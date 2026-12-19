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
#[cfg(all(unix, not(target_os = "macos")))]
const DEFAULT_SELECTED_HOME_RELATIVE: &[&str] = &[
    ".cache/thumbnails",
    ".cache/paru/clone",
    ".cache/yay",
    ".cargo/registry/cache",
    ".cargo/registry/src",
    ".npm/_cacache",
];

/// Windows/macOS: yalnızca her platformda gerçekten var olan araç
/// önbellekleri varsayılan seçilidir.
#[cfg(any(target_os = "macos", target_os = "windows"))]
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

    /// Görüntüleme etiketi: ev dizini `~` olarak kısaltılır.
    pub fn label(&self) -> String {
        if let Some(home) = std::env::home_dir() {
            if let Ok(rest) = self.path.strip_prefix(&home) {
                return format!("~/{}", rest.display());
            }
        }
        self.path.display().to_string()
    }
}

/// Ev dizini (`dirs` crate'i üzerinden).
fn home() -> PathBuf {
    dirs::home_dir().expect("ev dizini bulunamadı (HOME ayarlı mı?)")
}

/// Varsayılan seçili hedeflerin mutlak yolları.
fn default_selected_paths() -> Vec<PathBuf> {
    let home = home();
    DEFAULT_SELECTED_HOME_RELATIVE
        .iter()
        .map(|rel| home.join(rel))
        .collect()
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
    excluded_paths()
        .iter()
        .any(|ex| path.starts_with(ex))
}

/// İki yoldan biri diğerinin altında mı (ya da aynılar mı)?
fn is_related(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

/// Keşfedilebilir önbellek kökü: Linux/FreeBSD'de `~/.cache`, macOS'ta
/// `~/Library/Caches`. Windows'ta güvenilir bir karşılığı olmadığından
/// keşif yapılmaz.
fn cache_root() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        Some(home().join("Library/Caches"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Some(home().join(".cache"))
    }
    #[cfg(not(unix))]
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
        let cache = home.join(".cache");
        assert!(is_related(&home.join(".cache/paru/clone"), &home.join(".cache/paru")));
        assert!(is_related(&home.join(".cache/paru"), &home.join(".cache/paru/clone")));
        assert!(!is_related(&home.join(".cache/yay"), &home.join(".cache/paru")));
    }

    #[test]
    fn collected_targets_have_no_duplicates_or_excluded() {
        let targets = collect_targets();
        for t in &targets {
            assert!(!is_excluded(&t.path), "hariç tutulan yol listelendi: {:?}", t.path);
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
