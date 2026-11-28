use crate::client::{describe_http_error, ApiClient};
use anyhow::{anyhow, Result};
use corevia_core::orders::{
    build_create_order_payload, build_update_order_payload, parse_invoice_for_order,
    parse_managers, parse_order, parse_orders, translate_order_error, CreateOrderInput, OrderEntry,
    OrderItemDraft, OrderManagerOption,
};
use reqwest::Method;
use serde_json::json;

const ORDERS_QUERY: &str = "query { orders { id companyId companyName clientId clientName orderNumber status closed netAmount vatAmount totalAmount items { id productId productName productSku productDescription quantity unitPrice vatRate netAmount vatAmount totalAmount } createdAt updatedAt fakturaExists assignedToId assignedToName } }";
const MANAGERS_QUERY: &str = "query { users { id username firstName lastName role hasAvatar } }";
const INVOICE_BY_ORDER_QUERY: &str =
    "query($orderId: ID!) { invoiceByOrder(orderId: $orderId) { id invoiceNumber } }";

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
    pub async fn orders(&self) -> Result<Vec<OrderEntry>> {
        let data = self
            .graphql(ORDERS_QUERY, json!({}))
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        Ok(parse_orders(&data))
    }

    pub async fn order_managers(&self) -> Result<Vec<OrderManagerOption>> {
        let data = self
            .graphql(MANAGERS_QUERY, json!({}))
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        Ok(parse_managers(&data))
    }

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

    pub async fn update_order(&self, id: &str, items: &[OrderItemDraft]) -> Result<OrderEntry> {
        let payload = build_update_order_payload(items).map_err(|msg| anyhow!("{msg}"))?;
        let value = self
            .send_authenticated(Method::PUT, &format!("/api/orders/{id}"), Some(payload))
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        Ok(parse_order(&value))
    }

    pub async fn close_order(&self, id: &str) -> Result<OrderEntry> {
        let value = self
            .send_authenticated(Method::PATCH, &format!("/api/orders/{id}/close"), None)
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        Ok(parse_order(&value))
    }

    pub async fn cancel_order(&self, id: &str) -> Result<OrderEntry> {
        let value = self
            .send_authenticated(Method::POST, &format!("/api/orders/{id}/cancel"), None)
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        Ok(parse_order(&value))
    }

    pub async fn delete_order(&self, id: &str) -> Result<()> {
        self.send_authenticated(Method::DELETE, &format!("/api/orders/{id}"), None)
            .await
            .map_err(|e| anyhow!("{}", translate_order_error(&e.to_string())))?;
        Ok(())
    }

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
