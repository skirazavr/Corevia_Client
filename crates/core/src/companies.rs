//! Seller company domain models, validation/payload builders, and search/sort helpers.
//!
//! Represents internal seller legal entities (`CompanyEntry`) configured in Corevia CRM, along
//! with their banking coordinates, localized search field selectors, form validation, and GraphQL
//! `companySettings` response parsing.

use serde_json::{json, Value};

/// Seller legal entity and banking details configured in Corevia CRM.
#[derive(Debug, Clone)]
pub struct CompanyEntry {
    /// Unique identifier of the company record.
    pub id: String,
    /// Legal company name.
    pub name: String,
    /// Government registration number.
    pub registration_number: String,
    /// Tax / VAT identification number.
    pub vat_id: String,
    /// Registered legal street address.
    pub registration_address: String,
    /// Country of incorporation.
    pub country: String,
    /// Contact phone number.
    pub phone: String,
    /// Contact email address.
    pub email: String,
    /// Authorized signatory name.
    pub signatory: String,
    /// Servicing bank name.
    pub bank_name: String,
    /// Bank account / IBAN number.
    pub bank_account: String,
    /// Servicing bank address.
    pub bank_address: String,
    /// Bank BIC / SWIFT code.
    pub bic: String,
}

/// Target field selector used to filter the companies directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanySearchField {
    /// Match against all searchable company and banking attributes.
    All,
    /// Match against `name`.
    Name,
    /// Match against `registration_address`.
    RegistrationAddress,
    /// Match against `registration_number`.
    RegistrationNumber,
    /// Match against `vat_id`.
    VatId,
    /// Match against `country`.
    Country,
    /// Match against `phone`.
    Phone,
    /// Match against `email`.
    Email,
    /// Match against `bank_name`.
    BankName,
    /// Match against `bank_account`.
    BankAccount,
    /// Match against `bank_address`.
    BankAddress,
    /// Match against `bic`.
    Bic,
}

impl CompanySearchField {
    /// All search field options in UI selector order.
    pub const ALL: [Self; 12] = [
        Self::All,
        Self::Name,
        Self::RegistrationAddress,
        Self::RegistrationNumber,
        Self::VatId,
        Self::Country,
        Self::Phone,
        Self::Email,
        Self::BankName,
        Self::BankAccount,
        Self::BankAddress,
        Self::Bic,
    ];

    /// Returns the backend GraphQL `companyPage(field: ...)` key.
    pub fn api_key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Name => "name",
            Self::RegistrationAddress => "registrationAddress",
            Self::RegistrationNumber => "registrationNumber",
            Self::VatId => "vatId",
            Self::Country => "country",
            Self::Phone => "phone",
            Self::Email => "email",
            Self::BankName => "bankName",
            Self::BankAccount => "bankAccount",
            Self::BankAddress => "bankAddress",
            Self::Bic => "bic",
        }
    }

    /// Returns the full localized label for dropdown menus.
    pub fn label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.search_by_all_fields"),
            Self::Name => crate::i18n::t("common.name_3"),
            Self::RegistrationAddress => crate::i18n::t("companies.reg_address"),
            Self::RegistrationNumber => crate::i18n::t("common.reg_number"),
            Self::VatId => "VAT ID",
            Self::Country => crate::i18n::t("common.country_3"),
            Self::Phone => crate::i18n::t("common.phone_3"),
            Self::Email => "E-mail",
            Self::BankName => crate::i18n::t("companies.bank_2"),
            Self::BankAccount => crate::i18n::t("companies.account_number_3"),
            Self::BankAddress => crate::i18n::t("companies.bank_address_3"),
            Self::Bic => "BIC/SWIFT",
        }
    }

    /// Returns the compact localized label for narrow selector controls.
    pub fn short_label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.all_fields"),
            Self::Name => crate::i18n::t("common.name_3"),
            Self::RegistrationAddress => crate::i18n::t("companies.registered_address_3"),
            Self::RegistrationNumber => crate::i18n::t("common.registration_number_4"),
            Self::VatId => "VAT ID",
            Self::Country => crate::i18n::t("common.country_3"),
            Self::Phone => crate::i18n::t("common.phone_3"),
            Self::Email => "E-mail",
            Self::BankName => crate::i18n::t("companies.bank_2"),
            Self::BankAccount => crate::i18n::t("companies.account_number_3"),
            Self::BankAddress => crate::i18n::t("companies.bank_address_3"),
            Self::Bic => "BIC/SWIFT",
        }
    }
}

