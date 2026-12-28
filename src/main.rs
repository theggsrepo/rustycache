//! RustyCache — desktop entry point.
//!
//! With no arguments the eframe/glow GUI is launched. Any argument runs the
//! headless CLI instead (see `rustycache::cli`, `--help` for usage).
//! All application code lives in the library crate (see `src/lib.rs`), which
//! is also what the Android build loads as a shared library.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // The release build uses the GUI subsystem; attach to the parent console
    // so `--help`, `--json` etc. still print when invoked from a terminal.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        #[cfg(windows)]
        attach_parent_console();
        std::process::exit(rustycache::cli::run(&args));
    }
    if let Err(e) = rustycache::run() {
        eprintln!("RustyCache failed to start: {e}");
        std::process::exit(1);
    }
}
