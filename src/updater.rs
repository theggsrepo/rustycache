//! Self-update from GitHub Releases (no external crates).
//!
//! Checks `releases/latest`, compares the tag with the running version and
//! installs the matching asset for the running platform:
//! - Linux AppImage: downloads the new AppImage, atomically replaces the
//!   running one and restarts it.
//! - Linux binary / FreeBSD (tarball or package-managed installs): downloads
//!   the release tarball, extracts the new binary and atomically replaces the
//!   running executable (using `pkexec install` when the location is root-owned).
//! - Windows: downloads the NSIS installer (`rustycache-setup-*.exe`) and
//!   launches it; the app exits so the installer can replace the binary.
//! - macOS: downloads the `.dmg` and opens it in Finder (`hdiutil attach`)
//!   so the new app can be dragged to Applications.
//!
//! Uses `curl` (present on Linux and on Windows 10+), `wget`, or FreeBSD's
//! `fetch` for the HTTP work.

use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

/// Latest-release API endpoint of the repository.
const API_URL: &str = "https://api.github.com/repos/theggsrepo/rustycache/releases/latest";

/// A newer release found on GitHub.
#[derive(Debug, Clone)]
pub struct UpdateInfo {
    /// Version without the leading `v` (e.g. "1.2.3").
    pub version: String,
    /// Direct download URL of the asset for this platform.
    pub url: String,
    /// File name of the asset (used to look up its checksum).
    pub asset_name: String,
    /// URL of the release's `SHA256SUMS` asset (None if the release has none).
    pub sha256sums_url: Option<String>,
}

/// What happened after the update was downloaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallOutcome {
    /// A file (AppImage or executable) was replaced — restart this path to
    /// run the new build.
    Restart(PathBuf),
    /// An external installer / disk image was launched — the app should exit now.
    Launched,
}

/// How this build is packaged, which decides the asset and install method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    LinuxAppImage,
    LinuxBinary,
    Windows,
    MacOs,
    FreeBsd,
    Android,
    Unsupported,
}

/// The running app version (from Cargo.toml).
pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

// ----------------------------------------------------------------------
// Minimal JSON helpers (the GitHub API response is trusted-shape enough
// for simple string lookups; no serde dependency needed)
// ----------------------------------------------------------------------

/// Extract the first `"<key>": "value"` string value.
fn json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":");
    let start = json.find(&needle)? + needle.len();
    let rest = &json[start..];
    let quote = rest.find('"')?;
    let rest = &rest[quote + 1..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

/// All `"browser_download_url": "..."` values in order.
fn asset_urls(json: &str) -> Vec<String> {
    let needle = "\"browser_download_url\":";
    let mut out = Vec::new();
    let mut rest = json;
    while let Some(pos) = rest.find(needle) {
        let after = &rest[pos + needle.len()..];
        let Some(q1) = after.find('"') else { break };
        let after = &after[q1 + 1..];
        let Some(q2) = after.find('"') else { break };
        out.push(after[..q2].to_owned());
        rest = &after[q2 + 1..];
    }
    out
}

/// Parse "1.2.3" (optionally prefixed with `v`) into numeric components.
fn parse_version(v: &str) -> [u64; 3] {
    let v = v.trim().trim_start_matches('v');
    let mut parts = [0u64; 3];
    for (i, part) in v.split('.').take(3).enumerate() {
        let num: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
        parts[i] = num.parse().unwrap_or(0);
    }
    parts
}

/// `latest` is strictly newer than `current`?
pub fn is_newer(latest: &str, current: &str) -> bool {
    parse_version(latest) > parse_version(current)
}

/// File name portion of a URL.
fn url_file_name(url: &str) -> String {
    url.rsplit('/').next().unwrap_or(url).to_owned()
}

/// Finds the `SHA256SUMS` asset URL in a GitHub release's asset URLs.
fn pick_sha256sums(urls: &[String]) -> Option<String> {
    urls.iter()
        .find(|u| url_file_name(u) == "SHA256SUMS")
        .cloned()
}

/// Parses the expected SHA-256 hash for `file_name` from a `sha256sum`
/// style file (`<hex>  <name>` or `<hex> *<name>` lines).
pub fn parse_sha256sums(text: &str, file_name: &str) -> Option<String> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(name)) = (parts.next(), parts.next()) else {
            continue;
        };
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let name = name.trim_start_matches('*');
        if name == file_name || name.rsplit('/').next() == Some(file_name) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// SHA-256 of a file as lowercase hex.
