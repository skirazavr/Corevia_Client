//! SMTP mail configuration, outbound delivery audit log, and client portal link models.

use serde::{Deserialize, Serialize};

/// Persisted SMTP configuration returned by `GET /api/admin/mail/settings`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub configured: bool,
    #[serde(default)]
    pub host: String,
    #[serde(default = "default_smtp_port")]
    pub port: u16,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub has_password: bool,
    #[serde(default)]
    pub from_address: String,
    #[serde(default)]
    pub from_name: String,
    #[serde(default = "default_true")]
    pub starttls: bool,
    #[serde(default)]
    pub ssl_enabled: bool,
    #[serde(default)]
    pub public_base_url: String,
}

fn default_smtp_port() -> u16 {
    587
}

fn default_true() -> bool {
    true
}

/// Request payload for `PUT /api/admin/mail/settings`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateMailSettingsInput {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub username: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    pub clear_password: bool,
    pub from_address: String,
    pub from_name: String,
    pub starttls: bool,
    pub ssl_enabled: bool,
    pub public_base_url: String,
}

/// Outbound HTML email delivery audit entry returned by `/api/admin/mail/logs`, test email,
/// quote email, and payment reminder endpoints.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailLogEntry {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub recipient_email: String,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub template_name: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub error_message: Option<String>,
    #[serde(default)]
    pub entity_type: Option<String>,
    #[serde(default)]
    pub entity_id: Option<i64>,
    #[serde(default)]
    pub sent_by: Option<String>,
    #[serde(default)]
    pub created_at: String,
}

/// Public client portal link returned by quote/order portal-link endpoints.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortalLinkResponse {
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub url: String,
}
