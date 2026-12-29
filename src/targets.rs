//! Temizlenebilir önbellek hedeflerinin tanımları.
//!
//! Hedefler üç gruba ayrılır:
//! - [`TargetKind::DefaultSelected`]: arayüzde varsayılan olarak seçili gelir.
//! - [`TargetKind::DefaultUnselected`]: `~/.cache` altındaki, varsayılan olarak
//!   seçili olmayan diğer klasörler (kullanıcı isterse seçebilir).
//! - [`TargetKind::SizeOnly`]: yalnızca boyutu gösterilir, silme seçeneği sunulmaz.
//!
//! `~/.claude`, `~/.config` ve `~/.local/share` kesinlikle hariç tutulur
//! (bkz. [`EXCLUDED_HOME_RELATIVE`]).

use std::path::{Path, PathBuf};

/// Kesinlikle hariç tutulan, ev dizinine göreli yollar.
const EXCLUDED_HOME_RELATIVE: &[&str] = &[".claude", ".config", ".local/share"];

/// Varsayılan olarak seçili gelen hedefler (ev dizinine göreli).
/// Linux/FreeBSD ve diğer unix'lerde `~/.cache` düzeni geçerlidir.
/// (Android kendi özel [`android`] hedeflerini kullanır.)
#[cfg(all(unix, not(target_os = "android")))]
const DEFAULT_SELECTED_HOME_RELATIVE: &[&str] = &[
    ".cache/thumbnails",
    ".cache/paru/clone",
    ".cache/yay",
    ".cargo/registry/cache",
    ".cargo/registry/src",
    ".npm/_cacache",
];

/// Windows: yalnızca her platformda gerçekten var olan araç önbellekleri
/// varsayılan seçilidir.
#[cfg(not(unix))]
const DEFAULT_SELECTED_HOME_RELATIVE: &[&str] = &[
    ".cargo/registry/cache",
    ".cargo/registry/src",
    ".npm/_cacache",
];

/// Yalnızca boyut gösterilen sistem hedefi (yalnızca Linux).
#[cfg(target_os = "linux")]
const PACMAN_PKG_CACHE: &str = "/var/cache/pacman/pkg";

/// FreeBSD pkg önbelleği: yalnızca boyut gösterilir.
#[cfg(target_os = "freebsd")]
const PKG_CACHE: &str = "/var/cache/pkg";

/// Hedefin arayüzde nasıl davranacağını belirler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    /// Varsayılan olarak seçili gelen, silinebilir hedef.
    DefaultSelected,
    /// Varsayılan olarak seçili olmayan, silinebilir hedef.
    DefaultUnselected,
    /// Yalnızca boyutu gösterilir; silme seçeneği sunulmaz.
    SizeOnly,
}

/// Tek bir temizleme hedefi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Hedefin mutlak yolu.
    pub path: PathBuf,
    /// Hedefin türü.
    pub kind: TargetKind,
}

impl Target {
    /// Bu hedef arayüzde varsayılan olarak seçili mi?
    pub fn selected_by_default(&self) -> bool {
        matches!(self.kind, TargetKind::DefaultSelected)
    }

    /// Bu hedef silinebilir mi? (`SizeOnly` hedefler silinemez.)
    pub fn deletable(&self) -> bool {
        !matches!(self.kind, TargetKind::SizeOnly)
    }

    /// Görüntüleme etiketi: ev dizini `~` olarak kısaltılır (Android'de
    /// `/storage/emulated/0` → `/sdcard`).
    pub fn label(&self) -> String {
        if let Some(home) = home_dir() {
            if let Ok(rest) = self.path.strip_prefix(&home) {
                return format!("~/{}", rest.display());
            }
        }
        #[cfg(target_os = "android")]
        if let Ok(rest) = self.path.strip_prefix("/storage/emulated/0") {
            return format!("/sdcard/{}", rest.display());
        }
        self.path.display().to_string()
    }
}

/// Platform ev dizini: Android'de uygulamanın özel veri dizini (Android'de
/// `$HOME` yoktur), diğer platformlarda `dirs::home_dir()`.
pub fn home_dir() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        android::data_dir()
    }
    #[cfg(not(target_os = "android"))]
    {
        dirs::home_dir()
    }
}

