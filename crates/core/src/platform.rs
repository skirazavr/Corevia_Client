use crate::json_util::json_text;
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct GlobalSearchResult {
    pub category: String,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub link: String,
}

#[derive(Debug, Clone)]
pub struct ClientNote {
    pub id: i64,
    pub client_id: i64,
    pub author_username: String,
    pub content: String,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct ClientTimelineEntry {
    pub kind: String,
    pub title: String,
    pub details: String,
    pub actor: String,
    pub timestamp: String,
}

#[derive(Debug, Clone)]
pub struct UserSessionEntry {
    pub id: String,
    pub ip_address: String,
    pub user_agent: String,
    pub current: bool,
    pub created_at: String,
    pub last_active_at: String,
}

#[derive(Debug, Clone)]
pub struct UserPinEntry {
    pub id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub title: String,
    pub subtitle: String,
    pub created_at: String,
}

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

pub fn localize_timeline_kind(kind: &str) -> &'static str {
    match kind {
        "NOTE" => crate::i18n::t("platform.note"),
        "ORDER" => crate::i18n::t("common.deal"),
        "INVOICE" => crate::i18n::t("payments.invoice"),
        "TASK" => crate::i18n::t("common.task"),
        _ => crate::i18n::t("common.event"),
    }
}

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
    }
}