pub fn sha256_file(path: &Path) -> Result<String, String> {
    let data = std::fs::read(path).map_err(|e| format!("okunamadı: {e}"))?;
    let mut hasher = Sha256::new();
    hasher.update(&data);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    Ok(out)
}

/// Verifies `path` against an expected lowercase hex SHA-256.
pub fn verify_sha256(path: &Path, expected: &str) -> Result<(), String> {
    let actual = sha256_file(path)?;
    let expected = expected.to_ascii_lowercase();
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "checksum mismatch: expected {expected}, got {actual}"
        ))
    }
}

/// Downloads `url` to `dest` and verifies it against the release's SHA256SUMS.
/// Nothing is replaced or launched unless the checksum matches.
fn download_verified(url: &str, dest: &Path, info: &UpdateInfo) -> Result<(), String> {
    let sums_url = info
        .sha256sums_url
        .as_deref()
        .ok_or("release has no SHA256SUMS file; refusing unverified update")?;
    let sums = fetch_text(sums_url)?;
    let expected = parse_sha256sums(&sums, &info.asset_name)
        .ok_or_else(|| format!("no SHA256SUMS entry for {}", info.asset_name))?;
    download(url, dest)?;
    verify_sha256(dest, &expected).map_err(|e| {
        let _ = std::fs::remove_file(dest);
        e
    })
}

/// Which packaging is this process running from?
pub fn current_platform() -> Platform {
    #[cfg(windows)]
    {
        Platform::Windows
    }
    #[cfg(target_os = "macos")]
    {
        Platform::MacOs
    }
    #[cfg(target_os = "freebsd")]
    {
        Platform::FreeBsd
    }
    #[cfg(target_os = "android")]
    {
        Platform::Android
    }
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("APPIMAGE").is_some() {
            Platform::LinuxAppImage
        } else {
            Platform::LinuxBinary
        }
    }
    #[cfg(not(any(
        windows,
        target_os = "macos",
        target_os = "freebsd",
        target_os = "android",
        target_os = "linux"
    )))]
    {
        Platform::Unsupported
    }
}

/// Pick the release asset for `platform` + CPU architecture (must match the
/// names produced by `.github/workflows/release.yml`).
fn pick_asset_for(urls: &[String], platform: Platform, arch: &str) -> Option<String> {
    let find =
        |pred: &dyn Fn(&str) -> bool| urls.iter().find(|u| pred(&u.to_ascii_lowercase())).cloned();
    match platform {
        Platform::Windows => find(&|u| u.ends_with(".exe") && u.contains("setup")),
        Platform::MacOs => {
            let arch_tag = match arch {
                "aarch64" => "arm64",
                "x86_64" => "x86_64",
                _ => return None,
            };
            find(&|u| u.ends_with(".dmg") && u.contains("-macos-") && u.contains(arch_tag))
        }
        Platform::FreeBsd => {
            if arch != "x86_64" {
                return None;
            }
            find(&|u| u.ends_with(".tar.gz") && u.contains("freebsd"))
        }
        Platform::LinuxAppImage => match arch {
            "x86_64" => find(&|u| u.ends_with(".appimage") && u.contains("x86_64")),
            "aarch64" => find(&|u| u.ends_with(".appimage") && u.contains("aarch64")),
            _ => None,
        },
        Platform::LinuxBinary => {
            if arch != "x86_64" {
                return None;
            }
            find(&|u| u.ends_with(".tar.gz") && u.contains("linux") && u.contains("x86_64"))
        }
        Platform::Android | Platform::Unsupported => None,
    }
}

