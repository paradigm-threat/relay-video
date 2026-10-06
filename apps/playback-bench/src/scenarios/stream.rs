//! ffmpeg stream + latest-frame slot consumer (no UI, no GPU).

use crate::report::{tick_log, BenchResult};
use relay_video_core::ffmpeg_cli::{ffmpeg_on_path, ffprobe_media};
use relay_video_playback::{preview_dimensions, FrameStream};
use std::path::Path;
use std::time::{Duration, Instant};

pub fn run(
    mkv: &Path,
    duration: Duration,
    start_sec: f64,
    min_fps: f64,
) -> Result<BenchResult, String> {
    if !ffmpeg_on_path() {
        return Err("ffmpeg not on PATH".into());
    }
    if !mkv.exists() {
        return Err(format!("mkv not found: {}", mkv.display()));
    }

    let probe = ffprobe_media(mkv).map_err(|e| e.to_string())?;
    let (out_w, out_h) = preview_dimensions(probe.width, probe.height);
    eprintln!(
        "stream: {} ({out_w}x{out_h} preview, start {start_sec:.1}s, {}s bench)",
        mkv.display(),
        duration.as_secs()
    );

    let end_sec = start_sec + duration.as_secs_f64() + 5.0;
    let mut stream = FrameStream::start(mkv, start_sec, Some(end_sec)).map_err(|e| e.to_string())?;

    let poll_interval = Duration::from_micros(16_667);
    let t0 = Instant::now();
    let mut frames = 0u64;
    let mut polls = 0u64;
    let mut last_report = Instant::now();

    while t0.elapsed() < duration {
        polls += 1;
        if stream.poll_frame().is_some() {
            frames += 1;
        }
        std::thread::sleep(poll_interval);
        if last_report.elapsed().as_secs_f64() >= 2.0 {
            tick_log("stream", t0.elapsed().as_secs_f64(), frames, polls);
            last_report = Instant::now();
        }
    }

    stream.stop();
    Ok(BenchResult {
        scenario: "stream",
        frames,
        polls,
        elapsed: t0.elapsed(),
        min_fps,
    })
}
