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
    /// gizliyor mu? (Android 11+, "Tüm dosyalara erişim" izni verilmemişse.)
    pub(super) fn shared_storage_blocked() -> bool {
        if crate::android::all_files_access_granted() == Some(true) {
            return false;
        }
        // Probe: without the grant, listing Android/data fails with EACCES.
        // On Android 9 and older it succeeds without any permission.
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

    /// Paylaşılan depolamadaki diğer uygulamaların `cache` klasörleri.
    /// Erişilemeyenler (Android 11+ kısıtı) sessizce atlanır.
    pub(super) fn other_app_caches() -> Vec<Target> {
        let data_root = external_storage().join("Android/data");
        let own = package_name();
        let Ok(entries) = std::fs::read_dir(&data_root) else {
            return Vec::new();
        };
        let mut targets: Vec<Target> = entries
            .flatten()
            .filter_map(|e| {
                let pkg = e.file_name().to_string_lossy().into_owned();
                if own.as_deref() == Some(pkg.as_str()) || pkg.starts_with('.') {
                    return None;
                }
                let cache = e.path().join("cache");
                if cache.is_dir() {
                    Some(Target {
                        path: cache,
                        kind: TargetKind::DefaultUnselected,
                    })
                } else {
                    None
                }
            })
            .collect();
        targets.sort_by(|a, b| a.path.cmp(&b.path));
        targets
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

/// Android 11+ "Tüm dosyalara erişim" izni verilmeden diğer uygulamaların
/// önbelleklerinin gizlenip gizlenmediği. Diğer platformlarda her zaman `false`.
pub fn shared_storage_blocked() -> bool {
    #[cfg(target_os = "android")]
    {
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

/// Küçük yerel ayar dosyasının yolu (logo rengi vb.). Android'de uygulamanın
/// özel `files/` dizininde, masaüstünde kullanıcı yapılandırma dizininde
/// (`~/.config/rustycache/settings.txt`) tutulur.
pub fn settings_path() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        home_dir().map(|d| d.join("files").join("settings.txt"))
    }
    #[cfg(not(target_os = "android"))]
    {
        dirs::config_dir().map(|d| d.join("rustycache").join("settings.txt"))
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
        .chain(discover_unselected_cache_targets())
        .collect();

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

    targets.retain(|t| !is_excluded(&t.path));
    targets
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
