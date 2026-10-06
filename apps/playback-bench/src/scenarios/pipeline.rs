//! Stream + background upload thread — mirrors desktop VideoSurface architecture.

use crate::gpu_ctx::GpuCtx;
use crate::report::BenchResult;
use relay_video_core::ffmpeg_cli::{ffmpeg_on_path, ffprobe_media};
use relay_video_playback::{preview_dimensions, DecodedFrame, FrameStream};
use std::path::Path;
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

struct UploadJob {
    rgba: Arc<Vec<u8>>,
    width: u32,
    height: u32,
}

struct UploadThread {
    tx: mpsc::SyncSender<UploadJob>,
    uploaded: Arc<std::sync::atomic::AtomicU64>,
    _handle: JoinHandle<()>,
}

impl UploadThread {
    fn spawn() -> Self {
        let (tx, rx) = mpsc::sync_channel::<UploadJob>(1);
        let uploaded = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let count = Arc::clone(&uploaded);
        let handle = thread::spawn(move || {
            let mut gpu: Option<GpuCtx> = None;
            while let Ok(mut job) = rx.recv() {
                while let Ok(newer) = rx.try_recv() {
                    job = newer;
                }
                let needs_gpu = gpu
                    .as_ref()
                    .is_none_or(|g| g.width != job.width || g.height != job.height);
                if needs_gpu {
                    gpu = Some(GpuCtx::new(job.width, job.height));
                }
                if let Some(g) = gpu.as_mut() {
                    let frame = DecodedFrame {
                        width: job.width,
                        height: job.height,
                        rgba: job.rgba,
                    };
                    g.upload(&frame);
                    count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
        });
        Self {
            tx,
            uploaded,
            _handle: handle,
        }
    }

    fn try_queue(&self, frame: &DecodedFrame) {
        let job = UploadJob {
            rgba: Arc::clone(&frame.rgba),
            width: frame.width,
            height: frame.height,
        };
        let _ = self.tx.try_send(job);
    }

    fn uploaded_frames(&self) -> u64 {
        self.uploaded.load(std::sync::atomic::Ordering::Relaxed)
    }
}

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
        "pipeline: {} ({out_w}x{out_h}, async upload thread, {}s bench)",
        mkv.display(),
        duration.as_secs()
    );

    let end_sec = start_sec + duration.as_secs_f64() + 5.0;
    let mut stream = FrameStream::start(mkv, start_sec, Some(end_sec)).map_err(|e| e.to_string())?;
    let uploader = UploadThread::spawn();

    let poll_interval = Duration::from_micros(16_667);
    let t0 = Instant::now();
    let mut frames = 0u64;
    let mut polls = 0u64;
    let mut last_report = Instant::now();

    while t0.elapsed() < duration {
        polls += 1;
        if let Some(frame) = stream.poll_frame() {
            uploader.try_queue(&frame);
            frames += 1;
        }
        std::thread::sleep(poll_interval);
        if last_report.elapsed().as_secs_f64() >= 2.0 {
            let uploaded = uploader.uploaded_frames();
            eprintln!(
                "  [{:.1}s] pipeline: {:.1} fps poll ({frames} frames, {uploaded} uploaded, {polls} polls)",
                t0.elapsed().as_secs_f64(),
                frames as f64 / t0.elapsed().as_secs_f64().max(0.001),
            );
            last_report = Instant::now();
        }
    }

    stream.stop();
    drop(uploader);

    Ok(BenchResult {
        scenario: "pipeline",
        frames,
        polls,
        elapsed: t0.elapsed(),
        min_fps,
    })
}
