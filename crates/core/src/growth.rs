//! Growth CRM domain models: leads pipeline, commercial quotes, API keys, webhooks, and imports.
//!
//! These serde-derived DTOs mirror the backend REST contracts for `/api/leads`, `/api/quotes`,
//! `/api/webhooks`, and CSV/XLSX import endpoints, along with stage/status localization and
//! pipeline progression helpers.

use serde::{Deserialize, Serialize};

/// Canonical ordered lead pipeline stage codes supported by the backend.
pub const LEAD_STAGES: [&str; 6] = [
    "NEW",
    "QUALIFIED",
    "PROPOSAL",
    "NEGOTIATION",
    "WON",
    "LOST",
];

/// Canonical commercial quote lifecycle status codes.
pub const QUOTE_STATUSES: [&str; 5] = [
    "DRAFT",
    "SENT",
    "ACCEPTED",
    "REJECTED",
    "EXPIRED",
];

/// Sales lead / opportunity record returned by the leads API.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeadEntry {
    /// Numeric database identifier of the lead.
    pub id: i64,
    /// Short title or summary of the opportunity.
    #[serde(default)]
    pub title: String,
    /// Primary contact person name, if provided.
    #[serde(default)]
    pub contact_name: Option<String>,
    /// Prospect organization name, if provided.
    #[serde(default)]
    pub company_name: Option<String>,
    /// Contact email address.
    #[serde(default)]
    pub email: Option<String>,
    /// Contact phone number.
    #[serde(default)]
    pub phone: Option<String>,
    /// Acquisition channel or webhook source label.
    #[serde(default)]
    pub source: Option<String>,
    /// Current pipeline stage code (one of `LEAD_STAGES`).
    #[serde(default)]
    pub stage: String,
    /// Estimated monetary value of the lead.
    #[serde(default)]
    pub expected_value: f64,
    /// ISO currency code (e.g. `"EUR"`).
    #[serde(default)]
    pub currency: String,
    /// Optional free-form sales notes.
    #[serde(default)]
    pub notes: Option<String>,
    /// Username of the assigned owner, if any.
    #[serde(default)]
    pub assigned_to_username: Option<String>,
    /// ID of the CRM client created when this lead was converted, if converted.
    #[serde(default)]
    pub converted_client_id: Option<i64>,
    /// Creation timestamp string.
    #[serde(default)]
    pub created_at: String,
}

/// Aggregated lead count and expected value for a single pipeline stage.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageSummary {
    /// Pipeline stage code.
    #[serde(default)]
    pub stage: String,
    /// Number of leads currently in this stage.
    #[serde(default)]
    pub count: u64,
    /// Sum of `expected_value` across leads in this stage.
    #[serde(default)]
    pub total_value: f64,
}

/// Overall sales pipeline KPI summary returned by the backend.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineSummary {
    /// Total number of leads across all stages.
    #[serde(default)]
    pub total_leads: u64,
    /// Combined expected monetary value across all leads.
    #[serde(default)]
    pub total_value: f64,
    /// Share of leads converted/won (expressed as a percentage or ratio from the backend).
    #[serde(default)]
    pub conversion_rate: f64,
    /// Per-stage breakdown ordered by pipeline progression.
    #[serde(default)]
    pub stages: Vec<StageSummary>,
}

/// Request payload for creating a new lead via `POST /api/leads`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateLeadInput {
    /// Short title describing the lead.
    pub title: String,
    /// Optional primary contact name.
    pub contact_name: Option<String>,
    /// Optional prospect company name.
    pub company_name: Option<String>,
    /// Optional contact email.
    pub email: Option<String>,
    /// Optional contact phone.
    pub phone: Option<String>,
    /// Optional lead source label.
    pub source: Option<String>,
    /// Initial pipeline stage code.
    pub stage: String,
    /// Estimated deal value.
    pub expected_value: f64,
    /// ISO currency code.
    pub currency: String,
    /// Optional notes.
    pub notes: Option<String>,
}

/// Single product line item inside a commercial `QuoteEntry`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteItemEntry {
    /// Unique identifier of the quote item row.
    pub id: i64,
    /// Referenced catalog product ID.
    pub product_id: i64,
    /// Display name of the product at quote time.
    #[serde(default)]
    pub product_name: String,
    /// Quoted quantity.
    #[serde(default)]
    pub quantity: f64,
    /// Unit price before VAT and quote-level discount.
    #[serde(default)]
    pub unit_price: f64,
    /// VAT percentage rate applied to this line.
    #[serde(default)]
    pub vat_rate: f64,
    /// Computed total amount for this line item.
    #[serde(default)]
    pub line_total: f64,
}

