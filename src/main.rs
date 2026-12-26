//! RustyCache — entry point.
//!
//! eframe (glow backend) with a modern dark-themed, English UI.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod cleaner;
mod scanner;
mod targets;
mod updater;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_title("RustyCache")
            .with_inner_size([880.0, 640.0])
            .with_min_inner_size([700.0, 500.0]),
        ..Default::default()
    };

    eframe::run_native(
        "RustyCache",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