/// Android: uygulamaya özel dizinler JNI olmadan, `/proc/self/cmdline`'dan
/// okunan paket adı üzerinden türetilir. Paylaşılan depolamadaki diğer
/// uygulamaların önbellekleri yalnızca okunabiliyorsa (Android 11+ için
/// "Tüm dosyalara erişim" izni) keşfedilir.
#[cfg(target_os = "android")]
mod android {
    use super::*;

    /// Paket adı (`com.theggsrepo.rustycache`), `/proc/self/cmdline`'dan.
    pub(super) fn package_name() -> Option<String> {
        let raw = std::fs::read("/proc/self/cmdline").ok()?;
        let first = raw.split(|&b| b == 0).next()?;
        let name = String::from_utf8(first.to_vec()).ok()?;
        let name = name.trim().to_string();
        if name.is_empty() || !name.contains('.') || name.contains('/') || name.contains(':') {
            return None;
        }
        Some(name)
    }

    /// Uygulamanın özel veri dizini (`/data/user/0/<paket>`).
    pub(super) fn data_dir() -> Option<PathBuf> {
        let pkg = package_name()?;
        for base in ["/data/user/0", "/data/data"] {
            let dir = Path::new(base).join(&pkg);
            if dir.is_dir() {
                return Some(dir);
            }
        }
        None
    }

    /// Paylaşılan depolama kökü. `EXTERNAL_STORAGE` her cihazda ayarlı
    /// olmayabilir; yaygın konumlar sırayla denenir.
    fn external_storage() -> PathBuf {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(v) = std::env::var_os("EXTERNAL_STORAGE") {
            candidates.push(PathBuf::from(v));
        }
        candidates.push(PathBuf::from("/storage/emulated/0"));
        candidates.push(PathBuf::from("/storage/self/primary"));
        candidates.push(PathBuf::from("/sdcard"));
        candidates
            .iter()
            .find(|p| p.join("Android").is_dir())
            .cloned()
            .unwrap_or_else(|| PathBuf::from("/storage/emulated/0"))
    }

    /// Android'in kapsamlı depolama kısıtı şu anda `/sdcard/Android/data`'yı
    /// gizliyor mu? Android 11+ bu dizini `MANAGE_EXTERNAL_STORAGE` izni
    /// verilse bile uygulama sürecine kapatır (FUSE); yalnızca Shizuku kabuğu
    /// okuyabilir. Android 10 ve altında listeleme doğrudan çalışır.
    pub(super) fn shared_storage_blocked() -> bool {
        let root = external_storage().join("Android/data");
        match std::fs::read_dir(&root) {
            Ok(_) => false,
            Err(e) => e.kind() == std::io::ErrorKind::PermissionDenied,
        }
    }

    /// Uygulamanın kendi iç önbelleği (`.../cache`).
    pub(super) fn internal_cache() -> Option<PathBuf> {
        data_dir().map(|d| d.join("cache"))
    }

    /// Uygulamanın kendi dış önbelleği (`/sdcard/Android/data/<paket>/cache`).
    pub(super) fn external_cache() -> Option<PathBuf> {
        let p = external_storage()
            .join("Android/data")
            .join(package_name()?)
            .join("cache");
        p.is_dir().then_some(p)
    }

    /// Galeri küçük resim önbelleği (okunabiliyorsa).
    pub(super) fn thumbnails() -> Option<PathBuf> {
        let p = external_storage().join("DCIM/.thumbnails");
        p.is_dir().then_some(p)
    }

    /// Android package name shape: dot-separated identifiers, no leading dot.
    pub(super) fn valid_package(pkg: &str) -> bool {
        !pkg.is_empty()
            && !pkg.starts_with('.')
            && pkg.contains('.')
            && pkg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
    }

    /// True when `path` is another app's cache dir:
    /// `<external_storage>/Android/data/<pkg>/cache` (our own package excluded).
    pub(super) fn is_other_app_cache(path: &Path) -> bool {
        let data_root = external_storage().join("Android/data");
        if !path.is_absolute() {
            return false;
        }
        let Some(file) = path.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        if file != "cache" {
            return false;
        }
        let Some(pkg_dir) = path.parent() else {
            return false;
        };
        let Some(pkg) = pkg_dir.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        if !valid_package(pkg) || package_name().as_deref() == Some(pkg) {
            return false;
        }
        pkg_dir.parent() == Some(data_root.as_path())
    }

