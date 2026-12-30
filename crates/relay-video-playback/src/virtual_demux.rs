//! Virtual timeline playback with streaming decode during play.

use crate::debug_log::agent_log;
use crate::decode::{decode_video_frame_at, DecodeError, DecodedFrame};
use crate::engine::{
    MediaOpenRequest, PlaybackEngine, PlaybackError, PlaybackMetadata,
};
use crate::gate::{PlaybackGate, PlaybackGateState};
use crate::perf::PlaybackPerf;
use crate::stream_decode::FrameStream;
use relay_video_core::compile::compile_project;
use relay_video_core::project::Project;
use relay_video_core::scheduler::{ActiveSegment, SegmentScheduler};
use relay_video_core::segment::SegmentKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SOURCE_FRAME_SEC: f64 = 1001.0 / 24000.0;

/// Identity of the segment being streamed
#[derive(Debug, Clone, PartialEq)]
struct StreamKey {
    event_id: String,
    path: PathBuf,
}

pub struct VirtualDemuxEngine {
    duration_sec: f64,
    position_sec: f64,
    playing: bool,
    gate: PlaybackGateState,
    source_path: Option<PathBuf>,
    project_dir: Option<PathBuf>,
    scheduler: Option<SegmentScheduler>,
    latest_frame: Option<DecodedFrame>,
    stream: Option<FrameStream>,
    stream_key: Option<StreamKey>,
    perf: PlaybackPerf,
    frame_version: u64,
    /// Monotonic id for scrub seeks — stale decode results are discarded.
    scrub_generation: u64,
    /// Set on seek while paused; `poll_stream` starts decode without blocking UI.
    scrub_pending: bool,
    /// Generation of the in-flight scrub stream (if any).
    stream_scrub_generation: u64,
    /// Last scrub generation that produced a preview frame.
    scrub_satisfied_gen: u64,
}

impl Default for VirtualDemuxEngine {
    fn default() -> Self {
        Self {
            duration_sec: 0.0,
            position_sec: 0.0,
            playing: false,
            gate: PlaybackGateState::Idle,
            source_path: None,
            project_dir: None,
            scheduler: None,
            latest_frame: None,
            stream: None,
            stream_key: None,
            perf: PlaybackPerf::default(),
            frame_version: 0,
            scrub_generation: 0,
            scrub_pending: false,
            stream_scrub_generation: 0,
            scrub_satisfied_gen: 0,
        }
    }
}

impl VirtualDemuxEngine {
    pub fn gate_state(&self) -> &PlaybackGateState {
        &self.gate
    }

    pub fn latest_frame(&self) -> Option<&DecodedFrame> {
        self.latest_frame.as_ref()
    }

    pub fn perf(&self) -> &PlaybackPerf {
        &self.perf
    }

    pub fn frame_version(&self) -> u64 {
        self.frame_version
    }

    pub fn needs_poll(&self) -> bool {
        self.playing || self.scrub_pending || self.stream.is_some()
    }

    pub fn poll_stream(&mut self) {
        if self.scrub_pending && !self.playing && self.stream.is_none() {
            self.scrub_pending = false;
            self.ensure_stream();
        }

        let mut got_frame = false;
        let mut stream_dead = false;
        let frame_gen = self.stream_scrub_generation;
        if let Some(stream) = self.stream.as_mut() {
            if let Some(frame) = stream.poll_frame() {
                if frame.validate().is_ok() {
                    got_frame = true;
                    if self.playing || frame_gen == self.scrub_generation {
                        self.latest_frame = Some(frame);
                        self.frame_version = self.frame_version.wrapping_add(1);
                        self.perf.record_decode(Duration::from_micros(300));
                        if !self.playing {
                            self.scrub_satisfied_gen = self.scrub_generation;
                        }
                    }
                } else {
                    self.perf.record_error();
                }
            }
            stream_dead = stream.is_dead();
        }
        if stream_dead {
            tracing::debug!("ffmpeg stream ended — will restart if still playing");
            self.detach_stream();
            if self.playing {
                self.advance_past_current_segment();
                if self.at_end() {
                    tracing::info!(perf = %self.perf.summary(), "playback reached end");
                    self.playing = false;
                } else {
                    self.ensure_stream();
                }
            } else if self.stream_scrub_generation == self.scrub_generation
                && self.scrub_satisfied_gen != self.scrub_generation
            {
                // Scrub stream ended with no frame — retry once for this generation.
                self.scrub_pending = true;
            }
        } else if got_frame {
            if self.playing {
                self.advance_playhead_one_frame();
            } else {
                self.detach_stream();
            }
        } else if self.playing && self.stream.is_none() {
            self.ensure_stream();
        }
    }

