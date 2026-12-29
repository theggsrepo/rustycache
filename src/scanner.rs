//! Arayüzü dondurmayan boyut/dosya sayısı tarayıcısı.
//!
//! Tarama arka plan iş parçacıklarında (`std::thread`) çalışır; sonuçlar ve
//! ilerleme bilgisi bir `mpsc` kanalı üzerinden olay olarak akıtılır. Böylece
//! UI (ör. ana thread) taramayı beklemek zorunda kalmaz.
//!
//! - `walkdir` 3.1.1, `follow_links(false)` ile sembolik bağlar izlenmez
//!   (döngü ve çift sayım riski olmaz).
//! - `PermissionDenied` ve okunamayan/eksik yollar atlanır ve sayılır;
//!   tarama asla hata verip durmaz.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

/// Optional minimum-age filter by file modification time (`mtime`).
///
/// `min_days == 0` means no filter (all files). Files modified more recently
/// than `min_days` days are ignored by both the scanner and the cleaner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AgeFilter {
    /// Minimum age in days (0 = all files).
    pub min_days: u32,
}

impl AgeFilter {
    /// No age filter: every file is eligible.
    pub const ALL: AgeFilter = AgeFilter { min_days: 0 };

    /// Creates a filter requiring files to be at least `min_days` days old.
    pub fn new(min_days: u32) -> Self {
        Self { min_days }
    }

    /// True when an age filter is active.
    pub fn is_active(&self) -> bool {
        self.min_days > 0
    }

    /// True when a file modified at `modified` is old enough relative to `now`.
    pub fn matches(&self, modified: SystemTime, now: SystemTime) -> bool {
        file_older_than(modified, now, self.min_days)
    }

    /// Convenience overload using the current clock.
    pub fn matches_now(&self, modified: SystemTime) -> bool {
        self.matches(modified, SystemTime::now())
    }
}

/// True when a file modified at `modified` is at least `min_days` days old
/// relative to `now`. With `min_days == 0` every file qualifies. Files with a
/// timestamp in the future never qualify while a filter is active.
pub fn file_older_than(modified: SystemTime, now: SystemTime, min_days: u32) -> bool {
    if min_days == 0 {
        return true;
    }
    match now.duration_since(modified) {
        Ok(age) => age.as_secs() >= min_days as u64 * 86_400,
        Err(_) => false,
    }
}

/// Seconds since the Unix epoch for `t` (0 if before the epoch).
pub fn unix_secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Returns true when a file's metadata satisfies the age filter. Files whose
/// modification time cannot be read are treated as *not* matching when a
/// filter is active (safer: never delete what we cannot date).
pub fn metadata_matches_age(md: &walkdir::Metadata, age: AgeFilter, now: SystemTime) -> bool {
    if !age.is_active() {
        return true;
    }
    match md.modified() {
        Ok(m) => age.matches(m, now),
        Err(_) => false,
    }
}

/// Tek bir hedefin tarama sonucu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanResult {
    /// Taranan kök dizin.
    pub path: PathBuf,
    /// Toplam bayt (yalnızca normal dosyalar).
    pub size: u64,
    /// Normal dosya sayısı.
    pub files: u64,
    /// Dizin sayısı.
    pub dirs: u64,
    /// Atlanan hata sayısı (PermissionDenied, okunamayan metadata, ...).
    pub errors: u64,
    /// Kök dizin diskte mevcut değilse `true` (yine de sayılır ve atlanır).
    pub missing: bool,
}

/// Tarama sırasında kanaldan akacak olaylar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanEvent {
    /// Bir hedefin ara ilerlemesi (UI'ı canlı tutmak için).
    Progress {
        /// İlerlemenin ait olduğu hedef.
        path: PathBuf,
        /// O ana kadar bulunan dosya sayısı.
        files: u64,
        /// O ana kadar biriken bayt.
        size: u64,
    },
    /// Bir hedefin taraması tamamlandı.
    Finished(ScanResult),
    /// Tüm hedefler tamamlandı; kanal artık olay göndermeyecek.
    Done,
}

