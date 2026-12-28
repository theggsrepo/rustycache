//! Headless command-line interface.
//!
//! `rustycache` without arguments launches the GUI; any flag runs the CLI
//! instead. The CLI reuses the same target list, scanner, cleaner and safety
//! guards as the GUI:
//!
//! ```text
//! rustycache --dry-run [--older-than 30] [--json]
//! rustycache --clean [--older-than 30] [--json]
//! rustycache --clean --permanent --yes [--older-than 30]
//! rustycache --help
//! ```
//!
//! Dry-run is the default: `--clean` is required to really delete anything,
//! trash is used unless `--permanent --yes` is given, and nothing is ever
//! deleted without `--clean`.

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;

use crate::cleaner::{self, CleanOptions, DeleteMode};
use crate::config::Config;
use crate::scanner::{self, AgeFilter, ScanEvent};
use crate::targets;

/// CLI usage text (`--help`).
pub const HELP: &str = "\
RustyCache — safe cache cleaner (CLI)

USAGE:
    rustycache [OPTIONS]

With no options the desktop GUI is launched. Any option runs headless.

OPTIONS:
    --dry-run             Preview only: scan and report, delete nothing (default)
    --clean               Delete the matching files (trash by default)
    --permanent           Delete permanently instead of moving to trash
                          (requires --clean and --yes)
    --yes                 Confirm permanent deletion
    --older-than <DAYS>   Only include files older than DAYS days (mtime);
                          0 = all files (default: config min_age_days)
    --json                Print machine-readable JSON instead of text
    -h, --help            Show this help

EXAMPLES:
    rustycache --dry-run --older-than 30
    rustycache --clean --older-than 7
    rustycache --clean --permanent --yes --json

SAFETY:
    Filesystem roots, the home directory, ~/.claude, ~/.config, ~/.local/share,
    symlinked roots and paths in the persistent exclude list (config.toml) are
    never cleaned. Symlinks are never followed.
";

#[derive(Debug, Default)]
struct Args {
    clean: bool,
    dry_run: bool,
    permanent: bool,
    yes: bool,
    json: bool,
    older_than: Option<u32>,
    help: bool,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => a.help = true,
            "--dry-run" => a.dry_run = true,
            "--clean" => a.clean = true,
            "--permanent" => a.permanent = true,
            "--yes" | "-y" => a.yes = true,
            "--json" => a.json = true,
            "--older-than" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return Err(String::from("--older-than requires a number of days"));
                };
                let days: u32 = v
                    .parse()
                    .map_err(|_| format!("invalid --older-than value: {v}"))?;
                a.older_than = Some(days);
            }
            other => {
                if let Some(v) = other.strip_prefix("--older-than=") {
                    let days: u32 = v
                        .parse()
                        .map_err(|_| format!("invalid --older-than value: {v}"))?;
                    a.older_than = Some(days);
                } else {
                    return Err(format!("unknown option: {other}"));
                }
            }
        }
        i += 1;
    }
    if a.permanent && (!a.clean || !a.yes) {
        return Err(String::from(
            "--permanent requires --clean and --yes (permanent deletion must be explicit)",
        ));
    }
    Ok(a)
}

/// Writes output; on Windows release builds the GUI subsystem means stdout is
/// not attached, so output also tries the parent console (`CONOUT$`, attached
/// in `main.rs` before the CLI runs).
fn emit(text: &str) {
    #[cfg(windows)]
    {
        if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open("CONOUT$") {
            if f.write_all(text.as_bytes()).is_ok() {
                return;
            }
        }
    }
    let _ = std::io::stdout().write_all(text.as_bytes());
}

#[derive(Debug, Serialize)]
struct CliTarget {
    path: String,
    label: String,
    size: u64,
    files: u64,
    errors: u64,
    missing: bool,
    deleted_files: u64,
    deleted_dirs: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct CliTotals {
    size: u64,
    files: u64,
    deleted_files: u64,
    errors: u64,
}

#[derive(Debug, Serialize)]
struct CliOutput {
    mode: String,
    dry_run: bool,
    permanent: bool,
    older_than_days: u32,
    targets: Vec<CliTarget>,
    totals: CliTotals,
}

fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    if bytes == 0 {
        return String::from("0 B");
    }
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} B", bytes)
    } else {
        format!("{:.1} {}", value, UNITS[unit])
    }
}

