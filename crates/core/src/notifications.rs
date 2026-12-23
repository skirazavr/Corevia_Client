//! Real-time notification, presence, CRM event, and security alert models.
//!
//! This module defines the domain types and JSON parsers used by Corevia Client
//! to process active notification lists and WebSocket push events from the
//! Corevia backend. It resolves parameterized notification templates into
//! localized titles and messages via `crate::i18n`, formats timestamps into
//! compact local display strings, and maps WebSocket page identifiers to
//! localized UI labels.
//!
//! # Invariants
//! - Parameterized notifications take precedence over raw server strings when
//!   `params` is non-empty and `kind` matches a known template.
//! - Missing or malformed JSON fields fall back safely to empty strings,
//!   `false`, or localized defaults rather than panicking.

use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use serde_json::Value;
use std::collections::HashMap;

/// A user-facing notification entry displayed in the notification center and toasts.
#[derive(Debug, Clone)]
pub struct NotificationEntry {
    /// Unique server-assigned notification identifier.
    pub id: String,
    /// Notification category key (for example `"TASK_ASSIGNED"` or `"PAYMENT_OVERDUE"`).
    pub kind: String,
    /// Localized or trimmed notification heading.
    pub title: String,
    /// Localized or trimmed notification body text.
    pub message: String,
    /// In-app navigation route or entity reference associated with the notification.
    pub link: String,
    /// Whether the user has already marked this notification as read.
    pub read: bool,
    /// Whether the user has dismissed this notification from the active feed.
    pub dismissed: bool,
    /// Raw creation timestamp string as received from the backend.
    pub created_at: String,
    /// Compact local time (`HH:MM` for today) or date (`DD.MM` for older entries).
    pub date_display: String,
}

/// Maps a backend task status code to its localized display label.
///
/// Falls back to the raw `status` string if the status code is unrecognized.
fn task_status_label(status: &str) -> &str {
    match status {
        "TODO" => crate::i18n::t("tasks.to_do"),
        "IN_PROGRESS" => crate::i18n::t("common.in_progress"),
        "DONE" => crate::i18n::t("notifications.completed"),
        "CANCELLED" => crate::i18n::t("shell.cancelled"),
        other => other,
    }
}

/// Extracts a parameter value from `params` by `key`, returning `""` if absent.
fn p<'a>(params: &'a HashMap<String, String>, key: &str) -> &'a str {
    params.get(key).map(String::as_str).unwrap_or("")
}

