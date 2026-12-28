//! Application UI: eframe/egui, modern dark theme, English UI.
//!
//! - Top: app title, a card with the selected total size, and a filled
//!   accent **Scan** button.
//! - Middle: toolbar (**Select All / Clear Selection / counter**) and the
//!   target list grouped into **Default Caches**, **Other ~/.cache
//!   Folders** and **System (Read-only)**; each target is an equal-height
//!   card with a checkbox, name, path, size, a proportional size bar,
//!   file count and colored status pills.
//! - Bottom: **Dry-run** (on by default, with an amber PREVIEW pill),
//!   **Trash / Permanent** method, the primary **Clean Selected** button
//!   (amber when previewing, red for permanent deletes) and the secondary
//!   **Trim Pacman Cache** button, plus a rounded status strip.
//! - A confirmation dialog is always required before cleaning.
//!
//! Scanning and cleaning run on background threads; the UI polls the
//! channels with `try_recv` every frame and never freezes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

use eframe::egui::{self, Align, Align2, Color32, CornerRadius, Layout, Rect, Sense, Stroke, Vec2};

use crate::cleaner::{self, CleanError, CleanOptions, CleanResult, DeleteMode};
use crate::config::Config;
use crate::scanner::{self, AgeFilter, ScanEvent, ScanResult};
use crate::shizuku;
use crate::targets::{self, Target, TargetKind};
use crate::updater::{self, InstallOutcome, UpdateInfo};

// ----------------------------------------------------------------------
// Bundled assets
// ----------------------------------------------------------------------

/// 64x64 RGBA pixels of the app logo (`packaging/icon.png`), generated with
/// ImageMagick: `magick packaging/icon.png -resize 64x64 -depth 8 rgba:assets/icon64.rgba`.
const LOGO_RGBA: &[u8] = include_bytes!("../assets/icon64.rgba");
/// Side length of the logo texture above.
const LOGO_SIZE: u32 = 64;

/// Inter (SIL OFL) — bundled so every platform gets the same modern font.
const FONT_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const FONT_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const FONT_BOLD: &[u8] = include_bytes!("../assets/fonts/Inter-Bold.ttf");
/// Name of the custom bold font family (used for headings and the wordmark).
const FAMILY_BOLD: &str = "bold";

/// Font family of headings / wordmark (Inter Bold).
fn bold_family() -> egui::FontFamily {
    egui::FontFamily::Name(Arc::from(FAMILY_BOLD))
}

/// Bold proportional text in the bundled heading font.
fn bold_text(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).font(egui::FontId::new(size, bold_family()))
}

// ----------------------------------------------------------------------
// Palette (Catppuccin-inspired; manual Dark / Light themes)
// ----------------------------------------------------------------------

/// Every UI color comes from the active [`Palette`] so switching between the
/// dark (Mocha-inspired) and light (Latte-inspired) themes repaints the whole
/// app consistently.
#[derive(Clone, Copy)]
struct Palette {
    /// True for the light theme.
    light: bool,
    /// Window background.
    bg: Color32,
    /// Top/bottom panels and sidebar.
    panel: Color32,
    /// Cards and inputs.
    card: Color32,
    /// Hovered cards.
    card_hover: Color32,
    /// Borders / tracks.
    border: Color32,
    /// Primary text.
    text: Color32,
    /// Secondary text.
    muted: Color32,
    /// Accent (blue).
    accent: Color32,
    /// Success (green).
    ok: Color32,
    /// Warning (amber).
    warn: Color32,
    /// Danger (red).
    danger: Color32,
    /// Dim warning pill background.
    warn_bg: Color32,
    /// Dim danger pill background.
    danger_bg: Color32,
    /// Dim accent pill background.
    accent_bg: Color32,
    /// Dim success pill background.
    ok_bg: Color32,
    /// Deepest background (code blocks / inset areas).
    crust: Color32,
    /// Text drawn on filled accent / warn / danger buttons.
    on_accent: Color32,
}

impl Palette {
    const DARK: Palette = Palette {
        light: false,
        bg: Color32::from_rgb(0x1e, 0x1e, 0x2e),
        panel: Color32::from_rgb(0x18, 0x18, 0x25),
        card: Color32::from_rgb(0x25, 0x25, 0x36),
        card_hover: Color32::from_rgb(0x2a, 0x2a, 0x3d),
        border: Color32::from_rgb(0x31, 0x32, 0x44),
        text: Color32::from_rgb(0xcd, 0xd6, 0xf4),
        muted: Color32::from_rgb(0x93, 0x99, 0xb2),
        accent: Color32::from_rgb(0x89, 0xb4, 0xfa),
        ok: Color32::from_rgb(0xa6, 0xe3, 0xa1),
        warn: Color32::from_rgb(0xf9, 0xe2, 0xaf),
        danger: Color32::from_rgb(0xf3, 0x8b, 0xa8),
        warn_bg: Color32::from_rgb(0x45, 0x3f, 0x2c),
        danger_bg: Color32::from_rgb(0x4a, 0x32, 0x40),
        accent_bg: Color32::from_rgb(0x2f, 0x3b, 0x52),
        ok_bg: Color32::from_rgb(0x31, 0x3f, 0x38),
        crust: Color32::from_rgb(0x11, 0x11, 0x1b),
        on_accent: Color32::from_rgb(0x1e, 0x1e, 0x2e),
    };

    const LIGHT: Palette = Palette {
        light: true,
        bg: Color32::from_rgb(0xee, 0xf1, 0xf6),
        panel: Color32::from_rgb(0xe4, 0xe8, 0xf0),
        card: Color32::from_rgb(0xff, 0xff, 0xff),
        card_hover: Color32::from_rgb(0xf7, 0xf9, 0xfd),
        border: Color32::from_rgb(0xcc, 0xd2, 0xde),
        text: Color32::from_rgb(0x3b, 0x41, 0x59),
        muted: Color32::from_rgb(0x6b, 0x70, 0x86),
        accent: Color32::from_rgb(0x25, 0x63, 0xeb),
        ok: Color32::from_rgb(0x2e, 0x9e, 0x4f),
        warn: Color32::from_rgb(0xb4, 0x69, 0x0e),
        danger: Color32::from_rgb(0xd2, 0x1f, 0x3c),
        warn_bg: Color32::from_rgb(0xfd, 0xf0, 0xd5),
        danger_bg: Color32::from_rgb(0xfd, 0xe2, 0xe7),
        accent_bg: Color32::from_rgb(0xdb, 0xe7, 0xfe),
        ok_bg: Color32::from_rgb(0xd8, 0xf3, 0xdf),
        crust: Color32::from_rgb(0xdd, 0xe3, 0xee),
        on_accent: Color32::from_rgb(0xff, 0xff, 0xff),
    };
}

/// Active palette (set at startup from the saved setting and on theme switch).
static ACTIVE_PALETTE: std::sync::Mutex<Palette> = std::sync::Mutex::new(Palette::DARK);

/// The active palette (cheap copy).
fn p() -> Palette {
    ACTIVE_PALETTE.lock().map(|g| *g).unwrap_or(Palette::DARK)
}

/// Switches the active palette and re-applies the egui visuals.
fn set_palette(light: bool, ctx: &egui::Context) {
    if let Ok(mut g) = ACTIVE_PALETTE.lock() {
        *g = if light { Palette::LIGHT } else { Palette::DARK };
    }
    apply_theme(ctx);
}

/// Uniform height range of every target card, so all cards render the
/// same compact size (two-line name/path content) regardless of their
/// contents — and never stretch to the available viewport height.
const CARD_MIN_HEIGHT: f32 = 52.0;
const CARD_MAX_HEIGHT: f32 = 60.0;

/// Maximum content width of the "SELECTED TOTAL" card in the top bar,
/// so it wraps its content instead of filling the whole header.
const TOTAL_CARD_MAX_WIDTH: f32 = 190.0;

// ----------------------------------------------------------------------
// UI strings (English)
// ----------------------------------------------------------------------

/// Static UI strings.
struct Strings {
    scan: &'static str,
    scanning: &'static str,
    total_label: &'static str,
    unscanned_hint: &'static str,
    tip_unscanned: &'static str,
    select_all: &'static str,
    clear_sel: &'static str,
    g_default: &'static str,
    g_cache: &'static str,
    g_system: &'static str,
    st_pending: &'static str,
    st_scanning: &'static str,
    st_missing: &'static str,
    st_ready: &'static str,
    st_readonly: &'static str,
    tip_lock: &'static str,
    tip_missing: &'static str,
    tip_denied: &'static str,
    dry_run: &'static str,
    dry_run_tip: &'static str,
    preview: &'static str,
    live: &'static str,
    all_caches: &'static str,
    sidebar_hint: &'static str,
    method: &'static str,
    m_trash: &'static str,
    m_permanent: &'static str,
    clean: &'static str,
    clean_preview: &'static str,
    clean_permanent: &'static str,
    clean_disabled_tip: &'static str,
    pacman: &'static str,
    confirm_title: &'static str,
    row_targets: &'static str,
    row_total: &'static str,
    row_method: &'static str,
    warn_dry: &'static str,
    warn_perm: &'static str,
    warn_trash: &'static str,
    cancel: &'static str,
    yes: &'static str,
    initial: &'static str,
    no_selection: &'static str,
    job_died: &'static str,
}

/// All UI strings (English).
const TEXTS: Strings = Strings {
    scan: "Scan",
    scanning: "Scanning…",
    total_label: "SELECTED TOTAL",
    unscanned_hint: "some targets not scanned yet",
    tip_unscanned: "Some of the selected targets have not been scanned yet; the total may be incomplete.",
    select_all: "Select All",
    clear_sel: "Clear Selection",
    g_default: "Default Caches",
    g_cache: "Other ~/.cache Folders",
    g_system: "System (Read-only)",
    st_pending: "not scanned",
    st_scanning: "scanning…",
    st_missing: "missing",
    st_ready: "ready",
    st_readonly: "read-only",
    tip_lock: "This target is shown for its size only; it cannot be deleted here",
    tip_missing: "The target directory does not exist on disk.",
    tip_denied: "Some files could not be read (permission denied); the size may be incomplete.",
    dry_run: "Dry-run",
    dry_run_tip: "While enabled nothing is deleted; only a report of what would be cleaned",
    preview: "PREVIEW",
    live: "LIVE",
    all_caches: "All Caches",
    sidebar_hint: "Review, then clean safely",
    method: "Method:",
    m_trash: "Trash",
    m_permanent: "Permanent",
    clean: "Clean Selected",
    clean_preview: "Preview Clean",
    clean_permanent: "Delete Permanently",
    clean_disabled_tip: "Select targets to clean, or wait for the scan to finish",
    pacman: "Trim Pacman Cache",
    confirm_title: "Confirm Deletion",
    row_targets: "Targets",
    row_total: "Total size",
    row_method: "Method",
    warn_dry: "Dry-run is on: nothing will be deleted, only reported.",
    warn_perm: "Permanent deletion: cannot be undone!",
    warn_trash: "Files will be moved to the trash (recoverable).",
    cancel: "Cancel",
    yes: "Yes, Clean",
    initial: "Scanning your caches…",
    no_selection: "No targets selected.",
    job_died: "The job ended unexpectedly.",
};

