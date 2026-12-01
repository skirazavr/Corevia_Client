//! Cross-cutting platform REST operations on `ApiClient`.
//!
//! Covers global command-palette search (`/api/search`), Excel workbook exports (`/api/export/{kind}`),
//! per-client activity timelines and notes (`/api/clients/{id}/timeline|notes`), active account
//! session inspection and revocation (`/api/account/sessions`), and user entity pins (`/api/pins`).

use crate::client::ApiClient;
use anyhow::Result;
use corevia_core::platform::{
    parse_client_notes, parse_client_timeline, parse_database_backups, parse_global_search,
    parse_user_pins, parse_user_sessions, ClientNote, ClientTimelineEntry, DatabaseBackupEntry,
    GlobalSearchResult, UserPinEntry, UserSessionEntry,
};
use reqwest::Method;
use serde_json::json;

/// Percent-encodes UTF-8 bytes of `s` for use as a query-parameter value, keeping RFC 3986
/// unreserved ASCII characters (`A-Z`, `a-z`, `0-9`, `-`, `_`, `.`, `~`) literal.
fn encode_q(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl ApiClient {
    /// Executes a global search (`GET /api/search?q=...`) with the trimmed, percent-encoded `query`.
    pub async fn global_search(&self, query: &str) -> Result<Vec<GlobalSearchResult>> {
        let path = format!("/api/search?q={}", encode_q(query.trim()));
        let value = self.send_authenticated(Method::GET, &path, None).await?;
        Ok(parse_global_search(&value))
    }

    /// Downloads a binary Excel export from `/api/export/{kind}` using the shared session cookie jar.
    ///
    /// Returns a localized `"platform.export_error_http"` error when the server responds with a
    /// non-success HTTP status code.
    pub async fn export_excel(&self, kind: &str) -> Result<Vec<u8>> {
        let path = format!("/api/export/{kind}");
        let client = self.client()?;
        let resp = client
            .get(format!("{}{}", self.base_url(), path))
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow::anyhow!("{}", corevia_core::i18n::tf("platform.export_error_http", &[&resp.status().as_u16().to_string()])));
        }
        Ok(resp.bytes().await?.to_vec())
    }

    /// Fetches the chronological activity timeline for `client_id` (`GET /api/clients/{client_id}/timeline`).
    pub async fn client_timeline(&self, client_id: i64) -> Result<Vec<ClientTimelineEntry>> {
        let path = format!("/api/clients/{client_id}/timeline");
        let value = self.send_authenticated(Method::GET, &path, None).await?;
        Ok(parse_client_timeline(&value))
    }

    /// Lists internal notes attached to `client_id` (`GET /api/clients/{client_id}/notes`).
    pub async fn client_notes(&self, client_id: i64) -> Result<Vec<ClientNote>> {
        let path = format!("/api/clients/{client_id}/notes");
        let value = self.send_authenticated(Method::GET, &path, None).await?;
        Ok(parse_client_notes(&value))
    }

    /// Appends a new note with `content` to `client_id` (`POST /api/clients/{client_id}/notes`).
    pub async fn add_client_note(&self, client_id: i64, content: &str) -> Result<()> {
        let path = format!("/api/clients/{client_id}/notes");
        let body = json!({ "content": content });
        let _ = self
            .send_authenticated(Method::POST, &path, Some(body))
            .await?;
        Ok(())
    }

    /// Lists all active login sessions for the current user (`GET /api/account/sessions`).
    pub async fn account_sessions(&self) -> Result<Vec<UserSessionEntry>> {
        let value = self
            .send_authenticated(Method::GET, "/api/account/sessions", None)
            .await?;
        Ok(parse_user_sessions(&value))
    }

    /// Revokes a specific session identified by `session_id` (`DELETE /api/account/sessions/{session_id}`).
    pub async fn revoke_session(&self, session_id: &str) -> Result<()> {
        let path = format!("/api/account/sessions/{session_id}");
        let _ = self.send_authenticated(Method::DELETE, &path, None).await?;
        Ok(())
    }

    /// Revokes all active sessions for the current user except the current session (`DELETE /api/account/sessions/others`).
    pub async fn revoke_other_sessions(&self) -> Result<()> {
        let _ = self
            .send_authenticated(Method::DELETE, "/api/account/sessions/others", None)
            .await?;
        Ok(())
    }

    /// Lists all entity pins saved by the current user (`GET /api/pins`).
    pub async fn list_pins(&self) -> Result<Vec<UserPinEntry>> {
        let value = self
            .send_authenticated(Method::GET, "/api/pins", None)
            .await?;
        Ok(parse_user_pins(&value))
    }

    /// Toggles a pin for `(entity_type, entity_id)` via `POST /api/pins` and returns the updated pin list.
    pub async fn toggle_pin(
        &self,
        entity_type: &str,
        entity_id: &str,
        title: &str,
        subtitle: &str,
    ) -> Result<Vec<UserPinEntry>> {
        let body = json!({
            "entityType": entity_type,
            "entityId": entity_id,
            "title": title,
            "subtitle": subtitle,
        });
        let value = self
            .send_authenticated(Method::POST, "/api/pins", Some(body))
            .await?;
        Ok(parse_user_pins(&value))
    }

    /// Lists stored PostgreSQL `.dump` backups (`GET /api/admin/backups`).
    pub async fn list_backups(&self) -> Result<Vec<DatabaseBackupEntry>> {
        let value = self
            .send_authenticated(Method::GET, "/api/admin/backups", None)
            .await?;
        Ok(parse_database_backups(&value))
    }

    /// Triggers an immediate PostgreSQL backup (`POST /api/admin/backups`) and returns the new filename.
    pub async fn create_backup(&self) -> Result<String> {
        let value = self
            .send_authenticated(Method::POST, "/api/admin/backups", None)
            .await?;
        Ok(value
            .get("file")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string())
    }

    /// Restores PostgreSQL from a server-stored `.dump` backup (`POST /api/admin/backups/{file}/restore`).
    pub async fn restore_backup(&self, file_name: &str) -> Result<String> {
        let path = format!("/api/admin/backups/{}/restore", encode_q(file_name));
        let value = self
            .send_authenticated(Method::POST, &path, None)
            .await?;
        Ok(value
            .get("file")
            .and_then(|v| v.as_str())
            .unwrap_or(file_name)
            .to_string())
    }

    /// Uploads a local `.dump` file and restores PostgreSQL (`POST /api/admin/backups/restore/upload`).
    pub async fn restore_backup_from_bytes(&self, file_name: String, bytes: Vec<u8>) -> Result<String> {
        let (header_name, header_value) = self.csrf_header().await?;
        let client = self.client()?;
        let part = reqwest::multipart::Part::bytes(bytes).file_name(file_name.clone());
        let form = reqwest::multipart::Form::new().part("file", part);
        let resp = client
            .post(format!("{}/api/admin/backups/restore/upload", self.base_url()))
            .header(header_name, header_value)
            .multipart(form)
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            let detail = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(String::from))
                .unwrap_or(body);
            return Err(anyhow::anyhow!("HTTP {}: {}", status.as_u16(), detail));
        }
        let val: serde_json::Value = resp.json().await?;
        Ok(val
            .get("file")
            .and_then(|v| v.as_str())
            .unwrap_or(&file_name)
            .to_string())
    }
}
