//! Order (deal) lifecycle, invoice/faktura generation, and Excel download endpoints on `ApiClient`.
//!
//! Combines GraphQL queries for listing orders, manager assignees, and order-linked invoices
//! with authenticated REST mutations for creating, updating, closing, cancelling, deleting, and
//! exporting orders. All GraphQL and REST errors are mapped through
//! `corevia_core::orders::translate_order_error` so domain-specific backend error codes become
//! localized user-facing messages.

use crate::client::{describe_http_error, ApiClient};
use anyhow::{anyhow, Result};
use corevia_core::orders::{
    build_create_order_payload, build_update_order_payload, parse_invoice_for_order,
    parse_managers, parse_order, parse_orders, translate_order_error, CreateOrderInput, OrderEntry,
    OrderItemDraft, OrderManagerOption,
};
use corevia_core::pagination::{parse_page, PageResult};
use reqwest::Method;
use serde_json::{json, Value};

/// GraphQL query fetching all orders together with line items and assignee metadata.
const ORDERS_QUERY: &str = "query { orders { id companyId companyName clientId clientName orderNumber status closed netAmount vatAmount totalAmount items { id productId productName productSku productDescription quantity unitPrice vatRate netAmount vatAmount totalAmount } createdAt updatedAt fakturaExists assignedToId assignedToName } }";
/// GraphQL query fetching a server-paginated slice of orders.
const ORDER_PAGE_QUERY: &str = "query OrderPage($search: String, $field: String, $sort: String, $status: String, $page: Int) { orderPage(search: $search, field: $field, sort: $sort, status: $status, page: $page) { content { id companyId companyName clientId clientName orderNumber status closed netAmount vatAmount totalAmount items { id productId productName productSku productDescription quantity unitPrice vatRate netAmount vatAmount totalAmount } createdAt updatedAt fakturaExists assignedToId assignedToName } totalElements totalPages currentPage size } }";
/// GraphQL query fetching users eligible for assignment as order managers.
const MANAGERS_QUERY: &str = "query { users { id username firstName lastName role hasAvatar } }";
/// GraphQL query resolving the invoice ID and number associated with a given `orderId`.
const INVOICE_BY_ORDER_QUERY: &str =
    "query($orderId: ID!) { invoiceByOrder(orderId: $orderId) { id invoiceNumber } }";
/// Composite GraphQL query fetching all reference catalogs required by the Create Order form in a
/// single HTTP round trip instead of 4 separate requests.
const CREATE_ORDER_REFS_QUERY: &str = "query CreateOrderRefs { companySettings { id name registrationNumber vatId registrationAddress phone email bankName bankAccount bankAddress bic signatory country } clients { id name vatId registrationNumber country address email phone signatory createdAt updatedAt } products { id sku name description category unit defaultPrice currency } users { id username firstName lastName role hasAvatar } }";

/// Extracts the `filename=` parameter from an optional `Content-Disposition` header value.
///
/// Strips surrounding quotes and trailing semicolon parameters; returns `fallback` when the
/// header is absent or yields an empty filename.
fn extract_filename(header: Option<&str>, fallback: String) -> String {
    if let Some(raw) = header
        && let Some(pos) = raw.find("filename=") {
            let candidate = raw[pos + 9..]
                .trim()
                .trim_matches('"')
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches('"');
            if !candidate.is_empty() {
                return candidate.to_string();
            }
        }
    fallback
}

impl ApiClient {
    /// Lists all orders accessible to the current user via GraphQL.
    pub async fn orders(&self) -> Result<Vec<OrderEntry>> {
        let data = self
            .graphql(ORDERS_QUERY, json!({}))
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        Ok(parse_orders(&data))
    }

    /// Fetches a server-paginated slice of orders via GraphQL `orderPage` (1-based `page`).
    pub async fn orders_page(
        &self,
        search: Option<&str>,
        field: Option<&str>,
        sort: Option<&str>,
        status: Option<&str>,
        page: usize,
    ) -> Result<PageResult<OrderEntry>> {
        let data = self
            .graphql(
                ORDER_PAGE_QUERY,
                json!({
                    "search": search.filter(|s| !s.trim().is_empty()),
                    "field": field.filter(|s| !s.trim().is_empty()),
                    "sort": sort.filter(|s| !s.trim().is_empty()),
                    "status": status.filter(|s| !s.trim().is_empty()),
                    "page": page.max(1) as i64,
                }),
            )
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        let page_val = data.get("orderPage").unwrap_or(&Value::Null);
        Ok(parse_page(page_val, |arr| {
            arr.as_array()
                .map(|list| list.iter().map(parse_order).collect())
                .unwrap_or_default()
        }))
    }

    /// Fetches all users available as order managers via GraphQL.
    pub async fn order_managers(&self) -> Result<Vec<OrderManagerOption>> {
        let data = self
            .graphql(MANAGERS_QUERY, json!({}))
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        Ok(parse_managers(&data))
    }

