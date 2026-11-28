use serde::{Deserialize, Serialize};

pub const LEAD_STAGES: [&str; 6] = [
    "NEW",
    "QUALIFIED",
    "PROPOSAL",
    "NEGOTIATION",
    "WON",
    "LOST",
];

pub const QUOTE_STATUSES: [&str; 5] = [
    "DRAFT",
    "SENT",
    "ACCEPTED",
    "REJECTED",
    "EXPIRED",
];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeadEntry {
    pub id: i64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub contact_name: Option<String>,
    #[serde(default)]
    pub company_name: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub stage: String,
    #[serde(default)]
    pub expected_value: f64,
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub assigned_to_username: Option<String>,
    #[serde(default)]
    pub converted_client_id: Option<i64>,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageSummary {
    #[serde(default)]
    pub stage: String,
    #[serde(default)]
    pub count: u64,
    #[serde(default)]
    pub total_value: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineSummary {
    #[serde(default)]
    pub total_leads: u64,
    #[serde(default)]
    pub total_value: f64,
    #[serde(default)]
    pub conversion_rate: f64,
    #[serde(default)]
    pub stages: Vec<StageSummary>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateLeadInput {
    pub title: String,
    pub contact_name: Option<String>,
    pub company_name: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub source: Option<String>,
    pub stage: String,
    pub expected_value: f64,
    pub currency: String,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteItemEntry {
    pub id: i64,
    pub product_id: i64,
    #[serde(default)]
    pub product_name: String,
    #[serde(default)]
    pub quantity: f64,
    #[serde(default)]
    pub unit_price: f64,
    #[serde(default)]
    pub vat_rate: f64,
    #[serde(default)]
    pub line_total: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteEntry {
    pub id: i64,
    #[serde(default)]
    pub quote_number: String,
    pub client_id: i64,
    #[serde(default)]
    pub client_name: String,
    pub company_id: i64,
    #[serde(default)]
    pub company_name: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub valid_until: Option<String>,
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub discount_percent: f64,
    #[serde(default)]
    pub net_amount: f64,
    #[serde(default)]
    pub vat_amount: f64,
    #[serde(default)]
    pub total_amount: f64,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub converted_order_id: Option<i64>,
    #[serde(default)]
    pub items: Vec<QuoteItemEntry>,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateQuoteItemInput {
    pub product_id: i64,
    pub quantity: f64,
    pub vat_rate: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateQuoteInput {
    pub company_id: i64,
    pub client_id: i64,
    pub currency: String,
    pub discount_percent: f64,
    pub notes: Option<String>,
    pub items: Vec<CreateQuoteItemInput>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiKeySummary {
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub key_prefix: String,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub last_used_at: Option<String>,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiKeyCreated {
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub key_prefix: String,
    #[serde(default)]
    pub raw_key: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookSubscriptionSummary {
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub target_url: String,
    #[serde(default)]
    pub events: String,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookSubscriptionCreated {
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub target_url: String,
    #[serde(default)]
    pub events: String,
    #[serde(default)]
    pub signing_secret: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    #[serde(default)]
    pub created: usize,
    #[serde(default)]
    pub updated: usize,
    #[serde(default)]
    pub skipped: usize,
    #[serde(default)]
    pub errors: Vec<String>,
}

pub fn lead_stage_label(stage: &str) -> &'static str {
    match stage {
        "NEW" => crate::i18n::t("leads.stage.new"),
        "QUALIFIED" => crate::i18n::t("leads.stage.qualified"),
        "PROPOSAL" => crate::i18n::t("leads.stage.proposal"),
        "NEGOTIATION" => crate::i18n::t("leads.stage.negotiation"),
        "WON" => crate::i18n::t("leads.stage.won"),
        "LOST" => crate::i18n::t("leads.stage.lost"),
        _ => crate::i18n::t("common.unknown"),
    }
}

pub fn next_lead_stage(stage: &str) -> Option<&'static str> {
    match stage {
        "NEW" => Some("QUALIFIED"),
        "QUALIFIED" => Some("PROPOSAL"),
        "PROPOSAL" => Some("NEGOTIATION"),
        "NEGOTIATION" => Some("WON"),
        _ => None,
    }
}

pub fn quote_status_label(status: &str) -> &'static str {
    match status {
        "DRAFT" => crate::i18n::t("quotes.status.draft"),
        "SENT" => crate::i18n::t("quotes.status.sent"),
        "ACCEPTED" => crate::i18n::t("quotes.status.accepted"),
        "REJECTED" => crate::i18n::t("quotes.status.rejected"),
        "EXPIRED" => crate::i18n::t("quotes.status.expired"),
        _ => crate::i18n::t("common.unknown"),
    }
}
