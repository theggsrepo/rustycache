//! Android: scan and clean other apps' caches through the Shizuku shell.
//!
//! Android 11+ blocks `/sdcard/Android/data/<pkg>` in the FUSE layer for
//! every app process — `MANAGE_EXTERNAL_STORAGE` does not lift that — so the
//! scanner/cleaner cannot walk those directories directly. Shizuku's shell
//! user can, so these targets are handled with `sh` commands sent through
//! Shizuku's remote-process API (see `shell_cache.rs` for the commands).

use std::path::Path;
use std::sync::mpsc::Sender;

use crate::cleaner::{CleanOptions, CleanResult};
use crate::scanner::{AgeFilter, ScanEvent, ScanResult};
use crate::shell_cache;

fn run(cmd: &str) -> Result<String, String> {
    crate::shizuku::run_command(cmd)
}

/// Scans one other-app cache directory via the Shizuku shell.
pub fn scan(root: &Path, tx: &Sender<ScanEvent>, age: AgeFilter) -> ScanResult {
    let mut result = ScanResult {
        path: root.to_path_buf(),
        size: 0,
        files: 0,
        dirs: 0,
        errors: 0,
        missing: false,
    };
    match run(&shell_cache::scan_command(root, age)) {
        Ok(out) => match shell_cache::parse_scan_output(&out) {
            Some(stats) => {
                result.files = stats.files;
                result.size = stats.size;
                result.dirs = stats.dirs;
            }
            None => result.missing = true,
        },
        Err(_) => result.errors = 1,
    }
    let _ = tx.send(ScanEvent::Progress {
        path: root.to_path_buf(),
        files: result.files,
        size: result.size,
    });
    result
}

/// Cleans (or, for dry runs, measures) one other-app cache directory via the
/// Shizuku shell.
pub fn clean(root: &Path, opts: &CleanOptions, mut res: CleanResult) -> CleanResult {
    let output = match run(&shell_cache::scan_command(root, opts.age)) {
        Ok(out) => out,
        Err(_) => {
            res.errors += 1;
            return res;
        }
    };
    let Some(stats) = shell_cache::parse_scan_output(&output) else {
        res.missing = true;
        return res;
    };
    res.files = stats.files;
    res.size = stats.size;
    res.dirs = stats.dirs.saturating_sub(1);
    if opts.dry_run {
        return res;
    }

    match run(&shell_cache::delete_command(root, opts.age)) {
        Ok(_) => {
            res.deleted_files = stats.files;
            if opts.age.is_active() {
                let remaining = run(&shell_cache::dirs_command(root))
                    .ok()
                    .and_then(|o| shell_cache::parse_count(&o))
                    .unwrap_or(0);
                res.deleted_dirs = stats.dirs.saturating_sub(remaining);
            } else {
                res.deleted_dirs = stats.dirs;
            }
        }
        Err(_) => res.errors += 1,
    }
    res
}
