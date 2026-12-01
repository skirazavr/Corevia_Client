//! Own-company legal and banking settings endpoints on `ApiClient`.
//!
//! Queries company profiles via GraphQL (`COMPANIES_QUERY`) and performs CRUD
//! mutations via `/api/company-settings/*`, delegating payload validation and
//! error localization to `corevia_core::companies`.

use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::companies::{
    build_company_payload, parse_companies, parse_company, translate_company_error, CompanyEntry,
    CompanyFormInput,
};
use corevia_core::pagination::{parse_page, PageResult};
use reqwest::Method;
use serde_json::{json, Value};

/// GraphQL query selecting all legal, tax, and banking fields of `companySettings`.
const COMPANIES_QUERY: &str = "query { companySettings { id name registrationNumber vatId registrationAddress phone email bankName bankAccount bankAddress bic signatory country } }";
/// GraphQL query fetching a server-paginated slice of company settings.
const COMPANY_PAGE_QUERY: &str = "query CompanyPage($search: String, $field: String, $sort: String, $page: Int) { companyPage(search: $search, field: $field, sort: $sort, page: $page) { content { id name registrationNumber vatId registrationAddress phone email bankName bankAccount bankAddress bic signatory country } totalElements totalPages currentPage size } }";

impl ApiClient {
    /// Lists configured company settings via GraphQL `COMPANIES_QUERY`.
    pub async fn companies(&self) -> Result<Vec<CompanyEntry>> {
        let data = self
            .graphql(COMPANIES_QUERY, json!({}))
            .await
            .map_err(|e| anyhow!("{}", translate_company_error(&e.to_string())))?;
        Ok(parse_companies(&data))
    }

    /// Fetches a server-paginated slice of companies via GraphQL `companyPage` (1-based `page`).
    pub async fn companies_page(
        &self,
        search: Option<&str>,
        field: Option<&str>,
        sort: Option<&str>,
        page: usize,
    ) -> Result<PageResult<CompanyEntry>> {
        let data = self
            .graphql(
                COMPANY_PAGE_QUERY,
                json!({
                    "search": search.filter(|s| !s.trim().is_empty()),
                    "field": field.filter(|s| !s.trim().is_empty()),
                    "sort": sort.filter(|s| !s.trim().is_empty()),
                    "page": page.max(1) as i64,
                }),
            )
            .await
            .map_err(|e| anyhow!("{}", translate_company_error(&e.to_string())))?;
        let page_val = data.get("companyPage").unwrap_or(&Value::Null);
        Ok(parse_page(page_val, |arr| {
            arr.as_array()
                .map(|list| list.iter().map(parse_company).collect())
                .unwrap_or_default()
        }))
    }

    /// Validates `input` with `build_company_payload` and creates a company
    /// settings record via `POST /api/company-settings`.
    pub async fn create_company(&self, input: &CompanyFormInput) -> Result<CompanyEntry> {
        let payload = build_company_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        let value = self
            .send_authenticated(Method::POST, "/api/company-settings", Some(payload))
            .await
            .map_err(|e| anyhow!("{}", translate_company_error(&e.to_string())))?;
        Ok(parse_company(&value))
    }

    /// Validates `input` with `build_company_payload` and updates company settings
    /// `id` via `PUT /api/company-settings/{id}`.
    pub async fn update_company(
        &self,
        id: &str,
        input: &CompanyFormInput,
    ) -> Result<CompanyEntry> {
        let payload = build_company_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        let value = self
            .send_authenticated(
                Method::PUT,
                &format!("/api/company-settings/{id}"),
                Some(payload),
            )
            .await
            .map_err(|e| anyhow!("{}", translate_company_error(&e.to_string())))?;
        Ok(parse_company(&value))
    }

    /// Deletes company settings record `id` via `DELETE /api/company-settings/{id}`.
    pub async fn delete_company(&self, id: &str) -> Result<()> {
        self.send_authenticated(
            Method::DELETE,
            &format!("/api/company-settings/{id}"),
            None,
        )
        .await
        .map_err(|e| anyhow!("{}", translate_company_error(&e.to_string())))?;
        Ok(())
    }
}
