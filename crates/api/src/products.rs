//! Product catalog GraphQL query and REST CRUD endpoints on `ApiClient`.
//!
//! Fetches the product catalog via GraphQL (`PRODUCTS_QUERY`) and validates/submits product
//! creation, updates, and deletions via `/api/products`. Transport and server errors are mapped
//! through `corevia_core::products::translate_product_error` using operation-specific context
//! (`false` for read/create, `true` for update/delete).

use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::pagination::{parse_page, PageResult};
use corevia_core::products::{
    build_product_payload, parse_product, parse_products, translate_product_error, ProductEntry,
    ProductFormInput,
};
use reqwest::Method;
use serde_json::{json, Value};

/// GraphQL query fetching all catalog products with SKU, pricing, unit, and currency fields.
const PRODUCTS_QUERY: &str =
    "query { products { id sku name description category unit defaultPrice currency } }";
/// GraphQL query fetching a server-paginated slice of products.
const PRODUCT_PAGE_QUERY: &str = "query ProductPage($search: String, $field: String, $sort: String, $page: Int) { productPage(search: $search, field: $field, sort: $sort, page: $page) { content { id sku name description category unit defaultPrice currency } totalElements totalPages currentPage size } }";

impl ApiClient {
    /// Lists all products in the catalog via GraphQL.
    pub async fn products(&self) -> Result<Vec<ProductEntry>> {
        let data = self
            .graphql(PRODUCTS_QUERY, json!({}))
            .await
            .map_err(|e| anyhow!("{}", translate_product_error(&e.to_string(), false)))?;
        Ok(parse_products(&data))
    }

    /// Fetches a server-paginated slice of products via GraphQL `productPage` (1-based `page`).
    pub async fn products_page(
        &self,
        search: Option<&str>,
        field: Option<&str>,
        sort: Option<&str>,
        page: usize,
    ) -> Result<PageResult<ProductEntry>> {
        let data = self
            .graphql(
                PRODUCT_PAGE_QUERY,
                json!({
                    "search": search.filter(|s| !s.trim().is_empty()),
                    "field": field.filter(|s| !s.trim().is_empty()),
                    "sort": sort.filter(|s| !s.trim().is_empty()),
                    "page": page.max(1) as i64,
                }),
            )
            .await
            .map_err(|e| anyhow!("{}", translate_product_error(&e.to_string(), false)))?;
        let page_val = data.get("productPage").unwrap_or(&Value::Null);
        Ok(parse_page(page_val, |arr| {
            arr.as_array()
                .map(|list| list.iter().map(parse_product).collect())
                .unwrap_or_default()
        }))
    }

    /// Validates `input` and creates a new product (`POST /api/products`).
    pub async fn create_product(&self, input: &ProductFormInput) -> Result<ProductEntry> {
        let payload = build_product_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        let value = self
            .send_authenticated(Method::POST, "/api/products", Some(payload))
            .await
            .map_err(|e| anyhow!("{}", translate_product_error(&e.to_string(), false)))?;
        Ok(parse_product(&value))
    }

    /// Validates `input` and updates the existing product `id` (`PUT /api/products/{id}`).
    pub async fn update_product(
        &self,
        id: &str,
        input: &ProductFormInput,
    ) -> Result<ProductEntry> {
        let payload = build_product_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        let value = self
            .send_authenticated(Method::PUT, &format!("/api/products/{id}"), Some(payload))
            .await
            .map_err(|e| anyhow!("{}", translate_product_error(&e.to_string(), true)))?;
        Ok(parse_product(&value))
    }

    /// Deletes the product identified by `id` (`DELETE /api/products/{id}`).
    pub async fn delete_product(&self, id: &str) -> Result<()> {
        self.send_authenticated(Method::DELETE, &format!("/api/products/{id}"), None)
            .await
            .map_err(|e| anyhow!("{}", translate_product_error(&e.to_string(), true)))?;
        Ok(())
    }
}