// ----------------------------------------------------------------------
// State
// ----------------------------------------------------------------------

/// UI state of a single target.
struct TargetState {
    target: Target,
    /// Checkbox state.
    selected: bool,
    /// Scan state.
    status: ScanStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ScanStatus {
    /// Not scanned yet.
    Pending,
    /// Scan in progress; last reported intermediate values.
    Scanning { files: u64, size: u64 },
    /// Scan finished.
    Done {
        size: u64,
        files: u64,
        errors: u64,
        missing: bool,
    },
}

/// One-shot result of a background job (cleaning / pacman).
enum JobResult {
    Clean(Vec<(String, Result<CleanResult, CleanError>)>),
    Pacman(Result<std::process::ExitStatus, cleaner::PacmanCleanError>),
    #[cfg(target_os = "freebsd")]
    Pkg(Result<std::process::ExitStatus, cleaner::PacmanCleanError>),
}

/// State of the self-updater.
enum UpdateState {
    /// Checking GitHub releases in the background.
    Checking,
    /// No update available (or nothing to check against).
    Idle,
    /// A newer release exists and can be installed with one click.
    Available(UpdateInfo),
    /// Downloading and installing the update.
    Installing,
    /// The last attempt failed (message for the tooltip).
    Failed(String),
}

/// Result sent from the updater threads.
enum UpdateResult {
    Checked(Result<Option<UpdateInfo>, String>),
    Installed(Result<InstallOutcome, String>),
}

/// Connection state of the Shizuku integration (Android only).
#[derive(Clone, PartialEq)]
enum ShizukuState {
    /// Shizuku service not running (or not installed).
    NotRunning,
    /// Shizuku is running but RustyCache is not authorized yet.
    NeedPermission,
    /// Authorized; waiting for the helper service to connect.
    Connecting,
    /// Helper service connected and the access command applied.
    Connected,
    /// Something went wrong (message shown in the bar).
    Failed(String),
}

/// The application.
pub struct App {
    states: Vec<TargetState>,
    /// Scan channel; `Some` means a scan is running.
    scan_rx: Option<Receiver<ScanEvent>>,
    /// Clean/pacman job channel; `Some` means a job is running.
    job_rx: Option<Receiver<JobResult>>,
    /// Dry-run (on by default).
    dry_run: bool,
    /// Delete mode (default: trash).
    mode: DeleteMode,
    /// Is the confirmation dialog open?
    confirm_open: bool,
    /// Is the installation-guide window open?
    help_open: bool,
    /// Sort the target list by size (descending) instead of by name.
    sort_by_size: bool,
    /// Sidebar filter: `None` shows all groups, `Some(kind)` shows one.
    filter: Option<TargetKind>,
    /// Self-updater state.
    update: UpdateState,
    /// Channel of the updater background threads.
    update_rx: Option<Receiver<UpdateResult>>,
    /// Summary of the last operation.
    summary: String,
    /// Android 11+: true while other apps' caches are hidden behind the
    /// "All files access" permission (always false on other platforms).
    shared_blocked: bool,
    /// App logo texture (shown in the sidebar / app bar), tinted by
    /// [`Self::logo_hue`].
    logo: egui::TextureHandle,
    /// Persistent configuration (config.toml): theme, logo hue, exclude list,
    /// default age filter and lifetime stats.
    config: Config,
    /// Is the "Excludes & Stats" window open?
    prefs_open: bool,
    /// Text input for adding a new exclude path.
    exclude_input: String,
    /// FreeBSD: "pkg clean" confirmation dialog open?
    #[cfg(target_os = "freebsd")]
    pkg_confirm_open: bool,
    /// Mobile navigation drawer open? (compact layout only)
    drawer_open: bool,
    /// Desktop sidebar visible? (toggleable with the ☰ button)
    sidebar_open: bool,
    /// Shizuku connection state (Android only).
    shizuku: ShizukuState,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config = Config::load();
        set_palette(config.is_light(), &cc.egui_ctx);
        install_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx);

        let logo = cc.egui_ctx.load_texture(
            "rustycache-logo",
            logo_image(config.logo_hue),
            egui::TextureOptions::LINEAR,
        );

        let states = targets::collect_targets()
            .into_iter()
            .map(|target| TargetState {
                selected: target.selected_by_default(),
                status: ScanStatus::Pending,
                target,
            })
            .collect();

        let mut app = Self {
            states,
            scan_rx: None,
            job_rx: None,
            dry_run: true,
            // Android has no trash: deletion is always permanent there.
            mode: if cfg!(target_os = "android") {
                DeleteMode::Permanent
            } else {
                DeleteMode::Trash
            },
            confirm_open: false,
            help_open: false,
            sort_by_size: true,
            filter: None,
            update: UpdateState::Checking,
            update_rx: None,
            summary: TEXTS.initial.to_string(),
            shared_blocked: targets::shared_storage_blocked(),
            logo,
            config,
            prefs_open: false,
            exclude_input: String::new(),
            #[cfg(target_os = "freebsd")]
            pkg_confirm_open: false,
            drawer_open: false,
            sidebar_open: true,
            shizuku: ShizukuState::NotRunning,
        };

        // Auto-scan as soon as the app opens.
        app.start_scan();

        // Check GitHub Releases for a newer version in the background.
        app.start_update_check();

