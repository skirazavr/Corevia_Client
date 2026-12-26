//! Client directory domain models, agreement builders, validation, formatting, and JSON parsers.
//!
//! Represents CRM customers (`ClientEntry`), their contracts (`ClientAgreementEntry`), and linked
//! sales deals (`ClientOrderEntry`), together with search/sort helpers, form validation for client
//! and agreement creation, monetary/date formatters, and localized backend error translation.

use chrono::NaiveDate;
use serde_json::{json, Value};

/// CRM customer organization or individual counterparty record.
#[derive(Debug, Clone)]
pub struct ClientEntry {
    /// Unique identifier of the client record.
    pub id: String,
    /// Client display / legal name.
    pub name: String,
    /// Optional VAT identification number.
    pub vat_id: String,
    /// Government registration number.
    pub registration_number: String,
    /// Country name.
    pub country: String,
    /// Legal or billing address.
    pub address: String,
    /// Optional contact email address.
    pub email: String,
    /// Optional contact phone number.
    pub phone: String,
    /// Optional authorized signatory name.
    pub signatory: String,
    /// ISO-8601 creation timestamp string.
    pub created_at: String,
    /// ISO-8601 last-update timestamp string.
    pub updated_at: String,
}

/// Client contract / framework agreement record linked to a seller company.
#[derive(Debug, Clone)]
pub struct ClientAgreementEntry {
    /// Unique identifier of the agreement.
    pub id: String,
    /// Associated client ID.
    pub client_id: String,
    /// Associated seller company ID.
    pub company_id: String,
    /// Human-readable contract number.
    pub agreement_number: String,
    /// Contract signing date (`YYYY-MM-DD`).
    pub agreement_date: String,
    /// Generated or uploaded contract filename.
    pub file_name: String,
    /// Payment terms clause text.
    pub payment_terms: String,
}

/// Summary of a sales deal associated with a client profile.
#[derive(Debug, Clone)]
pub struct ClientOrderEntry {
    /// Unique deal/order identifier.
    pub id: String,
    /// Human-readable deal reference number.
    pub order_number: String,
    /// Backend order status code (e.g. `"DRAFT"`, `"CONFIRMED"`, `"COMPLETED"`).
    pub status: String,
    /// Total monetary amount, if calculated.
    pub total_amount: Option<f64>,
    /// ISO-8601 creation timestamp string.
    pub created_at: String,
}

/// Target field selector for filtering the clients list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientSearchField {
    /// Search across all client attributes.
    All,
    /// Match against `name`.
    Name,
    /// Match against `vat_id`.
    VatId,
    /// Match against `registration_number`.
    RegistrationNumber,
    /// Match against `country`.
    Country,
    /// Match against `address`.
    Address,
    /// Match against `email`.
    Email,
    /// Match against `phone`.
    Phone,
    /// Match against `signatory`.
    Signatory,
}

impl ClientSearchField {
    /// All search field options in UI selector order.
    pub const ALL: [Self; 9] = [
        Self::All,
        Self::Name,
        Self::VatId,
        Self::RegistrationNumber,
        Self::Country,
        Self::Address,
        Self::Email,
        Self::Phone,
        Self::Signatory,
    ];

    /// Returns the full localized label for dropdown selectors.
    pub fn label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.search_by_all_fields"),
            Self::Name => crate::i18n::t("clients.name"),
            Self::VatId => "VAT ID",
            Self::RegistrationNumber => crate::i18n::t("common.reg_number"),
            Self::Country => crate::i18n::t("common.country_3"),
            Self::Address => crate::i18n::t("clients.address_2"),
            Self::Email => "E-mail",
            Self::Phone => crate::i18n::t("common.phone_3"),
            Self::Signatory => crate::i18n::t("clients.signatory_2"),
        }
    }

    /// Returns the backend GraphQL `clientPage(field: ...)` key.
    pub fn api_key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Name => "name",
            Self::VatId => "vatId",
            Self::RegistrationNumber => "registrationNumber",
            Self::Country => "country",
            Self::Address => "address",
            Self::Email => "email",
            Self::Phone => "phone",
            Self::Signatory => "signatory",
        }
    }

    /// Returns the compact localized label for narrow selector controls.
    pub fn short_label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.all_fields"),
            Self::Name => crate::i18n::t("clients.name"),
            Self::VatId => "VAT ID",
            Self::RegistrationNumber => crate::i18n::t("common.registration_number_4"),
            Self::Country => crate::i18n::t("common.country_3"),
            Self::Address => crate::i18n::t("clients.address_2"),
            Self::Email => "E-mail",
            Self::Phone => crate::i18n::t("common.phone_3"),
            Self::Signatory => crate::i18n::t("clients.signatory_2"),
        }
    }
}

