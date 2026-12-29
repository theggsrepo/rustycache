//! Build script: embeds the application icon and version metadata into the
//! Windows executable (`rustycache.exe`), so Explorer, shortcuts and the file
//! Properties dialog show the RustyCache logo instead of the default icon.
//!
//! Only runs for MSVC Windows targets (the shipped Windows builds); other
//! targets and cross-checks skip it.

fn main() {
    println!("cargo:rerun-if-changed=packaging/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" || target_env != "msvc" {
        return;
    }

    let mut res = winresource::WindowsResource::new();
    res.set_icon("packaging/icon.ico");
    res.set_language(0x0409); // en-US
    res.set("ProductName", "RustyCache");
    res.set("FileDescription", "RustyCache - safe cache cleaner");
    res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
    res.set("FileVersion", env!("CARGO_PKG_VERSION"));
    res.set("OriginalFilename", "rustycache.exe");
    res.set("CompanyName", "theggsrepo");
    res.set("LegalCopyright", "theggsrepo");
    res.compile().expect("failed to compile Windows resources");
}