        app
    }

    /// Checks GitHub Releases for a newer build in a background thread.
    fn start_update_check(&mut self) {
        // Only installable builds (AppImage, Windows installer) can update
        // themselves; elsewhere (deb, tarball, Android) skip the check.
        if !updater::update_supported() {
            self.update = UpdateState::Idle;
            return;
        }
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let res = updater::check_for_update();
            let _ = tx.send(UpdateResult::Checked(res));
        });
        self.update_rx = Some(rx);
        self.update = UpdateState::Checking;
    }

    /// Downloads and installs the available update in a background thread.
    fn start_update_install(&mut self, info: UpdateInfo) {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let res = updater::install_update(&info);
            let _ = tx.send(UpdateResult::Installed(res));
        });
        self.update_rx = Some(rx);
        self.update = UpdateState::Installing;
    }

    fn poll_update(&mut self) {
        let Some(rx) = self.update_rx.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(UpdateResult::Checked(Ok(Some(info)))) => {
                self.update = UpdateState::Available(info);
            }
            Ok(UpdateResult::Checked(_)) => {
                self.update = UpdateState::Idle;
            }
            Ok(UpdateResult::Installed(Ok(outcome))) => {
                match outcome {
                    InstallOutcome::Replaced => {
                        // Relaunch the freshly replaced AppImage and exit.
                        if let Some(appimage) = std::env::var_os("APPIMAGE") {
                            let _ = std::process::Command::new(appimage).spawn();
                        }
                    }
                    InstallOutcome::LaunchedInstaller => {
                        // The Windows installer takes over; close so it can
                        // replace the running binary.
                    }
                }
                std::process::exit(0);
            }
            Ok(UpdateResult::Installed(Err(e))) => {
                self.summary = format!("Update failed: {e}");
                self.update = UpdateState::Failed(e);
            }
            Err(TryRecvError::Empty) => self.update_rx = Some(rx),
            Err(TryRecvError::Disconnected) => self.update = UpdateState::Idle,
        }
    }

    fn busy(&self) -> bool {
        self.job_rx.is_some()
    }

    fn scanning(&self) -> bool {
        self.scan_rx.is_some()
    }

    /// Indices of the selected, deletable targets.
    fn selected_indices(&self) -> Vec<usize> {
        self.states
            .iter()
            .enumerate()
            .filter(|(_, s)| s.target.deletable() && s.selected)
            .map(|(i, _)| i)
            .collect()
    }

    /// Total size of the selected, scanned and present targets.
    fn selected_size(&self) -> u64 {
        self.states
            .iter()
            .filter(|s| s.selected && s.target.deletable())
            .filter(|s| matches!(s.status, ScanStatus::Done { missing: false, .. }))
            .map(|s| match &s.status {
                ScanStatus::Done { size, .. } => *size,
                _ => 0,
            })
            .sum()
    }

    /// True if any selected target has not been scanned yet.
    fn selected_unscanned(&self) -> bool {
        self.states
            .iter()
            .any(|s| s.selected && s.target.deletable() && matches!(s.status, ScanStatus::Pending))
    }

    /// Total size of every scanned, present target (selected or not).
    fn all_scanned_size(&self) -> u64 {
        self.states
            .iter()
            .filter(|s| matches!(s.status, ScanStatus::Done { missing: false, .. }))
            .map(|s| match &s.status {
                ScanStatus::Done { size, .. } => *size,
                _ => 0,
            })
            .sum()
    }

    // ------------------------------------------------------------------
    // Background jobs
    // ------------------------------------------------------------------

    fn start_scan(&mut self) {
        let paths: Vec<PathBuf> = self.states.iter().map(|s| s.target.path.clone()).collect();
        for s in &mut self.states {
            s.status = ScanStatus::Pending;
        }
        let age = AgeFilter::new(self.config.min_age_days);
        self.scan_rx = Some(scanner::spawn_scan(paths, age));
    }

    /// Rebuilds the target list (e.g. after Android's "All files access" was
    /// granted), keeping the previous selection flags, then rescans.
    fn refresh_targets(&mut self) {
        let old = std::mem::take(&mut self.states);
        self.states = targets::collect_targets()
            .into_iter()
            .map(|target| {
                let selected = old
                    .iter()
                    .find(|s| s.target.path == target.path)
                    .map(|s| s.selected)
                    .unwrap_or_else(|| target.selected_by_default());
                TargetState {
                    selected,
                    status: ScanStatus::Pending,
                    target,
                }
            })
            .collect();
        if let Some(active) = self.filter {
            if !self.states.iter().any(|s| s.target.kind == active) {
                self.filter = None;
            }
        }
        self.start_scan();
    }

    /// Polls the channel; puts it back when empty, closes it when done.
    fn poll_scan(&mut self) {
        let Some(rx) = self.scan_rx.take() else {
            return;
        };
        let mut keep = true;
        loop {
            match rx.try_recv() {
                Ok(ScanEvent::Progress { path, files, size }) => {
                    if let Some(s) = self.state_mut(&path) {
                        s.status = ScanStatus::Scanning { files, size };
                    }
                }
                Ok(ScanEvent::Finished(result)) => {
                    let ScanResult {
                        path,
                        size,
                        files,
                        errors,
                        missing,
                        ..
                    } = result;
                    if let Some(s) = self.state_mut(&path) {
                        s.status = ScanStatus::Done {
                            size,
                            files,
                            errors,
                            missing,
                        };
                    }
                }
                Ok(ScanEvent::Done) => {
                    keep = false;
                    let targets = self.states.len();
                    self.summary = format!(
                        "Scan complete: {} targets, {} scanned in total.",
                        targets,
                        human_bytes(self.all_scanned_size())
                    );
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    keep = false;
                    break;
                }
            }
        }
        if keep {
            self.scan_rx = Some(rx);
        }
    }

    fn state_mut(&mut self, path: &Path) -> Option<&mut TargetState> {
        self.states.iter_mut().find(|s| s.target.path == path)
    }

    /// Cleans the selected targets in the background, after confirmation.
    fn start_clean(&mut self) {
        let selected: Vec<(PathBuf, String)> = self
            .selected_indices()
            .into_iter()
            .map(|i| {
                let t = &self.states[i].target;
                (t.path.clone(), t.label())
            })
            .collect();

        if selected.is_empty() {
            self.summary = TEXTS.no_selection.to_string();
            return;
        }

        let opts = CleanOptions {
            mode: self.mode,
            dry_run: self.dry_run,
            age: AgeFilter::new(self.config.min_age_days),
        };
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut results = Vec::with_capacity(selected.len());
            for (path, label) in selected {
                let res = cleaner::clean(&path, &opts);
                results.push((label, res));
            }
            let _ = tx.send(JobResult::Clean(results));
        });
        self.job_rx = Some(rx);
    }

    /// Starts trimming the pacman cache in the background.
    fn start_pacman(&mut self) {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let res = cleaner::clean_pacman_pkg_cache();
            let _ = tx.send(JobResult::Pacman(res));
        });
        self.job_rx = Some(rx);
    }

    /// Starts cleaning the FreeBSD pkg cache in the background (after the
    /// confirmation dialog).
    #[cfg(target_os = "freebsd")]
    fn start_pkg(&mut self) {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let res = cleaner::clean_pkg_cache();
            let _ = tx.send(JobResult::Pkg(res));
        });
        self.job_rx = Some(rx);
    }

    fn poll_job(&mut self) {
        let Some(rx) = self.job_rx.take() else { return };
        match rx.try_recv() {
            Ok(JobResult::Clean(results)) => {
                // Lifetime stats: only real (non-dry-run) deletions count.
                let mut bytes = 0u64;
                let mut files = 0u64;
                let mut real_clean = false;
                for (_, res) in &results {
                    if let Ok(r) = res {
                        if !r.dry_run && !r.missing {
                            real_clean = true;
                            bytes += r.size;
                            files += r.deleted_files;
                        }
                    }
                }
                if real_clean {
                    self.config.record_clean(bytes, files);
                    let _ = self.config.save();
                }
                self.summary = summarize_clean(&results, self.dry_run);
            }
            Ok(JobResult::Pacman(res)) => {
                self.summary = summarize_pacman(res);
            }
            #[cfg(target_os = "freebsd")]
            Ok(JobResult::Pkg(res)) => {
                self.summary = summarize_pkg(res);
            }
            // The job has not finished yet: put the channel back.
            Err(TryRecvError::Empty) => self.job_rx = Some(rx),
            Err(TryRecvError::Disconnected) => {
                self.summary = TEXTS.job_died.to_string();
            }
        }
    }

    // ------------------------------------------------------------------
    // UI
    // ------------------------------------------------------------------

    fn draw(&mut self, ui: &mut egui::Ui) {
        self.poll_scan();
        self.poll_job();
        self.poll_update();
        self.poll_shizuku();

        // Android: once "All files access" is granted, pick up the newly
        // visible targets and rescan without needing a manual refresh.
        if self.shared_blocked {
            if targets::shared_storage_blocked() {
                ui.ctx().request_repaint_after(Duration::from_millis(800));
            } else {
                self.shared_blocked = false;
                self.refresh_targets();
            }
        }

        // Keep the UI alive while scanning, cleaning or updating.
        let updating = matches!(self.update, UpdateState::Checking | UpdateState::Installing);
        if self.scanning() || self.busy() || updating {
            ui.ctx().request_repaint_after(Duration::from_millis(120));
        }
        if self.shizuku == ShizukuState::Connecting {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        } else if shizuku::supported() && self.shizuku != ShizukuState::Connected {
            // Keep polling the Shizuku connection (picks up a delayed binder
            // or Shizuku being started while the app is open).
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }

        // Narrow viewports (phones / Android): app bar + navigation drawer
        // instead of the sidebar.
        let compact = ui.ctx().content_rect().width() < 700.0;

        // Desktop sidebar (hideable with the ☰ button in the header).
        if !compact && self.sidebar_open {
            egui::Panel::left("sidebar")
                .resizable(false)
                .exact_size(232.0)
                .show(ui, |ui| {
                    self.ui_sidebar(ui, false);
                });
        }

        egui::Panel::top("top_panel").show(ui, |ui| {
            self.ui_top(ui, compact);
        });

        egui::Panel::bottom("bottom_panel").show(ui, |ui| {
            self.ui_bottom(ui, compact);
        });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p().bg)
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ui, |ui| {
                self.ui_list(ui, compact);
            });

        // Mobile navigation drawer (slides over the content).
        if compact && self.drawer_open {
            self.ui_drawer(ui.ctx());
        }

        self.ui_confirm(ui.ctx());
        self.ui_help(ui.ctx());
        self.ui_prefs(ui.ctx());
        #[cfg(target_os = "freebsd")]
        self.ui_pkg_confirm(ui.ctx());
    }

    /// Polls Shizuku on Android: running -> authorized -> helper service
    /// connected -> apply the "All files access" grant via shell.
    fn poll_shizuku(&mut self) {
        if !shizuku::supported() {
            return;
        }
        match &self.shizuku {
            ShizukuState::NotRunning => {
                if shizuku::ping() {
                    if shizuku::has_permission() {
                        self.shizuku = ShizukuState::Connecting;
                    } else {
                        self.shizuku = ShizukuState::NeedPermission;
                    }
                }
            }
            ShizukuState::NeedPermission => {
                if !shizuku::ping() {
                    self.shizuku = ShizukuState::NotRunning;
                } else if shizuku::has_permission() {
                    self.shizuku = ShizukuState::Connecting;
                }
            }
            ShizukuState::Connecting => {
                if !shizuku::ping() {
                    self.shizuku = ShizukuState::NotRunning;
                } else if !shizuku::has_permission() {
                    self.shizuku = ShizukuState::NeedPermission;
                } else {
                    match shizuku::run_command(shizuku::GRANT_COMMAND) {
                        Ok(_) => {
                            self.shizuku = ShizukuState::Connected;
                            self.shared_blocked = targets::shared_storage_blocked();
                            if !self.shared_blocked {
                                self.refresh_targets();
                            }
                            self.summary = String::from(
                                "Connected to Shizuku — other apps' caches are now visible.",
                            );
                        }
                        Err(e) => self.shizuku = ShizukuState::Failed(e),
                    }
                }
            }
            ShizukuState::Connected | ShizukuState::Failed(_) => {
                if !shizuku::ping() {
                    self.shizuku = ShizukuState::NotRunning;
                }
            }
        }
    }

    /// Mobile navigation drawer: dimmed backdrop + sliding sidebar panel.
    fn ui_drawer(&mut self, ctx: &egui::Context) {
        let screen = ctx.content_rect();
        let backdrop = egui::Area::new(egui::Id::unique("drawer_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(150));
                resp
            });
        if backdrop.inner.clicked() {
            self.drawer_open = false;
        }

        let width = (screen.width() * 0.78).clamp(248.0, 320.0);
        egui::Area::new(egui::Id::unique("drawer_panel"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(p().panel)
                    .stroke(Stroke::new(1.0, p().border))
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(width - 28.0);
                        ui.set_min_height(screen.height() - 20.0);
                        self.ui_sidebar(ui, true);
                    });
            });
    }

    /// Left sidebar: logo + wordmark, category navigation with counts,
    /// selection actions and the version footer. In the mobile drawer
    /// (`close_on_pick`) picking a category closes the drawer.
    fn ui_sidebar(&mut self, ui: &mut egui::Ui, close_on_pick: bool) {
        let logo_id = self.logo.id();
        // The footer stays pinned at the bottom; the content above scrolls
        // when the sidebar is too short to show everything.
        let footer_h = 58.0;
        let scroll_h = (ui.available_height() - footer_h).max(160.0);
        egui::ScrollArea::vertical()
            .max_height(scroll_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let _ = ui.add(egui::Image::new((logo_id, Vec2::splat(32.0))));
                    ui.add_space(2.0);
                    ui.label(bold_text("Rusty", 22.0).color(p().text));
                    ui.label(bold_text("Cache", 22.0).color(p().accent));
                    if close_on_pick {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(egui::RichText::new("✕").color(p().text))
                                        .frame(false),
                                )
                                .clicked()
                            {
                                self.drawer_open = false;
                            }
                        });
                    }
                });
                ui.label(
                    egui::RichText::new(TEXTS.sidebar_hint)
                        .small()
                        .color(p().muted),
                );
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                // Category navigation.
                let total = self.states.len();
                if sidebar_item(ui, TEXTS.all_caches, total, self.filter.is_none()) {
                    self.filter = None;
                    if close_on_pick {
                        self.drawer_open = false;
                    }
                }
                for kind in [
                    TargetKind::DefaultSelected,
                    TargetKind::DefaultUnselected,
                    TargetKind::SizeOnly,
                ] {
                    let count = self.states.iter().filter(|s| s.target.kind == kind).count();
                    if sidebar_item(
                        ui,
                        group_title(Some(kind)),
                        count,
                        self.filter == Some(kind),
                    ) {
                        self.filter = Some(kind);
                        if close_on_pick {
                            self.drawer_open = false;
                        }
                    }
                }

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                // Selection actions.
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.set_max_width(ui.available_width());
                    if ui
                        .add(egui::Button::new(
                            egui::RichText::new(TEXTS.select_all).color(p().text),
                        ))
                        .clicked()
                    {
                        for s in &mut self.states {
                            if s.target.deletable() {
                                s.selected = true;
                            }
                        }
                    }
                    if ui
                        .add(egui::Button::new(
                            egui::RichText::new(TEXTS.clear_sel).color(p().text),
                        ))
                        .clicked()
                    {
                        for s in &mut self.states {
                            s.selected = false;
                        }
                    }
                });

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                // Delete method selection (Android has no trash: always permanent).
                if !cfg!(target_os = "android") {
                    ui.label(egui::RichText::new(TEXTS.method).small().color(p().muted));
                    ui.radio_value(&mut self.mode, DeleteMode::Trash, TEXTS.m_trash);
                    ui.radio_value(&mut self.mode, DeleteMode::Permanent, TEXTS.m_permanent);
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);
                }

                // Appearance: manual Dark / Light theme and logo color.
                ui.label(egui::RichText::new("Theme").small().color(p().muted));
                ui.add_space(2.0);
                let theme_light = self.config.is_light();
                if theme_toggle(ui, theme_light) {
                    self.config.set_theme(!theme_light);
                    set_palette(self.config.is_light(), ui.ctx());
                    let _ = self.config.save();
                    ui.ctx().request_repaint();
                }
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Logo color").small().color(p().muted));
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for offset in LOGO_HUES {
                        if logo_swatch(ui, offset, (self.config.logo_hue - offset).abs() < 1.0)
                            .clicked()
                        {
                            self.config.logo_hue = offset;
                            self.logo
                                .set(logo_image(offset), egui::TextureOptions::LINEAR);
                            let _ = self.config.save();
                        }
                    }
                });
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);
                // Lifetime stats and the persistent exclude list editor
                // (available on desktop and inside the mobile drawer).
                ui.label(egui::RichText::new("Stats").small().color(p().muted));
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{} freed · {} files",
                        human_bytes(self.config.stats.bytes_cleaned),
                        self.config.stats.files_cleaned
                    ))
                    .small()
                    .color(p().text),
                );
                ui.add_space(6.0);
                let excl_label = if self.config.exclude.is_empty() {
                    String::from("Excludes & stats…")
                } else {
                    format!("Excludes ({}) & stats…", self.config.exclude.len())
                };
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new(excl_label).small().color(p().text))
                            .min_size(Vec2::new(ui.available_width(), 30.0)),
                    )
                    .clicked()
                {
                    self.prefs_open = true;
                    if close_on_pick {
                        self.drawer_open = false;
                    }
                }
            });

        // Footer pinned to the bottom of the sidebar.
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            ui.add_space(8.0);
            pill(
                ui,
                &format!("v{}", env!("CARGO_PKG_VERSION")),
                p().accent_bg,
                p().accent,
            );
            ui.label(
                egui::RichText::new(format!(
                    "of {} scanned",
                    human_bytes(self.all_scanned_size())
                ))
                .small()
                .color(p().muted),
            );
        });
    }

    /// Top strip of the content area: current section title + description
    /// on the left; selected-total card and the filled Scan button on the
    /// right.
    fn ui_top(&mut self, ui: &mut egui::Ui, compact: bool) {
        // Android: push the top bar a little further from the status bar.
        let top_gap = if cfg!(target_os = "android") {
            16.0
        } else {
            0.0
        };
        ui.add_space(4.0 + top_gap);
        let title = group_title(self.filter);

        if compact {
            // Mobile app bar: ☰ menu, logo, section title, Scan.
            ui.horizontal(|ui| {
                if hamburger_button(ui, 36.0).clicked() {
                    self.drawer_open = !self.drawer_open;
                }
                ui.add_space(2.0);
                let logo_id = self.logo.id();
                let _ = ui.add(egui::Image::new((logo_id, Vec2::splat(26.0))));
                ui.add_space(2.0);
                ui.label(bold_text(title, 20.0).color(p().text));

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let can_scan = !self.scanning() && !self.busy();
                    let scan_btn =
                        egui::Button::new(bold_text(TEXTS.scan, 14.0).color(p().on_accent))
                            .fill(p().accent)
                            .min_size(Vec2::new(74.0, 34.0))
                            .corner_radius(CornerRadius::same(9));
                    if ui.add_enabled(can_scan, scan_btn).clicked() {
                        self.start_scan();
                    }
                    if self.scanning() {
                        ui.spinner();
                    }
                });
            });
            ui.add_space(6.0);
            let width = ui.available_width();
            self.ui_total_card(ui, width);
            ui.add_space(4.0);
            return;
        }

        ui.horizontal(|ui| {
            // Desktop: toggle the sidebar visibility.
            if hamburger_button(ui, 30.0).clicked() {
                self.sidebar_open = !self.sidebar_open;
            }
            ui.vertical(|ui| {
                ui.heading(bold_text(title, 26.0).color(p().text));
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Self-update: an "Update to vX" button when a newer release
                // exists, a spinner while checking/installing, or a small
                // retry pill after a failure.
                match &self.update {
                    UpdateState::Available(info) => {
                        let info_clone = info.clone();
                        let btn = egui::Button::new(
                            egui::RichText::new(format!("Update to v{}", info.version))
                                .strong()
                                .color(p().on_accent),
                        )
                        .fill(p().ok)
                        .corner_radius(CornerRadius::same(9));
                        if ui
                            .add(btn)
                            .on_hover_text(
                                "Download the new release and install it automatically — no manual download needed",
                            )
                            .clicked()
                        {
                            self.start_update_install(info_clone);
                        }
                    }
                    UpdateState::Checking => {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new("Checking for updates…")
                                .small()
                                .color(p().muted),
                        );
                    }
                    UpdateState::Installing => {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new("Downloading update…")
                                .small()
                                .color(p().accent),
                        );
                    }
                    UpdateState::Failed(msg) => {
                        let msg = msg.clone();
                        if ui
                            .add(egui::Button::new(
                                egui::RichText::new("Retry update").small().color(p().danger),
                            ))
                            .on_hover_text(msg)
                            .clicked()
                        {
                            self.start_update_check();
                        }
                    }
                    UpdateState::Idle => {}
                }

                // Help / installation guide (leftmost in the right group).
                if ui
                    .add(egui::Button::new(
                        egui::RichText::new("Help").small().color(p().text),
                    ))
                    .clicked()
                {
                    self.help_open = !self.help_open;
                }

                // Primary Scan button (rightmost).
                let can_scan = !self.scanning() && !self.busy();
                let scan_btn =
                    egui::Button::new(egui::RichText::new(TEXTS.scan).strong().color(p().on_accent))
                        .fill(p().accent)
                        .min_size(Vec2::new(88.0, 32.0))
                        .corner_radius(CornerRadius::same(9));
                if ui.add_enabled(can_scan, scan_btn).clicked() {
                    self.start_scan();
                }

                if self.scanning() {
                    ui.spinner();
                    ui.label(egui::RichText::new(TEXTS.scanning).small().color(p().accent));
                }

                // Selected-total card.
                self.ui_total_card(ui, TOTAL_CARD_MAX_WIDTH);
            });
        });
        ui.add_space(4.0);
    }

    /// "SELECTED TOTAL" card: animated count-up of the selected size.
    /// `max_width` wraps the card content so it never fills the header.
    fn ui_total_card(&self, ui: &mut egui::Ui, max_width: f32) {
        egui::Frame::new()
            .fill(p().card)
            .stroke(Stroke::new(1.0, p().border))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                // Wrap the content width: without this cap the inner
                // vertical layout justifies its labels to the full
                // remaining width.
                ui.set_max_width(max_width);
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(TEXTS.total_label)
                            .small()
                            .color(p().muted),
                    );
                    ui.horizontal(|ui| {
                        // The total eases toward its new value when scans
                        // land or the selection changes.
                        let shown = ui.ctx().animate_value_with_time(
                            egui::Id::unique("selected_total"),
                            self.selected_size() as f32,
                            0.6,
                        );
                        ui.label(
                            egui::RichText::new(human_bytes(shown.round() as u64))
                                .strong()
                                .size(19.0)
                                .color(p().accent),
                        );
                        if self.selected_unscanned() {
                            ui.label(
                                egui::RichText::new(TEXTS.unscanned_hint)
                                    .small()
                                    .color(p().warn),
                            )
                            .on_hover_text(TEXTS.tip_unscanned);
                        }
                    });
                });
            });
    }

    /// "Connect to Shizuku" bar (Android): walk the user through starting
    /// Shizuku, authorizing RustyCache and applying the access grant.
    fn ui_shizuku_bar(&mut self, ui: &mut egui::Ui) {
        let (accent, title, desc, action): (Color32, &str, String, Option<(&str, u8)>) = match &self
            .shizuku
        {
            ShizukuState::NotRunning => (
                p().accent,
                "Connect to Shizuku",
                String::from(
                    "Start Shizuku (via ADB or root), then return — RustyCache connects automatically and unlocks other apps' caches without the All files access toggle.",
                ),
                Some(("Open Shizuku", 0)),
            ),
            ShizukuState::NeedPermission => (
                p().accent,
                "Connect to Shizuku",
                String::from(
                    "Shizuku is running. Tap Authorize and allow RustyCache in the dialog Shizuku shows.",
                ),
                Some(("Authorize", 1)),
            ),
            ShizukuState::Connecting => (
                p().accent,
                "Connecting to Shizuku…",
                String::from("Granting file access through Shizuku…"),
                None,
            ),
            ShizukuState::Connected => (
                p().ok,
                "Connected to Shizuku",
                String::from("Other apps' caches are unlocked."),
                None,
            ),
            ShizukuState::Failed(e) => (
                p().danger,
                "Shizuku connection failed",
                e.clone(),
                Some(("Retry", 2)),
            ),
        };
        let bg = if self.shizuku == ShizukuState::Connected {
            p().ok_bg
        } else {
            p().card
        };
        egui::Frame::new()
            .fill(bg)
            .stroke(Stroke::new(1.0, accent))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    if self.shizuku == ShizukuState::Connecting {
                        ui.spinner();
                    } else {
                        let (slot, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        ui.painter().circle_filled(slot.center(), 4.5, accent);
                    }
                    ui.label(bold_text(title, 15.0).color(accent));
                });
                ui.label(egui::RichText::new(desc).small().color(p().text));
                if matches!(
                    self.shizuku,
                    ShizukuState::NotRunning | ShizukuState::NeedPermission
                ) {
                    if let Some(diag) = shizuku::diagnose() {
                        ui.label(egui::RichText::new(diag).small().color(p().muted));
                    }
                }
                if let Some((label, which)) = action {
                    ui.add_space(6.0);
                    let btn = egui::Button::new(bold_text(label, 14.0).color(p().on_accent))
                        .fill(accent)
                        .corner_radius(CornerRadius::same(8));
                    if ui.add(btn).clicked() {
                        match which {
                            0 => {
                                if shizuku::open_app() {
                                    self.summary = String::from(
                                        "Start Shizuku, then return — RustyCache connects automatically.",
                                    );
                                } else {
                                    self.summary = shizuku::last_error().unwrap_or_else(|| {
                                        String::from(
                                            "Shizuku could not be opened. Install or enable Shizuku, then try again.",
                                        )
                                    });
                                }
                            }
                            1 => {
                                shizuku::request_permission();
                                self.summary =
                                    String::from("Allow RustyCache in the dialog Shizuku shows.");
                            }
                            _ => self.shizuku = ShizukuState::NotRunning,
                        }
                    }
                }
            });
    }

    /// Android 11+ hides other apps' caches until "All files access" is
    /// granted; this banner explains that and opens the settings screen.
    fn ui_access_banner(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(p().warn_bg)
            .stroke(Stroke::new(1.0, p().warn))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    egui::RichText::new("Other apps' caches are hidden by Android")
                        .strong()
                        .color(p().warn),
                );
                ui.label(
                    egui::RichText::new(
                        "Android blocks access to other apps' cache folders until you allow \"All files access\" for RustyCache. The list refreshes automatically once it is granted.",
                    )
                    .small()
                    .color(p().text),
                );
                ui.add_space(6.0);
                let btn = egui::Button::new(egui::RichText::new("Allow access").strong().color(p().on_accent))
                    .fill(p().warn)
                    .corner_radius(CornerRadius::same(8));
                if ui.add(btn).clicked() {
                    self.summary = if targets::open_shared_storage_settings() {
                        String::from(
                            "Grant \"All files access\" in Settings, then come back — the list refreshes automatically.",
                        )
                    } else {
                        String::from(
                            "Could not open Settings. Open Settings → Apps → RustyCache → Permissions manually.",
                        )
                    };
                }
            });
    }

    /// Middle section: toolbar + grouped target cards.
    fn ui_list(&mut self, ui: &mut egui::Ui, compact: bool) {
        // Android: the Shizuku bar is always visible so the connection can be
        // (re)established at any time — even after "All files access" was
        // granted through Settings and the app refreshed its targets.
        if shizuku::supported() {
            self.ui_shizuku_bar(ui);
            ui.add_space(6.0);
        }
        if self.shared_blocked {
            self.ui_access_banner(ui);
            ui.add_space(6.0);
        }
        if compact {
            // Sidebar is hidden on narrow screens: category chips and the
            // selection actions move to the top of the list instead.
            ui.horizontal_wrapped(|ui| {
                let total = self.states.len();
                if filter_chip(ui, TEXTS.all_caches, total, self.filter.is_none()) {
                    self.filter = None;
                }
                for kind in [
                    TargetKind::DefaultSelected,
                    TargetKind::DefaultUnselected,
                    TargetKind::SizeOnly,
                ] {
                    let count = self.states.iter().filter(|s| s.target.kind == kind).count();
                    if count == 0 {
                        continue;
                    }
                    if filter_chip(
                        ui,
                        group_title(Some(kind)),
                        count,
                        self.filter == Some(kind),
                    ) {
                        self.filter = Some(kind);
                    }
                }
            });
            ui.horizontal(|ui| {
                let small = |t: &str| egui::RichText::new(t).small().color(p().text);
                if ui.add(egui::Button::new(small(TEXTS.select_all))).clicked() {
                    for s in &mut self.states {
                        if s.target.deletable() {
                            s.selected = true;
                        }
                    }
                }
                if ui.add(egui::Button::new(small(TEXTS.clear_sel))).clicked() {
                    for s in &mut self.states {
                        s.selected = false;
                    }
                }
            });
            ui.add_space(4.0);
        }

        // Compact toolbar: selection counter + sort toggle (Select All /
        // Clear live in the sidebar).
        ui.horizontal(|ui| {
            let deletable = self.states.iter().filter(|s| s.target.deletable()).count();
            let chosen = self
                .states
                .iter()
                .filter(|s| s.target.deletable() && s.selected)
                .count();
            ui.label(
                egui::RichText::new(format!("{chosen} / {deletable} selected"))
                    .small()
                    .color(p().muted),
            );

            // Sort toggle (right side of the toolbar).
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if self.sort_by_size {
                    "Sort: size ↓"
                } else {
                    "Sort: name"
                };
                if ui
                    .add(egui::Button::new(
                        egui::RichText::new(label).small().color(p().text),
                    ))
                    .clicked()
                {
                    self.sort_by_size = !self.sort_by_size;
                }
            });
        });
        ui.add_space(4.0);

        // Age filter: only files older than the chosen age are counted and
        // cleaned (saved as the default in config.toml).
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Age:").small().color(p().muted));
            for days in [0u32, 7, 30, 90] {
                let label = if days == 0 {
                    String::from("All")
                } else {
                    format!(">{days}d")
                };
                let selected = self.config.min_age_days == days;
                if choice_chip(ui, &label, selected) && !selected {
                    self.config.min_age_days = days;
                    let _ = self.config.save();
                    self.start_scan();
                }
            }
            if self.config.min_age_days > 0 {
                ui.label(
                    egui::RichText::new(format!(
                        "only files older than {} days",
                        self.config.min_age_days
                    ))
                    .small()
                    .color(p().muted),
                );
            }
        });
        ui.add_space(6.0);

        // Largest scanned target, for the proportional size bars.
        let max_size = self
            .states
            .iter()
            .filter_map(|s| match &s.status {
                ScanStatus::Done {
                    size,
                    missing: false,
                    ..
                } => Some(*size),
                _ => None,
            })
            .max()
            .unwrap_or(0);

        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                let groups = [
                    TargetKind::DefaultSelected,
                    TargetKind::DefaultUnselected,
                    TargetKind::SizeOnly,
                ];
                for kind in groups {
                    let title = group_title(Some(kind));
                    // Sidebar filter: show only the selected category.
                    if let Some(active) = self.filter {
                        if active != kind {
                            continue;
                        }
                    }
                    let mut indices: Vec<usize> = self
                        .states
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| s.target.kind == kind)
                        .map(|(i, _)| i)
                        .collect();
                    if indices.is_empty() {
                        continue;
                    }

                    // Sort within the group: scanned size (descending) or name.
                    // Unscanned/missing targets always sink to the bottom.
                    if self.sort_by_size {
                        indices.sort_by(|&a, &b| {
                            let size_of = |i: usize| match &self.states[i].status {
                                ScanStatus::Done {
                                    size,
                                    missing: false,
                                    ..
                                } => *size,
                                _ => 0,
                            };
                            size_of(b).cmp(&size_of(a)).then_with(|| {
                                self.states[a].target.path.cmp(&self.states[b].target.path)
                            })
                        });
                    } else {
                        indices.sort_by(|&a, &b| {
                            name_of(&self.states[a].target.path)
                                .cmp(&name_of(&self.states[b].target.path))
                        });
                    }

                    // Group header.
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(title).strong().color(p().muted));
                        pill(
                            ui,
                            &format!(
                                "{} {}",
                                indices.len(),
                                if indices.len() == 1 {
                                    "target"
                                } else {
                                    "targets"
                                }
                            ),
                            p().border,
                            p().muted,
                        );
                    });
                    ui.add_space(4.0);

                    for i in indices {
                        self.ui_target_card(ui, i, max_size, compact);
                        ui.add_space(4.0);
                    }
                }
                ui.add_space(6.0);
            });
    }

    /// One target card: fixed minimum height so every card (thumbnails
    /// included) renders the same size, with animated hover/selection
    /// highlighting and an animated size bar.
    fn ui_target_card(&mut self, ui: &mut egui::Ui, idx: usize, max_size: u64, compact: bool) {
        // Stable per-card ids for the animations.
        let card_id = egui::Id::unique(("target_card", idx));

        // Selection state before drawing (for the animated border).
        let is_selected = self.states[idx].selected && self.states[idx].target.deletable();

        let mut prep = egui::Frame::new()
            .fill(p().card)
            .stroke(Stroke::new(1.0, p().border))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(12, 10))
            .begin(ui);

        {
            let card = &mut prep.content_ui;
            card.set_min_width(card.available_width());
            // Compact, equal height for all cards: clamp both min and max
            // so `Frame::begin`'s viewport-sized `max_rect` (from the
            // ScrollArea) can never stretch a row vertically.
            card.set_height_range(CARD_MIN_HEIGHT..=CARD_MAX_HEIGHT);

            let TargetState {
                target,
                selected,
                status,
            } = self.states.get_mut(idx).expect("target state");
            let status = status.clone();

            if compact {
                // Narrow card: checkbox, truncated name/path and a compact
                // right-hand readout (size or status pill).
                card.horizontal(|ui| {
                    // Checkbox (hidden for read-only targets).
                    if target.deletable() {
                        ui.add(egui::Checkbox::new(&mut *selected, ""));
                    } else {
                        ui.label(egui::RichText::new("🔒").small());
                    }
                    ui.add_space(4.0);

                    // Reserve the right-hand width first so the two text
                    // lines can truncate instead of pushing it off-screen.
                    let right_w = 96.0;
                    let text_w = (ui.available_width() - right_w).max(48.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(text_w, 40.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_max_width(text_w);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(name_of(&target.path))
                                        .strong()
                                        .color(p().text),
                                )
                                .truncate(),
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(target.label()).small().color(p().muted),
                                )
                                .truncate(),
                            );
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| match &status {
                        ScanStatus::Pending => {
                            pill(ui, TEXTS.st_pending, p().border, p().muted);
                        }
                        ScanStatus::Scanning { .. } => {
                            ui.spinner();
                        }
                        ScanStatus::Done {
                            size,
                            files,
                            errors,
                            missing,
                        } => {
                            if *missing {
                                pill(ui, TEXTS.st_missing, p().border, p().muted);
                            } else {
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(human_bytes(*size))
                                            .strong()
                                            .size(16.0)
                                            .color(p().accent),
                                    );
                                    if *errors > 0 {
                                        ui.label(
                                            egui::RichText::new(format!("{errors} denied"))
                                                .small()
                                                .color(p().warn),
                                        );
                                    } else {
                                        ui.label(
                                            egui::RichText::new(format!("{files} files"))
                                                .small()
                                                .color(p().muted),
                                        );
                                    }
                                });
                            }
                        }
                    });
                });
            } else {
                card.horizontal(|ui| {
                    // Checkbox (hidden for read-only targets).
                    if target.deletable() {
                        ui.add(egui::Checkbox::new(&mut *selected, ""));
                    } else {
                        ui.label(egui::RichText::new("🔒").small())
                            .on_hover_text(TEXTS.tip_lock);
                    }
                    ui.add_space(8.0);

                    // Name + full path.
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(name_of(&target.path))
                                .strong()
                                .color(p().text),
                        );
                        ui.label(egui::RichText::new(target.label()).small().color(p().muted));
                    });

                    // Right side: pills, file count, size.
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| match &status {
                        ScanStatus::Pending => {
                            pill(ui, TEXTS.st_pending, p().border, p().muted);
                        }
                        ScanStatus::Scanning { .. } => {
                            pill(ui, TEXTS.st_scanning, p().accent_bg, p().accent);
                            ui.spinner();
                        }
                        ScanStatus::Done {
                            size,
                            files,
                            errors,
                            missing,
                        } => {
                            if *missing {
                                pill(ui, TEXTS.st_missing, p().border, p().muted)
                                    .on_hover_text(TEXTS.tip_missing);
                            } else {
                                if *errors > 0 {
                                    pill(
                                        ui,
                                        &format!("{errors} access denied"),
                                        p().warn_bg,
                                        p().warn,
                                    )
                                    .on_hover_text(TEXTS.tip_denied);
                                } else if target.deletable() {
                                    pill(ui, TEXTS.st_ready, p().ok_bg, p().ok);
                                } else {
                                    pill(ui, TEXTS.st_readonly, p().border, p().muted);
                                }
                                ui.label(
                                    egui::RichText::new(format!("{files} files"))
                                        .small()
                                        .color(p().muted),
                                );
                                ui.label(
                                    egui::RichText::new(human_bytes(*size))
                                        .strong()
                                        .size(16.0)
                                        .color(p().accent),
                                );
                            }
                        }
                    });
                });
            }

            // Proportional size bar (relative to the largest target);
            // its fill grows in with an animation when the scan lands.
            if let ScanStatus::Done {
                size,
                missing: false,
                ..
            } = &status
            {
                if max_size > 0 && *size > 0 {
                    card.add_space(4.0);
                    size_bar(card, card_id.with("bar"), *size as f32 / max_size as f32);
                }
            }
        }

        let response = prep.allocate_space(ui);

        // Soft drop shadow under each card (stronger in the light theme).
        prep.frame.shadow = egui::epaint::Shadow {
            offset: [0, 3],
            blur: 12,
            spread: 0,
            color: Color32::from_black_alpha(if p().light { 24 } else { 60 }),
        };

        // Animated hover + selection highlight (drawn behind the content):
        // fill brightens, border eases toward the accent color.
        let hover_t =
            ui.ctx()
                .animate_bool_with_time(card_id.with("hover"), response.hovered(), 0.15);
        let sel_t = ui
            .ctx()
            .animate_bool_with_time(card_id.with("sel"), is_selected, 0.20);
        let lift = hover_t.max(sel_t * 0.55);
        prep.frame.fill = p().card.lerp_to_gamma(p().card_hover, lift);
        prep.frame.stroke = Stroke::new(
            1.0,
            p().border
                .lerp_to_gamma(p().accent, sel_t.max(hover_t * 0.6)),
        );
        prep.paint(ui);
    }

    /// Bottom strip, two rows: controls + status bar.
    fn ui_bottom(&mut self, ui: &mut egui::Ui, compact: bool) {
        ui.add_space(4.0);

        let (fill, label) = if self.dry_run {
            (p().warn, TEXTS.clean_preview)
        } else if self.mode == DeleteMode::Permanent {
            (p().danger, TEXTS.clean_permanent)
        } else {
            (p().accent, TEXTS.clean)
        };
        let has_selection = !self.selected_indices().is_empty();
        let can_clean = has_selection && !self.busy() && !self.scanning();

        if compact {
            // Narrow layout: dry-run switch on its own row, then a
            // full-width primary button.
            ui.horizontal(|ui| {
                switch(ui, &mut self.dry_run).on_hover_text(TEXTS.dry_run_tip);
                ui.label(
                    egui::RichText::new(TEXTS.dry_run)
                        .strong()
                        .color(if self.dry_run { p().warn } else { p().text }),
                )
                .on_hover_text(TEXTS.dry_run_tip);
                if self.dry_run {
                    pill(ui, TEXTS.preview, p().warn_bg, p().warn);
                } else if self.mode == DeleteMode::Permanent {
                    pill(ui, TEXTS.live, p().danger_bg, p().danger);
                } else {
                    pill(ui, TEXTS.live, p().accent_bg, p().accent);
                }
            });
            ui.add_space(6.0);
            let btn = egui::Button::new(egui::RichText::new(label).strong().color(p().on_accent))
                .fill(fill)
                .corner_radius(CornerRadius::same(8))
                .min_size(Vec2::new(ui.available_width(), 40.0));
            if ui
                .add_enabled(can_clean, btn)
                .on_disabled_hover_text(TEXTS.clean_disabled_tip)
                .clicked()
            {
                self.confirm_open = true;
            }
            ui.add_space(6.0);
        } else {
            // Row 1: dry-run switch, method, buttons.
            ui.horizontal(|ui| {
            // Dry-run mode as an animated toggle switch.
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    switch(ui, &mut self.dry_run).on_hover_text(TEXTS.dry_run_tip);
                    ui.label(
                        egui::RichText::new(TEXTS.dry_run)
                            .strong()
                            .color(if self.dry_run { p().warn } else { p().text }),
                    )
                    .on_hover_text(TEXTS.dry_run_tip);
                    if self.dry_run {
                        pill(ui, TEXTS.preview, p().warn_bg, p().warn);
                    } else {
                        let (bg, fg) = if self.mode == DeleteMode::Permanent {
                            (p().danger_bg, p().danger)
                        } else {
                            (p().accent_bg, p().accent)
                        };
                        pill(ui, TEXTS.live, bg, fg);
                    }
                });
            });
            ui.separator();

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Primary clean button (rightmost); color reflects the mode.
                let btn = egui::Button::new(egui::RichText::new(label).strong().color(p().on_accent))
                    .fill(fill)
                    .corner_radius(CornerRadius::same(8));
                if ui
                    .add_enabled(can_clean, btn)
                    .on_disabled_hover_text(TEXTS.clean_disabled_tip)
                    .clicked()
                {
                    self.confirm_open = true;
                }

                // Secondary pacman button (pacman only exists on Linux).
                if cfg!(not(target_os = "android"))
                    && ui
                        .add_enabled(!self.busy(), egui::Button::new(TEXTS.pacman))
                        .on_hover_text(
                            "Runs: pkexec paccache -rk2 (keeps the last 2 versions of each package)",
                        )
                        .clicked()
                {
                    self.start_pacman();
                }

                // FreeBSD pkg cache cleaning (with its own confirmation dialog).
                #[cfg(target_os = "freebsd")]
                if !self.busy()
                    && ui
                        .add_enabled(!self.busy(), egui::Button::new("Clean pkg Cache"))
                        .on_hover_text("Runs: pkexec pkg clean -y (deletes all cached packages)")
                        .clicked()
                {
                    self.pkg_confirm_open = true;
                }
            });
        });
        }
        ui.add_space(6.0);

        // Row 2: rounded status strip with a state dot.
        egui::Frame::new()
            .fill(p().card)
            .stroke(Stroke::new(1.0, p().border))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    // State dot: amber while a job runs, blue while scanning,
                    // green at rest — pulsing while work is in flight.
                    let working = self.busy() || self.scanning();
                    let base = if self.busy() {
                        p().warn
                    } else if self.scanning() {
                        p().accent
                    } else {
                        p().ok
                    };
                    let pulse = if working {
                        let now = ui.ctx().input(|i| i.time) as f32;
                        (now * 3.0).sin() * 0.5 + 0.5 // 0..1, ~0.5 Hz
                    } else {
                        1.0
                    };
                    let (slot, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    let radius = if working { 3.0 + 2.5 * pulse } else { 4.0 };
                    let dot =
                        egui::Rect::from_center_size(slot.center(), Vec2::splat(radius * 2.0));
                    // Soft glow behind the dot while working.
                    if working {
                        let glow = egui::Rect::from_center_size(
                            slot.center(),
                            Vec2::splat((radius + 4.0) * 2.0),
                        );
                        ui.painter().rect_filled(
                            glow,
                            CornerRadius::same((radius + 4.0) as u8),
                            base.gamma_multiply(0.25 * (1.0 - pulse * 0.5)),
                        );
                    }
                    ui.painter().rect_filled(
                        dot,
                        CornerRadius::same(radius as u8),
                        base.gamma_multiply(if working { 0.65 + 0.35 * pulse } else { 1.0 }),
                    );
                    if compact {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&self.summary).small().color(p().text),
                            )
                            .wrap(),
                        );
                    } else {
                        ui.label(egui::RichText::new(&self.summary).small().color(p().text));
                    }
                });
            });
        ui.add_space(2.0);
    }

    /// "Excludes & Stats" window: lifetime statistics and the persistent
    /// exclude list (paths that are never listed, scanned or cleaned).
    fn ui_prefs(&mut self, ctx: &egui::Context) {
        if !self.prefs_open {
            return;
        }
        let mut open = self.prefs_open;
        egui::Window::new("Excludes & Stats")
            .id(egui::Id::unique("prefs_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([400.0, 400.0])
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(bold_text("Lifetime stats", 15.0).color(p().accent));
                ui.add_space(2.0);
                egui::Grid::new("stats_grid")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new("Storage freed").color(p().muted));
                        ui.label(
                            bold_text(human_bytes(self.config.stats.bytes_cleaned), 15.0)
                                .color(p().text),
                        );
                        ui.end_row();
                        ui.label(egui::RichText::new("Files cleaned").color(p().muted));
                        ui.label(
                            bold_text(self.config.stats.files_cleaned.to_string(), 15.0)
                                .color(p().text),
                        );
                        ui.end_row();
                        ui.label(egui::RichText::new("Clean runs").color(p().muted));
                        ui.label(
                            bold_text(self.config.stats.clean_runs.to_string(), 15.0)
                                .color(p().text),
                        );
                        ui.end_row();
                    });

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(bold_text("Excluded paths", 15.0).color(p().accent));
                ui.label(
                    egui::RichText::new(
                        "Excluded paths are never listed, scanned or cleaned. Use ~ for your home directory.",
                    )
                    .small()
                    .color(p().muted),
                );
                ui.add_space(4.0);

                let mut remove: Option<usize> = None;
                egui::ScrollArea::vertical()
                    .max_height(140.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if self.config.exclude.is_empty() {
                            ui.label(
                                egui::RichText::new("No excluded paths.").small().color(p().muted),
                            );
                        }
                        for (i, path) in self.config.exclude.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(path).monospace().small().color(p().text),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(egui::Button::new(
                                            egui::RichText::new("Remove").small().color(p().danger),
                                        ))
                                        .clicked()
                                    {
                                        remove = Some(i);
                                    }
                                });
                            });
                        }
                    });
                if let Some(i) = remove {
                    self.config.remove_exclude(i);
                    let _ = self.config.save();
                    self.refresh_targets();
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.exclude_input)
                            .hint_text("~/some/cache or /path/to/cache")
                            .desired_width((ui.available_width() - 100.0).max(120.0)),
                    );
                    let enter =
                        resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.add(egui::Button::new("Add exclude")).clicked() || enter {
                        if self.config.add_exclude(&self.exclude_input) {
                            self.exclude_input.clear();
                            let _ = self.config.save();
                            self.refresh_targets();
                        }
                    }
                });
            });
        self.prefs_open = open;
    }

    /// FreeBSD `pkg clean` confirmation dialog.
    #[cfg(target_os = "freebsd")]
    fn ui_pkg_confirm(&mut self, ctx: &egui::Context) {
        if !self.pkg_confirm_open {
            return;
        }
        let mut open = self.pkg_confirm_open;
        let mut run = false;
        let mut close = false;
        egui::Window::new("Confirm pkg Clean")
            .id(egui::Id::unique("pkg_confirm_dialog"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(
                        "Run pkexec pkg clean -y to delete all cached FreeBSD packages in /var/cache/pkg?",
                    )
                    .color(p().text),
                );
                ui.label(
                    egui::RichText::new(
                        "Packages will be re-downloaded when next needed. This cannot be undone.",
                    )
                    .small()
                    .color(p().danger),
                );
                ui.add_space(8.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                bold_text("Yes, Clean pkg Cache", 14.0).color(p().on_accent),
                            )
                            .fill(p().danger)
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        run = true;
                        close = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
            });
        self.pkg_confirm_open = open && !close;
        if run {
            self.start_pkg();
        }
    }

    /// Deletion confirmation dialog (modal).
    fn ui_confirm(&mut self, ctx: &egui::Context) {
        if !self.confirm_open {
            return;
        }

        let selected = self.selected_indices();
        let count = selected.len();
        let total = self.selected_size();
        let mode_str = match self.mode {
            DeleteMode::Trash => TEXTS.m_trash,
            DeleteMode::Permanent => TEXTS.m_permanent,
        };

        let mut open = self.confirm_open;
        let mut close = false;
        egui::Window::new(TEXTS.confirm_title)
            .id(egui::Id::unique("confirm_dialog"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                // Tidy summary.
                egui::Grid::new("confirm_summary")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(TEXTS.row_targets).color(p().muted));
                        ui.label(
                            egui::RichText::new(count.to_string())
                                .strong()
                                .color(p().text),
                        );
                        ui.end_row();
                        ui.label(egui::RichText::new(TEXTS.row_total).color(p().muted));
                        ui.label(
                            egui::RichText::new(human_bytes(total))
                                .strong()
                                .size(16.0)
                                .color(p().accent),
                        );
                        ui.end_row();
                        ui.label(egui::RichText::new(TEXTS.row_method).color(p().muted));
                        ui.label(egui::RichText::new(mode_str).strong().color(p().text));
                        ui.end_row();
                    });

                ui.add_space(8.0);

                // Colored warning box.
                let (bg, fg, msg) = if self.dry_run {
                    (p().warn_bg, p().warn, TEXTS.warn_dry)
                } else if self.mode == DeleteMode::Permanent {
                    (p().danger_bg, p().danger, TEXTS.warn_perm)
                } else {
                    (p().accent_bg, p().accent, TEXTS.warn_trash)
                };
                egui::Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.0, fg))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(egui::RichText::new(msg).color(fg));
                    });

                ui.add_space(10.0);

                // Right-aligned, balanced buttons.
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let yes_fill = if self.dry_run {
                        p().warn
                    } else if self.mode == DeleteMode::Permanent {
                        p().danger
                    } else {
                        p().accent
                    };
                    let yes = egui::Button::new(
                        egui::RichText::new(TEXTS.yes).strong().color(p().on_accent),
                    )
                    .fill(yes_fill)
                    .corner_radius(CornerRadius::same(8));
                    if ui.add(yes).clicked() {
                        close = true;
                        self.start_clean();
                    }
                    if ui.button(TEXTS.cancel).clicked() {
                        close = true;
                    }
                });
            });
        self.confirm_open = open && !close;
    }

    /// Installation-guide window (opened from the Help button).
    fn ui_help(&mut self, ctx: &egui::Context) {
        if !self.help_open {
            return;
        }

        let mut open = self.help_open;
        egui::Window::new("Installation Guide")
            .id(egui::Id::unique("install_guide"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(420.0)
                    .show(ui, |ui| {
                        guide_section(
                            ui,
                            "Linux — .deb (Debian, Ubuntu, …)",
                            &["sudo apt install ./rustycache_*_amd64.deb", "rustycache"],
                        );
                        guide_section(
                            ui,
                            "Linux — AppImage (any distro)",
                            &[
                                "chmod +x rustycache-*-x86_64.AppImage",
                                "./rustycache-*-x86_64.AppImage",
                            ],
                        );
                        guide_section(
                            ui,
                            "Windows",
                            &[
                                "Unzip rustycache-windows-x86_64.zip",
                                "Double-click rustycache.exe (SmartScreen: More info → Run anyway)",
                            ],
                        );
                        guide_section(
                            ui,
                            "FreeBSD",
                            &[
                                "tar xzf rustycache-freebsd-amd64.tar.gz",
                                "sudo cp rustycache /usr/local/bin/",
                                "rustycache",
                            ],
                        );
                        guide_section(
                            ui,
                            "macOS (beta) — build from source",
                            &[
                                "git clone https://github.com/theggsrepo/rustycache.git",
                                "cd rustycache && ./packaging/macos/build-macos.sh",
                                "open dist/RustyCache.app",
                            ],
                        );
                        guide_section(
                            ui,
                            "Android",
                            &[
                                "Install rustycache-*-android-arm64.apk (allow unknown sources)",
                                "Optional: grant \"All files access\" in Settings to also clean other apps' caches",
                            ],
                        );
                        guide_section(
                            ui,
                            "Any OS — build from source",
                            &[
                                "git clone https://github.com/theggsrepo/rustycache.git",
                                "cd rustycache && cargo build --release",
                            ],
                        );
                    });
            });
        self.help_open = open;
    }
}

