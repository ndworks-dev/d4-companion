#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod guide;
mod hotkeys;
mod icons;
mod scanner;
mod theme;
mod tooltip;
mod views;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("D4 Companion")
            .with_inner_size([1400.0, 880.0])
            .with_min_inner_size([1000.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "D4 Companion",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            icons::init(&cc.egui_ctx);
            // Optional build link as the first argument: `d4-companion <link>`.
            let link = std::env::args().nth(1);
            Ok(Box::new(app::CompanionApp::new(cc, link)))
        }),
    )
}