/// Sort order options for the clients directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientSort {
    /// Alphabetical ascending by client name (`A -> Z`).
    NameAsc,
    /// Alphabetical descending by client name (`Z -> A`).
    NameDesc,
}

impl ClientSort {
    /// All supported sort options in UI order.
    pub const ALL: [Self; 2] = [Self::NameAsc, Self::NameDesc];

    /// Returns the backend GraphQL `clientPage(sort: ...)` key.
    pub fn api_key(self) -> &'static str {
        match self {
            Self::NameAsc => "nameAsc",
            Self::NameDesc => "nameDesc",
        }
    }

    /// Returns the localized display label for this sort order.
    pub fn label(self) -> &'static str {
        match self {
            Self::NameAsc => crate::i18n::t("clients.name_a_z"),
            Self::NameDesc => crate::i18n::t("clients.name_z_a"),
        }
    }
}

/// Mutable form state used when creating or editing a client.
#[derive(Debug, Clone, Default)]
pub struct ClientFormInput {
    /// Client name (required).
    pub name: String,
    /// Optional VAT ID.
    pub vat_id: String,
    /// Registration number (required).
    pub registration_number: String,
    /// Country name (required, minimum 4 characters).
    pub country: String,
    /// Address (required).
    pub address: String,
    /// Optional contact email (validated if non-empty).
    pub email: String,
    /// Optional contact phone.
    pub phone: String,
    /// Optional authorized signatory.
    pub signatory: String,
}

/// Mutable form state used to generate a new client contract/agreement.
#[derive(Debug, Clone, Default)]
pub struct AgreementFormInput {
    /// Selected seller company ID as text (must parse as `i64`).
    pub company_id: String,
    /// Selected seller company display name.
    pub company_name: String,
    /// Contract reference number.
    pub agreement_number: String,
    /// Contract date in `YYYY-MM-DD` format.
    pub agreement_date: String,
    /// Payment terms clause.
    pub payment_terms: String,
    /// Seller legal name printed on the contract.
    pub contractor_legal_name: String,
    /// Seller country printed on the contract.
    pub contractor_country: String,
    /// Seller legal address printed on the contract.
    pub contractor_address: String,
    /// Seller signatory name.
    pub contractor_signatory: String,
    /// Seller signatory authority basis (e.g. Charter / Power of Attorney).
    pub contractor_authority_basis: String,
    /// Customer legal name printed on the contract.
    pub customer_legal_name: String,
    /// Customer legal address printed on the contract.
    pub customer_address: String,
    /// Customer signatory name.
    pub customer_signatory: String,
    /// Customer signatory authority basis.
    pub customer_authority_basis: String,
}

/// Returns `true` if `value` is non-empty and contains `query_lower` case-insensitively.
fn contains_lower(value: &str, query_lower: &str) -> bool {
    !value.is_empty() && crate::search::contains_fuzzy(value, query_lower)
}

/// Returns `true` if `client` matches `query_lower` within the selected `field`.
///
/// Callers must pass `query_lower` already lowercased. An empty query matches all clients.
pub fn client_matches(client: &ClientEntry, query_lower: &str, field: ClientSearchField) -> bool {
    if query_lower.is_empty() {
        return true;
    }

    match field {
        ClientSearchField::All => [
            client.name.as_str(),
            client.vat_id.as_str(),
            client.registration_number.as_str(),
            client.country.as_str(),
            client.address.as_str(),
            client.email.as_str(),
            client.phone.as_str(),
            client.signatory.as_str(),
        ]
        .iter()
        .any(|v| contains_lower(v, query_lower)),
        ClientSearchField::Name => contains_lower(&client.name, query_lower),
        ClientSearchField::VatId => contains_lower(&client.vat_id, query_lower),
        ClientSearchField::RegistrationNumber => {
            contains_lower(&client.registration_number, query_lower)
        }
        ClientSearchField::Country => contains_lower(&client.country, query_lower),
        ClientSearchField::Address => contains_lower(&client.address, query_lower),
        ClientSearchField::Email => contains_lower(&client.email, query_lower),
        ClientSearchField::Phone => contains_lower(&client.phone, query_lower),
        ClientSearchField::Signatory => contains_lower(&client.signatory, query_lower),
    }
}

