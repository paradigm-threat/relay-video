//! Stream + wgpu write_texture — GPU upload cost without egui.

use crate::gpu_ctx::GpuCtx;
use crate::report::{tick_log, BenchResult};
use relay_video_core::ffmpeg_cli::{ffmpeg_on_path, ffprobe_media};
use relay_video_playback::{preview_dimensions, FrameStream};
use std::path::Path;
use std::sync::Arc;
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
        "gpu: {} ({out_w}x{out_h}, wgpu write_texture, {}s bench)",
        mkv.display(),
        duration.as_secs()
    );

    let end_sec = start_sec + duration.as_secs_f64() + 5.0;
    let mut stream = FrameStream::start(mkv, start_sec, Some(end_sec)).map_err(|e| e.to_string())?;
    let mut gpu = GpuCtx::new(out_w, out_h);

    let poll_interval = Duration::from_micros(16_667);
    let t0 = Instant::now();
    let mut frames = 0u64;
    let mut polls = 0u64;
    let mut last_report = Instant::now();
    let mut last_rgba: Option<Arc<Vec<u8>>> = None;

    while t0.elapsed() < duration {
        polls += 1;
        if let Some(frame) = stream.poll_frame() {
            gpu.upload(&frame);
            last_rgba = Some(Arc::clone(&frame.rgba));
            frames += 1;
        }
        if let Some(buf) = &last_rgba {
            std::hint::black_box(buf.len());
        }
        std::thread::sleep(poll_interval);
        if last_report.elapsed().as_secs_f64() >= 2.0 {
            tick_log("gpu", t0.elapsed().as_secs_f64(), frames, polls);
            last_report = Instant::now();
        }
    }

    stream.stop();
    Ok(BenchResult {
        scenario: "gpu",
        frames,
        polls,
        elapsed: t0.elapsed(),
        min_fps,
    })
}
