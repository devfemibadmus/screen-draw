mod app;
mod capture;
mod drawing;
mod image_ops;
mod input;
mod models;
mod selection;
mod settings;
mod ui;

use app::ScreenDrawApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Screen Draw")
            .with_fullscreen(true)
            .with_decorations(false),
        ..Default::default()
    };

    eframe::run_native(
        "Screen Draw",
        options,
        Box::new(|cc| Ok(Box::new(ScreenDrawApp::new(cc)))),
    )
}
