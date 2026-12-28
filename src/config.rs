//! Persistent configuration (`config.toml`), with backwards compatibility for
//! the legacy `settings.txt` (`logo_hue=…`, `theme=…` lines).
//!
//! Stored in the user config directory (`~/.config/rustycache/config.toml` on
//! Linux/FreeBSD/macOS, `%APPDATA%\rustycache\config.toml` on Windows) and in
//! the app's private `files/` directory on Android.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Lifetime cleaning statistics shown in the UI.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    /// Total bytes freed by real (non-dry-run) clean operations.
    pub bytes_cleaned: u64,
    /// Total files deleted by real clean operations.
    pub files_cleaned: u64,
    /// Number of real clean runs.
    pub clean_runs: u64,
}

/// Application configuration (serialized as TOML).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// "dark" or "light".
    pub theme: String,
    /// Logo hue rotation offset in degrees (0 = original colors).
    pub logo_hue: f32,
    /// Default minimum file age filter in days (0 = all files).
    pub min_age_days: u32,
    /// Persistent user exclude list: paths that are never listed/scanned/cleaned.
    pub exclude: Vec<String>,
    /// Lifetime statistics.
    pub stats: Stats,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: String::from("dark"),
            logo_hue: 0.0,
            min_age_days: 0,
            exclude: Vec::new(),
            stats: Stats::default(),
        }
    }
}

impl Config {
    /// True when the light theme is selected.
    pub fn is_light(&self) -> bool {
        self.theme == "light"
    }

    /// Sets the theme (`true` = light, `false` = dark).
    pub fn set_theme(&mut self, light: bool) {
        self.theme = if light { "light" } else { "dark" }.to_owned();
    }

    /// Normalizes values read from disk (clamp, dedupe, trim).
    pub fn sanitized(mut self) -> Self {
        self.theme = if self.theme == "light" {
            "light".to_owned()
        } else {
            "dark".to_owned()
        };
        if !self.logo_hue.is_finite() {
            self.logo_hue = 0.0;
        }
        self.logo_hue = self.logo_hue.rem_euclid(360.0);
        // Cap the age filter at a century to keep arithmetic sane.
        self.min_age_days = self.min_age_days.min(36_500);
        let mut cleaned: Vec<String> = Vec::new();
        for item in self.exclude.drain(..) {
            let trimmed = item.trim().to_owned();
            if !trimmed.is_empty() && !cleaned.contains(&trimmed) {
                cleaned.push(trimmed);
            }
        }
        self.exclude = cleaned;
        self
    }

    /// Parses the legacy `settings.txt` format (`key=value` lines).
    pub fn from_legacy(text: &str) -> Self {
        let mut cfg = Config::default();
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("logo_hue=") {
                if let Ok(h) = v.trim().parse::<f32>() {
                    cfg.logo_hue = h;
                }
            } else if let Some(v) = line.strip_prefix("theme=") {
                cfg.set_theme(v.trim() == "light");
            }
        }
        cfg.sanitized()
    }

    /// Loads the configuration.
    ///
    /// - `config.toml` is read when present (corrupt files fall back to
    ///   defaults).
    /// - When only the legacy `settings.txt` exists it is migrated and
    ///   `config.toml` is written.
    pub fn load() -> Self {
        let Some(path) = config_path() else {
            return Config::default();
        };
        if let Ok(text) = std::fs::read_to_string(&path) {
            return match toml::from_str::<Config>(&text) {
                Ok(cfg) => cfg.sanitized(),
                Err(_) => Config::default(),
            };
        }
        if let Some(legacy) = legacy_settings_path() {
            if let Ok(text) = std::fs::read_to_string(&legacy) {
                let cfg = Config::from_legacy(&text);
                let _ = cfg.save();
                return cfg;
            }
        }
        Config::default()
    }

    /// Writes the configuration to `config.toml`.
    pub fn save(&self) -> Result<(), String> {
        let Some(path) = config_path() else {
            return Err(String::from("config directory not found"));
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| e.to_string())
    }

    /// Expands `~` and returns the persistent exclude list as absolute-ish
    /// paths.
    pub fn exclude_paths(&self) -> Vec<PathBuf> {
        self.exclude.iter().map(|raw| expand_tilde(raw)).collect()
    }

    /// Adds a path to the exclude list. Returns false when empty/duplicate.
    pub fn add_exclude(&mut self, raw: &str) -> bool {
        let trimmed = raw.trim();
        if trimmed.is_empty() || self.exclude.iter().any(|e| e == trimmed) {
            return false;
        }
        self.exclude.push(trimmed.to_owned());
        true
    }

    /// Removes the exclude entry at `index`.
    pub fn remove_exclude(&mut self, index: usize) {
        if index < self.exclude.len() {
            self.exclude.remove(index);
        }
    }

    /// Records a real (non-dry-run) clean operation in the lifetime stats.
    pub fn record_clean(&mut self, bytes: u64, files: u64) {
        self.stats.bytes_cleaned = self.stats.bytes_cleaned.saturating_add(bytes);
        self.stats.files_cleaned = self.stats.files_cleaned.saturating_add(files);
        self.stats.clean_runs = self.stats.clean_runs.saturating_add(1);
    }
}

