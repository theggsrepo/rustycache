//! Önbellek temizleyici.
//!
//! - Varsayılan silme yöntemi **çöp kutusu** (`trash` crate'i, 5.4.2);
//!   `DeleteMode::Permanent` ile isteğe bağlı kalıcı silme yapılabilir.
//! - `dry_run` **varsayılan açık**tır: `CleanOptions::default()` yalnızca
//!   ne silineceğini ölçer, hiçbir şey silmez.
//! - Güvenlik: hedef kök bir sembolik bağ olamaz, tarama
//!   `follow_links(false)` ile yapılır (bağlar izlenmez, yalnızca bağın
//!   kendisi kaldırılır) ve her girdi silinmeden önce hedef kökün içinde
//!   olduğu doğrulanır — kök dışına asla taşınmaz.
//! - `~`, `~/.claude`, `~/.config`, `~/.local/share`, `/` ve
//!   `/var/cache/pacman/pkg` kök olarak verilirse temizleme reddedilir.
//! - Eksik yollar ve `PermissionDenied` dahil tüm hatalar atlanır ve
//!   sayılır; temizleme asla ortalamadan durmaz.
//!
//! `/var/cache/pacman/pkg` için ayrıca [`clean_pacman_pkg_cache`]
//! bakınız: yalnızca `paccache` ve `pkexec` PATH'te mevcutsa
//! `pkexec paccache -rk2` çalıştırır (son 2 paket sürümü tutulur).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::SystemTime;

use walkdir::WalkDir;

use crate::scanner::{AgeFilter, metadata_matches_age};

/// Pacman paket önbelleği; genel [`clean`] ile silinemez,
/// yalnızca [`clean_pacman_pkg_cache`] üzerinden yönetilir.
pub const PACMAN_PKG_CACHE: &str = "/var/cache/pacman/pkg";

/// Silme yöntemi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteMode {
    /// Çöp kutusuna taşı (varsayılan; `trash` crate'i).
    Trash,
    /// Kalıcı olarak sil (geri alınamaz).
    Permanent,
}

/// Temizleme seçenekleri. `dry_run` varsayılan olarak **açık**tır.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CleanOptions {
    /// Silme yöntemi.
    pub mode: DeleteMode,
    /// `true` ise (varsayılan) hiçbir şey silinmez, yalnızca ölçüm yapılır.
    pub dry_run: bool,
    /// Optional minimum-age filter (by file mtime). Only files older than the
    /// filter are counted and deleted; newer files are left untouched.
    pub age: AgeFilter,
}

impl Default for CleanOptions {
    fn default() -> Self {
        Self {
            mode: DeleteMode::Trash,
            dry_run: true,
            age: AgeFilter::ALL,
        }
    }
}

/// Tek bir hedefin temizleme sonucu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanResult {
    /// Temizlenen kök dizin (mutlak, çözümlenmiş yol).
    pub path: PathBuf,
    /// Kullanılan silme yöntemi.
    pub mode: DeleteMode,
    /// Bu sonuç bir deneme (dry-run) miydi?
    pub dry_run: bool,
    /// Serbest bırakılan (veya dry-run'da bırakılacak) toplam bayt.
    pub size: u64,
    /// Bulunan normal dosya sayısı.
    pub files: u64,
    /// Bulunan dizin sayısı (kök hariç).
    pub dirs: u64,
    /// Silinen dosya sayısı (dry-run'da 0).
    pub deleted_files: u64,
    /// Silinen dizin sayısı (dry-run'da 0).
    pub deleted_dirs: u64,
    /// Atlanan toplam hata sayarı (izin, eksik yol, ...).
    pub errors: u64,
    /// Bunlardan `PermissionDenied` olanların sayısı.
    pub permission_denied: u64,
    /// Kök dizin diskte mevcut değilse `true`; hiçbir şey yapılmaz, sayılır.
    pub missing: bool,
}

/// Kök dizin işlenemeyecek kadar güvenliksizse dönen hata.
#[derive(Debug)]
pub enum CleanError {
    /// Kök bir sembolik bağ; nereye gittiği belirsiz olduğu için reddedildi.
    RootIsSymlink(PathBuf),
    /// Kök dizin değil (dosya vb.).
    RootNotDir(PathBuf),
    /// Kök, korumalı bir yola denk geliyor ya da ev dizinini kapsıyor.
    RootProtected(PathBuf),
    /// Kök yol çözümlenemedi (canonicalize).
    CanonicalizeFailed(PathBuf, io::Error),
}