/// Commercial proposal / quote record returned by the quotes API.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteEntry {
    /// Unique database identifier of the quote.
    pub id: i64,
    /// Human-readable quote reference number.
    #[serde(default)]
    pub quote_number: String,
    /// Target client ID.
    pub client_id: i64,
    /// Target client display name.
    #[serde(default)]
    pub client_name: String,
    /// Issuing seller company ID.
    pub company_id: i64,
    /// Issuing seller company display name.
    #[serde(default)]
    pub company_name: String,
    /// Lifecycle status code (one of `QUOTE_STATUSES`).
    #[serde(default)]
    pub status: String,
    /// Optional expiration date (`YYYY-MM-DD`).
    #[serde(default)]
    pub valid_until: Option<String>,
    /// ISO currency code.
    #[serde(default)]
    pub currency: String,
    /// Quote-wide discount percentage (`0.0..=100.0`).
    #[serde(default)]
    pub discount_percent: f64,
    /// Subtotal net of VAT.
    #[serde(default)]
    pub net_amount: f64,
    /// Total VAT amount.
    #[serde(default)]
    pub vat_amount: f64,
    /// Grand total payable amount.
    #[serde(default)]
    pub total_amount: f64,
    /// Optional notes or terms attached to the quote.
    #[serde(default)]
    pub notes: Option<String>,
    /// ID of the deal/order created when this quote was converted, if converted.
    #[serde(default)]
    pub converted_order_id: Option<i64>,
    /// Line items included in this quote.
    #[serde(default)]
    pub items: Vec<QuoteItemEntry>,
    /// Creation timestamp string.
    #[serde(default)]
    pub created_at: String,
}

/// Line-item input payload when creating a commercial quote.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateQuoteItemInput {
    /// Catalog product ID.
    pub product_id: i64,
    /// Requested quantity.
    pub quantity: f64,
    /// VAT percentage rate.
    pub vat_rate: f64,
}

/// Request payload for creating a commercial quote via `POST /api/quotes`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateQuoteInput {
    /// Issuing seller company ID.
    pub company_id: i64,
    /// Target client ID.
    pub client_id: i64,
    /// ISO currency code.
    pub currency: String,
    /// Quote-wide discount percentage.
    pub discount_percent: f64,
    /// Optional quote notes.
    pub notes: Option<String>,
    /// Line items to include in the quote.
    pub items: Vec<CreateQuoteItemInput>,
}

/// Summary of an incoming-leads API key (secret material is never returned after creation).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiKeySummary {
    /// Unique identifier of the API key record.
    pub id: i64,
    /// Administrator-assigned label for the key.
    #[serde(default)]
    pub name: String,
    /// Non-secret prefix (e.g. `crv_...`) for identifying the key in the UI.
    #[serde(default)]
    pub key_prefix: String,
    /// Whether the key is currently active (not revoked).
    #[serde(default)]
    pub active: bool,
    /// Timestamp of the last authenticated request using this key, if any.
    #[serde(default)]
    pub last_used_at: Option<String>,
    /// Creation timestamp string.
    #[serde(default)]
    pub created_at: String,
}

/// One-time creation response containing the plaintext API key (`raw_key`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiKeyCreated {
    /// Unique identifier of the created API key.
    pub id: i64,
    /// Administrator-assigned label.
    #[serde(default)]
    pub name: String,
    /// Non-secret key prefix.
    #[serde(default)]
    pub key_prefix: String,
    /// Full plaintext API key, shown once on creation and never stored in plaintext on the server.
    #[serde(default)]
    pub raw_key: String,
}

/// Outgoing webhook subscription metadata.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookSubscriptionSummary {
    /// Unique identifier of the webhook subscription.
    pub id: i64,
    /// Human-readable subscription name.
    #[serde(default)]
    pub name: String,
    /// Destination HTTPS/HTTP endpoint URL.
    #[serde(default)]
    pub target_url: String,
    /// Comma-separated list of subscribed event names.
    #[serde(default)]
    pub events: String,
    /// Whether deliveries are currently enabled.
    #[serde(default)]
    pub active: bool,
    /// Creation timestamp string.
    #[serde(default)]
    pub created_at: String,
}

/// One-time creation response containing the webhook HMAC signing secret (`signing_secret`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookSubscriptionCreated {
    /// Unique identifier of the created subscription.
    pub id: i64,
    /// Human-readable subscription name.
    #[serde(default)]
    pub name: String,
    /// Destination URL.
    #[serde(default)]
    pub target_url: String,
    /// Comma-separated list of subscribed event names.
    #[serde(default)]
    pub events: String,
    /// Plaintext HMAC signing secret (`whsec_*`), returned only at creation time.
    #[serde(default)]
    pub signing_secret: String,
}

/// Summary of a bulk CSV/XLSX import operation returned by the backend.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    /// Number of new records created.
    #[serde(default)]
    pub created: usize,
    /// Number of existing records updated.
    #[serde(default)]
    pub updated: usize,
    /// Number of rows skipped.
    #[serde(default)]
    pub skipped: usize,
    /// Row-level validation or parsing error messages.
    #[serde(default)]
    pub errors: Vec<String>,
}

/// Returns the localized display label for a lead pipeline `stage` code.
///
/// Unrecognized stage codes resolve to `"common.unknown"`.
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

/// Returns the next sequential stage in the active sales pipeline, or `None` for terminal stages.
///
/// Advances `NEW` -> `QUALIFIED` -> `PROPOSAL` -> `NEGOTIATION` -> `WON`. Terminal stages
/// (`WON`, `LOST`) and unknown values return `None`.
pub fn next_lead_stage(stage: &str) -> Option<&'static str> {
    match stage {
        "NEW" => Some("QUALIFIED"),
        "QUALIFIED" => Some("PROPOSAL"),
        "PROPOSAL" => Some("NEGOTIATION"),
        "NEGOTIATION" => Some("WON"),
        _ => None,
    }
}

/// Returns the localized display label for a commercial quote `status` code.
///
/// Unrecognized status codes resolve to `"common.unknown"`.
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
