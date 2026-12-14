//! Persistent local client configuration (`settings.json`) and data directory resolution.
//!
//! This module manages `AppSettings` (theme, backend server URL, notification
//! sound preference, and UI language) for Corevia Client. It supports both
//! portable execution (reading/writing `settings.json` alongside the executable
//! or macOS `.app` bundle) and standard OS user-config fallback directories.
//!
//! # Invariants
//! - Passwords and session tokens are never stored in `settings.json`;
//!   remembered credentials live in `crate::credentials`.
//! - Default language is `"en"`.
//! - `AppSettings::resolved_server_url` honors runtime `COREVIA_API_URL`, then
//!   compile-time `COREVIA_API_URL`, then `server_url`, then `http://localhost:8080`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// Returns the default UI theme mode (`"system"`).
fn default_theme() -> String {
    "system".to_string()
}

/// Returns the default backend API base URL (`"http://localhost:8080"`).
fn default_server_url() -> String {
    "http://localhost:8080".to_string()
}

/// Returns the default notification sound toggle (`true`).
fn default_sound_enabled() -> bool {
    true
}

/// Returns the default UI language code (`"en"`).
fn default_language() -> String {
    "en".to_string()
}

/// User preferences persisted to `settings.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    /// Selected theme mode (`"system"`, `"dark"`, or `"light"`).
    #[serde(default = "default_theme")]
    pub theme: String,
    /// Configured Corevia backend base URL.
    #[serde(default = "default_server_url")]
    pub server_url: String,
    /// Whether desktop notification chimes are enabled.
    #[serde(default = "default_sound_enabled")]
    pub sound_enabled: bool,
    /// Selected UI language code (`"en"`, `"ru"`, or `"be"`).
    #[serde(default = "default_language")]
    pub language: String,
    /// Per-user visibility toggle for `?` contextual help tooltips (defaults to `true`).
    #[serde(default)]
    pub help_hints_by_user: HashMap<String, bool>,
    /// Experimental GPU-accelerated GPUI interface mode (replaces Iced on next launch).
    #[serde(default)]
    pub experimental_gpui: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            server_url: default_server_url(),
            sound_enabled: default_sound_enabled(),
            language: default_language(),
            help_hints_by_user: HashMap::new(),
            experimental_gpui: false,
        }
    }
}

/// Resolves the portable `settings.json` path next to the executable (or beside `.app` on macOS).
fn portable_settings_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?;

    #[cfg(target_os = "macos")]
    {
        if exe_dir.file_name().and_then(|n| n.to_str()) == Some("MacOS")
            && let Some(contents) = exe_dir.parent()
            && contents.file_name().and_then(|n| n.to_str()) == Some("Contents")
            && let Some(bundle) = contents.parent()
            && let Some(bundle_parent) = bundle.parent()
        {
            return Some(bundle_parent.join("settings.json"));
        }
    }

    Some(exe_dir.join("settings.json"))
}

/// Resolves the OS-standard per-user configuration path for `settings.json`.
fn fallback_settings_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("LOCALAPPDATA"))
            .map(|dir| PathBuf::from(dir).join("Corevia").join("settings.json"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|h| {
            PathBuf::from(h)
                .join("Library")
                .join("Application Support")
                .join("Corevia")
                .join("settings.json")
        })
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|dir| dir.join("corevia").join("settings.json"))
    }
}

/// Creates parent directories if needed and writes `settings` as pretty-printed JSON with a trailing newline.
fn write_pretty(path: &PathBuf, settings: &AppSettings) -> bool {
    if let Some(parent) = path.parent()
        && std::fs::create_dir_all(parent).is_err()
    {
        return false;
    }
    let Ok(mut json) = serde_json::to_string_pretty(settings) else {
        return false;
    };
    json.push('\n');
    std::fs::write(path, json).is_ok()
}