impl std::fmt::Display for CleanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RootIsSymlink(p) => write!(f, "hedef kök sembolik bağ: {}", p.display()),
            Self::RootNotDir(p) => write!(f, "hedef kök bir dizin değil: {}", p.display()),
            Self::RootProtected(p) => write!(f, "korumalı yol temizlenemez: {}", p.display()),
            Self::CanonicalizeFailed(p, e) => {
                write!(f, "hedef kök çözümlenemedi: {}: {}", p.display(), e)
            }
        }
    }
}

impl std::error::Error for CleanError {}

/// Bir kök dizini, verilen seçeneklerle temizler.
///
/// - `opts.dry_run == true` (varsayılan): yalnızca boyut/dosya sayısı
///   ölçülür, hiçbir şey silinmez.
/// - `DeleteMode::Trash`: doğrulama yürüyüşünden sonra kök **tek işlemde**
///   çöp kutusuna taşınır (binlerce ayrı çöplük girdisi oluşmasın diye).
/// - `DeleteMode::Permanent`: girdiler tek tek, önce dosyalar sonra
///   dizinler (çocuklar önce) kalıcı olarak silinir; her hata sayılır.
///
/// Hedef kök dizinin kendisi de temizlenir (ör. `~/.cache/yay` tümüyle
/// kalkar; önbellekler yeniden oluşturulur).
pub fn clean(root: &Path, opts: &CleanOptions) -> Result<CleanResult, CleanError> {
    // Android/iOS have no FreeDesktop trash and the `trash` crate cannot work
    // there, so trash requests fall back to permanent deletion.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let mode = DeleteMode::Permanent;
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let mode = opts.mode;

    let mut res = CleanResult {
        path: root.to_path_buf(),
        mode,
        dry_run: opts.dry_run,
        size: 0,
        files: 0,
        dirs: 0,
        deleted_files: 0,
        deleted_dirs: 0,
        errors: 0,
        permission_denied: 0,
        missing: false,
    };

    // Android: other apps' cache dirs are unreadable for this process, so
    // they are measured and cleaned as the Shizuku shell user.
    #[cfg(target_os = "android")]
    if crate::targets::is_shell_target(root) {
        ensure_not_protected(root)?;
        return Ok(crate::android_shell::clean(root, opts, res));
    }

    // 1) Kök dizin var mı, gerçekten dizin mi, sembolik bağ mı?
    let md = match fs::symlink_metadata(root) {
        Ok(md) => md,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            // Eksik yol: atla ve say.
            res.missing = true;
            return Ok(res);
        }
        Err(e) => {
            // Örn. PermissionDenied: atla ve say.
            record_io_error(&mut res, &e);
            res.missing = true;
            return Ok(res);
        }
    };
    if md.file_type().is_symlink() {
        return Err(CleanError::RootIsSymlink(root.to_path_buf()));
    }
    if !md.file_type().is_dir() {
        return Err(CleanError::RootNotDir(root.to_path_buf()));
    }

    let canonical = fs::canonicalize(root)
        .map_err(|e| CleanError::CanonicalizeFailed(root.to_path_buf(), e))?;
    res.path = canonical.clone();

    // 2) Korumalı yol guard'ı: ev dizinini kapsayan ya da yasaklı yollar.
    ensure_not_protected(&canonical)?;

    // 3) Ölçüm / dry-run.
    if opts.dry_run {
        gather_stats(&canonical, &mut res, opts.age);
        return Ok(res);
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    match mode {
        DeleteMode::Trash => {
            if opts.age.is_active() {
                // Age filter: the whole tree cannot be moved to the trash at
                // once; matching files are trashed individually and the
                // directories are removed only when they become empty.
                trash_filtered(&canonical, &mut res, opts.age);
            } else {
                // Boyutu bildirmek için önce ölç; silme tek hamlede yapılır.
                gather_stats(&canonical, &mut res, opts.age);
                match trash::delete(&canonical) {
                    Ok(()) => {
                        // Tek işlemde tüm ağaç taşındı: sayaçları ölçüme eşitle
                        // (+1: kökün kendisi).
                        res.deleted_files = res.files;
                        res.deleted_dirs = res.dirs + 1;
                    }
                    Err(_) => {
                        res.errors += 1;
                    }
                }
            }
        }
        DeleteMode::Permanent => {
            delete_permanently(&canonical, &mut res, opts.age);
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    delete_permanently(&canonical, &mut res, opts.age);

    Ok(res)
}

/// Yürüyüşle boyut/dosya sayısı toplar; kök dışına taşan girdileri sayar
/// ve asla işlemez. `follow_links(false)`: sembolik bağ dizinlerine inilmez.
fn gather_stats(canonical: &Path, res: &mut CleanResult, age: AgeFilter) {
    let now = SystemTime::now();
    for entry in WalkDir::new(canonical).follow_links(false) {
        match entry {
            Ok(e) => {
                if !is_within(canonical, e.path()) {
                    // Kök dışına kaçış (normalde olanaksız): ölçme, yalnızca say.
                    res.errors += 1;
                    continue;
                }
                let ft = e.file_type();
                if ft.is_dir() {
                    // Kökün kendisi sayılmaz (bkz. CleanResult::dirs).
                    if e.depth() > 0 {
                        res.dirs += 1;
                    }
                } else if ft.is_file() {
                    match e.metadata() {
                        Ok(md) => {
                            if metadata_matches_age(&md, age, now) {
                                res.files += 1;
                                res.size += md.len();
                            }
                        }
                        Err(_) => res.errors += 1,
                    }
                }
            }
            Err(err) => record_walk_error(res, &err),
        }
    }
}

/// Kalıcı silme: önce dosyalar (yürüyüş sırasında), sonra dizinler
/// (derinliğin tersine: önce çocuklar). Her hata sayılır, atlanır.
fn delete_permanently(canonical: &Path, res: &mut CleanResult, age: AgeFilter) {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let now = SystemTime::now();

    for entry in WalkDir::new(canonical).follow_links(false) {
        match entry {
            Ok(e) => {
                let p = e.path();
                if !is_within(canonical, p) {
                    // Kök dışına kaçış: asla silme, say.
                    res.errors += 1;
                    continue;
                }
                if e.file_type().is_dir() {
                    dirs.push(p.to_path_buf());
                } else {
                    // Normal dosya VEYA sembolik bağ: remove_file yalnızca
                    // bağın kendisini kaldırır, hedefe dokunmaz.
                    let md = match e.metadata() {
                        Ok(md) => md,
                        Err(err) => {
                            record_walk_error(res, &err);
                            continue;
                        }
                    };
                    if !metadata_matches_age(&md, age, now) {
                        // Too new for the age filter: leave it (and its
                        // parent directories) untouched.
                        continue;
                    }
                    res.files += 1;
                    res.size += md.len();
                    match fs::remove_file(p) {
                        Ok(()) => res.deleted_files += 1,
                        Err(err) => record_io_error(res, &err),
                    }
                }
            }
            Err(err) => record_walk_error(res, &err),
        }
    }

    for dir in dirs.iter().rev() {
        match fs::remove_dir(dir) {
            Ok(()) => res.deleted_dirs += 1,
            // Non-empty means newer files were kept by the age filter (or a
            // file could not be deleted): not an error.
            Err(err) if err.kind() == io::ErrorKind::DirectoryNotEmpty => {}
            Err(err) => record_io_error(res, &err),
        }
    }
}

/// Trash-mode deletion with an age filter: every matching file is moved to
/// the trash individually and directories are removed only when empty.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn trash_filtered(canonical: &Path, res: &mut CleanResult, age: AgeFilter) {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let now = SystemTime::now();

    for entry in WalkDir::new(canonical).follow_links(false) {
        match entry {
            Ok(e) => {
                let p = e.path();
                if !is_within(canonical, p) {
                    res.errors += 1;
                    continue;
                }
                if e.file_type().is_dir() {
                    if e.depth() > 0 {
                        dirs.push(p.to_path_buf());
                    }
                } else {
                    let md = match e.metadata() {
                        Ok(md) => md,
                        Err(err) => {
                            record_walk_error(res, &err);
                            continue;
                        }
                    };
                    if !metadata_matches_age(&md, age, now) {
                        continue;
                    }
                    res.files += 1;
                    res.size += md.len();
                    match trash::delete(p) {
                        Ok(()) => res.deleted_files += 1,
                        Err(_) => res.errors += 1,
                    }
                }
            }
            Err(err) => record_walk_error(res, &err),
        }
    }

    dirs.push(canonical.to_path_buf());
    for dir in dirs.iter().rev() {
        match fs::remove_dir(dir) {
            Ok(()) => res.deleted_dirs += 1,
            Err(err) if err.kind() == io::ErrorKind::DirectoryNotEmpty => {}
            Err(err) => record_io_error(res, &err),
        }
    }
}

/// `child` yolu `parent` içinde mi (ya da eşit mi)? Kök dışına silme
/// guard'ının temeli.
fn is_within(parent: &Path, child: &Path) -> bool {
    child.starts_with(parent)
}

/// Kök, korumalı bir yola denk mi ya da ev dizinini/ev altındaki yasaklı
/// dizinleri kapsıyor mu? Öyleyse temizleme reddedilir.
fn ensure_not_protected(canonical: &Path) -> Result<(), CleanError> {
    let protected = |p: &Path| Err(CleanError::RootProtected(p.to_path_buf()));

    // Dosya sistemi kökü (unix'te `/`, Windows'ta `C:\` gibi): reddet.
    if canonical.parent().is_none() || canonical == Path::new("/") {
        return protected(canonical);
    }

    if canonical.starts_with(PACMAN_PKG_CACHE) {
        // pacman önbelleği yalnızca paccache ile yönetilir.
        return protected(canonical);
    }

    // Persistent user exclude list from config.toml: excluded paths (and
    // anything below them) are never cleaned, even if passed by mistake.
    for ex in crate::config::Config::load().exclude_paths() {
        let ex = fs::canonicalize(&ex).unwrap_or(ex);
        if canonical.starts_with(&ex) {
            return protected(canonical);
        }
    }

    if let Some(home) = crate::targets::home_dir() {
        let home = fs::canonicalize(&home).unwrap_or(home);
        // Bir dosya sistemi kökü (ör. Android'de HOME="/" olabilir) anlamlı
        // bir ev dizini değildir; kökler zaten yukarıda reddedilir.
        let home_is_root = home.parent().is_none() || home == Path::new("/");
        if !home_is_root {
            // Kök ev dizininin kendisi ya da üstü (ör. /, /home): reddet.
            if home.starts_with(canonical) {
                return protected(canonical);
            }
            // `code_cache`: Android'in derlenmiş kod önbelleği — asla silinmez.
            for rel in [".claude", ".config", ".local/share", "code_cache"] {
                let p = home.join(rel);
                let p = fs::canonicalize(&p).unwrap_or(p);
                if canonical.starts_with(&p) {
                    return protected(canonical);
                }
            }
        }
    }

    Ok(())
}

/// io hatasını sayaca işler; `PermissionDenied` ayrıca ayrı sayılır.
fn record_io_error(res: &mut CleanResult, err: &io::Error) {
    res.errors += 1;
    if err.kind() == io::ErrorKind::PermissionDenied {
        res.permission_denied += 1;
    }
}

/// walkdir hatasını sayaca işler; `PermissionDenied` ayrıca ayrı sayılır.
fn record_walk_error(res: &mut CleanResult, err: &walkdir::Error) {
    res.errors += 1;
    if err.io_error().map(|io| io.kind()) == Some(io::ErrorKind::PermissionDenied) {
        res.permission_denied += 1;
    }
}

/// `/var/cache/pacman/pkg` önbelleğini `pkexec paccache -rk2` ile
/// temizler (her paketten son 2 sürüm tutulur).
///
/// Yalnızca `paccache` VE `pkexec` PATH üzerinde mevcutsa çalışır;
/// eksik araçta [`PacmanCleanError::MissingTool`] döner ve hiçbir şey
/// çalıştırılmaz. pkexec kullanıcıdan yetki (polkit parolası) isteyebilir.
/// Paket önbelleğinin kendisine [`clean`] uygulanamaz; tek giriş yolu
/// bu fonksiyondur.
pub fn clean_pacman_pkg_cache() -> Result<ExitStatus, PacmanCleanError> {
    const PACCACHE: &str = "paccache";
    const PKEXEC: &str = "pkexec";

    for tool in [PACCACHE, PKEXEC] {
        if find_in_path(tool).is_none() {
            return Err(PacmanCleanError::MissingTool { tool });
        }
    }

    Command::new(PKEXEC)
        .arg(PACCACHE)
        .arg("-rk2")
        .status()
        .map_err(PacmanCleanError::Spawn)
}

/// FreeBSD: `/var/cache/pkg` önbelleğini `pkexec pkg clean -y` ile temizler.
///
/// Yalnızca `pkg` VE `pkexec` PATH üzerinde mevcutsa çalışır; paket
/// önbelleğinin kendisine [`clean`] uygulanamaz (boyut gösterilir), tek giriş
/// yolu bu fonksiyondur. Çağıran taraf (GUI/CLI) kullanıcıdan onay almalıdır.
#[cfg(target_os = "freebsd")]
pub fn clean_pkg_cache() -> Result<ExitStatus, PacmanCleanError> {
    for tool in ["pkg", "pkexec"] {
        if find_in_path(tool).is_none() {
            return Err(PacmanCleanError::MissingTool { tool });
        }
    }
    Command::new("pkexec")
        .args(["pkg", "clean", "-y"])
        .status()
        .map_err(PacmanCleanError::Spawn)
}

/// `paccache`/`pkexec` (ve FreeBSD `pkg clean`) temizlemesiyle ilgili hatalar.
#[derive(Debug)]
pub enum PacmanCleanError {
    /// Gerekli araç PATH'te bulunamadı; hiçbir komut çalıştırılmadı.
    MissingTool { tool: &'static str },
    /// Komut başlatılamadı.
    Spawn(io::Error),
}

impl std::fmt::Display for PacmanCleanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingTool { tool } => {
                write!(f, "gerekli araç PATH'te yok: {}", tool)
            }
            Self::Spawn(e) => write!(f, "komut başlatılamadı: {}", e),
        }
    }
}