/// One section of the installation guide: heading + command lines.
fn guide_section(ui: &mut egui::Ui, title: &str, lines: &[&str]) {
    ui.label(egui::RichText::new(title).strong().color(p().accent));
    ui.add_space(2.0);
    for line in lines {
        egui::Frame::new()
            .fill(p().crust)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(if line.starts_with(' ') {
                        line.trim_start()
                    } else {
                        line
                    })
                    .monospace()
                    .small()
                    .color(p().text),
                );
            });
    }
    ui.add_space(8.0);
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

// ----------------------------------------------------------------------
// Theme
// ----------------------------------------------------------------------

/// Applies the modern dark theme (Catppuccin-inspired palette), a refined
/// type scale and comfortable spacing.
fn apply_theme(ctx: &egui::Context) {
    let pal = p();
    let theme = if pal.light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    };
    let mut v = if pal.light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    v.panel_fill = p().panel;
    v.window_fill = p().card;
    v.window_stroke = Stroke::new(1.0, p().border);
    v.window_corner_radius = CornerRadius::same(10);
    v.faint_bg_color = p().card;
    v.extreme_bg_color = p().crust;
    v.hyperlink_color = p().accent;
    v.warn_fg_color = p().warn;
    v.error_fg_color = p().danger;
    v.selection.bg_fill = p().accent_bg;
    v.selection.stroke = Stroke::new(1.0, p().accent);

    v.widgets.noninteractive.weak_bg_fill = p().panel;
    v.widgets.noninteractive.bg_fill = p().panel;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p().border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p().text);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    v.widgets.inactive.weak_bg_fill = p().card;
    v.widgets.inactive.bg_fill = p().card;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p().border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p().text);
    v.widgets.inactive.corner_radius = CornerRadius::same(8);

    v.widgets.hovered.weak_bg_fill = p().border;
    v.widgets.hovered.bg_fill = p().border;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p().accent);
    v.widgets.hovered.fg_stroke = Stroke::new(1.2, p().text);
    v.widgets.hovered.corner_radius = CornerRadius::same(8);

    v.widgets.active.weak_bg_fill = p().border;
    v.widgets.active.bg_fill = p().border;
    v.widgets.active.bg_stroke = Stroke::new(1.2, p().accent);
    v.widgets.active.fg_stroke = Stroke::new(1.3, p().text);
    v.widgets.active.corner_radius = CornerRadius::same(8);

    v.widgets.open = v.widgets.hovered;

    // Type scale on the bundled Inter font (headings use Inter Bold).
    let text_styles = [
        (
            egui::TextStyle::Heading,
            egui::FontId::new(26.0, bold_family()),
        ),
        (
            egui::TextStyle::Body,
            egui::FontId::new(15.5, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Button,
            egui::FontId::new(15.0, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Small,
            egui::FontId::new(12.5, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Monospace,
            egui::FontId::new(13.5, egui::FontFamily::Monospace),
        ),
    ];

    ctx.style_mut_of(theme, |style| {
        style.visuals = v;
        style.text_styles = text_styles.into_iter().collect();
        style.spacing.item_spacing = Vec2::new(10.0, 8.0);
        style.spacing.button_padding = Vec2::new(12.0, 6.0);
        style.spacing.window_margin = egui::Margin::same(14);
        style.spacing.interact_size = Vec2::new(40.0, 24.0);
        // Slim floating scrollbar for the target list.
        style.spacing.scroll.floating = true;
        style.spacing.scroll.floating_width = 6.0;
    });
    ctx.set_theme(theme);
}

// ----------------------------------------------------------------------
// Widgets / drawing helpers
// ----------------------------------------------------------------------

/// Small colored pill (badge) with a short text. Drawn manually at an
/// exact size so surrounding layouts can never stretch it vertically.
fn pill(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), egui::FontId::proportional(12.5), fg);
    let pad = Vec2::new(8.0, 3.0);
    let size = galley.size() + pad * 2.0;
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(7), bg);
    ui.painter().galley(rect.min + pad, galley, fg);
    response
}

