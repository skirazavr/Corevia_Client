use crate::client::ApiClient;
use anyhow::Result;
use corevia_core::platform::{
    parse_client_notes, parse_client_timeline, parse_global_search, parse_user_pins,
    parse_user_sessions, ClientNote, ClientTimelineEntry, GlobalSearchResult, UserPinEntry,
    UserSessionEntry,
};
use reqwest::Method;
use serde_json::json;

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
    pub async fn global_search(&self, query: &str) -> Result<Vec<GlobalSearchResult>> {
        let path = format!("/api/search?q={}", encode_q(query.trim()));
        let value = self.send_authenticated(Method::GET, &path, None).await?;
        Ok(parse_global_search(&value))
    }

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

    pub async fn client_timeline(&self, client_id: i64) -> Result<Vec<ClientTimelineEntry>> {
        let path = format!("/api/clients/{client_id}/timeline");
        let value = self.send_authenticated(Method::GET, &path, None).await?;
        Ok(parse_client_timeline(&value))
    }

    pub async fn client_notes(&self, client_id: i64) -> Result<Vec<ClientNote>> {
        let path = format!("/api/clients/{client_id}/notes");
        let value = self.send_authenticated(Method::GET, &path, None).await?;
        Ok(parse_client_notes(&value))
    }

    pub async fn add_client_note(&self, client_id: i64, content: &str) -> Result<()> {
        let path = format!("/api/clients/{client_id}/notes");
        let body = json!({ "content": content });
        let _ = self
            .send_authenticated(Method::POST, &path, Some(body))
            .await?;
        Ok(())
    }

    pub async fn account_sessions(&self) -> Result<Vec<UserSessionEntry>> {
        let value = self
            .send_authenticated(Method::GET, "/api/account/sessions", None)
            .await?;
        Ok(parse_user_sessions(&value))
    }

    pub async fn revoke_session(&self, session_id: &str) -> Result<()> {
        let path = format!("/api/account/sessions/{session_id}");
        let _ = self.send_authenticated(Method::DELETE, &path, None).await?;
        Ok(())
    }

    pub async fn revoke_other_sessions(&self) -> Result<()> {
        let _ = self
            .send_authenticated(Method::DELETE, "/api/account/sessions/others", None)
            .await?;
        Ok(())
    }

    pub async fn list_pins(&self) -> Result<Vec<UserPinEntry>> {
        let value = self
            .send_authenticated(Method::GET, "/api/pins", None)
            .await?;
        Ok(parse_user_pins(&value))
    }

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
}
