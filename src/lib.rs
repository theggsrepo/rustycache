//! RustyCache — library + platform entry points.
//!
//! The desktop binary (`src/main.rs`) simply calls [`run`]. On Android the
//! same crate is built as a `cdylib` and entered through `android_main` in
//! [`android`].

#[cfg(target_os = "android")]
pub mod android;
#[cfg(target_os = "android")]
pub mod android_shell;
pub mod app;
pub mod cleaner;
pub mod cli;
pub mod config;
pub mod scanner;
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
pub mod shell_cache;
pub mod shizuku;
pub mod targets;
pub mod updater;

use eframe::egui;

/// Runs the desktop application.
pub fn run() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_title("RustyCache")
            .with_inner_size([880.0, 640.0])
            // Below ~700 px wide the UI switches to its compact (phone)
            // layout, so the desktop window can be shrunk down to that too.
            .with_min_inner_size([360.0, 480.0]),
        ..Default::default()
    };

    eframe::run_native(
        "RustyCache",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
