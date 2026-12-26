//! CRM growth, quoting, webhook/API-key administration, and bulk import
//! endpoints on `ApiClient`.
//!
//! Covers four backend feature areas under `/api/leads*`, `/api/quotes*`,
//! `/api/admin/webhooks/*`, and `/api/import/*`, using `corevia_core::growth`
//! DTOs directly with `reqwest` JSON and multipart serialization.

use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::growth::{
    ApiKeyCreated, ApiKeySummary, CreateLeadInput, CreateQuoteInput, ImportResult, LeadEntry,
    PipelineSummary, QuoteEntry, RabbitMqOverview, RabbitMqReplayResult, RetryOutboxResult,
    WebhookDeliverySummary, WebhookSubscriptionCreated, WebhookSubscriptionSummary,
};
use corevia_core::pagination::PageResult;
use reqwest::header::ACCEPT;
use reqwest::multipart::{Form, Part};
use serde_json::json;

impl ApiClient {
    // ── Leads & Pipeline ───────────────────────────────────────────────

    /// Lists all CRM leads via `GET /api/leads`.
    pub async fn list_leads(&self) -> Result<Vec<LeadEntry>> {
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/leads", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<Vec<LeadEntry>>().await?)
    }

    /// Lists a server-paginated slice of CRM leads via `GET /api/leads/page` (1-based `page`).
    pub async fn list_leads_page(
        &self,
        stage: Option<&str>,
        q: Option<&str>,
        page: usize,
        size: usize,
    ) -> Result<PageResult<LeadEntry>> {
        let mut params = vec![
            format!("page={}", page.max(1)),
            format!("size={}", size.max(1)),
        ];
        if let Some(s) = stage.filter(|v| !v.trim().is_empty()) {
            params.push(format!("stage={}", s.trim()));
        }
        if let Some(query) = q.filter(|v| !v.trim().is_empty()) {
            params.push(format!("q={}", query.trim().replace(' ', "%20")));
        }
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/leads/page?{}", self.base_url, params.join("&")))
                    .header(ACCEPT, "application/json"),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<PageResult<LeadEntry>>().await?)
    }

    /// Lists a server-paginated slice of commercial quotes via `GET /api/quotes/page` (1-based `page`).
    pub async fn list_quotes_page(
        &self,
        status: Option<&str>,
        client_id: Option<i64>,
        q: Option<&str>,
        page: usize,
        size: usize,
    ) -> Result<PageResult<QuoteEntry>> {
        let mut params = vec![
            format!("page={}", page.max(1)),
            format!("size={}", size.max(1)),
        ];
        if let Some(s) = status.filter(|v| !v.trim().is_empty()) {
            params.push(format!("status={}", s.trim()));
        }
        if let Some(cid) = client_id {
            params.push(format!("clientId={cid}"));
        }
        if let Some(query) = q.filter(|v| !v.trim().is_empty()) {
            params.push(format!("q={}", query.trim().replace(' ', "%20")));
        }
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/quotes/page?{}", self.base_url, params.join("&")))
                    .header(ACCEPT, "application/json"),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<PageResult<QuoteEntry>>().await?)
    }

    /// Lists a server-paginated slice of webhook deliveries via
    /// `GET /api/admin/webhooks/deliveries/page` (1-based `page`).
    pub async fn list_webhook_deliveries_page(
        &self,
        status: Option<&str>,
        page: usize,
        size: usize,
    ) -> Result<PageResult<WebhookDeliverySummary>> {
        let mut params = vec![
            format!("page={}", page.max(1)),
            format!("size={}", size.max(1)),
        ];
        if let Some(s) = status.filter(|v| !v.trim().is_empty()) {
            params.push(format!("status={}", s.trim()));
        }
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .get(format!(
                        "{}/api/admin/webhooks/deliveries/page?{}",
                        self.base_url,
                        params.join("&")
                    ))
                    .header(ACCEPT, "application/json"),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<PageResult<WebhookDeliverySummary>>().await?)
    }

    /// Fetches aggregated lead pipeline stage counts and values via
    /// `GET /api/leads/pipeline`.
    pub async fn get_pipeline(&self) -> Result<PipelineSummary> {
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/leads/pipeline", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<PipelineSummary>().await?)
    }

    /// Creates a new lead via `POST /api/leads`, returning the HTTP status and
    /// trimmed response body on failure.
    pub async fn create_lead(&self, input: &CreateLeadInput) -> Result<LeadEntry> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/leads", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(input),
            )
            .await?;
        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            return Err(anyhow!("HTTP {status}: {}", text.trim()));
        }
        Ok(resp.json::<LeadEntry>().await?)
    }

    /// Moves lead `id` to `stage` via `PATCH /api/leads/{id}/stage`.
    pub async fn update_lead_stage(&self, id: i64, stage: &str) -> Result<LeadEntry> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .patch(format!("{}/api/leads/{id}/stage", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({ "stage": stage })),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<LeadEntry>().await?)
    }

    /// Converts lead `id` into a client record via `POST /api/leads/{id}/convert`.
    pub async fn convert_lead_to_client(&self, id: i64) -> Result<LeadEntry> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/leads/{id}/convert", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<LeadEntry>().await?)
    }

    /// Deletes lead `id` via `DELETE /api/leads/{id}`.
    pub async fn delete_lead(&self, id: i64) -> Result<()> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .delete(format!("{}/api/leads/{id}", self.base_url))
                    .header(h_name, h_val),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(())
    }

    // ── Commercial Quotes ──────────────────────────────────────────────

    /// Lists commercial quotes via `GET /api/quotes`.
    pub async fn list_quotes(&self) -> Result<Vec<QuoteEntry>> {
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/quotes", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<Vec<QuoteEntry>>().await?)
    }

    /// Creates a commercial quote via `POST /api/quotes`, including the
    /// response body text in non-2xx errors.
    pub async fn create_quote(&self, input: &CreateQuoteInput) -> Result<QuoteEntry> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/quotes", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(input),
            )
            .await?;
        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            return Err(anyhow!("HTTP {status}: {}", text.trim()));
        }
        Ok(resp.json::<QuoteEntry>().await?)
    }

    /// Updates the status of quote `id` via `PATCH /api/quotes/{id}/status`.
    pub async fn update_quote_status(&self, id: i64, status: &str) -> Result<QuoteEntry> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .patch(format!("{}/api/quotes/{id}/status", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({ "status": status })),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<QuoteEntry>().await?)
    }

    /// Converts quote `id` into an order via
    /// `POST /api/quotes/{id}/convert-to-order`.
    pub async fn convert_quote_to_order(&self, id: i64) -> Result<()> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/quotes/{id}/convert-to-order", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val),
            )
            .await?;
        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            return Err(anyhow!("HTTP {status}: {}", text.trim()));
        }
        Ok(())
    }

    /// Deletes quote `id` via `DELETE /api/quotes/{id}`.
    pub async fn delete_quote(&self, id: i64) -> Result<()> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .delete(format!("{}/api/quotes/{id}", self.base_url))
                    .header(h_name, h_val),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(())
    }

    // ── Webhooks & API Keys ────────────────────────────────────────────

    /// Lists admin webhook API keys (masked summaries) via
    /// `GET /api/admin/webhooks/api-keys`.
    pub async fn list_api_keys(&self) -> Result<Vec<ApiKeySummary>> {
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/admin/webhooks/api-keys", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<Vec<ApiKeySummary>>().await?)
    }

    /// Creates a new webhook API key named `name` via
    /// `POST /api/admin/webhooks/api-keys`, returning `ApiKeyCreated` with the
    /// one-time plaintext key.
    pub async fn create_api_key(&self, name: &str) -> Result<ApiKeyCreated> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/admin/webhooks/api-keys", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({ "name": name })),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<ApiKeyCreated>().await?)
    }

    /// Revokes webhook API key `id` via `DELETE /api/admin/webhooks/api-keys/{id}`.
    pub async fn revoke_api_key(&self, id: i64) -> Result<()> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .delete(format!("{}/api/admin/webhooks/api-keys/{id}", self.base_url))
                    .header(h_name, h_val),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(())
    }

    /// Lists configured outbound webhook subscriptions via
    /// `GET /api/admin/webhooks/subscriptions`.
    pub async fn list_webhook_subscriptions(&self) -> Result<Vec<WebhookSubscriptionSummary>> {
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/admin/webhooks/subscriptions", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<Vec<WebhookSubscriptionSummary>>().await?)
    }

    /// Registers a new outbound webhook subscription via
    /// `POST /api/admin/webhooks/subscriptions`, returning
    /// `WebhookSubscriptionCreated` with its one-time signing secret.
    pub async fn create_webhook_subscription(
        &self,
        name: &str,
        target_url: &str,
        events: &str,
    ) -> Result<WebhookSubscriptionCreated> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/admin/webhooks/subscriptions", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({
                        "name": name,
                        "targetUrl": target_url,
                        "events": events,
                    })),
            )
            .await?;
        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            return Err(anyhow!("HTTP {status}: {}", text.trim()));
        }
        Ok(resp.json::<WebhookSubscriptionCreated>().await?)
    }

    /// Deletes webhook subscription `id` via
    /// `DELETE /api/admin/webhooks/subscriptions/{id}`.
    pub async fn delete_webhook_subscription(&self, id: i64) -> Result<()> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .delete(format!(
                        "{}/api/admin/webhooks/subscriptions/{id}",
                        self.base_url
                    ))
                    .header(h_name, h_val),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(())
    }

    /// Lists recent outbound webhook deliveries via `GET /api/admin/webhooks/deliveries`.
    pub async fn list_webhook_deliveries(&self) -> Result<Vec<WebhookDeliverySummary>> {
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/admin/webhooks/deliveries", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<Vec<WebhookDeliverySummary>>().await?)
    }

    /// Sends a test webhook event for subscription `id` via
    /// `POST /api/admin/webhooks/subscriptions/{id}/test`.
    pub async fn test_webhook_subscription(&self, id: i64) -> Result<WebhookDeliverySummary> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .post(format!(
                        "{}/api/admin/webhooks/subscriptions/{id}/test",
                        self.base_url
                    ))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<WebhookDeliverySummary>().await?)
    }

    /// Retries a failed outbound webhook delivery via
    /// `POST /api/admin/webhooks/deliveries/{id}/retry`.
    pub async fn retry_webhook_delivery(&self, id: i64) -> Result<WebhookDeliverySummary> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .post(format!(
                        "{}/api/admin/webhooks/deliveries/{id}/retry",
                        self.base_url
                    ))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<WebhookDeliverySummary>().await?)
    }

    /// Fetches the documented outbound webhook event catalog via
    /// `GET /api/admin/webhooks/events`.
    pub async fn get_webhook_event_catalog(
        &self,
    ) -> Result<corevia_core::growth::WebhookEventCatalog> {
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/admin/webhooks/events", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<corevia_core::growth::WebhookEventCatalog>().await?)
    }

    // ── RabbitMQ & DLQ Administration ─────────────────────────────────

    /// Fetches RabbitMQ queue depths and transactional outbox stats via
    /// `GET /api/admin/rabbitmq/overview`.
    pub async fn get_rabbitmq_overview(&self) -> Result<RabbitMqOverview> {
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/admin/rabbitmq/overview", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<RabbitMqOverview>().await?)
    }

    /// Replays up to `limit` messages from an allowlisted DLQ back to its primary exchange via
    /// `POST /api/admin/rabbitmq/dlq/{queue}/replay`.
    pub async fn replay_rabbitmq_dlq(&self, queue_name: &str, limit: i32) -> Result<RabbitMqReplayResult> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .post(format!(
                        "{}/api/admin/rabbitmq/dlq/{queue_name}/replay?limit={limit}",
                        self.base_url
                    ))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<RabbitMqReplayResult>().await?)
    }

    /// Purges an allowlisted DLQ via `DELETE /api/admin/rabbitmq/dlq/{queue}`.
    pub async fn purge_rabbitmq_dlq(&self, queue_name: &str) -> Result<()> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .delete(format!(
                        "{}/api/admin/rabbitmq/dlq/{queue_name}",
                        self.base_url
                    ))
                    .header(h_name, h_val),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(())
    }

    /// Resets failed transactional outbox rows back to `NEW` via
    /// `POST /api/admin/rabbitmq/outbox/retry-failed`.
    pub async fn retry_failed_outbox(&self) -> Result<RetryOutboxResult> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .post(format!(
                        "{}/api/admin/rabbitmq/outbox/retry-failed",
                        self.base_url
                    ))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json::<RetryOutboxResult>().await?)
    }

    // ── CSV / Excel Bulk Import ────────────────────────────────────────

    /// Shared multipart upload helper posting a `"file"` part to `endpoint`
    /// with a CSRF header and decoding `ImportResult`.
    async fn import_file(&self, endpoint: &str, file_name: String, bytes: Vec<u8>) -> Result<ImportResult> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let part = Part::bytes(bytes).file_name(file_name);
        let form = Form::new().part("file", part);
        let resp = self
            .dispatch(
                client
                    .post(format!("{}{endpoint}", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .multipart(form),
            )
            .await?;
        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            return Err(anyhow!("HTTP {status}: {}", text.trim()));
        }
        Ok(resp.json::<ImportResult>().await?)
    }

    /// Bulk-imports clients from a CSV or Excel file via `POST /api/import/clients`.
    pub async fn import_clients_file(&self, file_name: String, bytes: Vec<u8>) -> Result<ImportResult> {
        self.import_file("/api/import/clients", file_name, bytes).await
    }

    /// Bulk-imports products from a CSV or Excel file via `POST /api/import/products`.
    pub async fn import_products_file(&self, file_name: String, bytes: Vec<u8>) -> Result<ImportResult> {
        self.import_file("/api/import/products", file_name, bytes).await
    }

    // ── Cashflow Forecast, Order Margin, Delta Sync, Requisites & Manifests ──

    /// Fetches the 30/60/90-day cashflow forecast via `GET /api/reports/cashflow?days={days}`.
    pub async fn get_cashflow_forecast(
        &self,
        days: i32,
    ) -> Result<corevia_core::growth::CashflowForecastResponse> {
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/reports/cashflow?days={days}", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json().await?)
    }

    /// Fetches real-time profitability & margin for an order via `GET /api/orders/{order_id}/margin`.
    pub async fn get_order_margin(
        &self,
        order_id: i64,
    ) -> Result<corevia_core::growth::OrderMarginResponse> {
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/orders/{order_id}/margin", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json().await?)
    }

    /// Fetches lightweight delta-sync counts since an optional ISO-8601 timestamp via `GET /api/sync/delta`.
    pub async fn get_delta_sync(
        &self,
        since: Option<&str>,
    ) -> Result<corevia_core::growth::DeltaSyncResponse> {
        let client = self.client()?;
        let url = match since {
            Some(ts) if !ts.is_empty() => format!("{}/api/sync/delta?since={ts}", self.base_url),
            _ => format!("{}/api/sync/delta", self.base_url),
        };
        let resp = self
            .dispatch(client.get(url).header(ACCEPT, "application/json"))
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json().await?)
    }

    /// Extracts company requisites from pasted/OCR text via `POST /api/ai/extract-requisites`.
    pub async fn extract_requisites(
        &self,
        raw_text: &str,
    ) -> Result<corevia_core::growth::ExtractedRequisitesResponse> {
        let (h_name, h_val) = self.csrf_header().await?;
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/ai/extract-requisites", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&serde_json::json!({ "rawText": raw_text })),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json().await?)
    }

    /// Lists curated webhook integration manifests via `GET /api/webhooks/manifests`.
    pub async fn list_webhook_manifests(
        &self,
    ) -> Result<Vec<corevia_core::growth::WebhookAppManifest>> {
        let client = self.client()?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/webhooks/manifests", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("HTTP {}", resp.status().as_u16()));
        }
        Ok(resp.json().await?)
    }
}
