use crate::engine::{
    MediaOpenRequest, PlaybackEngine, PlaybackError, PlaybackMetadata,
};
use relay_video_core::timeline::EditTimeline;
use std::path::PathBuf;

/// Scheduler over source spans + patches. Phase 1: stub; wire ffmpeg/rust-av next.
pub struct VirtualDemuxEngine {
    duration_sec: f64,
    position_sec: f64,
    playing: bool,
}

impl Default for VirtualDemuxEngine {
    fn default() -> Self {
        Self {
            duration_sec: 0.0,
            position_sec: 0.0,
            playing: false,
        }
    }
}

impl PlaybackEngine for VirtualDemuxEngine {
    fn open(&mut self, _source: &MediaOpenRequest) -> Result<PlaybackMetadata, PlaybackError> {
        Err(PlaybackError::NotImplemented("open — wire ffprobe + demux"))
    }

    fn open_fanedit(
        &mut self,
        _manifest_dir: &PathBuf,
        timeline: &EditTimeline,
    ) -> Result<PlaybackMetadata, PlaybackError> {
        let duration = timeline
            .events
            .iter()
            .map(|e| e.out_end_sec)
            .fold(0.0_f64, f64::max);
        self.duration_sec = duration;
        self.position_sec = 0.0;
        Ok(PlaybackMetadata {
            duration_sec: duration,
            width: 0,
            height: 0,
        })
    }

    fn play(&mut self) {
        self.playing = true;
    }

    fn pause(&mut self) {
        self.playing = false;
    }

    fn seek_output(&mut self, t_sec: f64) -> Result<(), PlaybackError> {
        self.position_sec = t_sec.clamp(0.0, self.duration_sec);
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
