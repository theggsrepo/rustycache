//! RustyCache — library + Android entry point.
//!
//! The desktop binary (`src/main.rs`) simply calls [`run`]. On Android the
//! same crate is built as a `cdylib` and entered through [`android_main`].

pub mod app;
pub mod cleaner;
pub mod scanner;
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

/// Android entry point called by `android-activity`'s `NativeActivity` glue
/// on a dedicated native thread. The `AndroidApp` handle must be handed to
/// eframe/winit so it can create the event loop.
#[cfg(target_os = "android")]
mod android {
    use eframe::NativeOptions;
    use winit::platform::android::activity::AndroidApp;

    #[unsafe(no_mangle)]
    fn android_main(app: AndroidApp) {
        let options = NativeOptions {
            renderer: eframe::Renderer::Glow,
            android_app: Some(app),
            ..Default::default()
        };
        let _ = eframe::run_native(
            "RustyCache",
            options,
            Box::new(|cc| Ok(Box::new(crate::app::App::new(cc)))),
        );
    }
}
