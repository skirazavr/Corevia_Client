//! Payments, debtors, and invoice advance-balance domain helpers.
//!
//! This module supports the Payments/Debtors view in Corevia Client. It defines
//! debtor and payment entry models, summary aggregation grouped by currency,
//! search/status filtering, due-date and payment-form validation, GraphQL/REST
//! JSON parsers, and backend error translation.
//!
//! # Invariants
//! - Empty currency strings default to `"EUR"` when computing summaries or parsing
//!   responses.
//! - Payment amounts accept `,` or `.` decimal separators, must be finite and
//!   strictly positive, and are rounded to two decimal places before submission.

use chrono::{Datelike, Local, NaiveDate};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Supported payment method tuples `(api_code, i18n_key)` for UI selectors.
pub const PAYMENT_METHODS: [(&str, &str); 4] = [
    ("BANK_TRANSFER", "payments.bank_transfer"),
    ("CASH", "payments.cash"),
    ("CARD", "payments.card"),
    ("OTHER", "payments.other"),
];

/// Status filter tabs for the invoice debtor list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebtorStatusFilter {
    /// Show all debtors regardless of payment status.
    All,
    /// Show only invoices with `"OVERDUE"` status.
    Overdue,
    /// Show only invoices with `"PARTIALLY_PAID"` status.
    Partial,
    /// Show only invoices with `"UNPAID"` status.
    Unpaid,
}

/// An unpaid, partially paid, or overdue invoice displayed in the debtors table.
#[derive(Debug, Clone)]
pub struct DebtorEntry {
    /// Invoice identifier.
    pub invoice_id: String,
    /// Human-readable invoice number (or `"—"` if empty).
    pub invoice_number: String,
    /// Associated order/deal identifier.
    pub order_id: String,
    /// Client identifier.
    pub client_id: String,
    /// Client display name (or `"—"` if empty).
    pub client_name: String,
    /// Three-letter ISO currency code (defaults to `"EUR"`).
    pub currency: String,
    /// Total invoiced amount.
    pub invoice_amount: f64,
    /// Amount already paid against the invoice.
    pub paid_amount: f64,
    /// Remaining balance due.
    pub outstanding_amount: f64,
    /// Invoice issue date string (`YYYY-MM-DD`).
    pub invoice_date: String,
    /// Payment due date string (`YYYY-MM-DD`), if set.
    pub due_date: String,
    /// Payment status code (`"PAID"`, `"PARTIALLY_PAID"`, `"UNPAID"`, `"OVERDUE"`).
    pub status: String,
}

/// A recorded payment or advance application linked to an invoice.
#[derive(Debug, Clone)]
pub struct PaymentEntry {
    /// Payment identifier.
    pub id: String,
    /// Target invoice identifier.
    pub invoice_id: String,
    /// Target invoice number.
    pub invoice_number: String,
    /// Payment record type as returned by the backend.
    pub payment_type: String,
    /// Total payment amount submitted.
    pub amount: f64,
    /// Portion of the payment applied to the invoice balance.
    pub applied_amount: f64,
    /// Surplus portion credited as client advance balance.
    pub advance_amount: f64,
    /// Three-letter ISO currency code (defaults to `"EUR"`).
    pub currency: String,
    /// Payment date (`YYYY-MM-DD`).
    pub paid_at: String,
    /// Payment method code (`"BANK_TRANSFER"`, `"CASH"`, `"CARD"`, `"OTHER"`).
    pub payment_method: String,
    /// External bank/PSP reference identifier, if provided.
    pub external_reference: String,
    /// Optional internal note attached to the payment.
    pub note: String,
    /// Lifecycle status (for example `"CONFIRMED"` or `"VOIDED"`).
    pub status: String,
    /// Reason given when the payment was voided, if any.
    pub void_reason: String,
    /// Username of the user who voided the payment, if any.
    pub voided_by_username: String,
}

/// Aggregated metrics displayed above the debtors list.
#[derive(Debug, Clone)]
pub struct PaymentSummary {
    /// Total number of debtor entries in the slice.
    pub total_count: usize,
    /// Number of debtor entries currently marked `"OVERDUE"`.
    pub overdue_count: usize,
    /// Formatted outstanding totals grouped by currency (for example `"120.00 EUR + 50.00 USD"`).
    pub outstanding_text: String,
}

