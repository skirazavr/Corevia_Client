//! Lightweight local JSON reference cache for instant tab warm-start and read-only offline resilience.

use serde::{de::DeserializeOwned, Serialize};
use std::path::PathBuf;

fn cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_CACHE_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    Some(base.join("corevia").join("cache"))
}

fn cache_path(key: &str) -> Option<PathBuf> {
    let clean: String = key
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    Some(cache_dir()?.join(format!("{clean}.json")))
}

/// Atomically persists a serializable snapshot under the local Corevia cache directory.
pub fn save_json<T: Serialize>(key: &str, value: &T) {
    let Some(path) = cache_path(key) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(bytes) = serde_json::to_vec(value) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, bytes).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

/// Loads a previously persisted JSON snapshot if present and valid.
pub fn load_json<T: DeserializeOwned>(key: &str) -> Option<T> {
    let path = cache_path(key)?;
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_local_json_cache() {
        let key = "test_roundtrip_cache_v1";
        let payload = vec!["alpha".to_string(), "beta".to_string()];
        save_json(key, &payload);
        let loaded: Option<Vec<String>> = load_json(key);
        assert_eq!(loaded, Some(payload));
    }
}