/// Returns the writable application data directory used for logs, crash dumps, and `settings.json`.
///
/// Probes the portable executable directory first by attempting to create and
/// remove a temporary `.corevia_write_probe` file; if that directory is
/// read-only (such as `Program Files` or `/usr/bin`), falls back to the OS
/// per-user application support/config directory.
pub fn app_data_dir() -> Option<PathBuf> {
    if let Some(primary) = portable_settings_path()
        && let Some(dir) = primary.parent()
    {
        let probe = dir.join(".corevia_write_probe");
        if std::fs::write(&probe, b"").is_ok() {
            let _ = std::fs::remove_file(&probe);
            return Some(dir.to_path_buf());
        }
    }
    fallback_settings_path().and_then(|p| p.parent().map(PathBuf::from))
}

impl AppSettings {
    /// Loads settings from the portable path or OS fallback path, creating defaults on first run.
    pub fn load_or_create() -> Self {
        if let Some(primary) = portable_settings_path()
            && let Ok(content) = std::fs::read_to_string(&primary)
            && let Ok(parsed) = serde_json::from_str::<Self>(&content)
        {
            return parsed;
        }

        if let Some(fallback) = fallback_settings_path()
            && let Ok(content) = std::fs::read_to_string(&fallback)
            && let Ok(parsed) = serde_json::from_str::<Self>(&content)
        {
            return parsed;
        }

        let defaults = Self::default();
        defaults.save();
        defaults
    }

    /// Persists the current settings to the portable path, falling back to the OS user config directory.
    pub fn save(&self) {
        if let Some(primary) = portable_settings_path()
            && write_pretty(&primary, self)
        {
            return;
        }
        if let Some(fallback) = fallback_settings_path() {
            let _ = write_pretty(&fallback, self);
        }
    }

    /// Resolves the effective backend API URL according to environment, build-time, and stored settings.
    ///
    /// Precedence order:
    /// 1. Runtime `COREVIA_API_URL` environment variable (when non-blank).
    /// 2. Compile-time `COREVIA_API_URL` environment variable (when non-blank).
    /// 3. Non-blank `self.server_url`.
    /// 4. Default `http://localhost:8080`.
    pub fn resolved_server_url(&self) -> String {
        if let Ok(env_url) = std::env::var("COREVIA_API_URL")
            && !env_url.trim().is_empty()
        {
            return env_url.trim().to_string();
        }
        if let Some(compile_url) = option_env!("COREVIA_API_URL")
            && !compile_url.trim().is_empty()
        {
            return compile_url.trim().to_string();
        }
        let trimmed = self.server_url.trim();
        if trimmed.is_empty() {
            default_server_url()
        } else {
            trimmed.to_string()
        }
    }

    /// Returns whether `?` help tooltips are enabled for `username` (defaults to `true`).
    pub fn help_hints_for(&self, username: &str) -> bool {
        let key = username.trim().to_ascii_lowercase();
        if key.is_empty() {
            return true;
        }
        self.help_hints_by_user.get(&key).copied().unwrap_or(true)
    }

    /// Updates and persists the `?` help tooltip preference for `username`.
    pub fn set_help_hints_for(&mut self, username: &str, enabled: bool) {
        let key = username.trim().to_ascii_lowercase();
        if !key.is_empty() {
            self.help_hints_by_user.insert(key, enabled);
        }
    }

    /// Loads `settings.json` and returns the per-user `?` help tooltip preference.
    pub fn load_help_hints_for(username: &str) -> bool {
        Self::load_or_create().help_hints_for(username)
    }

    /// Saves the per-user `?` help tooltip preference to `settings.json`.
    pub fn save_help_hints_for(username: &str, enabled: bool) {
        let mut s = Self::load_or_create();
        s.set_help_hints_for(username, enabled);
        s.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_json_roundtrip() {
        let def = AppSettings::default();
        assert_eq!(def.theme, "system");
        assert_eq!(def.server_url, "http://localhost:8080");
        assert!(def.sound_enabled);

        let pretty = serde_json::to_string_pretty(&def).unwrap();
        let parsed: AppSettings = serde_json::from_str(&pretty).unwrap();
        assert_eq!(parsed.theme, def.theme);
        assert_eq!(parsed.server_url, def.server_url);
        assert_eq!(parsed.sound_enabled, def.sound_enabled);
    }

    #[test]
    fn partial_json_fills_missing_defaults() {
        let parsed: AppSettings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(parsed.theme, "dark");
        assert_eq!(parsed.server_url, "http://localhost:8080");
        assert!(parsed.sound_enabled);
    }
}