/// Filters `clients` by `query_lower` and `field`, then sorts references according to `sort`.
pub fn filter_and_sort_clients<'a>(
    clients: &'a [ClientEntry],
    query_lower: &str,
    field: ClientSearchField,
    sort: ClientSort,
) -> Vec<&'a ClientEntry> {
    let mut list: Vec<&'a ClientEntry> = clients
        .iter()
        .filter(|c| client_matches(c, query_lower, field))
        .collect();

    list.sort_by(|a, b| match sort {
        ClientSort::NameAsc => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        ClientSort::NameDesc => b.name.to_lowercase().cmp(&a.name.to_lowercase()),
    });

    list
}

/// Validates basic email syntax (`local@host.tld` with no whitespace or leading/trailing dots on host).
fn is_valid_email(value: &str) -> bool {
    if value.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.is_empty() || domain.contains('@') {
        return false;
    }
    let Some((host, tld)) = domain.rsplit_once('.') else {
        return false;
    };
    !host.is_empty() && !tld.is_empty() && !host.starts_with('.') && !host.ends_with('.')
}

/// Validates client form fields and builds the GraphQL/REST JSON payload.
///
/// Requires non-empty `name`, `registration_number`, `country` (>= 4 chars), and `address`,
/// plus valid email syntax when `email` is provided. Optional blank fields (`vatId`, `email`,
/// `phone`, `signatory`) are serialized as JSON `null`.
pub fn build_client_payload(input: &ClientFormInput) -> Result<Value, String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(crate::i18n::t("clients.enter_client_name").to_string());
    }

    let reg = input.registration_number.trim();
    if reg.is_empty() {
        return Err(crate::i18n::t("common.enter_registration_number").to_string());
    }

    let country = input.country.trim();
    if country.is_empty() {
        return Err(crate::i18n::t("common.enter_country").to_string());
    }
    if country.chars().count() < 4 {
        return Err(crate::i18n::t("clients.country_must_be_at_least_4_characters").to_string());
    }

    let address = input.address.trim();
    if address.is_empty() {
        return Err(crate::i18n::t("clients.enter_address").to_string());
    }

    let email = input.email.trim();
    if !email.is_empty() && !is_valid_email(email) {
        return Err(crate::i18n::t("clients.enter_a_valid_e_mail").to_string());
    }

    let vat_id = input.vat_id.trim();
    let phone = input.phone.trim();
    let signatory = input.signatory.trim();

    Ok(json!({
        "name": name,
        "vatId": if vat_id.is_empty() { Value::Null } else { json!(vat_id) },
        "registrationNumber": reg,
        "country": country,
        "address": address,
        "email": if email.is_empty() { Value::Null } else { json!(email) },
        "phone": if phone.is_empty() { Value::Null } else { json!(phone) },
        "signatory": if signatory.is_empty() { Value::Null } else { json!(signatory) },
    }))
}

