#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod guide;
mod hotkeys;
mod icons;
mod scanner;
mod theme;
mod tooltip;
mod update;
mod views;

fn main() -> eframe::Result {
    let result = run();
    // After an in-app update: start the new version once this one is gone.
    update::restart_if_requested();
    result
}

fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("D4 Companion")
            .with_inner_size([1400.0, 880.0])
            .with_min_inner_size([1000.0, 640.0])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
                    .unwrap_or_default(),
            ),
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
