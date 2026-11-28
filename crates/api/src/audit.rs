use crate::client::ApiClient;
use anyhow::Result;
use corevia_core::audit::{parse_audit_events, AuditEntry};
use reqwest::Method;

impl ApiClient {
    pub async fn list_audit_events(
        &self,
        entity_type: Option<&str>,
        search: Option<&str>,
    ) -> Result<Vec<AuditEntry>> {
        let mut params: Vec<String> = Vec::new();
        if let Some(et) = entity_type.filter(|s| !s.trim().is_empty()) {
            params.push(format!("entityType={}", et.trim()));
        }
        if let Some(q) = search.filter(|s| !s.trim().is_empty()) {
            params.push(format!("search={}", q.trim().replace(' ', "%20")));
        }

        let path = if params.is_empty() {
            "/api/audit".to_string()
        } else {
            format!("/api/audit?{}", params.join("&"))
        };

        let value = self.send_authenticated(Method::GET, &path, None).await?;
        Ok(parse_audit_events(&value))
    }
}