/// Kaç girdi işlendiğinde bir `Progress` olayı gönderilecek.
const PROGRESS_EVERY: u64 = 512;

/// Verilen hedefleri arka planda, paralel olarak tarar.
///
/// İş parçacığı sayısı hedef sayısıyla sınırlıdır ve çekirdek sayısını
/// aşmaz. Dönen alıcı (`Receiver`) üzerinden `ScanEvent`'ler alınır; tüm
/// hedefler bitince `ScanEvent::Done` gönderilir ve kanal kapanır.
pub fn spawn_scan(targets: Vec<PathBuf>, age: AgeFilter) -> Receiver<ScanEvent> {
    let (tx, rx) = mpsc::channel::<ScanEvent>();

    // İş kuyruğu: her iş parçacığı kilit altında sıradaki hedefi alır.
    let (job_tx, job_rx) = mpsc::channel::<PathBuf>();
    let job_rx = Arc::new(Mutex::new(job_rx));

    let worker_count = targets.len().min(usable_parallelism());
    if worker_count == 0 {
        drop(job_tx);
        let _ = tx.send(ScanEvent::Done);
        return rx;
    }

    let mut handles = Vec::with_capacity(worker_count);
    for _ in 0..worker_count {
        let job_rx = Arc::clone(&job_rx);
        let tx = tx.clone();
        handles.push(thread::spawn(move || {
            loop {
                // recv() Mutex'in korumasında yapılır; taramanın kendisi kilide
                // girmez, bu yüzden iş parçacıkları gerçekten paralel tarar.
                let job = job_rx
                    .lock()
                    .expect("tarama iş kuyruğu kilitlenemedi")
                    .recv();
                match job {
                    Ok(path) => {
                        let result = scan_one(&path, &tx, age);
                        if tx.send(ScanEvent::Finished(result)).is_err() {
                            break; // alıcı düştü, devam etmenin anlamı yok
                        }
                    }
                    Err(_) => break, // kuyruk kapandı: iş bitti
                }
            }
        }));
    }

    // Düzenleyici (coordinator) iş parçacığı: işleri dağıtır, işçileri
    // bekler ve en son Done gönderir.
    thread::spawn(move || {
        for path in targets {
            if job_tx.send(path).is_err() {
                break; // işçiler öldü
            }
        }
        drop(job_tx);

        for handle in handles {
            let _ = handle.join();
        }
        let _ = tx.send(ScanEvent::Done);
    });

    rx
}

/// `available_parallelism`'in güvenli sarmalayıcısı (en az 1).
fn usable_parallelism() -> usize {
    thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .max(1)
}

