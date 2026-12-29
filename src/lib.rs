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

/// 64x64 RGBA pixels of the app logo, shown as the window/taskbar icon on
/// desktop platforms so the logo is present even when the binary is run
/// directly (e.g. from the release tarball without a desktop entry).
const WINDOW_ICON_RGBA: &[u8] = include_bytes!("../assets/icon64.rgba");

fn window_icon() -> egui::IconData {
    egui::IconData {
        rgba: WINDOW_ICON_RGBA.to_vec(),
        width: 64,
        height: 64,
    }
}

/// Runs the desktop application.
pub fn run() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        #[cfg(not(target_os = "ios"))]
        renderer: eframe::Renderer::Glow,
        #[cfg(target_os = "ios")]
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("RustyCache")
            .with_icon(std::sync::Arc::new(window_icon()))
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