/// Runs the CLI with `args` (without program name). Returns the exit code:
/// 0 success, 2 invalid arguments.
pub fn run(args: &[String]) -> i32 {
    let parsed = match parse_args(args) {
        Ok(a) => a,
        Err(e) => {
            emit(&format!("error: {e}\n\n{HELP}"));
            return 2;
        }
    };
    if parsed.help {
        emit(HELP);
        return 0;
    }

    let mut cfg = Config::load();
    let older_than = parsed.older_than.unwrap_or(cfg.min_age_days);
    let age = AgeFilter::new(older_than);
    // `--clean` performs deletion; `--dry-run` always wins and any invocation
    // without `--clean` is a preview.
    let do_clean = parsed.clean && !parsed.dry_run;
    let mode = if parsed.permanent {
        DeleteMode::Permanent
    } else {
        DeleteMode::Trash
    };

    let selected: Vec<(PathBuf, String)> = targets::collect_targets()
        .into_iter()
        .filter(|t| t.deletable())
        .map(|t| {
            let label = t.label();
            (t.path, label)
        })
        .collect();

    if selected.is_empty() {
        if parsed.json {
            emit(&format!(
                "{}\n",
                serde_json::to_string_pretty(&CliOutput {
                    mode: String::from(if do_clean { "clean" } else { "dry-run" }),
                    dry_run: !do_clean,
                    permanent: parsed.permanent,
                    older_than_days: older_than,
                    targets: Vec::new(),
                    totals: CliTotals {
                        size: 0,
                        files: 0,
                        deleted_files: 0,
                        errors: 0,
                    },
                })
                .unwrap_or_default()
            ));
        } else {
            emit("No cache targets found.\n");
        }
        return 0;
    }

    // Scan phase (reuses the GUI scanner; blocks on the channel).
    let paths: Vec<PathBuf> = selected.iter().map(|(p, _)| p.clone()).collect();
    let rx = scanner::spawn_scan(paths, age);
    let mut scanned: Vec<scanner::ScanResult> = Vec::new();
    loop {
        match rx.recv_timeout(Duration::from_secs(3600)) {
            Ok(ScanEvent::Finished(r)) => scanned.push(r),
            Ok(ScanEvent::Progress { .. }) => {}
            Ok(ScanEvent::Done) | Err(_) => break,
        }
    }

    let opts = CleanOptions {
        mode,
        dry_run: !do_clean,
        age,
    };

    let mut rows: Vec<CliTarget> = Vec::new();
    let mut totals = CliTotals {
        size: 0,
        files: 0,
        deleted_files: 0,
        errors: 0,
    };
    let mut lines = String::new();
    let mut stats_bytes = 0u64;
    let mut stats_files = 0u64;
    let mut any_ok = false;

    let age_suffix = if older_than > 0 {
        format!(", files older than {older_than} days")
    } else {
        String::new()
    };
    if do_clean {
        let method = if parsed.permanent || cfg!(target_os = "android") {
            "permanent"
        } else {
            "trash"
        };
        lines.push_str(&format!(
            "RustyCache {} — cleaning ({method}{age_suffix})\n",
            updater_version()
        ));
    } else {
        lines.push_str(&format!(
            "RustyCache {} — dry-run preview{}{}\n",
            updater_version(),
            if age_suffix.is_empty() { "" } else { " (" },
            if age_suffix.is_empty() {
                String::new()
            } else {
                format!("{})", age_suffix.trim_start_matches(", "))
            }
        ));
    }

    for (path, label) in &selected {
        let scan = scanned.iter().find(|r| &r.path == path);
        let mut row = CliTarget {
            path: path.display().to_string(),
            label: label.clone(),
            size: 0,
            files: 0,
            errors: 0,
            missing: false,
            deleted_files: 0,
            deleted_dirs: 0,
            error: None,
        };
        if do_clean {
            match cleaner::clean(path, &opts) {
                Ok(res) => {
                    any_ok = true;
                    row.size = res.size;
                    row.files = if res.dry_run {
                        res.files
                    } else {
                        res.deleted_files
                    };
                    row.errors = res.errors;
                    row.missing = res.missing;
                    row.deleted_files = res.deleted_files;
                    row.deleted_dirs = res.deleted_dirs;
                    stats_bytes += res.size;
                    stats_files += res.deleted_files;
                    let state = if res.missing {
                        "missing — skipped".to_owned()
                    } else if res.errors > 0 && res.deleted_files > 0 {
                        format!("partially deleted ({} errors)", res.errors)
                    } else if res.errors > 0 {
                        format!("failed ({} errors)", res.errors)
                    } else {
                        "deleted".to_owned()
                    };
                    lines.push_str(&format!(
                        "  • {label}: {} — {state} ({} files)\n",
                        human_bytes(res.size),
                        row.files
                    ));
                }
                Err(e) => {
                    row.errors = 1;
                    row.error = Some(e.to_string());
                    lines.push_str(&format!("  • {label}: FAILED — {e}\n"));
                }
            }
        } else if let Some(s) = scan {
            row.size = s.size;
            row.files = s.files;
            row.errors = s.errors;
            row.missing = s.missing;
            if s.missing {
                lines.push_str(&format!("  • {label}: missing — skipped\n"));
            } else {
                lines.push_str(&format!(
                    "  • {label}: {} would be cleaned ({} files)\n",
                    human_bytes(s.size),
                    s.files
                ));
            }
        }
        totals.size += row.size;
        totals.files += row.files;
        totals.deleted_files += row.deleted_files;
        totals.errors += row.errors;
        rows.push(row);
    }

    // Lifetime stats (real cleans only).
    if do_clean && any_ok {
        cfg.record_clean(stats_bytes, stats_files);
        let _ = cfg.save();
    }

    if parsed.json {
        let out = CliOutput {
            mode: String::from(if do_clean { "clean" } else { "dry-run" }),
            dry_run: !do_clean,
            permanent: parsed.permanent,
            older_than_days: older_than,
            targets: rows,
            totals: totals.clone(),
        };
        emit(&format!(
            "{}\n",
            serde_json::to_string_pretty(&out).unwrap_or_default()
        ));
    } else {
        lines.push_str(&format!(
            "\nTotal: {} • {} files",
            human_bytes(totals.size),
            totals.files
        ));
        if totals.errors > 0 {
            lines.push_str(&format!(" • {} errors skipped", totals.errors));
        }
        lines.push('\n');
        if do_clean {
            lines.push_str(&format!(
                "Deleted: {} files — {} freed.\n",
                totals.deleted_files,
                human_bytes(totals.size)
            ));
            lines.push_str(&format!(
                "Lifetime: {} freed • {} files cleaned.\n",
                human_bytes(cfg.stats.bytes_cleaned),
                cfg.stats.files_cleaned
            ));
        } else {
            lines.push_str("(Dry-run: nothing was deleted. Use --clean to delete.)\n");
        }
        emit(&lines);
    }
    0
}

fn updater_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn parses_basic_flags() {
        let a = parse_args(&s(&["--clean", "--older-than", "30", "--json"])).unwrap();
        assert!(a.clean && !a.dry_run && !a.permanent && !a.yes && a.json);
        assert_eq!(a.older_than, Some(30));
        let b = parse_args(&s(&["--help"])).unwrap();
        assert!(b.help);
        let c = parse_args(&s(&["--older-than=7"])).unwrap();
        assert_eq!(c.older_than, Some(7));
    }

    #[test]
    fn permanent_requires_clean_and_yes() {
        assert!(parse_args(&s(&["--permanent"])).is_err());
        assert!(parse_args(&s(&["--clean", "--permanent"])).is_err());
        assert!(parse_args(&s(&["--permanent", "--yes"])).is_err());
        assert!(parse_args(&s(&["--clean", "--permanent", "--yes"])).is_ok());
    }

    #[test]
    fn rejects_unknown_and_bad_values() {
        assert!(parse_args(&s(&["--nope"])).is_err());
        assert!(parse_args(&s(&["--older-than"])).is_err());
        assert!(parse_args(&s(&["--older-than", "abc"])).is_err());
    }
}
