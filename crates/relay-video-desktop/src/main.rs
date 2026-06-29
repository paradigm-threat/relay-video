mod app;
mod logging;

fn main() -> eframe::Result<()> {
    let log = logging::init();
    tracing::info!(
        log_file = %log.log_path.display(),
        version = env!("CARGO_PKG_VERSION"),
        "relay-video-desktop starting"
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

    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("relay-video"),
        ..Default::default()
    };
    let result = eframe::run_native(
        "relay-video",
        opts,
        Box::new(|cc| Ok(Box::new(app::RelayVideoApp::new(cc)))),
    );
    match &result {
        Ok(()) => tracing::info!("relay-video-desktop exited normally"),
        Err(e) => tracing::error!(error = %e, "relay-video-desktop exited with error"),
    }
    result
}
