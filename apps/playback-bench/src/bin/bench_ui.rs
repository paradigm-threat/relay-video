//! Minimal egui + wgpu video window — isolates UI presentation cost from full desktop chrome.

use clap::Parser;
use eframe::{NativeOptions, Renderer};
use relay_video_playback::agent_log;
use relay_video_playback::{DecodedFrame, FrameStream};
use relay_video_playback_bench::fixtures::resolve_mkv;
use relay_video_playback_bench::ui;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Parser)]
#[command(
    name = "relay-video-playback-bench-ui",
    about = "Minimal egui window playing real MKV — measures ui_hz vs headless pipeline"
)]
struct Cli {
    #[arg(long)]
    mkv: Option<PathBuf>,

    #[arg(long, default_value_t = 10)]
    seconds: u64,

    #[arg(long, default_value_t = 18.0)]
    min_fps: f64,

    #[arg(long, default_value_t = 0.0)]
    start_sec: f64,
}

struct BenchUiApp {
    stream: Option<FrameStream>,
    latest: Option<DecodedFrame>,
    frame_version: u64,
    video: ui::video_surface::VideoSurface,
    bench_start: Instant,
    bench_duration: Duration,
    min_fps: f64,
    done: Arc<AtomicBool>,
    ui_ticks: u64,
    poll_hits: u64,
    log_accum: f64,
    reported: bool,
}

impl BenchUiApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        mkv: &PathBuf,
        start_sec: f64,
        duration: Duration,
        min_fps: f64,
        done: Arc<AtomicBool>,
    ) -> Self {
        let end_sec = start_sec + duration.as_secs_f64() + 5.0;
        let stream = FrameStream::start(mkv, start_sec, Some(end_sec)).ok();
        Self {
            stream,
            latest: None,
            frame_version: 0,
            video: ui::video_surface::VideoSurface::new(cc),
            bench_start: Instant::now(),
            bench_duration: duration,
            min_fps,
            done,
            ui_ticks: 0,
            poll_hits: 0,
            log_accum: 0.0,
            reported: false,
        }
    }

    fn poll_stream(&mut self) {
        let Some(stream) = self.stream.as_mut() else {
            return;
        };
        if let Some(frame) = stream.poll_frame() {
            if frame.validate().is_ok() {
                self.latest = Some(frame);
                self.frame_version = self.frame_version.wrapping_add(1);
            }
        }
        if stream.is_dead() {
            self.stream = None;
        }
    }

    fn maybe_finish(&mut self, ctx: &egui::Context) {
        if self.bench_start.elapsed() < self.bench_duration || self.reported {
            return;
        }
        self.reported = true;
        let elapsed = self.bench_start.elapsed().as_secs_f64();
        let fps = self.poll_hits as f64 / elapsed.max(0.001);
        let ui_hz = self.ui_ticks as f64 / elapsed.max(0.001);
        let status = if fps >= self.min_fps { "PASS" } else { "FAIL" };
        eprintln!(
            "[{status}] bench-ui: {fps:.1} frame hits/s, {ui_hz:.1} ui_hz over {elapsed:.1}s"
        );
        agent_log(
            "bench-ui",
            "E",
            "bench_ui.rs:done",
            "egui bench complete",
            &format!(
                r#"{{"status":"{status}","poll_hit_hz":{fps:.2},"ui_hz":{ui_hz:.2},"ui_ticks":{},"poll_hits":{},"elapsed_s":{elapsed:.2},"min_fps":{}}}"#,
                self.ui_ticks, self.poll_hits, self.min_fps
            ),
        );
        self.done.store(fps >= self.min_fps, Ordering::Relaxed);
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

impl eframe::App for BenchUiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint();
        ctx.request_repaint_after(Duration::from_secs_f64(1.0 / 60.0));

        let fv_before = self.frame_version;
        self.poll_stream();
        let fv_after = self.frame_version;

        self.ui_ticks += 1;
        if fv_after > fv_before {
            self.poll_hits += 1;
        }

        let dt = ctx.input(|i| i.stable_dt) as f64;
        self.log_accum += dt;
        if self.log_accum >= 2.0 {
            let elapsed = self.bench_start.elapsed().as_secs_f64();
            let ui_hz = self.ui_ticks as f64 / elapsed.max(0.001);
            let hit_hz = self.poll_hits as f64 / elapsed.max(0.001);
            eprintln!(
                "  [{elapsed:.1}s] bench-ui: ui_hz={ui_hz:.1} poll_hit_hz={hit_hz:.1} stable_dt_ms={:.1}",
                dt * 1000.0
            );
            agent_log(
                "bench-ui",
                "E",
                "bench_ui.rs:tick",
                "egui playback loop",
                &format!(
                    r#"{{"ui_hz":{ui_hz:.1},"poll_hit_hz":{hit_hz:.1},"stable_dt_ms":{:.1},"frame_version":{}}}"#,
                    dt * 1000.0,
                    fv_after
                ),
            );
            self.log_accum = 0.0;
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("playback-bench-ui");
            ui.label(format!(
                "frames: {} | ui ticks: {}",
                self.poll_hits, self.ui_ticks
            ));
            self.video
                .show(ui, ctx, self.latest.as_ref(), self.frame_version);
        });

        self.maybe_finish(ctx);
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let mkv = resolve_mkv(cli.mkv.as_deref());
    if !mkv.exists() {
        eprintln!("mkv not found: {}", mkv.display());
        return ExitCode::from(2);
    }

    let duration = Duration::from_secs(cli.seconds);
    let done = Arc::new(AtomicBool::new(false));
    let done_out = Arc::clone(&done);
    let min_fps = cli.min_fps;
    let start_sec = cli.start_sec;
    let mkv_for_app = mkv.clone();

    eprintln!(
        "bench-ui: {} ({:.0}s, min {:.1} fps)",
        mkv.display(),
        duration.as_secs_f64(),
        min_fps
    );

    let native_options = NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 540.0])
            .with_title("relay-video playback-bench-ui"),
        renderer: Renderer::Wgpu,
        vsync: false,
        wgpu_options: {
            let mut cfg = eframe::egui_wgpu::WgpuConfiguration::default();
            cfg.desired_maximum_frame_latency = Some(1);
            if let eframe::egui_wgpu::WgpuSetup::CreateNew(ref mut setup) = cfg.wgpu_setup {
                setup.power_preference = eframe::wgpu::PowerPreference::HighPerformance;
            }
            cfg
        },
        ..Default::default()
    };

    let result = eframe::run_native(
        "playback-bench-ui",
        native_options,
        Box::new(move |cc| {
            Ok(Box::new(BenchUiApp::new(
                cc,
                &mkv_for_app,
                start_sec,
                duration,
                min_fps,
                done_out,
            )))
        }),
    );

    match result {
        Ok(()) => {
            if done.load(Ordering::Relaxed) {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(e) => {
            eprintln!("eframe error: {e}");
            ExitCode::from(2)
        }
    }
}