    /// When ffmpeg hits EOF before the playhead leaves this output segment, jump to the next.
    fn advance_past_current_segment(&mut self) {
        let Some(seg) = self.active_segment() else {
            return;
        };
        let from = self.position_sec;
        let end = seg.output_end_sec;
        if from + 1e-6 >= end {
            self.position_sec = (from + SOURCE_FRAME_SEC).min(self.duration_sec);
        } else {
            self.position_sec = end;
        }
        self.stream_key = None;
        // #region agent log
        agent_log(
            "bench",
            "F",
            "virtual_demux.rs:advance_past_segment",
            "stream EOF — advance playhead",
            &format!(
                r#"{{"from_sec":{from:.3},"to_sec":{:.3},"event_id":"{}","output_end_sec":{end:.3}}}"#,
                self.position_sec,
                seg.event_id
            ),
        );
        // #endregion
    }

    fn advance_playhead_one_frame(&mut self) {
        if !self.playing {
            return;
        }
        if !PlaybackGate::can_play_full_timeline(&self.gate) {
            self.playing = false;
            self.stop_stream();
            return;
        }
        let prev_seg = self.active_segment().map(|s| s.event_id);
        self.position_sec = (self.position_sec + SOURCE_FRAME_SEC).min(self.duration_sec);
        if self.at_end() {
            tracing::info!(perf = %self.perf.summary(), "playback reached end");
            self.playing = false;
            self.stop_stream();
            return;
        }
        if prev_seg != self.active_segment().map(|s| s.event_id) {
            self.stream_key = None;
            self.ensure_stream();
        }
    }

    pub fn load_project(&mut self, project: &Project, project_dir: &Path) -> Result<(), PlaybackError> {
        self.stop_stream();
        self.source_path = Some(PathBuf::from(&project.source.path));
        self.project_dir = Some(project_dir.to_path_buf());
        let compiled = compile_project(project);
        self.scheduler = Some(SegmentScheduler::new(
            compiled.timeline.clone(),
            &project.source.path,
            project_dir,
        ));
        self.duration_sec = compiled.timeline.output_duration_sec();
        self.position_sec = 0.0;
        self.gate = PlaybackGate::evaluate(project, &project_dir.join("stamps/render.lock"));
        self.latest_frame = None;
        self.stream_key = None;
        self.perf = PlaybackPerf::default();
        self.frame_version = 0;
        self.scrub_generation = 0;
        self.scrub_pending = true;
        self.stream_scrub_generation = 0;
        self.scrub_satisfied_gen = 0;
        tracing::info!(
            project_dir = %project_dir.display(),
            source = %project.source.path,
            spans = project.spans.len(),
            output_duration_sec = self.duration_sec,
            gate = ?self.gate,
            "virtual demux loaded project"
        );
        Ok(())
    }

    pub fn set_gate(&mut self, gate: PlaybackGateState) {
        self.gate = gate;
    }

    /// Stop playback without blocking the UI thread (for seeks / scrub).
    pub fn halt_playback(&mut self) {
        self.playing = false;
        self.detach_stream();
    }

    fn at_end(&self) -> bool {
        self.duration_sec > 0.0 && self.position_sec >= self.duration_sec - 1e-4
    }

    fn stop_stream(&mut self) {
        if self.stream.is_some() {
            // #region agent log
            agent_log(
                "bench",
                "A",
                "virtual_demux.rs:stop_stream",
                "stream stopped",
                r#"{"reason":"explicit"}"#,
            );
            // #endregion
        }
        if let Some(mut s) = self.stream.take() {
            s.stop();
        }
        self.stream_key = None;
    }

    fn detach_stream(&mut self) {
        if let Some(s) = self.stream.take() {
            s.detach();
        }
        self.stream_key = None;
    }

    /// Update playhead immediately; decode preview on next `poll_stream` (non-blocking).
    fn request_scrub_preview(&mut self) {
        if self.playing {
            return;
        }
        self.scrub_generation = self.scrub_generation.wrapping_add(1);
        self.scrub_pending = true;
        self.detach_stream();
    }

    fn active_segment(&self) -> Option<ActiveSegment> {
        self.scheduler.as_ref()?.resolve(self.position_sec)
    }

    fn is_patch_kind(kind: SegmentKind) -> bool {
        matches!(
            kind,
            SegmentKind::VideoPatch | SegmentKind::AudioPatch | SegmentKind::AvPatch
        )
    }

