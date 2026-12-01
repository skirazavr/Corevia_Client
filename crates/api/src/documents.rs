//! Generated and stored document listing and binary download endpoints on `ApiClient`.
//!
//! Fetches document metadata via GraphQL (`DOCUMENTS_QUERY`) and downloads
//! document files from either relative backend paths or absolute URLs.

use crate::client::{describe_http_error, ApiClient};
use anyhow::{anyhow, Result};
use corevia_core::documents::{parse_documents, DocumentEntry};
use corevia_core::pagination::{parse_page, PageResult};
use serde_json::{json, Value};

/// GraphQL query selecting all metadata fields for stored documents.
const DOCUMENTS_QUERY: &str = "query { documents { id category type name fileName clientId clientName companyName orderId orderNumber createdAt updatedAt url } }";
/// GraphQL query fetching a server-paginated slice of documents.
const DOCUMENT_PAGE_QUERY: &str = "query DocumentPage($search: String, $category: String, $sort: String, $page: Int, $size: Int) { documentPage(search: $search, category: $category, sort: $sort, page: $page, size: $size) { content { id category type name fileName clientId clientName companyName orderId orderNumber createdAt updatedAt url } totalElements totalPages currentPage size } }";

impl ApiClient {
    /// Lists available documents via GraphQL `DOCUMENTS_QUERY` and parses the
    /// result into `DocumentEntry` values.
    pub async fn documents(&self) -> Result<Vec<DocumentEntry>> {
        let data = self.graphql(DOCUMENTS_QUERY, json!({})).await?;
        parse_documents(&data).map_err(|msg| anyhow!("{msg}"))
    }

    /// Fetches a server-paginated slice of documents via GraphQL `documentPage` (1-based `page`).
    pub async fn documents_page(
        &self,
        search: Option<&str>,
        category: Option<&str>,
        sort: Option<&str>,
        page: usize,
        size: usize,
    ) -> Result<PageResult<DocumentEntry>> {
        let data = self
            .graphql(
                DOCUMENT_PAGE_QUERY,
                json!({
                    "search": search.filter(|s| !s.trim().is_empty()),
                    "category": category.filter(|s| !s.trim().is_empty()),
                    "sort": sort.filter(|s| !s.trim().is_empty()),
                    "page": page.max(1) as i64,
                    "size": size.max(1) as i64,
                }),
            )
            .await?;
        let page_val = data.get("documentPage").unwrap_or(&Value::Null);
        Ok(parse_page(page_val, |arr| {
            parse_documents(&json!({ "documents": arr })).unwrap_or_default()
        }))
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
