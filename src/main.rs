mod app;
mod cdp;
mod downloads;
mod engine;
mod navigation;
mod storage;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Obscura — Private Browser")
            .with_inner_size([1240.0, 800.0])
            .with_min_inner_size([760.0, 520.0]),
        ..Default::default()
    };

    eframe::run_native(
        "ObscuraBrowser",
        options,
        Box::new(|creation_context| Ok(Box::new(app::ObscuraApp::new(creation_context)))),
    )
}