    /// Paylaşılan depolamadaki diğer uygulamaların `cache` klasörleri.
    ///
    /// Android 11+ FUSE katmanı `/sdcard/Android/data`'yı uygulama sürecine
    /// kapalı tutar (`MANAGE_EXTERNAL_STORAGE` dahil), bu yüzden Shizuku
    /// bağlıyken liste `sh` ile (kabuk kullanıcısı olarak) alınır. Android 10
    /// ve altında doğrudan `read_dir` de çalışır; ikisi birleştirilir.
    pub(super) fn other_app_caches() -> Vec<Target> {
        let data_root = external_storage().join("Android/data");
        let own = package_name();
        let mut pkgs: Vec<String> = Vec::new();

        if crate::shizuku::connected() {
            let cmd = format!(
                "for d in {}/*/cache; do [ -d \"$d\" ] && echo \"$d\"; done 2>/dev/null",
                crate::shizuku::shell_quote(&data_root.to_string_lossy())
            );
            if let Ok(out) = crate::shizuku::run_command(&cmd) {
                for line in out.lines() {
                    let p = PathBuf::from(line.trim());
                    if p.file_name().and_then(|n| n.to_str()) != Some("cache") {
                        continue;
                    }
                    let Some(pkg_dir) = p.parent() else { continue };
                    if pkg_dir.parent() != Some(data_root.as_path()) {
                        continue;
                    }
                    if let Some(pkg) = pkg_dir.file_name().and_then(|n| n.to_str()) {
                        if valid_package(pkg) {
                            pkgs.push(pkg.to_owned());
                        }
                    }
                }
            }
        }

        if let Ok(entries) = std::fs::read_dir(&data_root) {
            for e in entries.flatten() {
                let pkg = e.file_name().to_string_lossy().into_owned();
                if valid_package(&pkg) && e.path().join("cache").is_dir() {
                    pkgs.push(pkg);
                }
            }
        }

        pkgs.sort();
        pkgs.dedup();
        pkgs.retain(|p| own.as_deref() != Some(p.as_str()));
        pkgs.into_iter()
            .map(|pkg| Target {
                path: data_root.join(pkg).join("cache"),
                kind: TargetKind::DefaultUnselected,
            })
            .collect()
    }
}

