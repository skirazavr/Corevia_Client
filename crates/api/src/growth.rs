use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::growth::{
    ApiKeyCreated, ApiKeySummary, CreateLeadInput, CreateQuoteInput, ImportResult, LeadEntry,
    PipelineSummary, QuoteEntry, WebhookSubscriptionCreated, WebhookSubscriptionSummary,
};
use reqwest::header::ACCEPT;
use reqwest::multipart::{Form, Part};
use serde_json::json;

impl ApiClient {
    // ── Leads & Pipeline ───────────────────────────────────────────────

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

    // ── CSV / Excel Bulk Import ────────────────────────────────────────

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

    pub async fn import_clients_file(&self, file_name: String, bytes: Vec<u8>) -> Result<ImportResult> {
        self.import_file("/api/import/clients", file_name, bytes).await
    }

    pub async fn import_products_file(&self, file_name: String, bytes: Vec<u8>) -> Result<ImportResult> {
        self.import_file("/api/import/products", file_name, bytes).await
    }
}
