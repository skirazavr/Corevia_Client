//! Receivables, payment registration, advance-credit redemption, and voiding endpoints on `ApiClient`.
//!
//! Queries debtor ledgers, client advance balances, and invoice payment histories via GraphQL,
//! and submits due-date updates, payment registrations, advance redemptions, and payment voids
//! over authenticated REST endpoints. All transport and GraphQL failures are translated through
//! `corevia_core::payments::translate_payment_error`.

use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::pagination::{parse_page, PageResult};
use corevia_core::payments::{
    build_create_payment_payload, parse_client_advance, parse_debtor_entry, parse_debtors,
    parse_payment_outcome, parse_payments, translate_payment_error, CreatePaymentInput,
    DebtorEntry, PaymentEntry, PaymentOutcome,
};
use reqwest::Method;
use serde_json::{json, Value};

/// GraphQL query fetching open or overdue debtor invoices and outstanding amounts.
const DEBTORS_QUERY: &str = "query($overdueOnly: Boolean!) { debtors(overdueOnly: $overdueOnly) { invoiceId invoiceNumber orderId clientId clientName currency invoiceAmount paidAmount outstandingAmount invoiceDate dueDate status } }";
/// GraphQL query fetching a client's unapplied advance balance in a specific currency.
const ADVANCE_QUERY: &str = "query($clientId: ID!, $currency: String!) { clientAdvance(clientId: $clientId, currency: $currency) { clientId currency advanceAmount } }";
/// GraphQL query listing all payments recorded against an invoice, including void metadata.
const PAYMENTS_FOR_INVOICE_QUERY: &str = "query($invoiceId: ID!) { paymentsForInvoice(invoiceId: $invoiceId) { id invoiceId invoiceNumber type amount appliedAmount advanceAmount currency paidAt paymentMethod externalReference note status createdById createdByUsername createdAt voidReason voidedAt voidedByUsername } }";

/// Translates any payment-endpoint `anyhow::Error` into a localized payment error message.
fn map_err(error: anyhow::Error) -> anyhow::Error {
    anyhow!("{}", translate_payment_error(&error.to_string()))
}

impl ApiClient {
    /// Lists debtor ledger entries via GraphQL, optionally restricted to `overdue_only` invoices.
    pub async fn debtors(&self, overdue_only: bool) -> Result<Vec<DebtorEntry>> {
        let data = self
            .graphql(DEBTORS_QUERY, json!({ "overdueOnly": overdue_only }))
            .await
            .map_err(map_err)?;
        Ok(parse_debtors(&data))
    }

    /// Lists server-paginated debtor ledger entries via `GET /api/payments/debtors/page`.
    pub async fn debtors_page(
        &self,
        status: Option<&str>,
        q: Option<&str>,
        field: Option<&str>,
        page: usize,
        size: usize,
    ) -> Result<PageResult<DebtorEntry>> {
        let mut params = vec![
            format!("page={}", page.max(1)),
            format!("size={}", size.clamp(1, 100)),
        ];
        if let Some(st) = status.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(format!("status={st}"));
        }
        if let Some(query) = q.map(str::trim).filter(|s| !s.is_empty()) {
            let encoded: String = query
                .bytes()
                .map(|b| {
                    if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                        (b as char).to_string()
                    } else {
                        format!("%{b:02X}")
                    }
                })
                .collect();
            params.push(format!("q={encoded}"));
        }
        if let Some(f) = field.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(format!("field={f}"));
        }
        let path = format!("/api/payments/debtors/page?{}", params.join("&"));
        let value = self
            .send_authenticated(Method::GET, &path, None)
            .await
            .map_err(map_err)?;
        Ok(parse_page(&value, |arr| {
            arr.as_array()
                .map(|list| list.iter().map(parse_debtor_entry).collect())
                .unwrap_or_default()
        }))
    }

    /// Queries the available advance credit for `client_id` in `currency` via GraphQL.
    pub async fn client_advance(&self, client_id: &str, currency: &str) -> Result<f64> {
        let data = self
            .graphql(
                ADVANCE_QUERY,
                json!({ "clientId": client_id, "currency": currency }),
            )
            .await
            .map_err(map_err)?;
        Ok(parse_client_advance(&data))
    }

    /// Lists all payment records (applied and voided) associated with `invoice_id` via GraphQL.
    pub async fn payments_for_invoice(&self, invoice_id: &str) -> Result<Vec<PaymentEntry>> {
        let data = self
            .graphql(PAYMENTS_FOR_INVOICE_QUERY, json!({ "invoiceId": invoice_id }))
            .await
            .map_err(map_err)?;
        Ok(parse_payments(&data))
    }

    /// Updates or clears the due date for `invoice_id` (`PATCH /api/payments/invoices/{invoice_id}/due-date`).
    pub async fn update_invoice_due_date(
        &self,
        invoice_id: &str,
        due_date: Option<&str>,
    ) -> Result<()> {
        self.send_authenticated(
            Method::PATCH,
            &format!("/api/payments/invoices/{invoice_id}/due-date"),
            Some(json!({ "dueDate": due_date })),
        )
        .await
        .map_err(map_err)?;
        Ok(())
    }

    /// Registers a new payment against `invoice_id` (`POST /api/payments/invoices/{invoice_id}`).
    ///
    /// Validates `input` with `build_create_payment_payload` locally before dispatching the request,
    /// returning the resulting `PaymentOutcome` (applied amount and any excess recorded as advance).
    pub async fn register_payment(
        &self,
        invoice_id: &str,
        input: &CreatePaymentInput,
    ) -> Result<PaymentOutcome> {
        let payload = build_create_payment_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        let value = self
            .send_authenticated(
                Method::POST,
                &format!("/api/payments/invoices/{invoice_id}"),
                Some(payload),
            )
            .await
            .map_err(map_err)?;
        Ok(parse_payment_outcome(&value))
    }

    /// Applies a client's existing advance credit toward `invoice_id` (`POST /api/payments/invoices/{invoice_id}/redeem-advance`).
    pub async fn redeem_advance(&self, invoice_id: &str) -> Result<PaymentOutcome> {
        let value = self
            .send_authenticated(
                Method::POST,
                &format!("/api/payments/invoices/{invoice_id}/redeem-advance"),
                Some(json!({})),
            )
            .await
            .map_err(map_err)?;
        Ok(parse_payment_outcome(&value))
    }

    /// Voids a previously recorded payment (`POST /api/payments/{payment_id}/void`).
    ///
    /// Trims `reason` and sends `null` in the JSON body when `reason` is `None` or whitespace-only.
    pub async fn void_payment(&self, payment_id: &str, reason: Option<&str>) -> Result<()> {
        let body = match reason.map(str::trim).filter(|s| !s.is_empty()) {
            Some(r) => json!({ "reason": r }),
            None => json!({ "reason": Value::Null }),
        };
        self.send_authenticated(Method::POST, &format!("/api/payments/{payment_id}/void"), Some(body))
            .await
            .map_err(map_err)?;
        Ok(())
    }
}