/// User-entered fields from the Create Payment dialog.
#[derive(Debug, Clone)]
pub struct CreatePaymentInput {
    /// Raw payment amount text.
    pub amount_raw: String,
    /// Payment date text expected in `YYYY-MM-DD` format.
    pub paid_at: String,
    /// Selected payment method code.
    pub payment_method: String,
    /// Optional external transaction reference.
    pub external_reference: String,
    /// Optional free-form note.
    pub note: String,
}

/// Summary returned after recording or redeeming a payment.
#[derive(Debug, Clone)]
pub struct PaymentOutcome {
    /// Total payment amount processed.
    pub amount: f64,
    /// Unused surplus added to the client's advance balance.
    pub advance_amount: f64,
    /// Currency code of the processed payment.
    pub currency: String,
}

/// Returns today's local calendar date formatted as `YYYY-MM-DD`.
pub fn today_iso() -> String {
    let now = Local::now();
    format!("{:04}-{:02}-{:02}", now.year(), now.month(), now.day())
}

/// Parses a `YYYY-MM-DD` string into `(year, month, day)`, returning `None` if invalid.
pub fn parse_iso_date(value: &str) -> Option<(i32, u32, u32)> {
    let d = NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok()?;
    Some((d.year(), d.month(), d.day()))
}

/// Maps an invoice payment status code to a localized label.
pub fn status_label(status: &str) -> &str {
    match status {
        "PAID" => crate::i18n::t("payments.paid_2"),
        "PARTIALLY_PAID" => crate::i18n::t("payments.partially_paid"),
        "UNPAID" => crate::i18n::t("payments.unpaid_2"),
        "OVERDUE" => crate::i18n::t("payments.overdue"),
        other if !other.is_empty() => other,
        _ => crate::i18n::t("common.unknown"),
    }
}

/// Maps a payment method code to its localized display label, or `"—"` when empty.
pub fn method_label(method: &str) -> &str {
    match method {
        "BANK_TRANSFER" => crate::i18n::t("payments.bank_transfer"),
        "CASH" => crate::i18n::t("payments.cash"),
        "CARD" => crate::i18n::t("payments.card"),
        "OTHER" => crate::i18n::t("payments.other"),
        other if !other.is_empty() => other,
        _ => "—",
    }
}

/// Formats `value` with two decimal places and `currency` (falling back to `"EUR"` when empty).
pub fn format_price(value: f64, currency: &str) -> String {
    let cur = if currency.is_empty() { "EUR" } else { currency };
    if !value.is_finite() {
        return format!("0.00 {cur}");
    }
    format!("{value:.2} {cur}")
}

/// Trims a date string for table display, returning `"—"` when blank.
pub fn format_date(value: &str) -> &str {
    if value.trim().is_empty() {
        "—"
    } else {
        value.trim()
    }
}

/// Target field selector for filtering the debtors list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentSearchField {
    /// Search across both invoice number and client name.
    All,
    /// Search only by invoice number.
    Invoice,
    /// Search only by client name.
    Client,
}

impl PaymentSearchField {
    /// All search field variants in UI order.
    pub const ALL: [Self; 3] = [Self::All, Self::Invoice, Self::Client];

    /// Returns the full localized label for dropdowns.
    pub fn label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.search_by_all_fields"),
            Self::Invoice => crate::i18n::t("payments.invoice"),
            Self::Client => crate::i18n::t("common.client_2"),
        }
    }

    /// Returns a compact localized label for filter chips.
    pub fn short_label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.all_fields"),
            Self::Invoice => crate::i18n::t("payments.invoice"),
            Self::Client => crate::i18n::t("common.client_2"),
        }
    }
}

/// Computes total debtor count, overdue count, and currency-grouped outstanding totals.
///
/// Currencies are ordered deterministically using a `BTreeMap` and joined with
/// `" + "` when multiple currencies are present.
pub fn compute_summary(debtors: &[DebtorEntry]) -> PaymentSummary {
    let mut totals: BTreeMap<&str, f64> = BTreeMap::new();
    let mut overdue_count = 0usize;

    for d in debtors {
        let cur = if d.currency.is_empty() {
            "EUR"
        } else {
            d.currency.as_str()
        };
        *totals.entry(cur).or_insert(0.0) += d.outstanding_amount;
        if d.status == "OVERDUE" {
            overdue_count += 1;
        }
    }

    let outstanding_text = if totals.is_empty() {
        "0.00 EUR".to_string()
    } else {
        totals
            .into_iter()
            .map(|(cur, amount)| format_price(amount, cur))
            .collect::<Vec<_>>()
            .join(" + ")
    };

    PaymentSummary {
        total_count: debtors.len(),
        overdue_count,
        outstanding_text,
    }
}

