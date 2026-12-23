#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod gui;
mod scan;
mod state;
#[cfg(test)]
mod tests;
mod theme;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960., 660.])
            .with_min_inner_size([680., 470.]),
        ..Default::default()
    };
    eframe::run_native(
        "NMRemove",
        options,
        Box::new(|cc| {
            theme::setup(&cc.egui_ctx);
            let mut app = gui::App::default();
            if let Some(dir) = std::env::args_os()
                .nth(1)
                .and_then(|p| p.into_string().ok())
            {
                app.state.input = dir;
                app.state.scan();
            }
            Ok(Box::new(app))
        }),
    )
}