/// Pick the release asset for the running platform/architecture.
fn pick_asset(urls: &[String]) -> Option<String> {
    pick_asset_for(urls, current_platform(), std::env::consts::ARCH)
}

/// Is automatic updating possible for how this build is running?
pub fn update_supported() -> bool {
    !matches!(
        current_platform(),
        Platform::Android | Platform::Unsupported
    )
}

// ----------------------------------------------------------------------
// Network
// ----------------------------------------------------------------------

fn fetch_text(url: &str) -> Result<String, String> {
    if let Ok(out) = Command::new("curl")
        .args(["-fsSL", "--max-time", "15", "-A", "rustycache-updater", url])
        .output()
    {
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
        }
    }
    if let Ok(out) = Command::new("wget")
        .args(["-qO-", "--timeout=15", url])
        .output()
    {
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
        }
    }
    if let Ok(out) = Command::new("fetch")
        .args(["-q", "-T", "15", "-o", "-", url])
        .output()
    {
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
        }
    }
    Err(format!(
        "indirme başarısız (curl/wget/fetch çalışmadı): {url}"
    ))
}

/// Download `url` to `dest`.
fn download(url: &str, dest: &Path) -> Result<(), String> {
    let dest_str = dest.to_string_lossy().into_owned();
    if let Ok(out) = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "300",
            "-A",
            "rustycache-updater",
            "-o",
            &dest_str,
            url,
        ])
        .output()
    {
        if out.status.success() {
            return Ok(());
        }
    }
    if let Ok(out) = Command::new("wget")
        .args(["-qO", &dest_str, "--timeout=300", url])
        .output()
    {
        if out.status.success() {
            return Ok(());
        }
    }
    if let Ok(out) = Command::new("fetch")
        .args(["-q", "-T", "300", "-o", &dest_str, url])
        .output()
    {
        if out.status.success() {
            return Ok(());
        }
    }
    Err(format!("indirme başarısız: {url}"))
}

// ----------------------------------------------------------------------
// Install helpers
// ----------------------------------------------------------------------

/// Unique scratch directory under the system temp dir.
fn work_dir() -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("rustycache-update-{}-{n}", std::process::id()))
}

/// Replaces `target` with `src` atomically: the new file is staged next to
/// the target (same filesystem, so `rename` never hits EXDEV even when /tmp
/// is a different mount, e.g. tmpfs vs. a home partition), made executable and
/// renamed over the target. If the target directory is not writable (system
/// install e.g. /usr/bin, /opt), retries through `pkexec install`.
fn atomic_replace(src: &Path, target: &Path) -> Result<(), String> {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| format!("invalid target path: {}", target.display()))?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| String::from("rustycache"));
    let staged = parent.join(format!(".{name}.update-{}", std::process::id()));
    let result = (|| -> std::io::Result<()> {
        std::fs::copy(src, &staged)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::rename(&staged, target)
    })();
    match result {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&staged);
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                // EACCES (13) / EPERM (1) / EROFS (30): install location is
                // root-owned. Ask the desktop polkit agent for help.
                let code = e.raw_os_error().unwrap_or(0);
                if matches!(e.kind(), std::io::ErrorKind::PermissionDenied) || code == 30 {
                    if let Ok(status) = Command::new("pkexec")
                        .args(["install", "-Dm755"])
                        .arg(src)
                        .arg(target)
                        .status()
                    {
                        if status.success() {
                            return Ok(());
                        }
                    }
                }
            }
            Err(format!("değiştirilemedi: {}: {e}", target.display()))
        }
    }
}

/// Finds the `rustycache` binary inside an extracted release archive.
fn find_binary(dir: &Path, name: &str) -> Option<PathBuf> {
    let staged = dir.join("stage").join(name);
    if staged.is_file() {
        return Some(staged);
    }
    let direct = dir.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().and_then(|n| n.to_str()) == Some(name) {
                return Some(path);
            }
        }
    }
    None
}

fn install_windows(info: &UpdateInfo) -> Result<InstallOutcome, String> {
    let dest = std::env::temp_dir().join("rustycache-setup.exe");
    download_verified(&info.url, &dest, info)?;
    Command::new(&dest)
        .spawn()
        .map_err(|e| format!("kurulum başlatılamadı: {e}"))?;
    Ok(InstallOutcome::Launched)
}