/// Returns `true` if `debtor` matches `filter` and the lowercase `query_lower` in `field`.
pub fn debtor_matches(
    debtor: &DebtorEntry,
    filter: DebtorStatusFilter,
    query_lower: &str,
    field: PaymentSearchField,
) -> bool {
    match filter {
        DebtorStatusFilter::All => {}
        DebtorStatusFilter::Overdue if debtor.status != "OVERDUE" => return false,
        DebtorStatusFilter::Partial if debtor.status != "PARTIALLY_PAID" => return false,
        DebtorStatusFilter::Unpaid if debtor.status != "UNPAID" => return false,
        _ => {}
    }

    if query_lower.is_empty() {
        return true;
    }

    match field {
        PaymentSearchField::All => {
            debtor.invoice_number.to_lowercase().contains(query_lower)
                || debtor.client_name.to_lowercase().contains(query_lower)
        }
        PaymentSearchField::Invoice => debtor.invoice_number.to_lowercase().contains(query_lower),
        PaymentSearchField::Client => debtor.client_name.to_lowercase().contains(query_lower),
    }
}

/// Validates an optional due-date string against `YYYY-MM-DD` format and `invoice_date`.
///
/// Blank or `None` inputs yield `Ok(None)` so the caller can clear the due date.
/// Returns a localized error if the format is invalid or precedes `invoice_date`.
pub fn validate_due_date(value: Option<&str>, invoice_date: &str) -> Result<Option<String>, String> {
    let Some(raw) = value.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };

    if parse_iso_date(raw).is_none() {
        return Err(crate::i18n::t("payments.enter_date_in_yyyy_mm_dd_format").to_string());
    }

    if !invoice_date.is_empty() && raw < invoice_date {
        return Err(crate::i18n::t("payments.due_date_cannot_be_earlier_than_the_invoice_date").to_string());
    }

    Ok(Some(raw.to_string()))
}

/// Validates `CreatePaymentInput` and builds the JSON request body for recording a payment.
///
/// Accepts `.` or `,` decimal separators, rounds to 2 decimal places, verifies
/// that the rounded amount is strictly positive, validates `paid_at` as
/// `YYYY-MM-DD`, and requires a non-empty `payment_method`.
pub fn build_create_payment_payload(input: &CreatePaymentInput) -> Result<Value, String> {
    let normalized_amount = input.amount_raw.trim().replace(',', ".");
    let amount: f64 = normalized_amount
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite() && *v > 0.0)
        .ok_or_else(|| crate::i18n::t("payments.enter_a_valid_amount").to_string())?;

    let rounded = (amount * 100.0).round() / 100.0;
    if rounded <= 0.0 {
        return Err(crate::i18n::t("payments.enter_a_valid_amount").to_string());
    }

    let paid_at = input.paid_at.trim();
    if paid_at.is_empty() || parse_iso_date(paid_at).is_none() {
        return Err(crate::i18n::t("payments.enter_payment_date_in_yyyy_mm_dd_format").to_string());
    }

    let method = input.payment_method.trim();
    if method.is_empty() {
        return Err(crate::i18n::t("payments.select_payment_method").to_string());
    }

    let ext_ref = input.external_reference.trim();
    let note = input.note.trim();

    Ok(json!({
        "amount": rounded,
        "paidAt": paid_at,
        "paymentMethod": method,
        "externalReference": if ext_ref.is_empty() { Value::Null } else { json!(ext_ref) },
        "note": if note.is_empty() { Value::Null } else { json!(note) },
    }))
}

