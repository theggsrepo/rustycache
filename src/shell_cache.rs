//! Shell commands used to inspect and clean cache directories that the app
//! process itself cannot read.
//!
//! On Android 11+ the FUSE storage layer blocks `/sdcard/Android/data/<pkg>`
//! for every app — even one holding `MANAGE_EXTERNAL_STORAGE` — unless it is
//! the directory's owner. The Shizuku shell user (UID 2000 / root) *can* read
//! it, so these other-app cache targets are scanned and cleaned by running
//! small `sh` commands through Shizuku's remote-process API and parsing their
//! output (see `android_shell.rs`).
//!
//! Only Android's toybox utilities are used (`find` with `-printf`, `-mmin`,
//! `-delete`, `-empty`; the mksh shell's `read`/arithmetic builtins; `rm`).

use std::path::Path;

use crate::scanner::AgeFilter;

/// Aggregated statistics of a cache directory tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShellStats {
    /// Normal files matching the age filter.
    pub files: u64,
    /// Total bytes of those files.
    pub size: u64,
    /// Directories in the tree (including the root itself).
    pub dirs: u64,
}

/// Quotes `value` as a single-quoted POSIX shell word.
pub fn shell_quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('\'');
    for ch in value.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

/// `find` time predicate for the age filter (empty when no filter is active).
fn age_predicate(age: AgeFilter) -> String {
    if age.is_active() {
        let minutes = u64::from(age.min_days) * 1440;
        format!(" -mmin +{minutes}")
    } else {
        String::new()
    }
}

/// Shell command printing `MISSING` or two lines:
/// `<files> <bytes>` (files matching the age filter) and `<dirs>` (all
/// directories, including the root).
pub fn scan_command(root: &Path, age: AgeFilter) -> String {
    let p = shell_quote(&root.to_string_lossy());
    let age_pred = age_predicate(age);
    format!(
        "if [ ! -d {p} ]; then echo MISSING; exit 0; fi; \
         find {p} -type f{age_pred} -printf '%s\\n' 2>/dev/null | ( n=0; s=0; \
           while IFS= read -r x; do n=$((n+1)); s=$((s+x)); done; echo \"$n $s\" ); \
         find {p} -type d 2>/dev/null | ( d=0; \
           while IFS= read -r x; do d=$((d+1)); done; echo \"$d\" )"
    )
}

/// Parses [`scan_command`] output. `None` when the directory is missing.
pub fn parse_scan_output(output: &str) -> Option<ShellStats> {
    let mut lines = output.lines();
    let first = lines.next()?.trim();
    if first == "MISSING" {
        return None;
    }
    let mut parts = first.split_whitespace();
    let files = parts.next()?.parse().ok()?;
    let size = parts.next()?.parse().ok()?;
    let dirs = lines.next()?.trim().parse().ok()?;
    Some(ShellStats { files, size, dirs })
}

/// Shell command printing the number of directories under `root`
/// (including `root` itself), or `0` when it no longer exists.
pub fn dirs_command(root: &Path) -> String {
    let p = shell_quote(&root.to_string_lossy());
    format!(
        "find {p} -type d 2>/dev/null | ( d=0; \
         while IFS= read -r x; do d=$((d+1)); done; echo \"$d\" )"
    )
}

/// Parses the directory count printed by [`dirs_command`].
pub fn parse_count(output: &str) -> Option<u64> {
    output.trim().parse().ok()
}

