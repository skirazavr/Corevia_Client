//! Product catalog GraphQL query and REST CRUD endpoints on `ApiClient`.
//!
//! Fetches the product catalog via GraphQL (`PRODUCTS_QUERY`) and validates/submits product
//! creation, updates, and deletions via `/api/products`. Transport and server errors are mapped
//! through `corevia_core::products::translate_product_error` using operation-specific context
//! (`false` for read/create, `true` for update/delete).

use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::products::{
    build_product_payload, parse_product, parse_products, translate_product_error, ProductEntry,
    ProductFormInput,
};
use reqwest::Method;
use serde_json::json;

/// GraphQL query fetching all catalog products with SKU, pricing, unit, and currency fields.
const PRODUCTS_QUERY: &str =
    "query { products { id sku name description category unit defaultPrice currency } }";

impl ApiClient {
    /// Lists all products in the catalog via GraphQL.
    pub async fn products(&self) -> Result<Vec<ProductEntry>> {
        let data = self
            .graphql(PRODUCTS_QUERY, json!({}))
            .await
            .map_err(|e| anyhow!("{}", translate_product_error(&e.to_string(), false)))?;
        Ok(parse_products(&data))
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
