//! RustyCache — desktop entry point.
//!
//! eframe (glow backend) with a modern dark-themed, English UI.
//! All application code lives in the library crate (see `src/lib.rs`), which
//! is also what the Android build loads as a shared library.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result<()> {
    rustycache::run()
}
