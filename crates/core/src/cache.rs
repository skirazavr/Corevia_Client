//! Bounded local JSON reference cache (with TTL & LRU disk pruning) and
//! generic in-memory `LruCache<K, V>` for instant warm-start and bounded RAM usage.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Maximum age (`7 days`) before a persisted JSON cache snapshot is considered stale.
const MAX_CACHE_TTL_SECS: u64 = 7 * 24 * 3600;
/// Maximum number of JSON snapshot files kept in the local cache directory.
const MAX_CACHE_FILES: usize = 64;
/// Maximum total disk footprint (`16 MiB`) across all persisted cache files.
const MAX_CACHE_TOTAL_BYTES: u64 = 16 * 1024 * 1024;
/// Binary magic prefix for OS-encrypted local cache snapshots.
const ENCRYPTED_CACHE_MAGIC: &[u8; 4] = b"CRVC";

#[derive(Serialize, Deserialize)]
struct CacheEnvelope<T> {
    saved_at_secs: u64,
    data: T,
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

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

/// Prunes oldest JSON cache files in `dir` whenever file count or total size exceeds limits.
fn prune_disk_cache(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, u64, SystemTime)> = entries
        .filter_map(|e| e.ok())
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                return None;
            }
            let meta = entry.metadata().ok()?;
            let modified = meta.modified().unwrap_or(UNIX_EPOCH);
            Some((path, meta.len(), modified))
        })
        .collect();

    let mut total_bytes: u64 = files.iter().map(|(_, len, _)| *len).sum();
    if files.len() <= MAX_CACHE_FILES && total_bytes <= MAX_CACHE_TOTAL_BYTES {
        return;
    }

    // Oldest modified files first
    files.sort_by_key(|(_, _, mtime)| *mtime);
    let mut remaining = files.len();
    for (path, len, _) in files {
        if remaining <= MAX_CACHE_FILES && total_bytes <= MAX_CACHE_TOTAL_BYTES {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            remaining = remaining.saturating_sub(1);
            total_bytes = total_bytes.saturating_sub(len);
        }
    }
}

/// Atomically persists a timestamped serializable snapshot under the local Corevia cache directory,
/// pruning stale/oldest entries when disk budget limits are exceeded.
pub fn save_json<T: Serialize>(key: &str, value: &T) {
    let Some(path) = cache_path(key) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let envelope = CacheEnvelope {
        saved_at_secs: unix_now_secs(),
        data: value,
    };
    let Ok(bytes) = serde_json::to_vec(&envelope) else {
        return;
    };
    let payload = if let Some(cipher) = crate::credentials::protect_bytes(&bytes) {
        let mut out = Vec::with_capacity(ENCRYPTED_CACHE_MAGIC.len() + cipher.len());
        out.extend_from_slice(ENCRYPTED_CACHE_MAGIC);
        out.extend_from_slice(&cipher);
        out
    } else {
        bytes
    };
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, payload).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
        if let Some(parent) = path.parent() {
            prune_disk_cache(parent);
        }
    }
}

/// Loads a previously persisted snapshot if present, valid, and within `MAX_CACHE_TTL_SECS`.
/// Transparently decrypts OS-protected `CRVC` snapshots and falls back to legacy plaintext JSON.
pub fn load_json<T: DeserializeOwned>(key: &str) -> Option<T> {
    let path = cache_path(key)?;
    let raw = std::fs::read(&path).ok()?;
    let bytes = if raw.starts_with(ENCRYPTED_CACHE_MAGIC) {
        crate::credentials::unprotect_bytes(&raw[ENCRYPTED_CACHE_MAGIC.len()..])?
    } else {
        raw
    };
    if let Ok(env) = serde_json::from_slice::<CacheEnvelope<T>>(&bytes) {
        let now = unix_now_secs();
        if now.saturating_sub(env.saved_at_secs) > MAX_CACHE_TTL_SECS {
            let _ = std::fs::remove_file(&path);
            return None;
        }
        return Some(env.data);
    }
    serde_json::from_slice(&bytes).ok()
}

/// Bounded in-memory LRU cache with optional per-entry TTL expiration.
pub struct LruCache<K, V> {
    max_entries: usize,
    ttl: Option<Duration>,
    map: HashMap<K, (V, Instant)>,
    order: VecDeque<K>,
}

impl<K: Eq + Hash + Clone, V> LruCache<K, V> {
    /// Creates an `LruCache` holding at most `max_entries` items with optional `ttl`.
    pub fn new(max_entries: usize, ttl: Option<Duration>) -> Self {
        let cap = max_entries.max(1);
        Self {
            max_entries: cap,
            ttl,
            map: HashMap::with_capacity(cap),
            order: VecDeque::with_capacity(cap),
        }
    }

    /// Inserts or refreshes `key -> value`, evicting the least-recently-used entry if full.
    pub fn insert(&mut self, key: K, value: V) {
        if self.map.contains_key(&key) {
            self.order.retain(|k| k != &key);
        } else if self.map.len() >= self.max_entries
            && let Some(oldest) = self.order.pop_front()
        {
            self.map.remove(&oldest);
        }
        self.order.push_back(key.clone());
        self.map.insert(key, (value, Instant::now()));
    }

    /// Returns a reference to `key`'s value if present and not expired, promoting it to MRU.
    pub fn get(&mut self, key: &K) -> Option<&V> {
        let expired = self.map.get(key).is_some_and(|(_, ts)| {
            self.ttl.is_some_and(|limit| ts.elapsed() > limit)
        });
        if expired {
            self.map.remove(key);
            self.order.retain(|k| k != key);
            return None;
        }
        if self.map.contains_key(key) {
            self.order.retain(|k| k != key);
            self.order.push_back(key.clone());
        }
        self.map.get(key).map(|(v, _)| v)
    }

    /// Returns the number of currently stored entries.
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Returns `true` when the cache contains no entries.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Clears all cached entries immediately.
    pub fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
    }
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

    #[test]
    fn lru_cache_evicts_oldest_and_promotes_hits() {
        let mut cache = LruCache::new(2, None);
        cache.insert("a", 1);
        cache.insert("b", 2);
        assert_eq!(cache.get(&"a"), Some(&1)); // "a" becomes MRU
        cache.insert("c", 3); // "b" should be evicted
        assert_eq!(cache.get(&"b"), None);
        assert_eq!(cache.get(&"a"), Some(&1));
        assert_eq!(cache.get(&"c"), Some(&3));
        assert_eq!(cache.len(), 2);
    }
}
