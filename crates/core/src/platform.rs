//! Cross-cutting CRM platform models and parsers.
//!
//! This module contains shared domain models for platform-wide features that
//! span multiple CRM entities: global command-palette search results, client
//! internal notes, client activity timelines, active HTTP sessions, pinned
//! sidebar entities, and human-readable file size formatting.
//!
//! # Invariants
//! - All JSON parsers tolerate missing or wrongly typed fields by returning
//!   empty collections or zero/empty defaults.

use crate::json_util::json_text;
use serde_json::Value;

/// A single hit returned by the global command-palette search (`Ctrl+K`).
#[derive(Debug, Clone)]
pub struct GlobalSearchResult {
    /// Entity category key (`"CLIENT"`, `"ORDER"`, `"TASK"`, `"PRODUCT"`, or `"COMPANY"`).
    pub category: String,
    /// Entity identifier as a string.
    pub id: String,
    /// Primary display title for the search row.
    pub title: String,
    /// Secondary context line (such as company or client name).
    pub subtitle: String,
    /// Target navigation route within the application.
    pub link: String,
}

/// An internal note attached to a client record.
#[derive(Debug, Clone)]
pub struct ClientNote {
    /// Unique note identifier.
    pub id: i64,
    /// Identifier of the client the note belongs to.
    pub client_id: i64,
    /// Username of the note's author.
    pub author_username: String,
    /// Plaintext note body.
    pub content: String,
    /// Creation timestamp string from the backend.
    pub created_at: String,
}

/// An entry in a client's unified chronological activity timeline.
#[derive(Debug, Clone)]
pub struct ClientTimelineEntry {
    /// Event category (`"NOTE"`, `"ORDER"`, `"INVOICE"`, or `"TASK"`).
    pub kind: String,
    /// Short event heading.
    pub title: String,
    /// Additional event description or context.
    pub details: String,
    /// Username or name of the actor who triggered the event.
    pub actor: String,
    /// Event timestamp string from the backend.
    pub timestamp: String,
}

/// An active authenticated session listed in the user profile security panel.
#[derive(Debug, Clone)]
pub struct UserSessionEntry {
    /// Server-side session identifier.
    pub id: String,
    /// Client IP address associated with the session.
    pub ip_address: String,
    /// Reported HTTP `User-Agent` string.
    pub user_agent: String,
    /// `true` if this entry corresponds to the currently running desktop session.
    pub current: bool,
    /// Session creation timestamp string.
    pub created_at: String,
    /// Timestamp string of the session's most recent activity.
    pub last_active_at: String,
}

/// A user-pinned entity shortcut displayed for quick navigation.
#[derive(Debug, Clone)]
pub struct UserPinEntry {
    /// Pin record identifier.
    pub id: String,
    /// Pinned entity type key.
    pub entity_type: String,
    /// Identifier of the pinned entity.
    pub entity_id: String,
    /// Display title of the pinned item.
    pub title: String,
    /// Secondary label shown beneath the title.
    pub subtitle: String,
    /// Timestamp when the pin was created.
    pub created_at: String,
}

/// A stored PostgreSQL `.dump` backup file returned by `GET /api/admin/backups`.
#[derive(Debug, Clone)]
pub struct DatabaseBackupEntry {
    /// Backup filename (e.g. `corevia_2026-12-01_20-00-00.dump`).
    pub file: String,
    /// Absolute server-side path to the backup file.
    pub path: String,
    /// Size of the `.dump` file in bytes.
    pub size_bytes: u64,
    /// ISO-8601 last-modified timestamp.
    pub modified_at: String,
}

