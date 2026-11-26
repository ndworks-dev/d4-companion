#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod guide;
mod hotkeys;
mod scanner;
mod views;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("D4 Companion")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "D4 Companion",
        options,
        Box::new(|cc| {
            // Optional build link as the first argument: `d4-companion <link>`.
            let link = std::env::args().nth(1);
            Ok(Box::new(app::CompanionApp::new(cc, link)))
        }),
    )
}