/// Shell command deleting the cache contents. With no age filter the whole
/// directory is removed; with a filter only matching files are deleted and
/// then the directories left empty.
///
/// The command refuses to act (exit code 4) if the path is not a real
/// directory or is a symbolic link, so a link placed in the tree can never
/// redirect the deletion outside the target.
pub fn delete_command(root: &Path, age: AgeFilter) -> String {
    let p = shell_quote(&root.to_string_lossy());
    if age.is_active() {
        let age_pred = age_predicate(age);
        format!(
            "if [ ! -d {p} ] || [ -L {p} ]; then exit 4; fi; \
             find {p} -type f{age_pred} -delete 2>/dev/null; \
             find {p} -depth -type d -empty -delete 2>/dev/null; exit 0"
        )
    } else {
        format!("if [ ! -d {p} ] || [ -L {p} ]; then exit 4; fi; rm -rf {p}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::path::PathBuf;
    #[cfg(unix)]
    use std::process::Command;
    #[cfg(unix)]
    use std::time::SystemTime;

    #[cfg(unix)]
    fn run(cmd: &str) -> Result<String, String> {
        let out = Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(format!(
                "exit {:?}: {}",
                out.status.code(),
                String::from_utf8_lossy(&out.stderr)
            ))
        }
    }

    #[cfg(unix)]
    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "shell-cache-test-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(unix)]
    fn set_mtime_days_ago(path: &Path, days: u64) {
        let mtime = SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
        let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        f.set_times(std::fs::FileTimes::new().set_modified(mtime))
            .unwrap();
    }

    #[test]
    fn shell_quote_escapes_single_quotes() {
        assert_eq!(shell_quote("/a/b"), "'/a/b'");
        assert_eq!(shell_quote("/a b/it's"), "'/a b/it'\\''s'");
    }

    #[cfg(unix)]
    #[test]
    fn scan_and_parse_all_and_age_filtered() {
        let root = temp_root("scan");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        let old = root.join("old.bin");
        let fresh = root.join("sub/fresh.bin");
        std::fs::write(&old, vec![0u8; 1000]).unwrap();
        std::fs::write(&fresh, vec![0u8; 500]).unwrap();
        set_mtime_days_ago(&old, 40);

        let out = run(&scan_command(&root, AgeFilter::ALL)).unwrap();
        let all = parse_scan_output(&out).expect("stats");
        assert_eq!(all.files, 2);
        assert_eq!(all.size, 1500);
        assert_eq!(all.dirs, 2); // root + sub

        let out = run(&scan_command(&root, AgeFilter::new(30))).unwrap();
        let aged = parse_scan_output(&out).expect("stats");
        assert_eq!(aged.files, 1);
        assert_eq!(aged.size, 1000);
        assert_eq!(aged.dirs, 2);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn scan_reports_missing_directory() {
        let root = std::env::temp_dir().join("shell-cache-missing-nope-9813/x");
        let out = run(&scan_command(&root, AgeFilter::ALL)).unwrap();
        assert!(parse_scan_output(&out).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn delete_all_removes_directory() {
        let root = temp_root("delall");
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::write(root.join("a/b/f.bin"), b"data").unwrap();
        let out = run(&delete_command(&root, AgeFilter::ALL)).unwrap();
        assert!(!root.exists(), "expected directory removed, output: {out}");
    }

    #[cfg(unix)]
    #[test]
    fn delete_with_age_keeps_newer_files_and_removes_empty_dirs() {
        let root = temp_root("delage");
        std::fs::create_dir_all(root.join("olddir")).unwrap();
        std::fs::create_dir_all(root.join("mixed")).unwrap();
        let old = root.join("olddir/old.bin");
        let old2 = root.join("mixed/old.bin");
        let fresh = root.join("mixed/fresh.bin");
        std::fs::write(&old, b"old").unwrap();
        std::fs::write(&old2, b"old").unwrap();
        std::fs::write(&fresh, b"fresh").unwrap();
        set_mtime_days_ago(&old, 40);
        set_mtime_days_ago(&old2, 40);

        run(&delete_command(&root, AgeFilter::new(30))).unwrap();
        assert!(!old.exists());
        assert!(!old2.exists());
        assert!(fresh.exists(), "newer file must survive");
        assert!(root.exists(), "root keeps newer files");
        assert!(!root.join("olddir").exists(), "now-empty dir removed");
        assert!(root.join("mixed").exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn delete_refuses_symlink_root() {
        let target = temp_root("symlink-target");
        std::fs::write(target.join("keep.txt"), b"keep").unwrap();
        let link_parent = temp_root("symlink-parent");
        let link = link_parent.join("cache");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let err = run(&delete_command(&link, AgeFilter::ALL));
        assert!(err.is_err(), "symlink root must be refused");
        assert!(target.join("keep.txt").exists());
        let _ = std::fs::remove_file(&link);
        let _ = std::fs::remove_dir_all(&target);
        let _ = std::fs::remove_dir_all(&link_parent);
    }
}