/// Validates all agreement creation fields and builds the JSON request payload.
///
/// Verifies that `agreement_date` parses as `YYYY-MM-DD`, `company_id` parses as `i64`, and all
/// contractor/customer legal fields are non-empty, returning localized validation errors otherwise.
pub fn build_agreement_payload(input: &AgreementFormInput) -> Result<Value, String> {
    let agreement_number = input.agreement_number.trim();
    if agreement_number.is_empty() {
        return Err(crate::i18n::t("clients.enter_contract_number").to_string());
    }

    let agreement_date = input.agreement_date.trim();
    if agreement_date.is_empty() {
        return Err(crate::i18n::t("clients.select_contract_date").to_string());
    }
    if NaiveDate::parse_from_str(agreement_date, "%Y-%m-%d").is_err() {
        return Err(crate::i18n::t("clients.enter_contract_date_in_yyyy_mm_dd_format").to_string());
    }

    let payment_terms = input.payment_terms.trim();
    if payment_terms.is_empty() {
        return Err(crate::i18n::t("clients.enter_payment_terms").to_string());
    }

    let company_id: i64 = input
        .company_id
        .trim()
        .parse()
        .map_err(|_| crate::i18n::t("common.select_seller").to_string())?;

    let required = [
        (
            input.contractor_legal_name.trim(),
            crate::i18n::t("clients.enter_seller_legal_name"),
        ),
        (input.contractor_country.trim(), crate::i18n::t("clients.enter_seller_country")),
        (input.contractor_address.trim(), crate::i18n::t("clients.enter_seller_address")),
        (
            input.contractor_signatory.trim(),
            crate::i18n::t("clients.enter_seller_signatory"),
        ),
        (
            input.contractor_authority_basis.trim(),
            crate::i18n::t("clients.enter_seller_authority_basis"),
        ),
        (
            input.customer_legal_name.trim(),
            crate::i18n::t("clients.enter_client_legal_name"),
        ),
        (input.customer_address.trim(), crate::i18n::t("clients.enter_client_address")),
        (input.customer_signatory.trim(), crate::i18n::t("clients.enter_client_signatory")),
        (
            input.customer_authority_basis.trim(),
            crate::i18n::t("clients.enter_client_authority_basis"),
        ),
    ];

    for (val, msg) in required {
        if val.is_empty() {
            return Err(msg.to_string());
        }
    }

    Ok(json!({
        "companyId": company_id,
        "agreementNumber": agreement_number,
        "agreementDate": agreement_date,
        "contractorLegalName": input.contractor_legal_name.trim(),
        "contractorCountry": input.contractor_country.trim(),
        "contractorAddress": input.contractor_address.trim(),
        "contractorSignatory": input.contractor_signatory.trim(),
        "contractorAuthorityBasis": input.contractor_authority_basis.trim(),
        "customerLegalName": input.customer_legal_name.trim(),
        "customerAddress": input.customer_address.trim(),
        "customerSignatory": input.customer_signatory.trim(),
        "customerAuthorityBasis": input.customer_authority_basis.trim(),
        "paymentTerms": payment_terms,
    }))
}

/// Formats an ISO date/timestamp prefix (`YYYY-MM-DD...`) as `DD.MM.YYYY`, returning `"—"` when
/// empty or the trimmed input verbatim if it does not match `YYYY-MM-DD`.
pub fn format_date_ru(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return "—".to_string();
    }
    let date_part = trimmed.get(..10).unwrap_or(trimmed);
    if let Ok(d) = NaiveDate::parse_from_str(date_part, "%Y-%m-%d") {
        return d.format("%d.%m.%Y").to_string();
    }
    trimmed.to_string()
}

/// Formats a client advance balance in EUR with two decimal places, substituting `"0.00 EUR"` for
/// non-finite values.
pub fn format_advance(amount: f64) -> String {
    if !amount.is_finite() {
        return "0.00 EUR".to_string();
    }
    format!("{amount:.2} EUR")
}

/// Formats an optional order total using space-grouped thousands and a comma decimal separator,
/// returning `"—"` when `amount` is `None` or non-finite.
pub fn format_order_amount(amount: Option<f64>) -> String {
    let Some(val) = amount.filter(|v| v.is_finite()) else {
        return "—".to_string();
    };
    let negative = val < 0.0;
    let abs = val.abs();
    let formatted = format!("{abs:.2}");
    let (int_part, frac_part) = formatted.split_once('.').unwrap_or((&formatted, "00"));
    let mut grouped = String::with_capacity(int_part.len() + int_part.len() / 3);
    for (idx, ch) in int_part.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            grouped.push(' ');
        }
        grouped.push(ch);
    }
    let int_grouped: String = grouped.chars().rev().collect();
    if negative {
        format!("-{int_grouped},{frac_part}")
    } else {
        format!("{int_grouped},{frac_part}")
    }
}

/// Maps a backend order status code to its localized label, preserving unknown non-empty codes or
/// returning `"—"` when empty.
pub fn order_status_label(status: &str) -> &str {
    match status {
        "DRAFT" => crate::i18n::t("clients.draft"),
        "CONFIRMED" => crate::i18n::t("clients.confirmed"),
        "INVOICED" => crate::i18n::t("clients.invoiced"),
        "COMPLETED" => crate::i18n::t("clients.completed"),
        "CANCELLED" => crate::i18n::t("clients.cancelled"),
        other if !other.is_empty() => other,
        _ => "—",
    }
}

