//! Generated and stored document listing and binary download endpoints on `ApiClient`.
//!
//! Fetches document metadata via GraphQL (`DOCUMENTS_QUERY`) and downloads
//! document files from either relative backend paths or absolute URLs.

use crate::client::{describe_http_error, ApiClient};
use anyhow::{anyhow, Result};
use corevia_core::documents::{parse_documents, DocumentEntry};
use serde_json::json;

/// GraphQL query selecting all metadata fields for stored documents.
const DOCUMENTS_QUERY: &str = "query { documents { id category type name fileName clientId clientName companyName orderId orderNumber createdAt updatedAt url } }";

impl ApiClient {
    /// Lists available documents via GraphQL `DOCUMENTS_QUERY` and parses the
    /// result into `DocumentEntry` values.
    pub async fn documents(&self) -> Result<Vec<DocumentEntry>> {
        let data = self.graphql(DOCUMENTS_QUERY, json!({})).await?;
        parse_documents(&data).map_err(|msg| anyhow!("{msg}"))
    }

    /// Downloads raw document bytes from `url`.
    ///
    /// Rejects empty or placeholder `"#"` links with a localized error. Relative
    /// paths are resolved against `self.base_url`, while `http://` and
    /// `https://` URLs are requested directly; non-2xx responses are mapped
    /// through `describe_http_error`.
    pub async fn download_document(&self, url: &str) -> Result<Vec<u8>> {
        if url.is_empty() || url == "#" {
            return Err(anyhow!("{}", corevia_core::i18n::t("documents.document_link_is_missing")));
        }

        let target = if url.starts_with("http://") || url.starts_with("https://") {
            url.to_string()
        } else {
            format!("{}{}", self.base_url, url)
        };

        let client = self.client()?;
        let response = self.dispatch(client.get(target)).await?;
        let status = response.status();

        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(describe_http_error(status.as_u16(), &body));
        }

        Ok(response.bytes().await?.to_vec())
    }
}
