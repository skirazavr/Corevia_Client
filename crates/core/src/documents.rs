use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentFilter {
    All,
    Agreement,
    Order,
}

#[derive(Debug, Clone)]
pub struct DocumentEntry {
    pub key: String,
    pub category: String,
    pub doc_type: String,
    pub type_label: String,
    pub name: String,
    pub raw_file_name: String,
    pub file_name_display: String,
    pub client_name: String,
    pub company_name: String,
    pub order_number: String,
    pub relation: String,
    pub date_label: &'static str,
    pub date_text: String,
    pub url: String,
}

pub fn format_document_type(doc_type: &str) -> String {
    match doc_type {
        "PROFORMA_INVOICE" => crate::i18n::t("documents.proforma_invoice").to_string(),
        "FAKTURA" => crate::i18n::t("documents.bill").to_string(),
        "AGREEMENT" => crate::i18n::t("common.contract").to_string(),
        other if !other.is_empty() => other.to_string(),
        _ => crate::i18n::t("documents.document").to_string(),
    }
}

use crate::json_util::json_text;

fn parse_timestamp(value: &str) -> Option<DateTime<Local>> {
    if value.is_empty() {
        return None;
    }

    if let Ok(dt) = DateTime::parse_from_rfc3339(value) {
        return Some(dt.with_timezone(&Local));
    }

    ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M"]
        .iter()
        .find_map(|fmt| NaiveDateTime::parse_from_str(value, fmt).ok())
        .and_then(|naive| Local.from_local_datetime(&naive).single())
}

fn format_date(dt: Option<DateTime<Local>>) -> String {
    dt.map(|d| d.format("%d.%m.%Y").to_string())
        .unwrap_or_else(|| "—".to_string())
}

pub fn parse_documents(data: &Value) -> Result<Vec<DocumentEntry>, String> {
    let list = data
        .get("documents")
        .and_then(Value::as_array)
        .ok_or_else(|| crate::i18n::t("documents.server_returned_an_invalid_documents_list").to_string())?;

    let mut out = Vec::with_capacity(list.len());

    for item in list {
        let id = json_text(item, "id");
        let category = json_text(item, "category");
        let doc_type = json_text(item, "type");
        let type_label = format_document_type(&doc_type);

        let raw_name = json_text(item, "name");
        let name = if raw_name.is_empty() {
            type_label.clone()
        } else {
            raw_name
        };

        let raw_file_name = json_text(item, "fileName");
        let file_name_display = if raw_file_name.is_empty() {
            crate::i18n::t("documents.file_not_specified").to_string()
        } else {
            raw_file_name.clone()
        };

        let raw_client = json_text(item, "clientName");
        let client_name = if raw_client.is_empty() {
            crate::i18n::t("common.no_client_specified").to_string()
        } else {
            raw_client
        };

        let raw_company = json_text(item, "companyName");
        let company_name = if raw_company.is_empty() {
            crate::i18n::t("documents.seller_not_specified").to_string()
        } else {
            raw_company
        };

        let raw_order = json_text(item, "orderNumber");
        let order_number = if raw_order.is_empty() {
            "—".to_string()
        } else {
            raw_order
        };

        let relation = if category == "AGREEMENT" {
            crate::i18n::t("documents.client_contract").to_string()
        } else {
            crate::i18n::tf("documents.deal", &[&order_number])
        };

        let created_dt = parse_timestamp(&json_text(item, "createdAt"));
        let updated_dt = parse_timestamp(&json_text(item, "updatedAt"));
        let was_updated = match (created_dt, updated_dt) {
            (Some(c), Some(u)) => u.timestamp_millis() != c.timestamp_millis(),
            _ => false,
        };

        let (date_label, date_text) = if was_updated {
            (crate::i18n::t("documents.updated"), format_date(updated_dt))
        } else {
            (crate::i18n::t("documents.created"), format_date(created_dt))
        };

        let url = json_text(item, "url");

        out.push(DocumentEntry {
            key: format!("{category}:{id}"),
            category,
            doc_type,
            type_label,
            name,
            raw_file_name,
            file_name_display,
            client_name,
            company_name,
            order_number,
            relation,
            date_label,
            date_text,
            url,
        });
    }

    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentSearchField {
    All,
    Name,
    File,
    Client,
    Company,
    Order,
}

impl DocumentSearchField {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Name,
        Self::File,
        Self::Client,
        Self::Company,
        Self::Order,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.search_by_all_fields"),
            Self::Name => crate::i18n::t("common.name_3"),
            Self::File => crate::i18n::t("chats.file"),
            Self::Client => crate::i18n::t("common.client_2"),
            Self::Company => crate::i18n::t("common.seller_2"),
            Self::Order => crate::i18n::t("common.deal"),
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.all_fields"),
            Self::Name => crate::i18n::t("common.name_3"),
            Self::File => crate::i18n::t("chats.file"),
            Self::Client => crate::i18n::t("common.client_2"),
            Self::Company => crate::i18n::t("common.seller_2"),
            Self::Order => crate::i18n::t("common.deal"),
        }
    }
}

pub fn document_matches(
    doc: &DocumentEntry,
    filter: DocumentFilter,
    query: &str,
    field: DocumentSearchField,
) -> bool {
    match filter {
        DocumentFilter::All => {}
        DocumentFilter::Agreement if doc.category != "AGREEMENT" => return false,
        DocumentFilter::Order if doc.category != "ORDER" => return false,
        _ => {}
    }

    if query.is_empty() {
        return true;
    }

    match field {
        DocumentSearchField::All => [
            doc.name.as_str(),
            doc.raw_file_name.as_str(),
            doc.client_name.as_str(),
            doc.company_name.as_str(),
            doc.order_number.as_str(),
            doc.relation.as_str(),
            doc.type_label.as_str(),
        ]
        .iter()
        .any(|f| !f.is_empty() && f.to_lowercase().contains(query)),
        DocumentSearchField::Name => {
            doc.name.to_lowercase().contains(query)
                || doc.type_label.to_lowercase().contains(query)
        }
        DocumentSearchField::File => doc.file_name_display.to_lowercase().contains(query),
        DocumentSearchField::Client => doc.client_name.to_lowercase().contains(query),
        DocumentSearchField::Company => doc.company_name.to_lowercase().contains(query),
        DocumentSearchField::Order => {
            doc.order_number.to_lowercase().contains(query)
                || doc.relation.to_lowercase().contains(query)
        }
    }
}