impl std::error::Error for PacmanCleanError {}

/// Bir çalıştırılabilir dosyayı PATH üzerinde arar; bulamazsa `None`.
#[cfg(unix)]
fn find_in_path(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(name))
        .find(|candidate| {
            fs::metadata(candidate)
                .map(|md| md.is_file() && md.permissions().mode() & 0o111 != 0)
                .unwrap_or(false)
        })
}

/// Windows sürümü: PATH'te `name` ya da `name.exe` aranır.
#[cfg(not(unix))]
fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(name))
        .find(|candidate| {
            let with_exe = candidate.with_extension("exe");
            fs::metadata(candidate)
                .map(|md| md.is_file())
                .unwrap_or(false)
                || fs::metadata(with_exe)
                    .map(|md| md.is_file())
                    .unwrap_or(false)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Benzersiz bir geçici hedef kökü oluşturur.
    fn temp_target(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cleaner-test-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn default_options_are_trash_and_dry_run() {
        let opts = CleanOptions::default();
        assert_eq!(opts.mode, DeleteMode::Trash);
        assert!(opts.dry_run);
    }

    #[test]
    fn dry_run_measures_but_deletes_nothing() {
        let dir = temp_target("dryrun");
        let nested = dir.join("a/b");
        fs::create_dir_all(&nested).unwrap();
        fs::write(dir.join("a/b/file.bin"), vec![0u8; 4096]).unwrap();
        fs::write(dir.join("top.txt"), b"merhaba").unwrap();

        let res = clean(&dir, &CleanOptions::default()).unwrap();

        assert!(res.dry_run);
        assert_eq!(res.files, 2);
        assert_eq!(res.dirs, 2); // a ve a/b
        assert!(res.size >= 4096);
        assert_eq!(res.deleted_files, 0);
        assert_eq!(res.deleted_dirs, 0);
        assert!(dir.join("a/b/file.bin").exists());
        assert!(dir.join("top.txt").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn permanent_delete_removes_tree_including_root() {
        let dir = temp_target("perm");
        fs::create_dir_all(dir.join("x/y")).unwrap();
        fs::write(dir.join("x/y/f.txt"), b"data").unwrap();
        fs::write(dir.join("g.txt"), b"data").unwrap();

        let opts = CleanOptions {
            mode: DeleteMode::Permanent,
            dry_run: false,
            age: AgeFilter::ALL,
        };
        let res = clean(&dir, &opts).unwrap();

        assert!(!res.dry_run);
        assert_eq!(res.deleted_files, 2);
        // x, x/y ve kökün kendisi
        assert_eq!(res.deleted_dirs, 3);
        assert_eq!(res.errors, 0);
        assert!(!dir.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_root_is_counted_not_fatal() {
        let dir = std::env::temp_dir().join("cleaner-yok-boyle-bir-kok-9817");
        let _ = fs::remove_dir_all(&dir);
        let res = clean(&dir, &CleanOptions::default()).unwrap();
        assert!(res.missing);
        assert_eq!(res.errors, 0);
        assert_eq!(res.files, 0);
    }

    #[test]
    fn home_and_root_are_protected() {
        let home = dirs::home_dir().unwrap();
        assert!(matches!(
            clean(&home, &CleanOptions::default()),
            Err(CleanError::RootProtected(_))
        ));
        assert!(matches!(
            clean(Path::new("/"), &CleanOptions::default()),
            Err(CleanError::RootProtected(_))
        ));
    }

    #[test]
    fn pacman_pkg_cache_is_protected_from_generic_clean() {
        let res = clean(Path::new(PACMAN_PKG_CACHE), &CleanOptions::default());
        // Dizin varsa RootProtected, yoksa missing sayılır; ikisi de güvenli.
        match res {
            Err(CleanError::RootProtected(_)) => {}
            Ok(r) => assert!(r.missing || r.dry_run),
            other => panic!("beklenmeyen sonuç: {:?}", other),
        }
    }

    #[test]
    #[cfg(unix)]
    fn symlink_root_is_rejected() {
        let dir = temp_target("symroot");
        fs::write(dir.join("f.txt"), b"x").unwrap();
        let link = std::env::temp_dir().join(format!("cleaner-link-{}", std::process::id()));
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(&dir, &link).unwrap();

        assert!(matches!(
            clean(&link, &CleanOptions::default()),
            Err(CleanError::RootIsSymlink(_))
        ));
        // Gerçek hedef de dokunulmamış olmalı.
        assert!(dir.join("f.txt").exists());

        let _ = fs::remove_file(&link);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn is_within_rejects_outside_paths() {
        let root = Path::new("/ev/.cache/yay");
        assert!(is_within(root, Path::new("/ev/.cache/yay/paket")));
        assert!(is_within(root, root));
        assert!(!is_within(root, Path::new("/ev/.cache/yay2")));
        assert!(!is_within(root, Path::new("/ev/.cache")));
    }

    #[test]
    #[cfg(unix)]
    fn find_in_path_finds_sh_but_not_nonexistent() {
        // Linux'ta sh neredeyse her zaman PATH'tedir.
        assert!(find_in_path("sh").is_some());
        assert!(find_in_path("boyle-bir-araç-kesinlikle-yok-4711").is_none());
    }

    fn set_mtime_days_ago(path: &Path, days: u64) {
        let mtime = SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
        let f = fs::OpenOptions::new().write(true).open(path).unwrap();
        f.set_times(std::fs::FileTimes::new().set_modified(mtime))
            .unwrap();
    }

    #[test]
    fn age_filter_dry_run_counts_only_old_files() {
        let dir = temp_target("agedry");
        let old = dir.join("old.bin");
        let fresh = dir.join("fresh.bin");
        fs::write(&old, vec![0u8; 2000]).unwrap();
        fs::write(&fresh, vec![0u8; 2000]).unwrap();
        set_mtime_days_ago(&old, 40);

        let opts = CleanOptions {
            mode: DeleteMode::Permanent,
            dry_run: true,
            age: AgeFilter::new(30),
        };
        let res = clean(&dir, &opts).unwrap();
        assert_eq!(res.files, 1);
        assert!(res.size >= 2000 && res.size < 4000);
        assert_eq!(res.deleted_files, 0);

        // No filter: both files counted.
        let all = clean(&dir, &CleanOptions::default()).unwrap();
        assert_eq!(all.files, 2);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn age_filter_permanent_delete_keeps_newer_files() {
        let dir = temp_target("ageperm");
        fs::create_dir_all(dir.join("sub")).unwrap();
        let old = dir.join("sub/old.bin");
        let fresh = dir.join("sub/fresh.bin");
        fs::write(&old, b"old data").unwrap();
        fs::write(&fresh, b"fresh data").unwrap();
        set_mtime_days_ago(&old, 100);

        let opts = CleanOptions {
            mode: DeleteMode::Permanent,
            dry_run: false,
            age: AgeFilter::new(90),
        };
        let res = clean(&dir, &opts).unwrap();
        assert_eq!(res.deleted_files, 1);
        assert_eq!(res.errors, 0, "non-empty dirs must not count as errors");
        assert!(!old.exists());
        assert!(fresh.exists(), "newer file must survive the age filter");
        assert!(dir.exists(), "directory holding newer files must stay");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn age_filter_permanent_delete_removes_all_when_all_old() {
        let dir = temp_target("ageall");
        let f = dir.join("old.bin");
        fs::write(&f, b"old").unwrap();
        set_mtime_days_ago(&f, 10);

        let opts = CleanOptions {
            mode: DeleteMode::Permanent,
            dry_run: false,
            age: AgeFilter::new(7),
        };
        let res = clean(&dir, &opts).unwrap();
        assert_eq!(res.deleted_files, 1);
        assert_eq!(res.errors, 0);
        assert!(!dir.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