/// Resolves a notification's `(title, message)` pair using localized templates.
///
/// When `params` is non-empty and `kind` matches a supported template
/// (`TASK_ASSIGNED`, `TASK_STATUS_CHANGED`, `TASK_COMMENT`, `ORDER_ASSIGNED`,
/// `REPEAT_SALE`, `PAYMENT_DUE_SOON`, `PAYMENT_DUE_TODAY`, `PAYMENT_OVERDUE`,
/// or `PAYMENT_OVERDUE_ESCALATION`), both title and message are formatted through
/// `crate::i18n`. Otherwise, this falls back to `raw_title` (or a generic
/// localized title when blank) and `raw_message` with trailing periods stripped.
pub fn resolve_notification_text(
    kind: &str,
    raw_title: &str,
    raw_message: &str,
    params: &HashMap<String, String>,
) -> (String, String) {
    if !params.is_empty() {
        match kind {
            "TASK_ASSIGNED" => {
                return (
                    crate::i18n::t("notifications.new_task").to_string(),
                    crate::i18n::tf("notifications.task_assigned_to_you", &[p(params, "taskTitle")]),
                );
            }
            "TASK_STATUS_CHANGED" => {
                return (
                    crate::i18n::t("notifications.task_status_changed").to_string(),
                    crate::i18n::tf(
                        "notifications.task_is_now",
                        &[p(params, "taskTitle"), task_status_label(p(params, "status"))],
                    ),
                );
            }
            "TASK_COMMENT" => {
                return (
                    crate::i18n::t("notifications.new_comment").to_string(),
                    crate::i18n::tf(
                        "notifications.commented_on_task",
                        &[p(params, "author"), p(params, "taskTitle")],
                    ),
                );
            }
            "ORDER_ASSIGNED" => {
                return (
                    crate::i18n::t("notifications.new_order_assigned").to_string(),
                    crate::i18n::tf(
                        "notifications.order_assigned_to_you_client_amount",
                        &[p(params, "orderNumber"), p(params, "clientName"), p(params, "amount")],
                    ),
                );
            }
            "REPEAT_SALE" => {
                let prev = p(params, "daysSincePrevious");
                let prev_part = if prev.is_empty() {
                    String::new()
                } else {
                    crate::i18n::tf("notifications.previous_d_ago", &[prev])
                };
                return (
                    crate::i18n::t("notifications.repeat_sale").to_string(),
                    crate::i18n::tf(
                        "notifications.client_placed_a_repeat_order_purchase",
                        &[
                            p(params, "clientName"),
                            p(params, "orderNumber"),
                            p(params, "sequenceNumber"),
                            &prev_part,
                        ],
                    ),
                );
            }
            "PAYMENT_DUE_SOON" => {
                return (
                    crate::i18n::t("notifications.payment_due_soon").to_string(),
                    crate::i18n::tf(
                        "notifications.invoice_is_due_in_3_days_balance",
                        &[
                            p(params, "invoiceNumber"),
                            p(params, "outstanding"),
                            p(params, "currency"),
                        ],
                    )
                    .trim_end()
                    .to_string(),
                );
            }
            "PAYMENT_DUE_TODAY" => {
                return (
                    crate::i18n::t("notifications.payment_due_today").to_string(),
                    crate::i18n::tf(
                        "notifications.invoice_is_due_today_balance",
                        &[
                            p(params, "invoiceNumber"),
                            p(params, "outstanding"),
                            p(params, "currency"),
                        ],
                    )
                    .trim_end()
                    .to_string(),
                );
            }
            "PAYMENT_OVERDUE" => {
                return (
                    crate::i18n::t("notifications.overdue_invoice").to_string(),
                    crate::i18n::tf(
                        "notifications.invoice_is_d_overdue_balance",
                        &[
                            p(params, "invoiceNumber"),
                            p(params, "daysOverdue"),
                            p(params, "outstanding"),
                            p(params, "currency"),
                        ],
                    )
                    .trim_end()
                    .to_string(),
                );
            }
            "PAYMENT_OVERDUE_ESCALATION" => {
                return (
                    crate::i18n::t("notifications.critical_payment_overdue").to_string(),
                    crate::i18n::tf(
                        "notifications.invoice_is_d_overdue_balance_manager_attention_r",
                        &[
                            p(params, "invoiceNumber"),
                            p(params, "daysOverdue"),
                            p(params, "outstanding"),
                            p(params, "currency"),
                        ],
                    ),
                );
            }
            _ => {}
        }
    }

    let title = if raw_title.trim().is_empty() {
        crate::i18n::t("notifications.notification").to_string()
    } else {
        raw_title.trim().trim_end_matches('.').to_string()
    };
    let message = raw_message.trim().trim_end_matches('.').to_string();
    (title, message)
}

/// Formats a notification timestamp into local `HH:MM` (today) or `DD.MM` (other days).
///
/// Accepts RFC 3339 timestamps as well as naive ISO-8601 date-time strings
/// with or without fractional seconds. Returns an empty string if `raw` is
/// blank or cannot be parsed.
pub fn format_notification_date(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let local_dt = if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        Some(dt.with_timezone(&Local))
    } else if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S%.f") {
        Local.from_local_datetime(&naive).earliest()
    } else if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S") {
        Local.from_local_datetime(&naive).earliest()
    } else {
        None
    };

    let Some(dt) = local_dt else {
        return String::new();
    };

    let now = Local::now();
    if dt.date_naive() == now.date_naive() {
        dt.format("%H:%M").to_string()
    } else {
        dt.format("%d.%m").to_string()
    }
}

/// Returns the localized pluralized subtitle describing `count` unread notifications.
pub fn unread_subtitle(count: usize) -> String {
    crate::i18n::plural_unread(count)
}

/// Formats the unread notification badge count, capping values above 99 as `"99+"`.
pub fn badge_text(count: usize) -> String {
    if count > 99 {
        "99+".to_string()
    } else {
        count.to_string()
    }
}

use crate::json_util::json_text;

/// Extracts template parameters from either an array of `{key, value}` objects or a JSON map.
fn parse_params(value: &Value) -> HashMap<String, String> {
    let mut map = HashMap::new();
    match value.get("params") {
        Some(Value::Array(arr)) => {
            for item in arr {
                let k = json_text(item, "key");
                if !k.is_empty() {
                    map.insert(k, json_text(item, "value"));
                }
            }
        }
        Some(Value::Object(obj)) => {
            for (k, v) in obj {
                let val = match v {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    Value::Bool(b) => b.to_string(),
                    _ => String::new(),
                };
                map.insert(k.clone(), val);
            }
        }
        _ => {}
    }
    map
}

