use chrono::{Datelike, Local, NaiveDate};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const PAYMENT_METHODS: [(&str, &str); 4] = [
    ("BANK_TRANSFER", "payments.bank_transfer"),
    ("CASH", "payments.cash"),
    ("CARD", "payments.card"),
    ("OTHER", "payments.other"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebtorStatusFilter {
    All,
    Overdue,
    Partial,
    Unpaid,
}

#[derive(Debug, Clone)]
pub struct DebtorEntry {
    pub invoice_id: String,
    pub invoice_number: String,
    pub order_id: String,
    pub client_id: String,
    pub client_name: String,
    pub currency: String,
    pub invoice_amount: f64,
    pub paid_amount: f64,
    pub outstanding_amount: f64,
    pub invoice_date: String,
    pub due_date: String,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct PaymentEntry {
    pub id: String,
    pub invoice_id: String,
    pub invoice_number: String,
    pub payment_type: String,
    pub amount: f64,
    pub applied_amount: f64,
    pub advance_amount: f64,
    pub currency: String,
    pub paid_at: String,
    pub payment_method: String,
    pub external_reference: String,
    pub note: String,
    pub status: String,
    pub void_reason: String,
    pub voided_by_username: String,
}

#[derive(Debug, Clone)]
pub struct PaymentSummary {
    pub total_count: usize,
    pub overdue_count: usize,
    pub outstanding_text: String,
}

#[derive(Debug, Clone)]
pub struct CreatePaymentInput {
    pub amount_raw: String,
    pub paid_at: String,
    pub payment_method: String,
    pub external_reference: String,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct PaymentOutcome {
    pub amount: f64,
    pub advance_amount: f64,
    pub currency: String,
}

pub fn today_iso() -> String {
    let now = Local::now();
    format!("{:04}-{:02}-{:02}", now.year(), now.month(), now.day())
}

pub fn parse_iso_date(value: &str) -> Option<(i32, u32, u32)> {
    let d = NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok()?;
    Some((d.year(), d.month(), d.day()))
}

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

pub fn format_price(value: f64, currency: &str) -> String {
    let cur = if currency.is_empty() { "EUR" } else { currency };
    if !value.is_finite() {
        return format!("0.00 {cur}");
    }
    format!("{value:.2} {cur}")
}

pub fn format_date(value: &str) -> &str {
    if value.trim().is_empty() {
        "—"
    } else {
        value.trim()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentSearchField {
    All,
    Invoice,
    Client,
}

impl PaymentSearchField {
    pub const ALL: [Self; 3] = [Self::All, Self::Invoice, Self::Client];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.search_by_all_fields"),
            Self::Invoice => crate::i18n::t("payments.invoice"),
            Self::Client => crate::i18n::t("common.client_2"),
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.all_fields"),
            Self::Invoice => crate::i18n::t("payments.invoice"),
            Self::Client => crate::i18n::t("common.client_2"),
        }
    }
}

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

pub fn parse_client_advance(data: &Value) -> f64 {
    data.get("clientAdvance")
        .map(|v| json_num(v, "advanceAmount"))
        .unwrap_or(0.0)
}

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

pub fn parse_payment_outcome(value: &Value) -> PaymentOutcome {
    let cur = json_text(value, "currency");
    PaymentOutcome {
        amount: json_num(value, "amount"),
        advance_amount: json_num(value, "advanceAmount"),
        currency: if cur.is_empty() { "EUR".to_string() } else { cur },
    }
}
