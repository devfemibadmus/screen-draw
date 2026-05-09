mod app;
mod capture;
mod drawing;
mod hotkeys;
mod image_ops;
mod input;
mod models;
mod recorder;
mod selection;
mod settings;
mod ui;

use app::ScreenDrawApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Screen Draw")
            .with_maximized(true)
            .with_always_on_top()
            .with_transparent(true)
            .with_decorations(false),
        ..Default::default()
    };

    eframe::run_native(
        "Screen Draw",
        options,
        Box::new(|cc| Ok(Box::new(ScreenDrawApp::new(cc)))),
    )
}