/// Hamburger menu button (☰) drawn manually so it looks identical on every
/// platform regardless of font/emoji coverage.
fn hamburger_button(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let bg = if response.is_pointer_button_down_on() {
        p().border
    } else if response.hovered() {
        p().card_hover
    } else {
        p().card
    };
    ui.painter().rect_filled(rect, CornerRadius::same(9), bg);
    let c = rect.center();
    let half_w = size * 0.21;
    let stroke = Stroke::new(2.0, p().text);
    for i in -1..=1 {
        let y = c.y + i as f32 * size * 0.17;
        ui.painter().line_segment(
            [egui::pos2(c.x - half_w, y), egui::pos2(c.x + half_w, y)],
            stroke,
        );
    }
    response
}

/// Installs the bundled Inter font: Regular as the proportional family
/// (egui's default fonts stay as fallback for glyphs like emoji) and Bold as
/// the custom `bold` family used by headings and the wordmark.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "inter".to_owned(),
        Arc::new(egui::FontData::from_static(FONT_REGULAR)),
    );
    fonts.font_data.insert(
        "inter_semibold".to_owned(),
        Arc::new(egui::FontData::from_static(FONT_SEMIBOLD)),
    );
    fonts.font_data.insert(
        "inter_bold".to_owned(),
        Arc::new(egui::FontData::from_static(FONT_BOLD)),
    );
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "inter".to_owned());
    fonts.families.insert(
        bold_family(),
        vec!["inter_bold".to_owned(), "inter".to_owned()],
    );
    ctx.set_fonts(fonts);
}