/// Android: paket adı (`/proc/self/cmdline`'dan). Diğer platformlarda `None`.
pub fn android_package() -> Option<String> {
    #[cfg(target_os = "android")]
    {
        android::package_name()
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

/// True when `path` is another app's cache directory on Android. Such paths
/// cannot be read by this process (Android 11+ FUSE restriction) and are
/// scanned/cleaned through the Shizuku shell instead.
pub fn is_shell_target(path: &Path) -> bool {
    #[cfg(target_os = "android")]
    {
        android::is_other_app_cache(path)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = path;
        false
    }
}

/// Android 11+ "Tüm dosyalara erişim" izni verilmeden diğer uygulamaların
/// önbelleklerinin gizlenip gizlenmediği. Diğer platformlarda her zaman `false`.
/// Shizuku bağlıyken diğer uygulama önbellekleri kabuk üzerinden görülebildiği
/// için `false` döner.
pub fn shared_storage_blocked() -> bool {
    #[cfg(target_os = "android")]
    {
        if crate::shizuku::connected() {
            return false;
        }
        android::shared_storage_blocked()
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

/// Android'de "Tüm dosyalara erişim" ayar ekranını açar (uygulama ayrıntıları
/// ekranına geri düşer). Bir ayar ekranı açıldıysa `true`. Diğer platformlarda
/// her zaman `false`.
pub fn open_shared_storage_settings() -> bool {
    #[cfg(target_os = "android")]
    {
        crate::android::open_all_files_access_settings()
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

/// Ev dizini (platforma özgü, bkz. [`home_dir`]).
fn home() -> PathBuf {
    home_dir().expect("ev dizini bulunamadı (HOME ayarlı mı?)")
}

/// Varsayılan seçili hedeflerin mutlak yolları.
fn default_selected_paths() -> Vec<PathBuf> {
    #[cfg(target_os = "android")]
    {
        [
            android::internal_cache(),
            android::external_cache(),
            android::thumbnails(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
    #[cfg(not(target_os = "android"))]
    {
        let home = home();
        DEFAULT_SELECTED_HOME_RELATIVE
            .iter()
            .map(|rel| home.join(rel))
            .collect()
    }
}

/// Hariç tutulan mutlak yollar.
fn excluded_paths() -> Vec<PathBuf> {
    let home = home();
    EXCLUDED_HOME_RELATIVE
        .iter()
        .map(|rel| home.join(rel))
        .collect()
}

/// `path` kesinlikle hariç tutulan yollardan biri mi (veya altında mı)?
fn is_excluded(path: &Path) -> bool {
    excluded_paths().iter().any(|ex| path.starts_with(ex))
}

/// İki yoldan biri diğerinin altında mı (ya da aynılar mı)?
#[cfg(not(target_os = "android"))]
fn is_related(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

/// Keşfedilebilir önbellek kökü: unix'te `~/.cache`.
/// Windows'ta güvenilir bir karşılığı olmadığından keşif yapılmaz.
#[cfg(not(target_os = "android"))]
fn cache_root() -> Option<PathBuf> {
    #[cfg(all(unix, not(target_os = "android")))]
    {
        Some(home().join(".cache"))
    }
    #[cfg(any(not(unix), target_os = "android"))]
    {
        None
    }
}

/// Önbellek kökü altındaki, varsayılan olarak seçili OLMAYAN hedefleri
/// keşfeder.
///
/// Varsayılan seçili hedeflerin kendisi ve üst/alt klasörleri atlanır ki bir
/// dizin iki kez listelenmesin ve boyutlar çift sayılmasın.
pub fn discover_unselected_cache_targets() -> Vec<Target> {
    #[cfg(target_os = "android")]
    {
        android::other_app_caches()
    }
    #[cfg(not(target_os = "android"))]
    {
        let Some(cache_dir) = cache_root() else {
            return Vec::new();
        };
        let selected = default_selected_paths();
        let user_excludes = crate::config::Config::load().exclude_paths();

        let mut targets = Vec::new();
        let entries = match std::fs::read_dir(&cache_dir) {
            Ok(entries) => entries,
            Err(_) => return targets, // ~/.cache yok ya da okunamıyor: sessizce boş dön
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if is_excluded(&path) {
                continue;
            }
            if is_user_excluded(&path, &user_excludes) {
                continue;
            }
            if selected.iter().any(|sel| is_related(&path, sel)) {
                continue;
            }
            targets.push(Target {
                path,
                kind: TargetKind::DefaultUnselected,
            });
        }

        targets.sort_by(|a, b| a.path.cmp(&b.path));
        targets
    }
}

/// Adds a target only when the directory exists on disk (keeps the list free
/// of optional caches that are not present on this machine).
#[cfg(not(target_os = "android"))]
fn push_existing(out: &mut Vec<Target>, path: PathBuf, kind: TargetKind) {
    if path.is_dir() {
        out.push(Target { path, kind });
    }
}

/// Expands a path pattern whose components may contain `*` (one directory
/// level wildcard, e.g. `Mozilla/Firefox/Profiles/*/cache2`).
#[cfg(not(unix))]
fn expand_wildcard(pattern: &Path) -> Vec<PathBuf> {
    let mut current = vec![PathBuf::new()];
    for comp in pattern.components() {
        let part = comp.as_os_str();
        if part == "*" {
            let mut next = Vec::new();
            for base in current {
                if let Ok(entries) = std::fs::read_dir(&base) {
                    let mut dirs: Vec<PathBuf> = entries
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| p.is_dir())
                        .collect();
                    dirs.sort();
                    next.extend(dirs);
                }
            }
            current = next;
        } else {
            current = current.iter().map(|base| base.join(part)).collect();
        }
    }
    current
}

/// Adds the cache-only folders of a Chromium-style browser profile
/// (`User Data/<Profile>/Cache`, `Code Cache`, `GPUCache`). Profile data such
/// as cookies, history and bookmarks is never touched.
#[cfg(not(unix))]
fn push_chromium_caches(out: &mut Vec<Target>, user_data: &Path, kind: TargetKind) {
    let Ok(entries) = std::fs::read_dir(user_data) else {
        return;
    };
    let mut profiles: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    profiles.sort();
    for profile in profiles {
        for rel in ["Cache", "Code Cache", "GPUCache"] {
            push_existing(out, profile.join(rel), kind);
        }
    }
}

/// Extra developer / tool / platform caches (added only when they exist).
#[cfg(all(unix, not(target_os = "android")))]
fn extra_targets() -> Vec<Target> {
    let mut out = Vec::new();
    let home = home();
    // Cross-platform dev caches (regenerable).
    for rel in [
        ".cache/pip",
        ".cache/uv",
        ".cache/yarn",
        ".cache/go-build",
        ".cache/node-gyp",
        ".cache/pnpm",
        ".gradle/caches",
        ".pnpm-store",
        "go/pkg/mod/cache/download",
    ] {
        push_existing(&mut out, home.join(rel), TargetKind::DefaultSelected);
    }
    // Flatpak per-app caches: ~/.var/app/<app-id>/cache (unselected, one per app).
    if let Ok(entries) = std::fs::read_dir(home.join(".var/app")) {
        let mut caches: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path().join("cache"))
            .filter(|p| p.is_dir())
            .collect();
        caches.sort();
        for cache in caches {
            out.push(Target {
                path: cache,
                kind: TargetKind::DefaultUnselected,
            });
        }
    }
    #[cfg(target_os = "macos")]
    {
        let lib_caches = home.join("Library/Caches");
        for rel in ["pip", "uv", "yarn", "go-build", "Homebrew"] {
            push_existing(&mut out, lib_caches.join(rel), TargetKind::DefaultSelected);
        }
        push_existing(
            &mut out,
            home.join("Library/Developer/Xcode/DerivedData"),
            TargetKind::DefaultUnselected,
        );
    }
    // Docker / Podman root caches: size shown only (read-only; rootless stores
    // live under ~/.local/share which is protected and never touched).
    for sys in ["/var/lib/docker", "/var/lib/containers"] {
        push_existing(&mut out, PathBuf::from(sys), TargetKind::SizeOnly);
    }
    out
}

/// Extra Windows caches (added only when they exist).
#[cfg(not(unix))]
fn extra_targets() -> Vec<Target> {
    let mut out = Vec::new();
    let home = home();
    // Temp folders (user temp and %LOCALAPPDATA%\Temp).
    push_existing(&mut out, std::env::temp_dir(), TargetKind::DefaultSelected);
    if let Some(local) = dirs::cache_dir() {
        push_existing(&mut out, local.join("Temp"), TargetKind::DefaultSelected);
        // GPU shader caches.
        for rel in [
            "D3DSCache",
            "NVIDIA/DXCache",
            "NVIDIA/GLCache",
            "NVIDIA Corporation/DXCache",
            "AMD/DxCache",
            "Intel/ShaderCache",
        ] {
            push_existing(&mut out, local.join(rel), TargetKind::DefaultSelected);
        }
        // Browser cache-only folders (never cookies / history / passwords).
        for browser in [
            "Google/Chrome/User Data",
            "Microsoft/Edge/User Data",
            "BraveSoftware/Brave-Browser/User Data",
            "Chromium/User Data",
        ] {
            push_chromium_caches(&mut out, &local.join(browser), TargetKind::DefaultSelected);
        }
        for pattern in [
            "Mozilla/Firefox/Profiles/*/cache2",
            "Mozilla/Firefox/Profiles/*/startupCache",
        ] {
            for p in expand_wildcard(&local.join(pattern)) {
                push_existing(&mut out, p, TargetKind::DefaultSelected);
            }
        }
        // Dev tool caches.
        for rel in [
            "pip/Cache",
            "uv/cache",
            "Yarn/Cache",
            "yarn/berry/cache",
            "pnpm/store",
            "pnpm-cache",
            "go-build",
        ] {
            push_existing(&mut out, local.join(rel), TargetKind::DefaultSelected);
        }
    }
    for rel in [".gradle/caches", ".pnpm-store", "go/pkg/mod/cache/download"] {
        push_existing(&mut out, home.join(rel), TargetKind::DefaultSelected);
    }
    out
}

/// Android: no extra desktop/dev targets.
#[cfg(target_os = "android")]
fn extra_targets() -> Vec<Target> {
    Vec::new()
}

/// True when `path` is covered by the persistent user exclude list.
fn is_user_excluded(path: &Path, excludes: &[PathBuf]) -> bool {
    excludes.iter().any(|ex| path.starts_with(ex))
}

/// Tüm hedefleri toplar: varsayılan seçililer + keşfedilen `~/.cache`
/// alt klasörleri + yalnızca boyut gösterilen sistem hedefi.
///
/// Hariç tutulan yollara denk düşen hedefler (yanlışlıkla eklenmiş olsalar
/// bile) en son bir güvenlik filtresiyle elenir.
pub fn collect_targets() -> Vec<Target> {
    let mut targets: Vec<Target> = default_selected_paths()
        .into_iter()
        .map(|path| Target {
            path,
            kind: TargetKind::DefaultSelected,
        })
        .collect();
    targets.extend(extra_targets());
    targets.extend(discover_unselected_cache_targets());

    // pacman paket önbelleği yalnızca Linux'ta listelenir.
    #[cfg(target_os = "linux")]
    targets.push(Target {
        path: PathBuf::from(PACMAN_PKG_CACHE),
        kind: TargetKind::SizeOnly,
    });

    // FreeBSD pkg önbelleği: yalnızca boyut gösterilir.
    #[cfg(target_os = "freebsd")]
    targets.push(Target {
        path: PathBuf::from(PKG_CACHE),
        kind: TargetKind::SizeOnly,
    });

    // Hard-excluded paths are never listed, even if added by mistake.
    targets.retain(|t| !is_excluded(&t.path));
    // Persistent user excludes from config.toml.
    let user_excludes = crate::config::Config::load().exclude_paths();
    targets.retain(|t| !is_user_excluded(&t.path, &user_excludes));

    // Remove nested / duplicate targets, keeping the first (higher-priority)
    // entry so sizes are never counted twice.
    #[cfg(not(target_os = "android"))]
    {
        let mut deduped: Vec<Target> = Vec::with_capacity(targets.len());
        for t in targets {
            if deduped.iter().any(|k| is_related(&k.path, &t.path)) {
                continue;
            }
            deduped.push(t);
        }
        deduped
    }
    #[cfg(target_os = "android")]
    {
        targets
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excluded_paths_are_excluded() {
        let home = home();
        assert!(is_excluded(&home.join(".claude")));
        assert!(is_excluded(&home.join(".config/nvim")));
        assert!(is_excluded(&home.join(".local/share/foo")));
        assert!(!is_excluded(&home.join(".cache/thumbnails")));
    }

    #[test]
    fn related_paths_detect_nesting() {
        let home = home();
        assert!(is_related(
            &home.join(".cache/paru/clone"),
            &home.join(".cache/paru")
        ));
        assert!(is_related(
            &home.join(".cache/paru"),
            &home.join(".cache/paru/clone")
        ));
        assert!(!is_related(
            &home.join(".cache/yay"),
            &home.join(".cache/paru")
        ));
    }

    #[test]
    fn collected_targets_have_no_duplicates_or_excluded() {
        let targets = collect_targets();
        for t in &targets {
            assert!(
                !is_excluded(&t.path),
                "hariç tutulan yol listelendi: {:?}",
                t.path
            );
        }
        for (i, a) in targets.iter().enumerate() {
            for b in targets.iter().skip(i + 1) {
                assert!(
                    !is_related(&a.path, &b.path),
                    "iç içe/yinelen hedefler: {:?} ile {:?}",
                    a.path,
                    b.path
                );
            }
        }
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn pacman_pkg_is_size_only() {
        let targets = collect_targets();
        let pacman = targets
            .iter()
            .find(|t| t.path == Path::new(PACMAN_PKG_CACHE))
            .expect("pacman paket önbelleği hedeflerde olmalı");
        assert_eq!(pacman.kind, TargetKind::SizeOnly);
        assert!(!pacman.deletable());
    }
}