/// Maps known backend payment and advance-redemption error messages to localized text.
pub fn translate_payment_error(message: &str) -> String {
    let text = message.trim().trim_end_matches('.');

    match text {
        "A confirmed payment with this external reference already exists" => {
            return crate::i18n::t("payments.a_payment_with_this_external_reference_already_e").to_string();
        }
        "Invoice is already fully paid" => {
            return crate::i18n::t("payments.invoice_is_already_fully_paid").to_string();
        }
        "Redeem amount must be positive" => {
            return crate::i18n::t("payments.redemption_amount_must_be_greater_than_zero").to_string();
        }
        "Payment is already voided" => {
            return crate::i18n::t("payments.payment_is_already_voided").to_string();
        }
        "The payment due date cannot be earlier than the invoice date" => {
            return crate::i18n::t("payments.due_date_cannot_be_earlier_than_the_invoice_date").to_string();
        }
        _ => {}
    }

    if let Some(rest) = text.strip_prefix("Client has no advance in ")
        && let Some(cur) = rest.strip_suffix(" to redeem") {
            return crate::i18n::tf("payments.client_has_no_advance_balance_in_to_redeem", &[cur]);
        }

    if let Some(rest) = text.strip_prefix("Redeem amount exceeds available advance or invoice balance:")
    {
        return crate::i18n::tf(
            "payments.redemption_amount_exceeds_available_advance_or_i",
            &[rest.trim()],
        );
    }

    if let Some(rest) = text.strip_prefix("Invoice with ID ")
        && let Some(id) = rest.strip_suffix(" not found") {
            return crate::i18n::tf("payments.invoice_with_id_not_found", &[id]);
        }

    if let Some(rest) = text.strip_prefix("Payment with ID ")
        && let Some(id) = rest.strip_suffix(" not found") {
            return crate::i18n::tf("payments.payment_with_id_not_found", &[id]);
        }

    text.to_string()
}

use crate::json_util::{json_num, json_text};

/// Parses the `debtors` array from a GraphQL/REST response into `DebtorEntry` items.
pub fn parse_debtors(data: &Value) -> Vec<DebtorEntry> {
    data.get("debtors")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|item| {
                    let cur = json_text(item, "currency");
                    DebtorEntry {
                        invoice_id: json_text(item, "invoiceId"),
                        invoice_number: {
                            let s = json_text(item, "invoiceNumber");
                            if s.is_empty() { "—".to_string() } else { s }
                        },
                        order_id: json_text(item, "orderId"),
                        client_id: json_text(item, "clientId"),
                        client_name: {
                            let s = json_text(item, "clientName");
                            if s.is_empty() { "—".to_string() } else { s }
                        },
                        currency: if cur.is_empty() { "EUR".to_string() } else { cur },
                        invoice_amount: json_num(item, "invoiceAmount"),
                        paid_amount: json_num(item, "paidAmount"),
                        outstanding_amount: json_num(item, "outstandingAmount"),
                        invoice_date: json_text(item, "invoiceDate"),
                        due_date: json_text(item, "dueDate"),
                        status: json_text(item, "status"),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Extracts the client's available advance balance from `data.clientAdvance.advanceAmount`.
pub fn parse_client_advance(data: &Value) -> f64 {
    data.get("clientAdvance")
        .map(|v| json_num(v, "advanceAmount"))
        .unwrap_or(0.0)
}

/// Parses `data.paymentsForInvoice` into a list of `PaymentEntry` records.
pub fn parse_payments(data: &Value) -> Vec<PaymentEntry> {
    data.get("paymentsForInvoice")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|item| {
                    let cur = json_text(item, "currency");
                    PaymentEntry {
                        id: json_text(item, "id"),
                        invoice_id: json_text(item, "invoiceId"),
                        invoice_number: json_text(item, "invoiceNumber"),
                        payment_type: json_text(item, "type"),
                        amount: json_num(item, "amount"),
                        applied_amount: json_num(item, "appliedAmount"),
                        advance_amount: json_num(item, "advanceAmount"),
                        currency: if cur.is_empty() { "EUR".to_string() } else { cur },
                        paid_at: json_text(item, "paidAt"),
                        payment_method: json_text(item, "paymentMethod"),
                        external_reference: json_text(item, "externalReference"),
                        note: json_text(item, "note"),
                        status: json_text(item, "status"),
                        void_reason: json_text(item, "voidReason"),
                        voided_by_username: json_text(item, "voidedByUsername"),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parses a payment creation/redemption response object into a `PaymentOutcome`.
pub fn parse_payment_outcome(value: &Value) -> PaymentOutcome {
    let cur = json_text(value, "currency");
    PaymentOutcome {
        amount: json_num(value, "amount"),
        advance_amount: json_num(value, "advanceAmount"),
        currency: if cur.is_empty() { "EUR".to_string() } else { cur },
    }
}
