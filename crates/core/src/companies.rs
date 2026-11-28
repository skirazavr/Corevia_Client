use serde_json::{json, Value};

#[derive(Debug, Clone)]
pub struct CompanyEntry {
    pub id: String,
    pub name: String,
    pub registration_number: String,
    pub vat_id: String,
    pub registration_address: String,
    pub country: String,
    pub phone: String,
    pub email: String,
    pub signatory: String,
    pub bank_name: String,
    pub bank_account: String,
    pub bank_address: String,
    pub bic: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanySearchField {
    All,
    Name,
    RegistrationAddress,
    RegistrationNumber,
    VatId,
    Country,
    Phone,
    Email,
    BankName,
    BankAccount,
    BankAddress,
    Bic,
}

impl CompanySearchField {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanySort {
    NameAsc,
    NameDesc,
}

impl CompanySort {
    pub const ALL: [Self; 2] = [Self::NameAsc, Self::NameDesc];

    pub fn label(self) -> &'static str {
        match self {
            Self::NameAsc => crate::i18n::t("common.name_a_z"),
            Self::NameDesc => crate::i18n::t("common.name_z_a"),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CompanyFormInput {
    pub name: String,
    pub registration_address: String,
    pub registration_number: String,
    pub vat_id: String,
    pub country: String,
    pub phone: String,
    pub email: String,
    pub signatory: String,
    pub bank_name: String,
    pub bank_account: String,
    pub bank_address: String,
    pub bic: String,
}

fn contains_lower(value: &str, query_lower: &str) -> bool {
    !value.is_empty() && value.to_lowercase().contains(query_lower)
}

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

pub fn translate_company_error(message: &str) -> String {
    let text = message.trim().trim_end_matches('.');
    let lower = text.to_lowercase();

    if lower.starts_with("company with id ") && lower.ends_with(" not found") {
        return crate::i18n::t("common.company_not_found").to_string();
    }

    text.to_string()
}

use crate::json_util::json_text;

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

pub fn parse_companies(data: &Value) -> Vec<CompanyEntry> {
    data.get("companySettings")
        .and_then(Value::as_array)
        .map(|list| list.iter().map(parse_company).collect())
        .unwrap_or_default()
}