fn install_macos(info: &UpdateInfo) -> Result<InstallOutcome, String> {
    let dir = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Downloads"))
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let dest = dir.join(&info.asset_name);
    download_verified(&info.url, &dest, info)?;
    let status = Command::new("hdiutil")
        .arg("attach")
        .arg(&dest)
        .status()
        .map_err(|e| format!("hdiutil attach çalıştırılamadı: {e}"))?;
    if !status.success() {
        return Err(format!("hdiutil attach başarısız ({status})"));
    }
    Ok(InstallOutcome::Launched)
}

/// Downloads the new AppImage, verifies it and atomically replaces `appimage`.
fn install_appimage_to(info: &UpdateInfo, appimage: &Path) -> Result<InstallOutcome, String> {
    let target = std::fs::canonicalize(appimage).unwrap_or_else(|_| appimage.to_path_buf());
    let work = work_dir();
    std::fs::create_dir_all(&work).map_err(|e| format!("geçici dizin: {e}"))?;
    let downloaded = work.join(&info.asset_name);
    let res = download_verified(&info.url, &downloaded, info)
        .and_then(|()| atomic_replace(&downloaded, &target));
    let _ = std::fs::remove_dir_all(&work);
    res?;
    Ok(InstallOutcome::Restart(target))
}

/// Downloads the release tarball, extracts the binary and atomically replaces
/// the executable at `exe`.
fn install_binary_to(info: &UpdateInfo, exe: &Path) -> Result<InstallOutcome, String> {
    let target = std::fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
    let work = work_dir();
    let extract = work.join("extract");
    let archive = work.join(&info.asset_name);
    std::fs::create_dir_all(&extract).map_err(|e| format!("geçici dizin: {e}"))?;
    let outcome = (|| -> Result<InstallOutcome, String> {
        download_verified(&info.url, &archive, info)?;
        let status = Command::new("tar")
            .arg("-xzf")
            .arg(&archive)
            .arg("-C")
            .arg(&extract)
            .status()
            .map_err(|e| format!("tar çalıştırılamadı: {e}"))?;
        if !status.success() {
            return Err(format!("arşiv açılamadı ({status})"));
        }
        let binary =
            find_binary(&extract, "rustycache").ok_or("arşivde rustycache ikilisi bulunamadı")?;
        atomic_replace(&binary, &target)?;
        Ok(InstallOutcome::Restart(target))
    })();
    let _ = std::fs::remove_dir_all(&work);
    outcome
}

// ----------------------------------------------------------------------
// Public entry points (called from background threads in app.rs)
// ----------------------------------------------------------------------

/// Query GitHub for a newer release. `Ok(None)` = already up to date.
pub fn check_for_update() -> Result<Option<UpdateInfo>, String> {
    if !update_supported() {
        return Ok(None);
    }
    let body = fetch_text(API_URL)?;
    let tag = json_string(&body, "tag_name").ok_or("sürüm bilgisi okunamadı")?;
    if !is_newer(&tag, current_version()) {
        return Ok(None);
    }
    let urls = asset_urls(&body);
    let url = pick_asset(&urls).ok_or("bu platform için paket yok")?;
    let asset_name = url_file_name(&url);
    Ok(Some(UpdateInfo {
        version: tag.trim_start_matches('v').to_owned(),
        url,
        asset_name,
        sha256sums_url: pick_sha256sums(&urls),
    }))
}