/// Tek bir kök dizini tarar; hataları atlar ve sayar.
///
/// Bu fonksiyon asla paniklemez ve asla `Err` yaymaz: okunamayan girdiler
/// `errors` sayacına eklenir, eksik kök dizin `missing` olarak işaretlenir.
fn scan_one(root: &PathBuf, tx: &Sender<ScanEvent>, age: AgeFilter) -> ScanResult {
    // Android: other apps' cache dirs are unreadable for this process, so they
    // are scanned as the Shizuku shell user.
    #[cfg(target_os = "android")]
    if crate::targets::is_shell_target(root) {
        return crate::android_shell::scan(root, tx, age);
    }
    let now = SystemTime::now();
    let mut result = ScanResult {
        path: root.clone(),
        size: 0,
        files: 0,
        dirs: 0,
        errors: 0,
        missing: false,
    };

    if !root.is_dir() {
        // Eksik yol: atla ve say.
        result.missing = true;
        return result;
    }

    let mut since_progress: u64 = 0;
    for entry in WalkDir::new(root).follow_links(false) {
        match entry {
            Ok(e) => {
                let ft = e.file_type();
                if ft.is_file() {
                    match e.metadata() {
                        Ok(md) => {
                            if metadata_matches_age(&md, age, now) {
                                result.files += 1;
                                result.size += md.len();
                            }
                        }
                        Err(_) => result.errors += 1, // okunamayan metadata: atla, say
                    }
                } else if ft.is_dir() {
                    result.dirs += 1;
                }
                // Sembolik bağlar ve özel dosyalar yalnızca geçilir; takip
                // edilmez (follow_links(false)) ve boyuta katkıları yoktur.
            }
            Err(_) => {
                // PermissionDenied, ENOENT (tarama sırasında silinen dosya)
                // vb.: atla ve say.
                result.errors += 1;
            }
        }

        since_progress += 1;
        if since_progress >= PROGRESS_EVERY {
            since_progress = 0;
            let _ = tx.send(ScanEvent::Progress {
                path: root.clone(),
                files: result.files,
                size: result.size,
            });
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_reports_missing_root_without_error() {
        let (tx, rx) = mpsc::channel();
        let result = scan_one(
            &PathBuf::from("/var/tmp/böyle-bir-dizin-yok-5649"),
            &tx,
            AgeFilter::ALL,
        );
        assert!(result.missing);
        assert_eq!(result.files, 0);
        assert_eq!(result.size, 0);
        // Kanala Progress/Finished göndermeyi scan_one değil çağıran yapar;
        // burada yalnızca sonucu doğruladık.
        drop(tx);
        assert!(rx.recv().is_err());
    }

    #[test]
    fn spawn_scan_finishes_with_done() {
        let targets = vec![
            PathBuf::from("/var/tmp/böyle-bir-dizin-yok-5649"),
            std::env::temp_dir(),
        ];
        let rx = spawn_scan(targets, AgeFilter::ALL);
        let mut done = false;
        let mut finished = 0;
        for event in rx {
            match event {
                ScanEvent::Done => done = true,
                ScanEvent::Finished(_) => finished += 1,
                ScanEvent::Progress { .. } => {}
            }
        }
        assert!(done);
        assert_eq!(finished, 2);
    }

    #[cfg(test)]
    fn set_file_mtime(path: &std::path::Path, mtime: SystemTime) {
        let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        f.set_times(std::fs::FileTimes::new().set_modified(mtime))
            .unwrap();
    }

    #[test]
    fn age_filter_boundaries() {
        let now = SystemTime::now();
        let day = std::time::Duration::from_secs(86_400);
        assert!(file_older_than(now - 8 * day, now, 0));
        assert!(file_older_than(now - 7 * day, now, 7));
        assert!(!file_older_than(now - 6 * day, now, 7));
        assert!(!file_older_than(now + day, now, 1)); // future mtime
        assert!(!AgeFilter::new(30).matches(now - 29 * day, now));
        assert!(AgeFilter::new(30).matches(now - 31 * day, now));
        assert!(!AgeFilter::ALL.is_active());
        assert!(AgeFilter::new(7).is_active());
    }

    #[test]
    fn scan_respects_age_filter() {
        let dir = std::env::temp_dir().join(format!("scanner-age-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = dir.join("old.bin");
        let fresh = dir.join("fresh.bin");
        std::fs::write(&old, vec![0u8; 1000]).unwrap();
        std::fs::write(&fresh, vec![0u8; 1000]).unwrap();
        let old_time = SystemTime::now() - std::time::Duration::from_secs(40 * 86_400);
        set_file_mtime(&old, old_time);

        let (tx, _rx) = mpsc::channel();
        let all = scan_one(&dir, &tx, AgeFilter::ALL);
        assert_eq!(all.files, 2);
        let aged = scan_one(&dir, &tx, AgeFilter::new(30));
        assert_eq!(aged.files, 1);
        assert!(aged.size >= 1000 && aged.size < 2000);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