    /// Scrub skips patch interiors (too short for a preview frame) — jump to adjacent source.
    fn snap_scrub_position(&self, target_sec: f64, from_sec: f64) -> f64 {
        if self.playing {
            return target_sec;
        }
        let Some(sched) = self.scheduler.as_ref() else {
            return target_sec;
        };
        let Some(event) = sched.timeline().event_at(target_sec) else {
            return target_sec;
        };
        if !Self::is_patch_kind(event.kind) {
            return target_sec;
        }
        let snapped = if target_sec < from_sec {
            (event.out_start_sec - SOURCE_FRAME_SEC).max(0.0)
        } else {
            (event.out_end_sec + SOURCE_FRAME_SEC).min(self.duration_sec)
        };
        // #region agent log
        agent_log(
            "ui",
            "H",
            "virtual_demux.rs:snap_scrub",
            "skip patch interior",
            &format!(
                r#"{{"from_sec":{from_sec:.3},"target_sec":{target_sec:.3},"snapped_sec":{snapped:.3},"patch_id":"{}"}}"#,
                event.id
            ),
        );
        // #endregion
        snapped
    }

    fn scrub_media_start(seg: &ActiveSegment, playing: bool) -> f64 {
        if playing {
            return seg.media_time_sec;
        }
        let remain = seg.media_end_sec - seg.media_time_sec;
        if remain >= SOURCE_FRAME_SEC * 2.0 {
            return seg.media_time_sec;
        }
        (seg.media_time_sec - SOURCE_FRAME_SEC * 5.0).max(0.0)
    }

    fn ensure_stream(&mut self) {
        let Some(seg) = self.active_segment() else {
            return;
        };
        if matches!(seg.kind, SegmentKind::AudioPatch) {
            return;
        }
        if !seg.media_path.exists() {
            return;
        }

        let key = StreamKey {
            event_id: seg.event_id.clone(),
            path: seg.media_path.clone(),
        };

        if self.stream_key.as_ref() == Some(&key) && self.stream.is_some() {
            return;
        }

        if self.playing {
            self.stop_stream();
        } else {
            self.detach_stream();
        }

        // #region agent log
        agent_log(
            "ui",
            "I",
            "virtual_demux.rs:ensure_stream",
            "starting new stream",
            &format!(
                r#"{{"event_id":"{}","media_time_sec":{:.3},"media_end_sec":{:.3},"scrub_gen":{},"playing":{}}}"#,
                seg.event_id,
                seg.media_time_sec,
                seg.media_end_sec,
                self.scrub_generation,
                self.playing
            ),
        );
        // #endregion

        let end_sec = if self.playing {
            Some(seg.media_end_sec)
        } else {
            None
        };

        let media_start = if self.playing {
            seg.media_time_sec
        } else {
            Self::scrub_media_start(&seg, false)
        };

        match FrameStream::start_with_pace(
            &seg.media_path,
            media_start,
            end_sec,
            self.playing,
        ) {
            Ok(s) => {
                self.stream_scrub_generation = self.scrub_generation;
                self.stream = Some(s);
                self.stream_key = Some(key);
            }
            Err(e) => {
                tracing::warn!(error = %e, path = %seg.media_path.display(), "stream start failed");
                self.perf.record_error();
            }
        }
    }

    fn refresh_still_frame(&mut self) {
        let Some(seg) = self.active_segment() else {
            if let Some(path) = self.source_path.clone() {
                self.decode_still(&path, self.position_sec);
            }
            return;
        };
        if matches!(seg.kind, SegmentKind::AudioPatch) {
            return;
        }
        if seg.media_path.exists() {
            self.decode_still(&seg.media_path, seg.media_time_sec);
        }
    }

    fn decode_still(&mut self, path: &Path, time_sec: f64) {
        let t0 = Instant::now();
        match decode_video_frame_at(path, time_sec) {
            Ok(frame) => {
                self.perf.record_decode(t0.elapsed());
                self.latest_frame = Some(frame);
                self.frame_version = self.frame_version.wrapping_add(1);
            }
            Err(DecodeError::NoVideo) => self.perf.record_error(),
            Err(e) => {
                self.perf.record_error();
                tracing::warn!(path = %path.display(), error = %e, "still frame decode failed");
            }
        }
    }
}

impl PlaybackEngine for VirtualDemuxEngine {
    fn open(&mut self, source: &MediaOpenRequest) -> Result<PlaybackMetadata, PlaybackError> {
        self.stop_stream();
        self.source_path = Some(source.path.clone());
        self.project_dir = None;
        self.scheduler = None;
        self.gate = PlaybackGateState::ReadyHardCutsOnly;
        let probe = crate::probe::probe_media(&source.path).map_err(|e| PlaybackError::Media(e.to_string()))?;
        self.duration_sec = probe.duration_sec;
        self.position_sec = 0.0;
        self.latest_frame = None;
        self.stream_key = None;
        self.perf = PlaybackPerf::default();
        self.frame_version = 0;
        self.refresh_still_frame();
        Ok(PlaybackMetadata {
            duration_sec: probe.duration_sec,
            width: probe.width,
            height: probe.height,
        })
    }

