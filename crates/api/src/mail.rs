//! SMTP mail configuration, delivery logs, and public client portal / email action endpoints.

use crate::client::ApiClient;
use anyhow::Result;
use corevia_core::mail::{
    EmailLogEntry, MailSettings, PortalLinkResponse, UpdateMailSettingsInput,
};
use reqwest::Method;
use serde_json::json;

impl ApiClient {
    /// Fetches persisted SMTP mail configuration via `GET /api/admin/mail/settings`.
    pub async fn mail_get_settings(&self) -> Result<MailSettings> {
        let value = self
            .send_authenticated(Method::GET, "/api/admin/mail/settings", None)
            .await?;
        Ok(serde_json::from_value(value)?)
    }

    /// Updates SMTP mail configuration via `PUT /api/admin/mail/settings`.
    pub async fn mail_save_settings(
        &self,
        input: &UpdateMailSettingsInput,
    ) -> Result<MailSettings> {
        let body = serde_json::to_value(input)?;
        let value = self
            .send_authenticated(Method::PUT, "/api/admin/mail/settings", Some(body))
            .await?;
        Ok(serde_json::from_value(value)?)
    }

    /// Sends a test HTML email via `POST /api/admin/mail/test`.
    pub async fn mail_send_test(&self, recipient_email: &str) -> Result<EmailLogEntry> {
        let body = json!({ "recipientEmail": recipient_email.trim() });
        let value = self
            .send_authenticated(Method::POST, "/api/admin/mail/test", Some(body))
            .await?;
        Ok(serde_json::from_value(value)?)
    }

    /// Fetches recent outbound email delivery logs via `GET /api/admin/mail/logs`.
    pub async fn mail_list_logs(&self, limit: usize) -> Result<Vec<EmailLogEntry>> {
        let path = format!("/api/admin/mail/logs?limit={}", limit.clamp(1, 200));
        let value = self.send_authenticated(Method::GET, &path, None).await?;
        Ok(serde_json::from_value(value)?)
    }

    /// Generates or retrieves a public client portal link for a quote via `POST /api/quotes/{id}/portal-link`.
    pub async fn quote_portal_link(&self, quote_id: i64) -> Result<PortalLinkResponse> {
        let path = format!("/api/quotes/{quote_id}/portal-link");
        let value = self.send_authenticated(Method::POST, &path, None).await?;
        Ok(serde_json::from_value(value)?)
    }

    /// Sends a commercial quote HTML email with a portal link via `POST /api/quotes/{id}/send-email`.
    pub async fn quote_send_email(
        &self,
        quote_id: i64,
        recipient_override: Option<&str>,
    ) -> Result<EmailLogEntry> {
        let path = format!("/api/quotes/{quote_id}/send-email");
        let body = recipient_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|email| json!({ "recipientEmail": email }));
        let value = self.send_authenticated(Method::POST, &path, body).await?;
        Ok(serde_json::from_value(value)?)
    }

    /// Generates or retrieves a public client portal link for an order via `POST /api/orders/{id}/portal-link`.
    pub async fn order_portal_link(&self, order_id: i64) -> Result<PortalLinkResponse> {
        let path = format!("/api/orders/{order_id}/portal-link");
        let value = self.send_authenticated(Method::POST, &path, None).await?;
        Ok(serde_json::from_value(value)?)
    }

    /// Sends a payment reminder HTML email for an unpaid invoice via `POST /api/payments/invoices/{id}/send-reminder`.
    pub async fn invoice_send_reminder(
        &self,
        invoice_id: i64,
        recipient_override: Option<&str>,
    ) -> Result<EmailLogEntry> {
        let path = format!("/api/payments/invoices/{invoice_id}/send-reminder");
        let body = recipient_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|email| json!({ "recipientEmail": email }));
        let value = self.send_authenticated(Method::POST, &path, body).await?;
        Ok(serde_json::from_value(value)?)
    }
}