/// Download and install the update.
pub fn install_update(info: &UpdateInfo) -> Result<InstallOutcome, String> {
    match current_platform() {
        Platform::Windows => install_windows(info),
        Platform::MacOs => install_macos(info),
        Platform::LinuxAppImage => {
            let appimage = std::env::var_os("APPIMAGE")
                .map(PathBuf::from)
                .ok_or("APPIMAGE ortam değişkeni yok")?;
            install_appimage_to(info, &appimage)
        }
        Platform::LinuxBinary | Platform::FreeBsd => {
            let exe =
                std::env::current_exe().map_err(|e| format!("çalışan ikili bulunamadı: {e}"))?;
            install_binary_to(info, &exe)
        }
        Platform::Android | Platform::Unsupported => Err(String::from(
            "otomatik güncelleme bu platformda desteklenmiyor",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::collections::HashMap;
    #[cfg(unix)]
    use std::io::{Read, Write};
    #[cfg(unix)]
    use std::net::TcpListener;
    #[cfg(unix)]
    use std::sync::Arc;
    #[cfg(unix)]
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn version_comparison() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.0.9", "0.1.0"));
        assert_eq!(parse_version("v2.3.4"), [2, 3, 4]);
    }

    fn sample_info(urls: &[String], asset: &str) -> UpdateInfo {
        UpdateInfo {
            version: String::from("1.2.3"),
            url: asset.to_owned(),
            asset_name: url_file_name(asset),
            sha256sums_url: pick_sha256sums(urls),
        }
    }

    #[test]
    fn sha256_known_vector() {
        let path = std::env::temp_dir().join(format!("rc-sha-test-{}", std::process::id()));
        std::fs::write(&path, b"abc").unwrap();
        // SHA-256("abc") — FIPS 180-4 test vector.
        assert_eq!(
            sha256_file(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(
            verify_sha256(
                &path,
                "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"
            )
            .is_ok()
        );
        assert!(verify_sha256(&path, "00").is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn parses_sha256sums_file() {
        let sums = "aaaa\n\
1111111111111111111111111111111111111111111111111111111111111111  rustycache-1.0.0-x86_64.AppImage\n\
2222222222222222222222222222222222222222222222222222222222222222 *rustycache-setup-v1.0.0.exe\n";
        assert_eq!(
            parse_sha256sums(sums, "rustycache-setup-v1.0.0.exe").as_deref(),
            Some("2222222222222222222222222222222222222222222222222222222222222222")
        );
        assert_eq!(
            parse_sha256sums(sums, "rustycache-1.0.0-x86_64.AppImage").as_deref(),
            Some("1111111111111111111111111111111111111111111111111111111111111111")
        );
        assert!(parse_sha256sums(sums, "other.bin").is_none());
    }

    #[test]
    fn picks_sha256sums_asset() {
        let urls = vec![
            String::from("https://example.com/rustycache-v1.0.0-x86_64.AppImage"),
            String::from("https://example.com/SHA256SUMS"),
        ];
        assert_eq!(
            pick_sha256sums(&urls).as_deref(),
            Some("https://example.com/SHA256SUMS")
        );
        assert!(pick_sha256sums(&urls[..1]).is_none());
        let info = sample_info(&urls, &urls[0]);
        assert_eq!(info.asset_name, "rustycache-v1.0.0-x86_64.AppImage");
        assert!(info.sha256sums_url.is_some());
    }

    /// Real asset names of the v1.1.1 release.
    fn release_urls() -> Vec<String> {
        [
            "rustycache-1.1.1-android-arm64.apk",
            "rustycache-1.1.1-linux-x86_64.tar.gz",
            "rustycache-1.1.1-macos-arm64.dmg",
            "rustycache-freebsd-amd64.tar.gz",
            "rustycache-setup-v1.1.1.exe",
            "rustycache-v1.1.1-windows-x86_64.zip",
            "rustycache-v1.1.1-x86_64.AppImage",
            "rustycache_1.1.1_amd64.deb",
            "SHA256SUMS",
        ]
        .iter()
        .map(|n| format!("https://github.com/theggsrepo/rustycache/releases/download/v1.1.1/{n}"))
        .collect()
    }

    #[test]
    fn picks_asset_per_platform() {
        let urls = release_urls();
        assert_eq!(
            pick_asset_for(&urls, Platform::LinuxAppImage, "x86_64").as_deref(),
            Some(urls[6].as_str())
        );
        assert_eq!(
            pick_asset_for(&urls, Platform::LinuxBinary, "x86_64").as_deref(),
            Some(urls[1].as_str())
        );
        assert_eq!(
            pick_asset_for(&urls, Platform::Windows, "x86_64").as_deref(),
            Some(urls[4].as_str())
        );
        assert_eq!(
            pick_asset_for(&urls, Platform::MacOs, "aarch64").as_deref(),
            Some(urls[2].as_str())
        );
        assert_eq!(
            pick_asset_for(&urls, Platform::FreeBsd, "x86_64").as_deref(),
            Some(urls[3].as_str())
        );
        // No asset for unsupported architectures / platforms.
        assert!(pick_asset_for(&urls, Platform::MacOs, "x86_64").is_none());
        assert!(pick_asset_for(&urls, Platform::FreeBsd, "aarch64").is_none());
        assert!(pick_asset_for(&urls, Platform::Android, "aarch64").is_none());
        assert!(pick_asset_for(&urls, Platform::Unsupported, "x86_64").is_none());
    }

    #[test]
    fn parses_github_style_json() {
        let json = r#"{
            "tag_name": "v0.2.0",
            "assets": [
                {"name": "x.AppImage", "browser_download_url": "https://example.com/rustycache-v0.2.0-x86_64.AppImage"},
                {"name": "setup.exe", "browser_download_url": "https://example.com/rustycache-setup-v0.2.0.exe"}
            ]
        }"#;
        assert_eq!(json_string(json, "tag_name").as_deref(), Some("v0.2.0"));
        let urls = asset_urls(json);
        assert_eq!(urls.len(), 2);
        assert_eq!(
            pick_asset_for(&urls, Platform::LinuxAppImage, "x86_64").as_deref(),
            Some("https://example.com/rustycache-v0.2.0-x86_64.AppImage")
        );
        assert_eq!(
            pick_asset_for(&urls, Platform::Windows, "x86_64").as_deref(),
            Some("https://example.com/rustycache-setup-v0.2.0.exe")
        );
        // A Linux tarball install must not grab the AppImage or the setup exe.
        assert!(pick_asset_for(&urls, Platform::LinuxBinary, "x86_64").is_none());
    }

    // ------------------------------------------------------------------
    // Install-path tests with a tiny local HTTP server (Unix only)
    // ------------------------------------------------------------------

    #[cfg(unix)]
    struct Server {
        url: String,
        stop: Arc<AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    #[cfg(unix)]
    impl Server {
        fn start(files: HashMap<String, Vec<u8>>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
            listener.set_nonblocking(true).expect("nonblocking");
            let port = listener.local_addr().unwrap().port();
            let stop = Arc::new(AtomicBool::new(false));
            let stop_bg = Arc::clone(&stop);
            let handle = std::thread::spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let mut buf = [0u8; 4096];
                            let n = stream.read(&mut buf).unwrap_or(0);
                            let req = String::from_utf8_lossy(&buf[..n]);
                            let path = req
                                .lines()
                                .next()
                                .and_then(|l| l.split_whitespace().nth(1))
                                .unwrap_or("/");
                            let body = files.get(path).cloned();
                            let (status, payload) = match body {
                                Some(b) => ("200 OK", b),
                                None => ("404 Not Found", Vec::new()),
                            };
                            let header = format!(
                                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                payload.len()
                            );
                            let _ = stream.write_all(header.as_bytes());
                            let _ = stream.write_all(&payload);
                            let _ = stream.flush();
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(std::time::Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                url: format!("http://127.0.0.1:{port}"),
                stop,
                handle: Some(handle),
            }
        }
    }

    #[cfg(unix)]
    impl Drop for Server {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    #[cfg(unix)]
    fn sha256_hex(data: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(data);
        let digest = hasher.finalize();
        let mut out = String::new();
        for b in digest {
            use std::fmt::Write as _;
            let _ = write!(out, "{b:02x}");
        }
        out
    }

    #[cfg(unix)]
    fn test_dir(name: &str) -> PathBuf {
        // Under the project's target/ (a different filesystem from /tmp on
        // many systems), so the cross-device rename bug would be caught here.
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("rc-upd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create test dir");
        dir
    }

    #[cfg(unix)]
    #[test]
    fn appimage_update_replaces_across_filesystems() {
        let payload = b"NEW-APPIMAGE-CONTENT".to_vec();
        let asset = "rustycache-v9.9.9-x86_64.AppImage";
        let sums = format!("{}  {asset}\n", sha256_hex(&payload));
        let mut files = HashMap::new();
        files.insert(format!("/{asset}"), payload.clone());
        files.insert(String::from("/SHA256SUMS"), sums.into_bytes());
        let server = Server::start(files);
        let info = UpdateInfo {
            version: String::from("9.9.9"),
            url: format!("{}/{asset}", server.url),
            asset_name: String::from(asset),
            sha256sums_url: Some(format!("{}/SHA256SUMS", server.url)),
        };

        let dir = test_dir("appimage");
        let target = dir.join("RustyCache.AppImage");
        std::fs::write(&target, b"OLD").unwrap();

        let outcome = install_appimage_to(&info, &target).expect("install");
        assert_eq!(outcome, InstallOutcome::Restart(target.clone()));
        assert_eq!(std::fs::read(&target).unwrap(), payload);
        // Executable bit set on the replaced file.
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&target).unwrap().permissions().mode();
        assert_ne!(mode & 0o111, 0, "new AppImage must be executable");
        // No staged temp files left next to the target.
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".update-"))
            .collect();
        assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn appimage_update_rejects_bad_checksum() {
        let asset = "rustycache-v9.9.9-x86_64.AppImage";
        let mut files = HashMap::new();
        files.insert(format!("/{asset}"), b"TAMPERED".to_vec());
        files.insert(
            String::from("/SHA256SUMS"),
            format!("{}  {asset}\n", sha256_hex(b"expected")).into_bytes(),
        );
        let server = Server::start(files);
        let info = UpdateInfo {
            version: String::from("9.9.9"),
            url: format!("{}/{asset}", server.url),
            asset_name: String::from(asset),
            sha256sums_url: Some(format!("{}/SHA256SUMS", server.url)),
        };
        let dir = test_dir("badsum");
        let target = dir.join("RustyCache.AppImage");
        std::fs::write(&target, b"KEEP-ME").unwrap();
        let err = install_appimage_to(&info, &target).unwrap_err();
        assert!(err.contains("checksum"), "unexpected error: {err}");
        assert_eq!(std::fs::read(&target).unwrap(), b"KEEP-ME");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn binary_update_replaces_from_tarball() {
        // Build a release-style tarball (stage/rustycache) with system tar.
        let src_root = test_dir("bin-src");
        let stage = src_root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        let new_bin = stage.join("rustycache");
        std::fs::write(&new_bin, b"NEW-BINARY").unwrap();
        let asset = "rustycache-9.9.9-linux-x86_64.tar.gz";
        let archive = src_root.join(asset);
        let status = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&src_root)
            .arg("stage")
            .status()
            .expect("run tar");
        assert!(status.success());
        let payload = std::fs::read(&archive).unwrap();

        let mut files = HashMap::new();
        files.insert(format!("/{asset}"), payload.clone());
        files.insert(
            String::from("/SHA256SUMS"),
            format!("{}  {asset}\n", sha256_hex(&payload)).into_bytes(),
        );
        let server = Server::start(files);
        let info = UpdateInfo {
            version: String::from("9.9.9"),
            url: format!("{}/{asset}", server.url),
            asset_name: String::from(asset),
            sha256sums_url: Some(format!("{}/SHA256SUMS", server.url)),
        };

        let dir = test_dir("bin");
        let target_exe = dir.join("rustycache");
        std::fs::write(&target_exe, b"OLD-BINARY").unwrap();

        let outcome = install_binary_to(&info, &target_exe).expect("install");
        assert_eq!(outcome, InstallOutcome::Restart(target_exe.clone()));
        assert_eq!(std::fs::read(&target_exe).unwrap(), b"NEW-BINARY");
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&target_exe).unwrap().permissions().mode();
        assert_ne!(mode & 0o111, 0, "replaced binary must be executable");

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&src_root);
    }
}