/// Logo color presets: hue rotation offsets (degrees) applied to the bundled
/// logo. 0 = the original colors.
const LOGO_HUES: [f32; 6] = [0.0, 40.0, 80.0, 130.0, 180.0, 300.0];

/// RGB (0..=1) -> HSV (h in degrees 0..360, s/v 0..=1).
fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= f32::EPSILON {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    let s = if max <= f32::EPSILON { 0.0 } else { d / max };
    (h, s, max)
}

/// HSV (h in degrees, s/v 0..=1) -> RGB (0..=1).
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let h = h.rem_euclid(360.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (r + m, g + m, b + m)
}

/// The bundled logo rotated by `hue_offset` degrees (0 = original colors).
fn logo_image(hue_offset: f32) -> egui::ColorImage {
    let size = LOGO_SIZE as usize;
    let mut pixels = LOGO_RGBA.to_vec();
    if hue_offset.rem_euclid(360.0) > 0.5 {
        for px in pixels.chunks_exact_mut(4) {
            if px[3] == 0 {
                continue;
            }
            let (h, s, v) = rgb_to_hsv(
                px[0] as f32 / 255.0,
                px[1] as f32 / 255.0,
                px[2] as f32 / 255.0,
            );
            let (r, g, b) = hsv_to_rgb(h + hue_offset, s, v);
            px[0] = (r * 255.0).round() as u8;
            px[1] = (g * 255.0).round() as u8;
            px[2] = (b * 255.0).round() as u8;
        }
    }
    egui::ColorImage::from_rgba_unmultiplied([size, size], &pixels)
}

