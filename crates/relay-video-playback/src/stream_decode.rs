//! Stream decoded RGBA frames from ffmpeg stdout (sequential decode — fast during play).

use crate::debug_log::agent_log;
use crate::decode::{premultiply_rgba_inplace, DecodedFrame};
use relay_video_core::ffmpeg_cli::{ffmpeg_on_path, ffprobe_media, FfmpegCliError};
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

/// Preview width during play — 640 keeps GPU upload fast on integrated graphics.
const PREVIEW_MAX_WIDTH: u32 = 640;

#[derive(Default)]
struct StreamSlot {
    frame: Option<DecodedFrame>,
    seq: u64,
    dead: bool,
}

pub struct FrameStream {
    slot: Arc<Mutex<StreamSlot>>,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    _child: Option<Child>,
    last_seq: u64,
}

impl FrameStream {
    /// Start streaming from `path` at `start_sec` until `end_sec` (media time, exclusive).
    /// Uses `-re` pacing for realtime playback.
    pub fn start(
        path: &Path,
        start_sec: f64,
        end_sec: Option<f64>,
    ) -> Result<Self, FfmpegCliError> {
        Self::start_with_pace(path, start_sec, end_sec, true)
    }

    /// `realtime_pace`: when false, omit `-re` so scrub/seek previews decode frames immediately.
    pub fn start_with_pace(
        path: &Path,
        start_sec: f64,
        end_sec: Option<f64>,
        realtime_pace: bool,
    ) -> Result<Self, FfmpegCliError> {
        if !ffmpeg_on_path() {
            return Err(FfmpegCliError::FfmpegNotFound);
        }
        if !path.exists() {
            return Err(FfmpegCliError::CommandFailed(format!(
                "missing file {}",
                path.display()
            )));
        }
        let probe = ffprobe_media(path)?;
        if probe.width == 0 || probe.height == 0 {
            return Err(FfmpegCliError::Parse("no video stream".into()));
        }
        let (out_w, out_h) = preview_dimensions(probe.width, probe.height);
        let frame_bytes = (out_w * out_h * 4) as usize;

        let start_s = format!("{start_sec:.3}");
        let mut args = vec![
            "-hide_banner".to_string(),
            "-loglevel".to_string(),
            "error".to_string(),
            "-ss".to_string(),
            start_s,
        ];
        if realtime_pace {
            args.push("-re".to_string());
        }
        args.push("-i".to_string());
        args.push(
            path.to_str()
                .ok_or_else(|| FfmpegCliError::Parse("non-utf8 path".into()))?
                .to_string(),
        );
        if let Some(end) = end_sec {
            args.push("-to".to_string());
            args.push(format!("{end:.3}"));
        }
        if !realtime_pace {
            args.extend([
                "-frames:v".into(),
                "1".into(),
            ]);
        }
        args.extend([
            "-threads".into(),
            "0".into(),
            "-an".into(),
            "-vf".into(),
            format!("scale={out_w}:{out_h}"),
            "-f".into(),
            "rawvideo".into(),
            "-pix_fmt".into(),
            "rgba".into(),
            "pipe:1".into(),
        ]);

        let mut child = Command::new("ffmpeg")
            .args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| FfmpegCliError::CommandFailed(e.to_string()))?;

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| FfmpegCliError::CommandFailed("no stdout".into()))?;

        let slot = Arc::new(Mutex::new(StreamSlot::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = Arc::clone(&stop);
        let slot_t = Arc::clone(&slot);
        let path_log = path.to_path_buf();

        let join = thread::spawn(move || {
            let t0 = Instant::now();
            let mut reader = stdout;
            let mut buf = vec![0u8; frame_bytes];
            let mut frames: u64 = 0;
            let mut last_log = Instant::now();
            loop {
                if stop_t.load(Ordering::Relaxed) {
                    break;
                }
                match read_exact(&mut reader, &mut buf) {
                    Ok(()) => {
                        frames += 1;
                        if last_log.elapsed().as_secs_f64() >= 1.0 {
                            // #region agent log
                            agent_log(
                                "bench",
                                "B",
                                "stream_decode.rs:producer",
                                "ffmpeg frame read",
                                &format!(
                                    r#"{{"frames":{frames},"elapsed_s":{:.3}}}"#,
                                    t0.elapsed().as_secs_f64()
                                ),
                            );
                            // #endregion
                            last_log = Instant::now();
                        }
                        let mut rgba = std::mem::take(&mut buf);
                        premultiply_rgba_inplace(&mut rgba);
                        let frame = DecodedFrame {
                            width: out_w,
                            height: out_h,
                            rgba: Arc::new(rgba),
                        };
                        if let Ok(mut g) = slot_t.lock() {
                            g.seq += 1;
                            g.frame = Some(frame);
                        }
                        buf = vec![0u8; frame_bytes];
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "ffmpeg stream read error");
                        if let Ok(mut g) = slot_t.lock() {
                            g.dead = true;
                        }
                        break;
                    }
                }
            }
            if let Ok(mut g) = slot_t.lock() {
                g.dead = true;
            }
            // #region agent log
            agent_log(
                "bench",
                "B",
                "stream_decode.rs:producer_end",
                "stream ended",
                &format!(
                    r#"{{"frames":{frames},"elapsed_s":{:.3},"fps":{:.2}}}"#,
                    t0.elapsed().as_secs_f64(),
                    frames as f64 / t0.elapsed().as_secs_f64().max(0.001)
                ),
            );
            // #endregion
            tracing::debug!(
                path = %path_log.display(),
                start_sec,
                frames,
                elapsed_ms = t0.elapsed().as_millis(),
                "stream decode ended"
            );
        });

        tracing::info!(
            path = %path.display(),
            start_sec,
            end_sec,
            out_w,
            out_h,
            "ffmpeg stream started"
        );

        Ok(Self {
            slot,
            stop,
            join: Some(join),
            _child: Some(child),
            last_seq: 0,
        })
    }

    pub fn is_dead(&self) -> bool {
        self.slot.lock().ok().is_some_and(|g| g.dead)
    }

    pub fn poll_frame(&mut self) -> Option<DecodedFrame> {
        let g = self.slot.lock().ok()?;
        if g.seq > self.last_seq {
            if let Some(frame) = g.frame.clone() {
                self.last_seq = g.seq;
                return Some(frame);
            }
        }
        None
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(child) = self._child.as_mut() {
            let _ = child.kill();
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }

    /// Kill ffmpeg without blocking the caller (join runs on a background thread).
    pub fn detach(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(child) = self._child.as_mut() {
            let _ = child.kill();
        }
        if let Some(j) = self.join.take() {
            std::thread::spawn(move || {
                let _ = j.join();
            });
        }
    }
}