/// Sort order options for the seller companies list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanySort {
    /// Alphabetical ascending by company name (`A -> Z`).
    NameAsc,
    /// Alphabetical descending by company name (`Z -> A`).
    NameDesc,
}

impl CompanySort {
    /// All supported sort options in UI order.
    pub const ALL: [Self; 2] = [Self::NameAsc, Self::NameDesc];

    /// Returns the backend GraphQL `companyPage(sort: ...)` key.
    pub fn api_key(self) -> &'static str {
        match self {
            Self::NameAsc => "nameAsc",
            Self::NameDesc => "nameDesc",
        }
    }

    /// Returns the localized display label for this sort order.
    pub fn label(self) -> &'static str {
        match self {
            Self::NameAsc => crate::i18n::t("common.name_a_z"),
            Self::NameDesc => crate::i18n::t("common.name_z_a"),
        }
    }
}

/// Mutable form state used when creating or editing a seller company.
#[derive(Debug, Clone, Default)]
pub struct CompanyFormInput {
    /// Company legal name.
    pub name: String,
    /// Registered legal address.
    pub registration_address: String,
    /// Registration number.
    pub registration_number: String,
    /// VAT / tax ID.
    pub vat_id: String,
    /// Country of registration.
    pub country: String,
    /// Contact phone number.
    pub phone: String,
    /// Contact email address.
    pub email: String,
    /// Authorized signatory name.
    pub signatory: String,
    /// Servicing bank name.
    pub bank_name: String,
    /// Bank account / IBAN.
    pub bank_account: String,
    /// Servicing bank address.
    pub bank_address: String,
    /// Bank BIC / SWIFT code.
    pub bic: String,
}

/// Returns `true` if `value` is non-empty and contains `query_lower` case-insensitively.
fn contains_lower(value: &str, query_lower: &str) -> bool {
    !value.is_empty() && crate::search::contains_fuzzy(value, query_lower)
}

/// Returns `true` if `company` matches `query_lower` within the selected `field`.
///
/// An empty `query_lower` matches all companies. Callers are expected to pass `query_lower`
/// already lowercased.
pub fn company_matches(
    company: &CompanyEntry,
    query_lower: &str,
    field: CompanySearchField,
) -> bool {
    if query_lower.is_empty() {
        return true;
    }

    match field {
        CompanySearchField::All => [
            company.name.as_str(),
            company.registration_number.as_str(),
            company.vat_id.as_str(),
            company.country.as_str(),
            company.registration_address.as_str(),
            company.email.as_str(),
            company.phone.as_str(),
            company.bank_name.as_str(),
            company.bank_account.as_str(),
            company.bank_address.as_str(),
            company.bic.as_str(),
        ]
        .iter()
        .any(|v| contains_lower(v, query_lower)),
        CompanySearchField::Name => contains_lower(&company.name, query_lower),
        CompanySearchField::RegistrationAddress => {
            contains_lower(&company.registration_address, query_lower)
        }
        CompanySearchField::RegistrationNumber => {
            contains_lower(&company.registration_number, query_lower)
        }
        CompanySearchField::VatId => contains_lower(&company.vat_id, query_lower),
        CompanySearchField::Country => contains_lower(&company.country, query_lower),
        CompanySearchField::Phone => contains_lower(&company.phone, query_lower),
        CompanySearchField::Email => contains_lower(&company.email, query_lower),
        CompanySearchField::BankName => contains_lower(&company.bank_name, query_lower),
        CompanySearchField::BankAccount => contains_lower(&company.bank_account, query_lower),
        CompanySearchField::BankAddress => contains_lower(&company.bank_address, query_lower),
        CompanySearchField::Bic => contains_lower(&company.bic, query_lower),
    }
}