/// Dominant hue of the bundled logo (cached), used to draw the swatches in
/// the colors the logo will actually take.
fn logo_base_hue() -> f32 {
    static HUE: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *HUE.get_or_init(|| {
        let (mut sin_sum, mut cos_sum, mut weight) = (0.0f32, 0.0f32, 0.0f32);
        for px in LOGO_RGBA.chunks_exact(4) {
            if px[3] < 128 {
                continue;
            }
            let (h, s, _) = rgb_to_hsv(
                px[0] as f32 / 255.0,
                px[1] as f32 / 255.0,
                px[2] as f32 / 255.0,
            );
            if s < 0.2 {
                continue;
            }
            let rad = h.to_radians();
            sin_sum += rad.sin() * s;
            cos_sum += rad.cos() * s;
            weight += s;
        }
        if weight <= 0.0 {
            0.0
        } else {
            sin_sum.atan2(cos_sum).to_degrees().rem_euclid(360.0)
        }
    })
}

/// Manual Dark / Light theme switch: two-segment control. Returns true when
/// the user picks the other theme.
fn theme_toggle(ui: &mut egui::Ui, light: bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (is_light, label) in [(false, "Dark"), (true, "Light")] {
            let selected = light == is_light;
            let btn = egui::Button::new(egui::RichText::new(label).small().color(if selected {
                p().accent
            } else {
                p().text
            }))
            .fill(if selected { p().accent_bg } else { p().card })
            .stroke(Stroke::new(
                1.0,
                if selected { p().accent } else { p().border },
            ))
            .corner_radius(CornerRadius::same(9))
            .min_size(Vec2::new(64.0, 28.0));
            if ui.add(btn).clicked() && !selected {
                changed = true;
            }
        }
    });
    changed
}