impl Drop for FrameStream {
    fn drop(&mut self) {
        self.stop();
    }
}

fn read_exact(r: &mut impl Read, buf: &mut [u8]) -> Result<(), String> {
    let mut off = 0;
    while off < buf.len() {
        match r.read(&mut buf[off..]) {
            Ok(0) if off == 0 => return Err("unexpected EOF".into()),
            Ok(0) => return Err("truncated frame".into()),
            Ok(n) => off += n,
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}

pub fn preview_dimensions(src_w: u32, src_h: u32) -> (u32, u32) {
    let w = PREVIEW_MAX_WIDTH.min(src_w);
    let mut h = ((src_h as u64 * w as u64) / src_w.max(1) as u64) as u32;
    h &= !1;
    h = h.max(2);
    (w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_scales_to_max_width() {
        assert_eq!(preview_dimensions(1280, 692), (640, 346));
        assert_eq!(preview_dimensions(640, 360), (640, 360));
    }
}

#[cfg(test)]
mod stream_tests {
    use super::*;
    use relay_video_core::ffmpeg_cli::generate_noise_source;
    use std::time::{Duration, Instant};
    use tempfile::TempDir;

    #[test]
    fn stream_reads_multiple_frames() {
        if !ffmpeg_on_path() {
            return;
        }
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("t.mkv");
        generate_noise_source(&src, 1.0).unwrap();
        let mut stream = FrameStream::start(&src, 0.0, Some(1.0)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut count = 0;
        while Instant::now() < deadline {
            if stream.poll_frame().is_some() {
                count += 1;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        stream.stop();
        assert!(count >= 3, "expected multiple frames, got {count}");
    }

    #[test]
    #[ignore = "manual: benchmarks real 80GB source via ffmpeg stream"]
    fn spirited_away_stream_fps_benchmark() {
        use crate::debug_log::agent_log;
        use std::path::Path;

        if !ffmpeg_on_path() {
            return;
        }
        let src = Path::new(
            "/home/ari/Videos/FanEditRender/Spirited Away (2001) - Kid friendly/ Spirited Away~Sen to Chihiro no Kamikakushi (720p Blu-ray 8bit Dual Audio) [NoobSubs] [FAE6635D].mkv",
        );
        if !src.exists() {
            eprintln!("skip: Spirited Away source not found at {}", src.display());
            return;
        }

        let probe = ffprobe_media(src).expect("ffprobe");
        let (out_w, out_h) = preview_dimensions(probe.width, probe.height);

        let mut stream = FrameStream::start(src, 0.0, Some(15.0)).expect("stream start");
        let bench_duration = Duration::from_secs(10);
        let frame_interval = Duration::from_micros(16_667);
        let t0 = Instant::now();
        let mut consumer_frames = 0u64;
        let mut polls = 0u64;
        let mut last_report = Instant::now();

        while t0.elapsed() < bench_duration {
            polls += 1;
            if stream.poll_frame().is_some() {
                consumer_frames += 1;
            }
            std::thread::sleep(frame_interval);
            if last_report.elapsed().as_secs_f64() >= 2.0 {
                let elapsed = t0.elapsed().as_secs_f64();
                let consumer_fps = consumer_frames as f64 / elapsed;
                agent_log(
                    "bench-v2",
                    "C",
                    "stream_decode.rs:bench_tick",
                    "consumer fps sample",
                    &format!(
                        r#"{{"consumer_fps":{consumer_fps:.2},"consumer_frames":{consumer_frames},"polls":{polls},"elapsed_s":{elapsed:.2}}}"#
                    ),
                );
                eprintln!(
                    "  [{elapsed:.1}s] consumer_fps={consumer_fps:.1} polls={polls} frames={consumer_frames}"
                );
                last_report = Instant::now();
            }
        }

        stream.stop();
        let elapsed = t0.elapsed().as_secs_f64();
        let consumer_fps = consumer_frames as f64 / elapsed;
        agent_log(
            "bench-v2",
            "ALL",
            "stream_decode.rs:bench_done",
            "benchmark complete",
            &format!(
                r#"{{"consumer_fps":{consumer_fps:.2},"consumer_frames":{consumer_frames},"elapsed_s":{elapsed:.2},"out_w":{out_w},"out_h":{out_h}}}"#
            ),
        );
        eprintln!(
            "Spirited Away stream bench: consumer_fps={consumer_fps:.1} over {elapsed:.1}s"
        );
        assert!(
            consumer_fps >= 20.0,
            "consumer FPS {consumer_fps:.1} too low — need >= 20 for smooth playback"
        );
    }
}
