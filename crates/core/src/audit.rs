//! Audit log domain model, JSON parser, and localized label formatters.
//!
//! Represents immutable financial and administrative audit trail records returned by the Corevia
//! backend so the GUI can display actor, target entity, action type, and before/after values in
//! the active UI language.

use crate::json_util::json_text;
use serde_json::Value;

/// A single immutable audit trail entry recorded by the backend.
#[derive(Debug, Clone)]
pub struct AuditEntry {
    /// Unique numeric identifier of the audit event.
    pub id: i64,
    /// Username of the actor who performed the action.
    pub actor_username: String,
    /// Backend entity type code (e.g. `"PAYMENT"`, `"INVOICE"`, `"ORDER"`).
    pub entity_type: String,
    /// Backend action code (e.g. `"CREATED"`, `"PAYMENT_VOIDED"`).
    pub action: String,
    /// Serialized state before the change, or empty if not applicable.
    pub old_value: String,
    /// Serialized state after the change, or empty if not applicable.
    pub new_value: String,
    /// ISO-8601 timestamp string of when the event occurred.
    pub created_at: String,
}

/// Parses a JSON array of audit events into a `Vec<AuditEntry>`.
///
/// Non-array inputs return an empty vector. Missing fields default to `0` for `id` and empty
/// strings for text properties.
pub fn parse_audit_events(value: &Value) -> Vec<AuditEntry> {
    value
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|item| AuditEntry {
                    id: item.get("id").and_then(Value::as_i64).unwrap_or(0),
                    actor_username: json_text(item, "actorUsername"),
                    entity_type: json_text(item, "entityType"),
                    action: json_text(item, "action"),
                    old_value: json_text(item, "oldValue"),
                    new_value: json_text(item, "newValue"),
                    created_at: json_text(item, "createdAt"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Maps a backend audit `entityType` code to a localized display label.
///
/// Normalizes whitespace and ASCII casing before matching; unrecognized codes fall back to the
/// localized `"audit.system"` label.
pub fn localize_audit_entity(entity: &str) -> &'static str {
    match entity.trim().to_ascii_uppercase().as_str() {
        "PAYMENT" => crate::i18n::t("audit.payment"),
        "INVOICE" => crate::i18n::t("payments.invoice"),
        "ORDER" => crate::i18n::t("common.deal"),
        "CLIENT" => crate::i18n::t("common.client_2"),
        "COMPANY" => crate::i18n::t("common.company"),
        "PRODUCT" => crate::i18n::t("products.product"),
        "USER" => crate::i18n::t("settings.user"),
        "TASK" => crate::i18n::t("common.task"),
        "AGREEMENT" => crate::i18n::t("common.contract"),
        _ => crate::i18n::t("audit.system"),
    }
}

/// Maps a backend audit `action` code to a localized display label.
///
/// Normalizes whitespace and ASCII casing before matching; unrecognized actions fall back to the
/// localized `"common.event"` label.
pub fn localize_audit_action(action: &str) -> &'static str {
    match action.trim().to_ascii_uppercase().as_str() {
        "PAYMENT_REGISTERED" => crate::i18n::t("payments.record_payment"),
        "PAYMENT_VOIDED" => crate::i18n::t("audit.payment_void"),
        "ADVANCE_REDEEMED" => crate::i18n::t("audit.advance_redemption"),
        "DUE_DATE_UPDATED" => crate::i18n::t("audit.due_date_change"),
        "CREATED" => crate::i18n::t("audit.create"),
        "UPDATED" => crate::i18n::t("audit.update"),
        "DELETED" => crate::i18n::t("audit.delete"),
        _ => crate::i18n::t("common.event"),
    }
}
