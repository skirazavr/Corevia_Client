//! Offline-first mutation outbox queue for `corevia-core`.
//!
//! Stores pending user mutations (client notes, task status transitions, draft orders) on disk
//! when the backend is unreachable and replays them in FIFO order once connectivity is restored.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// A single queued offline HTTP mutation waiting to be synced with the Corevia backend.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QueuedMutation {
    pub id: String,
    pub kind: String,
    pub method: String,
    pub path: String,
    pub payload: Value,
    pub created_at_ms: u64,
    pub attempts: u32,
    pub last_error: Option<String>,
}

/// Persistent FIFO outbox stored as JSON in the user's Corevia data directory.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineQueue {
    pub items: Vec<QueuedMutation>,
}

impl OfflineQueue {
    fn storage_path() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("XDG_DATA_HOME"))
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)?;
        Some(base.join("Corevia").join("offline_queue.json"))
    }

    /// Loads the persisted offline queue from disk, returning an empty queue if absent.
    pub fn load() -> Self {
        let Some(path) = Self::storage_path() else {
            return Self::default();
        };
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    /// Atomically persists the current queue to disk.
    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = Self::storage_path() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        let json = serde_json::to_string_pretty(self).unwrap_or_else(|_| "{\"items\":[]}".into());
        std::fs::write(&tmp, json)?;
        std::fs::rename(tmp, path)
    }

    /// Enqueues a new pending mutation and returns its generated ID.
    pub fn enqueue(&mut self, kind: &str, method: &str, path: &str, payload: Value) -> String {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let id = format!("{kind}-{now_ms}-{}", self.items.len());
        self.items.push(QueuedMutation {
            id: id.clone(),
            kind: kind.to_string(),
            method: method.to_ascii_uppercase(),
            path: path.to_string(),
            payload,
            created_at_ms: now_ms,
            attempts: 0,
            last_error: None,
        });
        id
    }

    /// Removes a successfully synced mutation by ID.
    pub fn mark_synced(&mut self, id: &str) {
        self.items.retain(|m| m.id != id);
    }

    /// Records a failed sync attempt for a queued mutation.
    pub fn record_failure(&mut self, id: &str, error: String) {
        if let Some(item) = self.items.iter_mut().find(|m| m.id == id) {
            item.attempts = item.attempts.saturating_add(1);
            item.last_error = Some(error);
        }
    }

    pub fn pending_count(&self) -> usize {
        self.items.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn enqueue_retry_and_sync_lifecycle() {
        let mut q = OfflineQueue::default();
        let id = q.enqueue("CLIENT_NOTE", "POST", "/api/clients/1/notes", json!({"content":"Call back"}));
        assert_eq!(q.pending_count(), 1);
        q.record_failure(&id, "offline".into());
        assert_eq!(q.items[0].attempts, 1);
        assert_eq!(q.items[0].last_error.as_deref(), Some("offline"));
        q.mark_synced(&id);
        assert_eq!(q.pending_count(), 0);
    }
}
