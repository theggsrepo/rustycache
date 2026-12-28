//! Self-update from GitHub Releases (no external crates).
//!
//! Checks `releases/latest`, compares the tag with the running version and
//! installs the matching asset:
//! - Linux (AppImage): downloads the new AppImage and atomically replaces
//!   the running one (rename over it), then the app relaunches itself.
//! - Windows: downloads the NSIS installer (`rustycache-setup-*.exe`) and
//!   launches it; the app exits so the installer can replace the binary.
//!
//! Uses `curl` (present on Linux and on Windows 10+) with a `wget`
//! fallback for the HTTP work.

use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

/// Latest-release API endpoint of the repository.
const API_URL: &str = "https://api.github.com/repos/theggsrepo/rustycache/releases/latest";

/// A newer release found on GitHub.
#[derive(Debug, Clone)]
pub struct UpdateInfo {
    /// Version without the leading `v` (e.g. "0.2.0").
    pub version: String,
    /// Direct download URL of the asset for this platform.
    pub url: String,
    /// File name of the asset (used to look up its checksum).
    pub asset_name: String,
    /// URL of the release's `SHA256SUMS` asset (None if the release has none).
    pub sha256sums_url: Option<String>,
}

/// What happened after the update was downloaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallOutcome {
    /// The AppImage on disk was replaced — restart to run the new build.
    Replaced,
    /// The Windows installer was launched — the app should exit now.
    #[cfg_attr(not(windows), allow(dead_code))]
    LaunchedInstaller,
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
fn download_verified(url: &str, dest: &PathBuf, info: &UpdateInfo) -> Result<(), String> {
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

/// Pick the release asset for the running platform.
fn pick_asset(urls: &[String]) -> Option<String> {
    #[cfg(windows)]
    {
        urls.iter()
            .find(|u| u.to_lowercase().contains("setup") && u.to_lowercase().ends_with(".exe"))
            .cloned()
    }
    #[cfg(not(windows))]
    {
        urls.iter().find(|u| u.ends_with(".AppImage")).cloned()
    }
}

/// Is automatic updating possible for how this build is running?
pub fn update_supported() -> bool {
    #[cfg(windows)]
    {
        true
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("APPIMAGE").is_some()
    }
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
    let out = Command::new("wget")
        .args(["-qO-", "--timeout=15", url])
        .output()
        .map_err(|e| format!("curl/wget bulunamadı: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!("indirme başarısız: {url}"))
    }
}

/// Download `url` to `dest`.
fn download(url: &str, dest: &PathBuf) -> Result<(), String> {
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
    let out = Command::new("wget")
        .args(["-qO", &dest_str, "--timeout=300", url])
        .output()
        .map_err(|e| format!("curl/wget bulunamadı: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("indirme başarısız: {url}"))
    }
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
    let tmp_dir = std::env::temp_dir();

    #[cfg(windows)]
    {
        let dest = tmp_dir.join("rustycache-setup.exe");
        download_verified(&info.url, &dest, info)?;
        Command::new(&dest)
            .spawn()
            .map_err(|e| format!("kurulum başlatılamadı: {e}"))?;
        Ok(InstallOutcome::LaunchedInstaller)
    }

    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let target = std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .ok_or("otomatik güncelleme yalnızca AppImage sürümünde kullanılabilir")?;
        let tmp = tmp_dir.join(format!("rustycache-{}.AppImage", info.version));
        download_verified(&info.url, &tmp, info)?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("izin ayarlanamadı: {e}"))?;
        // Atomic replace: rename over the running AppImage (the old inode
        // stays alive for the current process until it exits).
        std::fs::rename(&tmp, &target).map_err(|e| format!("değiştirilemedi: {e}"))?;
        Ok(InstallOutcome::Replaced)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let picked = pick_asset(&urls).expect("asset");
        #[cfg(not(windows))]
        assert!(picked.ends_with(".AppImage"));
        #[cfg(windows)]
        assert!(picked.ends_with(".exe"));
    }
}
