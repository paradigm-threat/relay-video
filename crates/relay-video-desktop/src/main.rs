mod app;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt::init();
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("relay-video"),
        ..Default::default()
    };
    eframe::run_native(
        "relay-video",
        opts,
        Box::new(|cc| Ok(Box::new(app::RelayVideoApp::new(cc)))),
    )
}
