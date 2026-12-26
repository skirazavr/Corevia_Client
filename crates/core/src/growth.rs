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
    /// Unguessable public client portal token, if generated.
    #[serde(default)]
    pub public_token: Option<String>,
    /// Optional feedback left by the client via the public quote portal.
    #[serde(default)]
    pub client_feedback: Option<String>,
    /// Timestamp when the client accepted or declined via the public quote portal.
    #[serde(default)]
    pub client_responded_at: Option<String>,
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
    /// Number of consecutive delivery failures on this subscription.
    #[serde(default)]
    pub consecutive_failures: i32,
    /// Last delivery error summary, if any.
    #[serde(default)]
    pub last_error: Option<String>,
    /// Timestamp of the last successful delivery, if any.
    #[serde(default)]
    pub last_delivery_at: Option<String>,
    /// Creation timestamp string.
    #[serde(default)]
    pub created_at: String,
}

/// Summary of an individual outbound webhook delivery attempt.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookDeliverySummary {
    /// Delivery identifier.
    pub id: i64,
    /// Parent webhook subscription ID.
    pub subscription_id: i64,
    /// Subscription display name.
    #[serde(default)]
    pub subscription_name: String,
    /// Destination URL.
    #[serde(default)]
    pub target_url: String,
    /// CRM event type / routing key.
    #[serde(default)]
    pub event_type: String,
    /// Delivery status (`PENDING`, `DELIVERED`, `RETRYING`, `FAILED`).
    #[serde(default)]
    pub status: String,
    /// Number of attempts executed so far.
    #[serde(default)]
    pub attempt: i32,
    /// Last HTTP status code received, if any.
    #[serde(default)]
    pub http_status: Option<i32>,
    /// Last error summary, if any.
    #[serde(default)]
    pub last_error: Option<String>,
    /// Next scheduled delayed retry timestamp, if retrying.
    #[serde(default)]
    pub next_retry_at: Option<String>,
    /// Creation timestamp.
    #[serde(default)]
    pub created_at: String,
    /// Completion timestamp, if delivered.
    #[serde(default)]
    pub delivered_at: Option<String>,
}

/// Queue telemetry snapshot returned by `GET /api/admin/rabbitmq/overview`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RabbitMqQueueStats {
    /// RabbitMQ queue name.
    #[serde(default)]
    pub name: String,
    /// Number of messages currently queued (`-1` if broker unreachable).
    #[serde(default)]
    pub message_count: i64,
    /// Active consumer count.
    #[serde(default)]
    pub consumer_count: i64,
    /// Whether this queue is an allowlisted dead-letter queue.
    #[serde(default)]
    pub dlq: bool,
    /// Whether this queue is a TTL delayed retry queue.
    #[serde(default)]
    pub retry_queue: bool,
}

/// Transactional outbox counters returned inside `RabbitMqOverview`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutboxStats {
    /// Pending `NEW` outbox rows awaiting broker publish.
    #[serde(default)]
    pub new_count: i64,
    /// Successfully published outbox rows.
    #[serde(default)]
    pub published_count: i64,
    /// Failed outbox rows.
    #[serde(default)]
    pub failed_count: i64,
    /// Creation timestamp of the oldest pending row, if any.
    #[serde(default)]
    pub oldest_pending_at: Option<String>,
}

/// Full RabbitMQ & transactional outbox administrative overview.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RabbitMqOverview {
    /// Whether the RabbitMQ broker responded to queue inspection.
    #[serde(default)]
    pub broker_available: bool,
    /// Whether Quorum Queues are enabled on the backend.
    #[serde(default)]
    pub quorum_queues_enabled: bool,
    /// Whether RabbitMQ STOMP Broker Relay is enabled for WebSockets.
    #[serde(default)]
    pub stomp_relay_enabled: bool,
    /// Transactional outbox counters.
    #[serde(default)]
    pub outbox: OutboxStats,
    /// Monitored primary, retry, and dead-letter queue snapshots.
    #[serde(default)]
    pub queues: Vec<RabbitMqQueueStats>,
}