    /// Fetches companies, clients, products, and managers for the Create Order form in a single
    /// composite GraphQL request.
    pub async fn create_order_refs(
        &self,
    ) -> Result<(
        Vec<corevia_core::companies::CompanyEntry>,
        Vec<corevia_core::clients::ClientEntry>,
        Vec<corevia_core::products::ProductEntry>,
        Vec<OrderManagerOption>,
    )> {
        let data = self
            .graphql(CREATE_ORDER_REFS_QUERY, json!({}))
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        Ok((
            corevia_core::companies::parse_companies(&data),
            corevia_core::clients::parse_clients(&data),
            corevia_core::products::parse_products(&data),
            parse_managers(&data),
        ))
    }

    /// Creates a new order and immediately generates its corresponding invoice.
    ///
    /// Validates `input` with `build_create_order_payload`, posts to `POST /api/orders`, and then
    /// invokes `POST /api/invoices/from-order/{id}` for the newly created order. Returns the parsed
    /// `OrderEntry` from the creation response once invoice creation succeeds.
    pub async fn create_order_with_invoice(&self, input: &CreateOrderInput) -> Result<OrderEntry> {
        let payload = build_create_order_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        let created = self
            .send_authenticated(Method::POST, "/api/orders", Some(payload))
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        let order = parse_order(&created);

        self.send_authenticated(
            Method::POST,
            &format!("/api/invoices/from-order/{}", order.id),
            None,
        )
        .await
        .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;

        Ok(order)
    }

    /// Replaces the line items on an existing order (`PUT /api/orders/{id}`).
    ///
    /// Validates `items` with `build_update_order_payload` before sending and returns the updated
    /// `OrderEntry`.
    pub async fn update_order(&self, id: &str, items: &[OrderItemDraft]) -> Result<OrderEntry> {
        let payload = build_update_order_payload(items).map_err(|msg| anyhow!("{msg}"))?;
        let value = self
            .send_authenticated(Method::PUT, &format!("/api/orders/{id}"), Some(payload))
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        Ok(parse_order(&value))
    }

    /// Marks the order identified by `id` as closed (`PATCH /api/orders/{id}/close`).
    pub async fn close_order(&self, id: &str) -> Result<OrderEntry> {
        let value = self
            .send_authenticated(Method::PATCH, &format!("/api/orders/{id}/close"), None)
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        Ok(parse_order(&value))
    }

    /// Cancels the order identified by `id` (`POST /api/orders/{id}/cancel`).
    pub async fn cancel_order(&self, id: &str) -> Result<OrderEntry> {
        let value = self
            .send_authenticated(Method::POST, &format!("/api/orders/{id}/cancel"), None)
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        Ok(parse_order(&value))
    }

    /// Permanently deletes the order identified by `id` (`DELETE /api/orders/{id}`).
    pub async fn delete_order(&self, id: &str) -> Result<()> {
        self.send_authenticated(Method::DELETE, &format!("/api/orders/{id}"), None)
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        Ok(())
    }

    /// Generates a VAT invoice (faktura) document for `order_id` (`POST /api/invoices/order/{order_id}/faktura`).
    pub async fn create_faktura(&self, order_id: &str) -> Result<()> {
        self.send_authenticated(
            Method::POST,
            &format!("/api/invoices/order/{order_id}/faktura"),
            None,
        )
        .await
        .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        Ok(())
    }

    /// Resolves the invoice for `order_id` and downloads its Excel workbook (`faktura` or standard `excel`).
    ///
    /// First queries `INVOICE_BY_ORDER_QUERY`; if no invoice exists, returns a localized error
    /// matching `faktura`. Otherwise downloads `/api/invoices/{invoice_id}/{faktura|excel}` and
    /// returns `(filename, bytes)`, deriving the filename from `Content-Disposition` or falling
    /// back to `{invoice_number|order_number|order-{id}}-{faktura|invoice}.xlsx`.
    pub async fn download_order_invoice(
        &self,
        order_id: &str,
        order_number: &str,
        faktura: bool,
    ) -> Result<(String, Vec<u8>)> {
        let data = self
            .graphql(INVOICE_BY_ORDER_QUERY, json!({ "orderId": order_id }))
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;

        let Some((invoice_id, invoice_number)) = parse_invoice_for_order(&data) else {
            return Err(anyhow!(if faktura {
                corevia_core::i18n::t("orders.no_bill_found_for_this_deal")
            } else {
                corevia_core::i18n::t("orders.no_invoice_found_for_this_deal")
            }));
        };

        let endpoint = if faktura { "faktura" } else { "excel" };
        let target = format!("{}/api/invoices/{invoice_id}/{endpoint}", self.base_url);
        let client = self.client()?;
        let response = self.dispatch(client.get(target)).await?;
        let status = response.status();

        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(describe_http_error(status.as_u16(), &body));
        }

        let base = if !invoice_number.is_empty() {
            invoice_number
        } else if !order_number.is_empty() {
            order_number.to_string()
        } else {
            format!("order-{order_id}")
        };
        let fallback = if faktura {
            format!("{base}-faktura.xlsx")
        } else {
            format!("{base}-invoice.xlsx")
        };

        let file_name = extract_filename(
            response
                .headers()
                .get(reqwest::header::CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok()),
            fallback,
        );

        let bytes = response.bytes().await?.to_vec();
        Ok((file_name, bytes))
    }
}