/// Parses a JSON array of global search hits into `GlobalSearchResult` items.
pub fn parse_global_search(value: &Value) -> Vec<GlobalSearchResult> {
    value
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|item| GlobalSearchResult {
                    category: json_text(item, "category"),
                    id: json_text(item, "id"),
                    title: json_text(item, "title"),
                    subtitle: json_text(item, "subtitle"),
                    link: json_text(item, "link"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parses a JSON array of client notes into `ClientNote` items.
pub fn parse_client_notes(value: &Value) -> Vec<ClientNote> {
    value
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|item| ClientNote {
                    id: item.get("id").and_then(Value::as_i64).unwrap_or(0),
                    client_id: item.get("clientId").and_then(Value::as_i64).unwrap_or(0),
                    author_username: json_text(item, "authorUsername"),
                    content: json_text(item, "content"),
                    created_at: json_text(item, "createdAt"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parses a JSON array of client timeline events into `ClientTimelineEntry` items.
pub fn parse_client_timeline(value: &Value) -> Vec<ClientTimelineEntry> {
    value
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|item| ClientTimelineEntry {
                    kind: json_text(item, "kind"),
                    title: json_text(item, "title"),
                    details: json_text(item, "details"),
                    actor: json_text(item, "actor"),
                    timestamp: json_text(item, "timestamp"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parses a JSON array of active user sessions into `UserSessionEntry` items.
pub fn parse_user_sessions(value: &Value) -> Vec<UserSessionEntry> {
    value
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|item| UserSessionEntry {
                    id: json_text(item, "id"),
                    ip_address: json_text(item, "ipAddress"),
                    user_agent: json_text(item, "userAgent"),
                    current: item
                        .get("current")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    created_at: json_text(item, "createdAt"),
                    last_active_at: json_text(item, "lastActiveAt"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parses a JSON array of pinned entities into `UserPinEntry` items.
pub fn parse_user_pins(value: &Value) -> Vec<UserPinEntry> {
    value
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|item| UserPinEntry {
                    id: json_text(item, "id"),
                    entity_type: json_text(item, "entityType"),
                    entity_id: json_text(item, "entityId"),
                    title: json_text(item, "title"),
                    subtitle: json_text(item, "subtitle"),
                    created_at: json_text(item, "createdAt"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parses a JSON array of stored PostgreSQL backups into `DatabaseBackupEntry` items.
pub fn parse_database_backups(value: &Value) -> Vec<DatabaseBackupEntry> {
    value
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|item| DatabaseBackupEntry {
                    file: json_text(item, "file"),
                    path: json_text(item, "path"),
                    size_bytes: item.get("sizeBytes").and_then(Value::as_u64).unwrap_or(0),
                    modified_at: json_text(item, "modifiedAt"),
                })
                .filter(|b| !b.file.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Maps a global search category code to its localized display label (defaulting to `"CRM"`).
pub fn localize_search_category(cat: &str) -> &'static str {
    match cat {
        "CLIENT" => crate::i18n::t("common.client_2"),
        "ORDER" => crate::i18n::t("common.deal"),
        "TASK" => crate::i18n::t("common.task"),
        "PRODUCT" => crate::i18n::t("products.product"),
        "COMPANY" => crate::i18n::t("common.company"),
        _ => "CRM",
    }
}

/// Maps a client timeline event kind to its localized label.
pub fn localize_timeline_kind(kind: &str) -> &'static str {
    match kind {
        "NOTE" => crate::i18n::t("platform.note"),
        "ORDER" => crate::i18n::t("common.deal"),
        "INVOICE" => crate::i18n::t("payments.invoice"),
        "TASK" => crate::i18n::t("common.task"),
        _ => crate::i18n::t("common.event"),
    }
}

/// Formats a byte count into localized `B`, `KB`, or `MB` units (binary 1024-byte steps).
pub fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        crate::i18n::tf("platform.b", &[&bytes.to_string()])
    } else if bytes < 1024 * 1024 {
        crate::i18n::tf("platform.kb", &[&format!("{:.1}", bytes as f64 / 1024.0)])
    } else {
        crate::i18n::tf("platform.mb", &[&format!("{:.1}", bytes as f64 / (1024.0 * 1024.0))])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_search_timeline_and_sessions() {
        let s = parse_global_search(&json!([{
            "category": "ORDER",
            "id": "10",
            "title": "#ORD-10",
            "subtitle": "ACME",
            "link": "/orders"
        }]));
        assert_eq!(s.len(), 1);
        assert_eq!(localize_search_category(&s[0].category), "Deal");

        let tl = parse_client_timeline(&json!([{
            "kind": "NOTE",
            "title": "Manager note",
            "details": "Call tomorrow",
            "actor": "@ivan",
            "timestamp": "2026-11-26T15:00:00Z"
        }]));
        assert_eq!(tl.len(), 1);
        assert_eq!(localize_timeline_kind(&tl[0].kind), "Note");

        let sess = parse_user_sessions(&json!([{
            "id": "550e8400-e29b-41d4-a716-446655440000",
            "ipAddress": "127.0.0.1",
            "userAgent": "Corevia",
            "current": true,
            "createdAt": "2026-11-26T15:00:00Z",
            "lastActiveAt": "2026-11-26T15:10:00Z"
        }]));
        assert_eq!(sess.len(), 1);
        assert!(sess[0].current);
        assert_eq!(format_file_size(2048), "2.0 KB");

        let backups = parse_database_backups(&json!([{
            "file": "corevia_2026-12-01_20-00-00.dump",
            "path": "/var/backups/corevia_2026-12-01_20-00-00.dump",
            "sizeBytes": 4096,
            "modifiedAt": "2026-12-01T20:00:00Z"
        }]));
        assert_eq!(backups.len(), 1);
        assert_eq!(backups[0].file, "corevia_2026-12-01_20-00-00.dump");
        assert_eq!(backups[0].size_bytes, 4096);
    }
}