/// Response from `POST /api/admin/rabbitmq/dlq/{queue}/replay`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RabbitMqReplayResult {
    /// Replayed DLQ name.
    #[serde(default)]
    pub dlq_name: String,
    /// Target exchange.
    #[serde(default)]
    pub target_exchange: String,
    /// Target routing key.
    #[serde(default)]
    pub target_routing_key: String,
    /// Number of replayed messages.
    #[serde(default)]
    pub replayed_count: i32,
}

/// Response from `POST /api/admin/rabbitmq/outbox/retry-failed`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetryOutboxResult {
    /// Number of failed outbox rows reset to `NEW`.
    #[serde(default)]
    pub reset_count: i32,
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

/// Metadata for a single outbound webhook event type returned by `GET /api/admin/webhooks/events`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookEventDescriptor {
    /// Routing key / `X-Corevia-Event` header value.
    #[serde(default)]
    pub event_type: String,
    /// Logical domain category (e.g. `payment`, `invoice`, `security`, `system`).
    #[serde(default)]
    pub category: String,
    /// Human-readable description of when the event is emitted.
    #[serde(default)]
    pub description: String,
    /// Compact sample JSON payload.
    #[serde(default)]
    pub sample_payload: String,
}

/// Self-describing webhook event catalog and signature specification.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookEventCatalog {
    #[serde(default)]
    pub signature_header: String,
    #[serde(default)]
    pub timestamp_header: String,
    #[serde(default)]
    pub event_header: String,
    #[serde(default)]
    pub delivery_header: String,
    #[serde(default)]
    pub signature_algorithm: String,
    #[serde(default)]
    pub retry_schedule: String,
    #[serde(default)]
    pub wildcard_examples: Vec<String>,
    #[serde(default)]
    pub events: Vec<WebhookEventDescriptor>,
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

/// Projected cashflow horizon bucket returned by `GET /api/reports/cashflow`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CashflowHorizon {
    pub days: i32,
    #[serde(default)]
    pub through_date: String,
    #[serde(default)]
    pub expected_order_inflow: f64,
    #[serde(default)]
    pub weighted_quote_inflow: f64,
    #[serde(default)]
    pub overdue_risk: f64,
    #[serde(default)]
    pub net_projected_inflow: f64,
}

/// 30/60/90-day cashflow forecast returned by `GET /api/reports/cashflow`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CashflowForecastResponse {
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub total_unpaid_orders: f64,
    #[serde(default)]
    pub total_open_quotes: f64,
    #[serde(default)]
    pub recent30d_collected: f64,
    #[serde(default)]
    pub horizons: Vec<CashflowHorizon>,
}

/// Deal profitability & margin calculation returned by `GET /api/orders/{id}/margin`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderMarginResponse {
    pub order_id: i64,
    #[serde(default)]
    pub revenue: f64,
    #[serde(default)]
    pub items_cost: f64,
    #[serde(default)]
    pub labor_cost: f64,
    #[serde(default)]
    pub net_profit: f64,
    #[serde(default)]
    pub margin_percent: f64,
    #[serde(default)]
    pub total_minutes: i32,
}

/// Single time-tracking entry on an order (`GET /api/orders/{id}/time-entries`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderTimeEntry {
    pub id: i64,
    pub order_id: i64,
    pub minutes: i32,
    #[serde(default)]
    pub hourly_rate: f64,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub logged_at: String,
}

/// Lightweight delta-sync response returned by `GET /api/sync/delta`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeltaSyncResponse {
    #[serde(default)]
    pub server_time: String,
    #[serde(default)]
    pub since: String,
    #[serde(default)]
    pub changed_counts: std::collections::HashMap<String, i64>,
}

/// Extracted company legal/banking requisites returned by `POST /api/ai/extract-requisites`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedRequisitesResponse {
    #[serde(default)]
    pub company_name: String,
    #[serde(default)]
    pub tax_id: String,
    #[serde(default)]
    pub bank_account: String,
    #[serde(default)]
    pub bic: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub phone: String,
}

/// Curated external integration manifest returned by `GET /api/webhooks/manifests`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookAppManifest {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub recommended_events: Vec<String>,
    #[serde(default)]
    pub sample_target_url: String,
}
