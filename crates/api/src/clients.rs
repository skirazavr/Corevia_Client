//! Customer (client), agreement, advance balance, and client-order endpoints on `ApiClient`.
//!
//! Combines GraphQL queries (`CLIENTS_QUERY`, `CLIENT_ORDERS_QUERY`) with
//! authenticated REST endpoints under `/api/clients/*` and `/api/payments/clients/*`,
//! validating payloads and translating server errors through `corevia_core::clients`.

use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::clients::{
    build_agreement_payload, build_client_payload, parse_agreement, parse_client,
    parse_client_advance_rest, parse_client_agreements, parse_client_orders, parse_clients,
    translate_client_error, AgreementFormInput, ClientAgreementEntry, ClientEntry, ClientFormInput,
    ClientOrderEntry,
};
use corevia_core::pagination::{parse_page, PageResult};
use reqwest::Method;
use serde_json::{json, Value};

/// GraphQL query selecting all client directory fields.
const CLIENTS_QUERY: &str = "query { clients { id name vatId registrationNumber country address email phone signatory createdAt updatedAt } }";
/// GraphQL query fetching a server-paginated slice of clients.
const CLIENT_PAGE_QUERY: &str = "query ClientPage($search: String, $field: String, $sort: String, $page: Int) { clientPage(search: $search, field: $field, sort: $sort, page: $page) { content { id name vatId registrationNumber country address email phone signatory createdAt updatedAt } totalElements totalPages currentPage size } }";
/// GraphQL query fetching order summaries belonging to a single client ID.
const CLIENT_ORDERS_QUERY: &str = "query ClientOrders($id: ID!) { client(id: $id) { id orders { id orderNumber status totalAmount createdAt } } }";
/// Composite GraphQL query loading a client's EUR advance, agreements, and orders in 1 round trip.
const CLIENT_DETAILS_BUNDLE_QUERY: &str = "query ClientDetailsBundle($id: ID!) { clientAdvance(clientId: $id, currency: \"EUR\") { advanceAmount } agreements(clientId: $id) { id clientId companyId agreementNumber agreementDate fileName createdAt updatedAt } client(id: $id) { id orders { id orderNumber status totalAmount createdAt } } }";

impl ApiClient {
    /// Lists all clients via GraphQL `CLIENTS_QUERY`, mapping errors through
    /// `translate_client_error`.
    pub async fn clients(&self) -> Result<Vec<ClientEntry>> {
        let data = self
            .graphql(CLIENTS_QUERY, json!({}))
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(parse_clients(&data))
    }

    /// Fetches a server-paginated slice of clients via GraphQL `clientPage` (1-based `page`).
    pub async fn clients_page(
        &self,
        search: Option<&str>,
        field: Option<&str>,
        sort: Option<&str>,
        page: usize,
    ) -> Result<PageResult<ClientEntry>> {
        let data = self
            .graphql(
                CLIENT_PAGE_QUERY,
                json!({
                    "search": search.filter(|s| !s.trim().is_empty()),
                    "field": field.filter(|s| !s.trim().is_empty()),
                    "sort": sort.filter(|s| !s.trim().is_empty()),
                    "page": page.max(1) as i64,
                }),
            )
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        let page_val = data.get("clientPage").unwrap_or(&Value::Null);
        Ok(parse_page(page_val, |arr| {
            arr.as_array()
                .map(|list| list.iter().map(parse_client).collect())
                .unwrap_or_default()
        }))
    }

    /// Validates `input` with `build_client_payload` and creates a client via
    /// `POST /api/clients`.
    pub async fn create_client(&self, input: &ClientFormInput) -> Result<ClientEntry> {
        let payload = build_client_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        let value = self
            .send_authenticated(Method::POST, "/api/clients", Some(payload))
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(parse_client(&value))
    }

    /// Validates `input` with `build_client_payload` and updates client `id` via
    /// `PUT /api/clients/{id}`.
    pub async fn update_client(&self, id: &str, input: &ClientFormInput) -> Result<ClientEntry> {
        let payload = build_client_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        let value = self
            .send_authenticated(Method::PUT, &format!("/api/clients/{id}"), Some(payload))
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(parse_client(&value))
    }

    /// Deletes client `id` via `DELETE /api/clients/{id}`.
    pub async fn delete_client(&self, id: &str) -> Result<()> {
        self.send_authenticated(Method::DELETE, &format!("/api/clients/{id}"), None)
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(())
    }

    /// Queries a client's unallocated advance balance in EUR via
    /// `GET /api/payments/clients/{client_id}/advance?currency=EUR`.
    pub async fn client_advance_eur(&self, client_id: &str) -> Result<f64> {
        let value = self
            .send_authenticated(
                Method::GET,
                &format!("/api/payments/clients/{client_id}/advance?currency=EUR"),
                None,
            )
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(parse_client_advance_rest(&value))
    }

    /// Lists agreements attached to `client_id` via
    /// `GET /api/clients/{client_id}/agreements`.
    pub async fn client_agreements(&self, client_id: &str) -> Result<Vec<ClientAgreementEntry>> {
        let value = self
            .send_authenticated(
                Method::GET,
                &format!("/api/clients/{client_id}/agreements"),
                None,
            )
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(parse_client_agreements(&value))
    }

    /// Fetches orders associated with `client_id` via GraphQL `CLIENT_ORDERS_QUERY`.
    pub async fn client_orders(&self, client_id: &str) -> Result<Vec<ClientOrderEntry>> {
        let data = self
            .graphql(CLIENT_ORDERS_QUERY, json!({ "id": client_id }))
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(parse_client_orders(&data))
    }

    /// Fetches a client's EUR advance balance, agreements, and order summaries in a single
    /// composite GraphQL round trip.
    pub async fn client_details_bundle(
        &self,
        client_id: &str,
    ) -> Result<(f64, Vec<ClientAgreementEntry>, Vec<ClientOrderEntry>)> {
        let data = self
            .graphql(CLIENT_DETAILS_BUNDLE_QUERY, json!({ "id": client_id }))
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        let advance = data
            .get("clientAdvance")
            .map(parse_client_advance_rest)
            .unwrap_or(0.0);
        let agreements = data
            .get("agreements")
            .map(parse_client_agreements)
            .unwrap_or_default();
        let orders = parse_client_orders(&data);
        Ok((advance, agreements, orders))
    }

    /// Validates `input` with `build_agreement_payload` and creates a new
    /// agreement for `client_id` via `POST /api/clients/{client_id}/agreements`.
    pub async fn create_client_agreement(
        &self,
        client_id: &str,
        input: &AgreementFormInput,
    ) -> Result<ClientAgreementEntry> {
        let payload = build_agreement_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        let value = self
            .send_authenticated(
                Method::POST,
                &format!("/api/clients/{client_id}/agreements"),
                Some(payload),
            )
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(parse_agreement(&value))
    }
}