/// Parses a single JSON notification object into a localized `NotificationEntry`.
pub fn parse_notification(value: &Value) -> NotificationEntry {
    let kind = json_text(value, "type");
    let raw_title = json_text(value, "title");
    let raw_message = json_text(value, "message");
    let params = parse_params(value);
    let (title, message) = resolve_notification_text(&kind, &raw_title, &raw_message, &params);
    let created_at = json_text(value, "createdAt");
    let date_display = format_notification_date(&created_at);

    NotificationEntry {
        id: json_text(value, "id"),
        kind,
        title,
        message,
        link: json_text(value, "link"),
        read: value.get("read").and_then(Value::as_bool).unwrap_or(false),
        dismissed: value
            .get("dismissed")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        created_at,
        date_display,
    }
}

/// Parses the `activeNotifications` array from a GraphQL/REST response payload.
pub fn parse_active_notifications(data: &Value) -> Vec<NotificationEntry> {
    data.get("activeNotifications")
        .and_then(Value::as_array)
        .map(|list| list.iter().map(parse_notification).collect())
        .unwrap_or_default()
}

/// Real-time CRM entity mutation event broadcast over WebSocket.
#[derive(Debug, Clone)]
pub struct CrmRealtimeEvent {
    /// Affected entity kind (for example `"ORDER"`, `"CLIENT"`, or `"TASK"`).
    pub entity: String,
    /// Mutation action performed (for example `"CREATED"`, `"UPDATED"`, or `"DELETED"`).
    pub action: String,
    /// Human-readable entity reference such as an order number or identifier.
    pub entity_ref: String,
    /// Username of the actor who triggered the change.
    pub actor_username: String,
    /// Server-provided summary description of the event.
    pub summary: String,
}

/// Online user presence snapshot received from the WebSocket presence channel.
#[derive(Debug, Clone)]
pub struct OnlineUserPresence {
    /// Login username of the online user.
    pub username: String,
    /// Display name shown in the active users list.
    pub display_name: String,
    /// Backend role identifier (`"ADMIN"`, `"MANAGER"`, or `"USER"`).
    pub role: String,
    /// Raw page route key currently viewed by the user.
    pub current_page: String,
    /// Number of active concurrent sessions held by this user.
    pub session_count: u32,
}

/// Security alert event emitted when the backend detects suspicious user activity.
#[derive(Debug, Clone)]
pub struct SecurityAlertEvent {
    /// Identifier of the session associated with the alert.
    pub session_id: String,
    /// Username of the user involved in the alert.
    pub username: String,
    /// Display name of the user involved in the alert.
    pub display_name: String,
    /// Role of the user involved in the alert.
    pub user_role: String,
    /// Severity classification (for example `"HIGH"` or `"MEDIUM"`).
    pub risk_level: String,
    /// Machine-readable risk indicators attached to the alert.
    pub risk_flags: Vec<String>,
    /// Human-readable alert summary.
    pub summary: String,
}

/// Cross-session synchronization event for notification read/dismiss state changes.
#[derive(Debug, Clone)]
pub struct NotificationSyncEvent {
    /// Synchronization action name (for example `"READ"`, `"READ_ALL"`, or `"DISMISS"`).
    pub action: String,
    /// Optional target notification ID when the action applies to a single item.
    pub notification_id: Option<String>,
}

/// Unified stream of events produced by the WebSocket real-time client.
#[derive(Debug, Clone)]
pub enum WsRealtimeEvent {
    /// WebSocket connection established or re-established.
    Connected,
    /// WebSocket connection closed or lost.
    Disconnected,
    /// Newly pushed notification entry.
    Notification(NotificationEntry),
    /// Notification state change synchronized from another session.
    NotificationSync(NotificationSyncEvent),
    /// Real-time CRM entity update event.
    CrmEvent(CrmRealtimeEvent),
    /// Updated snapshot of currently online users.
    Presence(Vec<OnlineUserPresence>),
    /// Security anomaly alert for administrators.
    SecurityAlert(SecurityAlertEvent),
    /// Incoming team chat message.
    ChatMessage(crate::chat::ChatMessage),
    /// Team chat metadata or status event.
    ChatEvent(crate::chat::ChatEvent),
}