/// Filters `companies` by `query_lower` and `field`, then sorts references according to `sort`.
///
/// Performs case-insensitive lexicographical comparison on `name`.
pub fn filter_and_sort_companies<'a>(
    companies: &'a [CompanyEntry],
    query_lower: &str,
    field: CompanySearchField,
    sort: CompanySort,
) -> Vec<&'a CompanyEntry> {
    let mut list: Vec<&'a CompanyEntry> = companies
        .iter()
        .filter(|c| company_matches(c, query_lower, field))
        .collect();

    list.sort_by(|a, b| match sort {
        CompanySort::NameAsc => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        CompanySort::NameDesc => b.name.to_lowercase().cmp(&a.name.to_lowercase()),
    });

    list
}

/// Validates all required company fields and builds the trimmed JSON request payload.
///
/// Every field in `CompanyFormInput` is mandatory; returns a localized error message for the
/// first missing field after trimming whitespace.
pub fn build_company_payload(input: &CompanyFormInput) -> Result<Value, String> {
    let required = [
        (input.name.trim(), crate::i18n::t("companies.enter_company_name")),
        (input.registration_address.trim(), crate::i18n::t("companies.enter_registered_address")),
        (input.registration_number.trim(), crate::i18n::t("common.enter_registration_number")),
        (input.vat_id.trim(), crate::i18n::t("companies.enter_vat_id")),
        (input.country.trim(), crate::i18n::t("common.enter_country")),
        (input.phone.trim(), crate::i18n::t("companies.enter_phone")),
        (input.email.trim(), crate::i18n::t("companies.enter_e_mail")),
        (input.signatory.trim(), crate::i18n::t("companies.enter_signatory")),
        (input.bank_name.trim(), crate::i18n::t("companies.enter_bank_name")),
        (input.bank_account.trim(), crate::i18n::t("companies.enter_account_number")),
        (input.bank_address.trim(), crate::i18n::t("companies.enter_bank_address")),
        (input.bic.trim(), crate::i18n::t("companies.enter_bic_swift")),
    ];

    for (val, msg) in required {
        if val.is_empty() {
            return Err(msg.to_string());
        }
    }

    Ok(json!({
        "name": input.name.trim(),
        "registrationNumber": input.registration_number.trim(),
        "registrationAddress": input.registration_address.trim(),
        "vatId": input.vat_id.trim(),
        "country": input.country.trim(),
        "phone": input.phone.trim(),
        "email": input.email.trim(),
        "signatory": input.signatory.trim(),
        "bankName": input.bank_name.trim(),
        "bankAccount": input.bank_account.trim(),
        "bankAddress": input.bank_address.trim(),
        "bic": input.bic.trim(),
    }))
}

/// Translates known backend company error messages into localized UI strings.
///
/// Strips trailing periods and maps `"company with id ... not found"` messages to
/// `"common.company_not_found"`, returning unrecognized messages trimmed.
pub fn translate_company_error(message: &str) -> String {
    let text = message.trim().trim_end_matches('.');
    let lower = text.to_lowercase();

    if lower.starts_with("company with id ") && lower.ends_with(" not found") {
        return crate::i18n::t("common.company_not_found").to_string();
    }

    text.to_string()
}

use crate::json_util::json_text;

/// Parses a single company JSON object into a `CompanyEntry`.
pub fn parse_company(item: &Value) -> CompanyEntry {
    CompanyEntry {
        id: json_text(item, "id"),
        name: json_text(item, "name"),
        registration_number: json_text(item, "registrationNumber"),
        vat_id: json_text(item, "vatId"),
        registration_address: json_text(item, "registrationAddress"),
        country: json_text(item, "country"),
        phone: json_text(item, "phone"),
        email: json_text(item, "email"),
        signatory: json_text(item, "signatory"),
        bank_name: json_text(item, "bankName"),
        bank_account: json_text(item, "bankAccount"),
        bank_address: json_text(item, "bankAddress"),
        bic: json_text(item, "bic"),
    }
}

/// Parses the GraphQL `companySettings` array into a `Vec<CompanyEntry>`.
///
/// Returns an empty vector if `data["companySettings"]` is missing or not an array.
pub fn parse_companies(data: &Value) -> Vec<CompanyEntry> {
    data.get("companySettings")
        .and_then(Value::as_array)
        .map(|list| list.iter().map(parse_company).collect())
        .unwrap_or_default()
}