/// Expands a leading `~` or `~/` to the user's home directory.
pub fn expand_tilde(raw: &str) -> PathBuf {
    if raw == "~" {
        if let Some(home) = crate::targets::home_dir() {
            return home;
        }
    }
    if let Some(rest) = raw.strip_prefix("~/") {
        if let Some(home) = crate::targets::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(raw)
}

/// Path of `config.toml`.
pub fn config_path() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        crate::targets::home_dir().map(|d| d.join("files").join("config.toml"))
    }
    #[cfg(not(target_os = "android"))]
    {
        dirs::config_dir().map(|d| d.join("rustycache").join("config.toml"))
    }
}

/// Path of the legacy `settings.txt` next to `config.toml`.
pub fn legacy_settings_path() -> Option<PathBuf> {
    config_path().map(|p| p.with_file_name("settings.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_dark_all_ages_no_excludes() {
        let cfg = Config::default();
        assert!(!cfg.is_light());
        assert_eq!(cfg.min_age_days, 0);
        assert!(cfg.exclude.is_empty());
        assert_eq!(cfg.stats.bytes_cleaned, 0);
    }

    #[test]
    fn toml_roundtrip_preserves_fields() {
        let mut cfg = Config::default();
        cfg.set_theme(true);
        cfg.logo_hue = 130.0;
        cfg.min_age_days = 30;
        cfg.add_exclude("~/tmp/junk");
        cfg.record_clean(4096, 3);
        let text = toml::to_string_pretty(&cfg).unwrap();
        let parsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let parsed: Config = toml::from_str("theme = \"light\"\n").unwrap();
        assert!(parsed.is_light());
        assert_eq!(parsed.min_age_days, 0);
        assert!(parsed.exclude.is_empty());
    }

    #[test]
    fn legacy_settings_txt_is_migrated() {
        let cfg = Config::from_legacy("logo_hue=130\ntheme=light\n");
        assert!(cfg.is_light());
        assert!((cfg.logo_hue - 130.0).abs() < 0.01);
        assert_eq!(cfg.min_age_days, 0);
    }

    #[test]
    fn sanitize_clamps_and_dedupes() {
        let cfg = Config {
            theme: String::from("purple"),
            logo_hue: 400.0,
            min_age_days: 99_999,
            exclude: vec![
                String::from(" /a "),
                String::from("/a"),
                String::from("  "),
                String::from("/b"),
            ],
            stats: Stats::default(),
        }
        .sanitized();
        assert_eq!(cfg.theme, "dark");
        assert!((cfg.logo_hue - 40.0).abs() < 0.01);
        assert_eq!(cfg.min_age_days, 36_500);
        assert_eq!(cfg.exclude, vec!["/a".to_string(), "/b".to_string()]);
    }

    #[test]
    fn excludes_expand_tilde() {
        let mut cfg = Config::default();
        assert!(cfg.add_exclude("~/cache-test"));
        assert!(!cfg.add_exclude("~/cache-test"));
        assert!(!cfg.add_exclude("   "));
        let paths = cfg.exclude_paths();
        assert_eq!(paths.len(), 1);
        if let Some(home) = crate::targets::home_dir() {
            assert_eq!(paths[0], home.join("cache-test"));
        }
        cfg.remove_exclude(0);
        assert!(cfg.exclude.is_empty());
    }
}
