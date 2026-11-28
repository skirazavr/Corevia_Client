use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::payments::{
    build_create_payment_payload, parse_client_advance, parse_debtors, parse_payment_outcome,
    parse_payments, translate_payment_error, CreatePaymentInput, DebtorEntry, PaymentEntry,
    PaymentOutcome,
};
use reqwest::Method;
use serde_json::{json, Value};

const DEBTORS_QUERY: &str = "query($overdueOnly: Boolean!) { debtors(overdueOnly: $overdueOnly) { invoiceId invoiceNumber orderId clientId clientName currency invoiceAmount paidAmount outstandingAmount invoiceDate dueDate status } }";
const ADVANCE_QUERY: &str = "query($clientId: ID!, $currency: String!) { clientAdvance(clientId: $clientId, currency: $currency) { clientId currency advanceAmount } }";
const PAYMENTS_FOR_INVOICE_QUERY: &str = "query($invoiceId: ID!) { paymentsForInvoice(invoiceId: $invoiceId) { id invoiceId invoiceNumber type amount appliedAmount advanceAmount currency paidAt paymentMethod externalReference note status createdById createdByUsername createdAt voidReason voidedAt voidedByUsername } }";

fn map_err(error: anyhow::Error) -> anyhow::Error {
    anyhow!("{}", translate_payment_error(&error.to_string()))
}

impl ApiClient {
    pub async fn debtors(&self, overdue_only: bool) -> Result<Vec<DebtorEntry>> {
        let data = self
            .graphql(DEBTORS_QUERY, json!({ "overdueOnly": overdue_only }))
            .await
            .map_err(map_err)?;
        Ok(parse_debtors(&data))
    }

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

    pub async fn payments_for_invoice(&self, invoice_id: &str) -> Result<Vec<PaymentEntry>> {
        let data = self
            .graphql(PAYMENTS_FOR_INVOICE_QUERY, json!({ "invoiceId": invoice_id }))
            .await
            .map_err(map_err)?;
        Ok(parse_payments(&data))
    }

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
