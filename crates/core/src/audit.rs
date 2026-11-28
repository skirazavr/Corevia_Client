use crate::json_util::json_text;
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct AuditEntry {
    pub id: i64,
    pub actor_username: String,
    pub entity_type: String,
    pub action: String,
    pub old_value: String,
    pub new_value: String,
    pub created_at: String,
}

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
