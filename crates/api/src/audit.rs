//! Audit log retrieval endpoints on `ApiClient`.
//!
//! Queries the backend audit trail (`GET /api/audit`) with optional entity-type
//! and search-text filters and parses the response into `corevia_core::audit::AuditEntry`
//! records.

use crate::client::ApiClient;
use anyhow::Result;
use corevia_core::audit::{parse_audit_events, AuditEntry};
use corevia_core::pagination::{parse_page, PageResult};
use reqwest::Method;

impl ApiClient {
    /// Lists audit trail events via `GET /api/audit`.
    ///
    /// Trims optional `entity_type` and `search` filters, omitting blank values.
    /// Spaces in `search` are encoded as `%20` before building the query string,
    /// and the JSON payload is parsed with `parse_audit_events`.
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

    /// Lists a server-paginated slice of audit trail events via `GET /api/audit/page` (1-based `page`).
    pub async fn list_audit_events_page(
        &self,
        entity_type: Option<&str>,
        search: Option<&str>,
        page: usize,
        size: usize,
    ) -> Result<PageResult<AuditEntry>> {
        let mut params: Vec<String> = vec![
            format!("page={}", page.max(1)),
            format!("size={}", size.max(1)),
        ];
        if let Some(et) = entity_type.filter(|s| !s.trim().is_empty()) {
            params.push(format!("entityType={}", et.trim()));
        }
        if let Some(q) = search.filter(|s| !s.trim().is_empty()) {
            params.push(format!("search={}", q.trim().replace(' ', "%20")));
        }

        let path = format!("/api/audit/page?{}", params.join("&"));
        let value = self.send_authenticated(Method::GET, &path, None).await?;
        Ok(parse_page(&value, parse_audit_events))
    }

    /// Verifies the server-side SHA-256 hash chain on `audit_events` (`GET /api/audit/verify`).
    pub async fn verify_audit_integrity(&self) -> Result<(bool, usize, Option<i64>)> {
        let value = self
            .send_authenticated(Method::GET, "/api/audit/verify", None)
            .await?;
        let valid = value.get("valid").and_then(|v| v.as_bool()).unwrap_or(false);
        let checked = value
            .get("checkedCount")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize;
        let broken = value.get("brokenEventId").and_then(|v| v.as_i64());
        Ok((valid, checked, broken))
    }
}
