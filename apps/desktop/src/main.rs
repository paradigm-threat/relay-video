mod app;
mod cli;
mod diagnostics;
mod logging;
mod patch_status;
mod project_log;
mod recent;
mod statusbar;
mod theme;
mod video_surface;

use cli::parse as parse_cli;
use eframe::{Renderer, NativeOptions};

fn main() -> eframe::Result<()> {
    let run_id = format!("{:x}", std::process::id());
    let log = logging::init();
    tracing::info!(
        run_id = %run_id,
        pid = std::process::id(),
        log_file = %log.log_path.display(),
        version = env!("CARGO_PKG_VERSION"),
        "relay-video-desktop session start"
    );
    tracing::info!(
        decode_backend = diagnostics::DECODE_BACKEND,
        ui_renderer = "wgpu",
        "relay-video-desktop using wgpu renderer + GPU video surface"
    );

    let hw = relay_video_core::HardwareReport::probe();
    tracing::info!(
        ffmpeg_cli = hw.ffmpeg_cli,
        ffprobe_cli = hw.ffprobe_cli,
        cli_render = hw.ready_for_cli_render,
        hwaccels = ?hw.ffmpeg_hwaccels,
        vainfo = ?hw.vainfo,
        "hardware readiness"
    );
    if !hw.is_playback_ready() {
        tracing::warn!("no ffprobe on PATH — source probe and patch validation may fail");
    }

    let launch = parse_cli();
    if let Some(ref path) = launch.open {
        tracing::info!(path = %path.display(), "launch open requested");
    }

    let native_options = NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("relay-video"),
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
        "relay-video",
        native_options,
        Box::new(|cc| Ok(Box::new(app::RelayVideoApp::new(cc, launch)))),
    );
    match &result {
        Ok(()) => tracing::info!(run_id = %run_id, "relay-video-desktop session end"),
        Err(e) => tracing::error!(run_id = %run_id, error = %e, "relay-video-desktop exited with error"),
    }
    result
}