/// Swatch for one logo color preset: a filled circle in the tinted color.
fn logo_swatch(ui: &mut egui::Ui, hue_offset: f32, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    let (r, g, b) = hsv_to_rgb(logo_base_hue() + hue_offset, 0.72, 0.95);
    let color = Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8);
    let c = rect.center();
    if selected {
        ui.painter()
            .circle_stroke(c, 10.5, Stroke::new(2.0, p().text));
    }
    ui.painter().circle_filled(c, 8.0, color);
    if response.hovered() {
        ui.painter()
            .circle_stroke(c, 10.5, Stroke::new(1.5, p().muted));
    }
    response.on_hover_text(if hue_offset == 0.0 {
        "Original logo colors"
    } else {
        "Logo color"
    })
}

/// Small selectable chip (no count) for filter rows such as the age filter.
fn choice_chip(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
    let btn = egui::Button::new(egui::RichText::new(label).small().color(if selected {
        p().accent
    } else {
        p().text
    }))
    .fill(if selected { p().accent_bg } else { p().card })
    .stroke(Stroke::new(
        1.0,
        if selected { p().accent } else { p().border },
    ))
    .corner_radius(CornerRadius::same(9));
    ui.add(btn).clicked()
}

/// Animated on/off toggle switch (track + sliding knob). Click toggles.
fn switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let desired = Vec2::new(36.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(desired, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("switch"), *on, 0.15);
    let track = p().border.lerp_to_gamma(p().warn, t);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(10), track);
    let knob_x = rect.min.x + 10.0 + t * (rect.width() - 20.0);
    ui.painter().circle_filled(
        egui::pos2(knob_x, rect.center().y),
        7.0,
        if *on { p().on_accent } else { p().text },
    );
    response
}

/// Display title of a target group / sidebar filter. On Android the
/// "other folders" group is other apps' caches on shared storage.
fn group_title(kind: Option<TargetKind>) -> &'static str {
    match kind {
        None => TEXTS.all_caches,
        Some(TargetKind::DefaultSelected) => TEXTS.g_default,
        Some(TargetKind::DefaultUnselected) => {
            if cfg!(target_os = "android") {
                "Other App Caches"
            } else {
                TEXTS.g_cache
            }
        }
        Some(TargetKind::SizeOnly) => TEXTS.g_system,
    }
}

/// Compact, tappable filter chip for narrow layouts: label + count.
fn filter_chip(ui: &mut egui::Ui, label: &str, count: usize, selected: bool) -> bool {
    let btn = egui::Button::new(
        egui::RichText::new(format!("{label} · {count}"))
            .small()
            .color(if selected { p().accent } else { p().text }),
    )
    .fill(if selected { p().accent_bg } else { p().card })
    .stroke(Stroke::new(
        1.0,
        if selected { p().accent } else { p().border },
    ))
    .corner_radius(CornerRadius::same(9));
    ui.add(btn).clicked()
}

/// One sidebar navigation item: label + count badge, highlighted when
/// selected and on hover. Returns `true` when clicked.
fn sidebar_item(ui: &mut egui::Ui, label: &str, count: usize, selected: bool) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
    let bg = if selected {
        p().accent_bg
    } else if resp.hovered() {
        p().card
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
    let color = if selected { p().accent } else { p().text };
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), egui::FontId::proportional(15.0), color);
    let y = rect.center().y - galley.size().y / 2.0;
    ui.painter()
        .galley(egui::pos2(rect.min.x + 10.0, y), galley, color);
    let count_g = ui.painter().layout_no_wrap(
        count.to_string(),
        egui::FontId::proportional(12.0),
        p().muted,
    );
    let cy = rect.center().y - count_g.size().y / 2.0;
    ui.painter().galley(
        egui::pos2(rect.max.x - 10.0 - count_g.size().x, cy),
        count_g,
        p().muted,
    );
    resp.clicked()
}

/// Thin proportional size bar (relative to the largest target). The fill
/// width eases toward `fraction` so bars grow in when a scan completes.
fn size_bar(ui: &mut egui::Ui, id: egui::Id, fraction: f32) {
    let target = fraction.clamp(0.0, 1.0);
    let t = ui.ctx().animate_value_with_time(id, target, 0.7);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 4.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(2), p().border);
    let fill_w = (rect.width() * t).max(4.0).min(rect.width());
    let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
    ui.painter()
        .rect_filled(fill_rect, CornerRadius::same(2), p().accent);
}

// ----------------------------------------------------------------------
// Text helpers
// ----------------------------------------------------------------------

/// Short name of a target (last path component).
fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Human-readable byte size.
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

/// Summary text for cleaning results.
fn summarize_clean(results: &[(String, Result<CleanResult, CleanError>)], dry_run: bool) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut total_size = 0u64;
    let mut total_files = 0u64;
    let mut total_errors = 0u64;

    for (label, res) in results {
        match res {
            Ok(r) => {
                total_size += r.size;
                let files = if dry_run { r.files } else { r.deleted_files };
                total_files += files;
                total_errors += r.errors;

                let state = if r.missing {
                    String::from("missing — skipped")
                } else if dry_run {
                    String::from("dry-run: not deleted")
                } else if r.errors > 0 {
                    format!("partially deleted ({} errors)", r.errors)
                } else {
                    String::from("deleted")
                };
                lines.push(format!(
                    "• {}: {} — {} ({} files)",
                    label,
                    human_bytes(r.size),
                    state,
                    files
                ));
            }
            Err(e) => lines.push(format!("• {}: FAILED — {}", label, e)),
        }
    }

    let mut out = String::new();
    // Headline: how many files were deleted and how much space was freed.
    if dry_run {
        out.push_str(&format!(
            "{} files would be deleted — {} storage saved.\n",
            total_files,
            human_bytes(total_size)
        ));
    } else {
        out.push_str(&format!(
            "{} files deleted — {} storage saved.\n",
            total_files,
            human_bytes(total_size)
        ));
    }
    out.push_str(&lines.join("\n"));
    out.push_str(&format!(
        "\nTotal: {} • {} files",
        human_bytes(total_size),
        total_files
    ));
    if total_errors > 0 {
        out.push_str(&format!(" • {total_errors} errors skipped"));
    }
    if dry_run {
        out.push_str("\n(Dry-run was on: nothing was deleted.)");
    }
    out
}

/// Summary text for the pacman trim job.
fn summarize_pacman(res: Result<std::process::ExitStatus, cleaner::PacmanCleanError>) -> String {
    match res {
        Ok(status) if status.success() => {
            String::from("Pacman cache trimmed: the last 2 versions of each package were kept.")
        }
        Ok(status) => format!(
            "paccache failed (exit code: {})",
            status.code().unwrap_or(-1)
        ),
        Err(e) => format!("Could not trim the pacman cache: {e}"),
    }
}

/// Summary text for the FreeBSD pkg clean job.
#[cfg(target_os = "freebsd")]
fn summarize_pkg(res: Result<std::process::ExitStatus, cleaner::PacmanCleanError>) -> String {
    match res {
        Ok(status) if status.success() => String::from("FreeBSD pkg cache cleaned."),
        Ok(status) => format!(
            "pkg clean failed (exit code: {})",
            status.code().unwrap_or(-1)
        ),
        Err(e) => format!("Could not clean the pkg cache: {e}"),
    }
}