    fn open_fanedit(
        &mut self,
        project: &Project,
        project_dir: &PathBuf,
    ) -> Result<PlaybackMetadata, PlaybackError> {
        self.load_project(project, project_dir)?;
        if !PlaybackGate::can_play_full_timeline(&self.gate) {
            return Err(PlaybackError::StalePatches);
        }
        let w = self.latest_frame.as_ref().map(|f| f.width).unwrap_or(0);
        let h = self.latest_frame.as_ref().map(|f| f.height).unwrap_or(0);
        Ok(PlaybackMetadata {
            duration_sec: self.duration_sec,
            width: w,
            height: h,
        })
    }

    fn play(&mut self) -> Result<(), PlaybackError> {
        if !PlaybackGate::can_play_full_timeline(&self.gate) {
            return Err(PlaybackError::StalePatches);
        }
        if self.at_end() {
            self.position_sec = 0.0;
            self.stream_key = None;
            tracing::info!("playback restarting from beginning");
        }
        self.playing = true;
        self.ensure_stream();
        tracing::info!(
            position_sec = self.position_sec,
            duration_sec = self.duration_sec,
            "playback started (stream decode)"
        );
        Ok(())
    }

    fn pause(&mut self) {
        if self.playing {
            tracing::info!(position_sec = self.position_sec, "playback paused");
        }
        self.playing = false;
        self.stop_stream();
        self.request_scrub_preview();
    }

    fn tick(&mut self, _dt_sec: f64) {
        // Playhead advances on decoded frames in `poll_stream`, not wall clock.
    }

    fn seek_output(&mut self, t_sec: f64) -> Result<(), PlaybackError> {
        if !PlaybackGate::can_play_full_timeline(&self.gate) {
            return Err(PlaybackError::StalePatches);
        }
        let from = self.position_sec;
        let t0 = Instant::now();
        let target = t_sec.clamp(0.0, self.duration_sec);
        self.position_sec = self.snap_scrub_position(target, from);
        self.request_scrub_preview();
        // #region agent log
        agent_log(
            "ui",
            "G",
            "virtual_demux.rs:seek_output",
            "seek",
            &format!(
                r#"{{"from_sec":{from:.3},"target_sec":{target:.3},"position_sec":{:.3},"playing":{},"elapsed_ms":{:.1}}}"#,
                self.position_sec,
                self.playing,
                t0.elapsed().as_secs_f64() * 1000.0
            ),
        );
        // #endregion
        Ok(())
    }

    fn output_position(&self) -> f64 {
        self.position_sec
    }

    fn output_duration(&self) -> f64 {
        self.duration_sec
    }

    fn is_playing(&self) -> bool {
        self.playing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::PlaybackEngine;
    use relay_video_core::project::Project;
    use std::path::Path;
    use std::time::{Duration, Instant};

    #[test]
    #[ignore = "manual: full engine playback on Spirited Away source"]
    fn spirited_away_engine_playback_fps() {
        let src = "/home/ari/Videos/FanEditRender/Spirited Away (2001) - Kid friendly/ Spirited Away~Sen to Chihiro no Kamikakushi (720p Blu-ray 8bit Dual Audio) [NoobSubs] [FAE6635D].mkv";
        if !Path::new(src).exists() {
            return;
        }
        let project_dir = Path::new(
            "/home/ari/Videos/FanEdits/KidFriendly/Spirited Away (2001) - Kid friendly",
        );
        let raw = std::fs::read_to_string(project_dir.join("project.json")).unwrap();
        let project = Project::from_json(&raw).unwrap();

        let mut engine = VirtualDemuxEngine::default();
        engine.load_project(&project, project_dir).unwrap();
        engine.play().unwrap();

        let bench = Duration::from_secs(10);
        let t0 = Instant::now();
        let mut hits = 0u64;
        let mut ticks = 0u64;
        let mut last_fv = 0u64;
        while t0.elapsed() < bench {
            engine.poll_stream();
            ticks += 1;
            let fv = engine.frame_version();
            if fv > last_fv {
                hits += 1;
                last_fv = fv;
            }
            std::thread::sleep(Duration::from_micros(16_667));
        }
        let elapsed = t0.elapsed().as_secs_f64();
        let hit_hz = hits as f64 / elapsed;
        eprintln!("engine play: {hit_hz:.1} frame hits/s over {elapsed:.1}s ({hits} hits, {ticks} ticks)");
        assert!(hit_hz >= 18.0, "engine frame rate {hit_hz:.1} too low");
    }
}