/// Parses a JSON payload into a `CrmRealtimeEvent`.
pub fn parse_crm_realtime_event(value: &Value) -> CrmRealtimeEvent {
    CrmRealtimeEvent {
        entity: json_text(value, "entity"),
        action: json_text(value, "action"),
        entity_ref: json_text(value, "entityRef"),
        actor_username: json_text(value, "actorUsername"),
        summary: json_text(value, "summary"),
    }
}

/// Parses a JSON array of online user presence records, defaulting `session_count` to `1`.
pub fn parse_presence_list(value: &Value) -> Vec<OnlineUserPresence> {
    value
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|item| OnlineUserPresence {
                    username: json_text(item, "username"),
                    display_name: json_text(item, "displayName"),
                    role: json_text(item, "role"),
                    current_page: json_text(item, "currentPage"),
                    session_count: item
                        .get("sessionCount")
                        .and_then(Value::as_u64)
                        .unwrap_or(1) as u32,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parses a JSON payload into a `SecurityAlertEvent`.
pub fn parse_security_alert(value: &Value) -> SecurityAlertEvent {
    let risk_flags = value
        .get("riskFlags")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    SecurityAlertEvent {
        session_id: json_text(value, "sessionId"),
        username: json_text(value, "username"),
        display_name: json_text(value, "displayName"),
        user_role: json_text(value, "userRole"),
        risk_level: json_text(value, "riskLevel"),
        risk_flags,
        summary: json_text(value, "summary"),
    }
}

/// Parses a JSON notification synchronization event, accepting string or numeric IDs.
pub fn parse_notification_sync(value: &Value) -> NotificationSyncEvent {
    let notification_id = match value.get("notificationId") {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    };
    NotificationSyncEvent {
        action: json_text(value, "action"),
        notification_id,
    }
}

/// Maps a presence `page` key (for example `"orders"` or `"chats"`) to a localized label.
///
/// Falls back to `"Corevia"` for unknown page keys.
pub fn localize_presence_page(page: &str) -> &'static str {
    match page {
        "dashboard" => crate::i18n::t("notifications.dashboard"),
        "appearance" => crate::i18n::t("settings.appearance_menu"),
        "orders" => crate::i18n::t("common.deals"),
        "payments" => crate::i18n::t("common.payments"),
        "clients" => crate::i18n::t("common.clients"),
        "products" => crate::i18n::t("common.products"),
        "companies" => crate::i18n::t("common.companies"),
        "documents" => crate::i18n::t("common.documents"),
        "tasks" => crate::i18n::t("common.tasks"),
        "reports" => crate::i18n::t("common.reports_2"),
        "users" => crate::i18n::t("common.users"),
        "audit" => crate::i18n::t("shell.audit"),
        "ai" => crate::i18n::t("notifications.ai_assistant"),
        "chats" => crate::i18n::t("common.chats"),
        "leads" => crate::i18n::t("shell.leads"),
        "quotes" => crate::i18n::t("shell.quotes"),
        "webhooks" => crate::i18n::t("shell.webhooks"),
        "customization" => crate::i18n::t("shell.customization"),
        "scheduler" => crate::i18n::t("shell.scheduler"),
        _ => "Corevia",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn formats_badges_and_unread_subtitles() {
        assert_eq!(badge_text(5), "5");
        assert_eq!(badge_text(120), "99+");
        assert_eq!(unread_subtitle(0), "No new notifications");
        assert_eq!(unread_subtitle(1), "1 unread notification");
        assert_eq!(unread_subtitle(3), "3 unread notifications");
        assert_eq!(unread_subtitle(11), "11 unread notifications");
        assert_eq!(localize_presence_page("chats"), "Chats");
    }

    #[test]
    fn parses_notification_sync_and_security_alert() {
        let sync = parse_notification_sync(&json!({
            "action": "READ",
            "notificationId": 42
        }));
        assert_eq!(sync.action, "READ");
        assert_eq!(sync.notification_id.as_deref(), Some("42"));

        let alert = parse_security_alert(&json!({
            "sessionId": "550e8400-e29b-41d4-a716-446655440000",
            "username": "user1",
            "displayName": "Oleg",
            "userRole": "USER",
            "riskLevel": "HIGH",
            "riskFlags": ["CREDENTIAL_PROBE"],
            "summary": "CREDENTIAL_PROBE: show api key"
        }));
        assert_eq!(alert.username, "user1");
        assert_eq!(alert.risk_flags, vec!["CREDENTIAL_PROBE".to_string()]);
    }
}
