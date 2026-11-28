use serde::{Deserialize, Serialize};
use std::path::PathBuf;

fn default_theme() -> String {
    "system".to_string()
}

fn default_server_url() -> String {
    "http://localhost:8080".to_string()
}

fn default_sound_enabled() -> bool {
    true
}

fn default_language() -> String {
    "en".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_server_url")]
    pub server_url: String,
    #[serde(default = "default_sound_enabled")]
    pub sound_enabled: bool,
    #[serde(default = "default_language")]
    pub language: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            server_url: default_server_url(),
            sound_enabled: default_sound_enabled(),
            language: default_language(),
        }
    }
}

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