/// Translates known backend client/agreement error strings into localized UI messages.
pub fn translate_client_error(message: &str) -> String {
    let text = message.trim().trim_end_matches('.');
    let lower = text.to_lowercase();

    match text {
        "Client with this VAT ID already exists" => {
            return crate::i18n::t("clients.a_client_with_this_vat_id_already_exists").to_string();
        }
        "Client name is required" => return crate::i18n::t("clients.enter_client_name").to_string(),
        "Registration number is required" => {
            return crate::i18n::t("common.enter_registration_number").to_string();
        }
        "Country is required" => return crate::i18n::t("common.enter_country").to_string(),
        "Country must contain minimum 4 characters" => {
            return crate::i18n::t("clients.country_must_be_at_least_4_characters").to_string();
        }
        "Address is required" => return crate::i18n::t("clients.enter_address").to_string(),
        "Invalid email address" => return crate::i18n::t("clients.enter_a_valid_e_mail").to_string(),
        _ => {}
    }

    if lower.starts_with("client with id ") && lower.ends_with(" not found") {
        return crate::i18n::t("common.client_not_found").to_string();
    }
    if lower.starts_with("company with id ") && lower.ends_with(" not found") {
        return crate::i18n::t("common.company_not_found").to_string();
    }
    if lower.starts_with("agreement with id ") && lower.contains(" not found") {
        return crate::i18n::t("clients.contract_not_found").to_string();
    }
    if lower.contains("agreement_number") && (lower.contains("duplicate") || lower.contains("unique"))
    {
        return crate::i18n::t("clients.a_contract_with_this_number_already_exists").to_string();
    }

    text.to_string()
}

use crate::json_util::{json_opt_num, json_text};

/// Parses a single client JSON object into `ClientEntry`.
pub fn parse_client(item: &Value) -> ClientEntry {
    ClientEntry {
        id: json_text(item, "id"),
        name: json_text(item, "name"),
        vat_id: json_text(item, "vatId"),
        registration_number: json_text(item, "registrationNumber"),
        country: json_text(item, "country"),
        address: json_text(item, "address"),
        email: json_text(item, "email"),
        phone: json_text(item, "phone"),
        signatory: json_text(item, "signatory"),
        created_at: json_text(item, "createdAt"),
        updated_at: json_text(item, "updatedAt"),
    }
}

/// Parses the GraphQL `clients` array into `Vec<ClientEntry>`.
pub fn parse_clients(data: &Value) -> Vec<ClientEntry> {
    data.get("clients")
        .and_then(Value::as_array)
        .map(|list| list.iter().map(parse_client).collect())
        .unwrap_or_default()
}

/// Parses a single client agreement JSON object into `ClientAgreementEntry`.
pub fn parse_agreement(item: &Value) -> ClientAgreementEntry {
    ClientAgreementEntry {
        id: json_text(item, "id"),
        client_id: json_text(item, "clientId"),
        company_id: json_text(item, "companyId"),
        agreement_number: json_text(item, "agreementNumber"),
        agreement_date: json_text(item, "agreementDate"),
        file_name: json_text(item, "fileName"),
        payment_terms: json_text(item, "paymentTerms"),
    }
}

/// Parses a JSON array of client agreements into `Vec<ClientAgreementEntry>`.
pub fn parse_client_agreements(value: &Value) -> Vec<ClientAgreementEntry> {
    value
        .as_array()
        .map(|list| list.iter().map(parse_agreement).collect())
        .unwrap_or_default()
}

/// Parses `data["client"]["orders"]` from a GraphQL client detail payload into `Vec<ClientOrderEntry>`.
pub fn parse_client_orders(data: &Value) -> Vec<ClientOrderEntry> {
    data.get("client")
        .and_then(|c| c.get("orders"))
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|item| ClientOrderEntry {
                    id: json_text(item, "id"),
                    order_number: json_text(item, "orderNumber"),
                    status: json_text(item, "status"),
                    total_amount: json_opt_num(item, "totalAmount"),
                    created_at: json_text(item, "createdAt"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Extracts the remaining client advance balance (`advanceAmount`) from JSON, defaulting to `0.0`.
pub fn parse_client_advance_rest(value: &Value) -> f64 {
    json_opt_num(value, "advanceAmount").unwrap_or(0.0)
}
