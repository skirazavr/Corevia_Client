//! Document archive domain model, GraphQL payload parser, and search/category filtering.
//!
//! Normalizes both client agreements (`AGREEMENT`) and order/invoice PDFs (`ORDER`) returned by the
//! backend `documents` GraphQL query into display-ready `DocumentEntry` values with localized
//! fallbacks, relation labels, and creation/update timestamps.

use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use serde_json::Value;

/// Category filter applied to the documents archive view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentFilter {
    /// Show all document categories.
    All,
    /// Show only client contracts (`category == "AGREEMENT"`).
    Agreement,
    /// Show only deal/invoice documents (`category == "ORDER"`).
    Order,
}

impl DocumentFilter {
    /// Returns the backend GraphQL `documentPage(category: ...)` key.
    pub fn api_key(self) -> &'static str {
        match self {
            Self::All => "ALL",
            Self::Agreement => "AGREEMENT",
            Self::Order => "ORDER",
        }
    }
}

/// Normalized document record ready for display and download in the documents view.
#[derive(Debug, Clone)]
pub struct DocumentEntry {
    /// Composite key (`"{category}:{id}"`) uniquely identifying the document across categories.
    pub key: String,
    /// Document category (`"AGREEMENT"` or `"ORDER"`).
    pub category: String,
    /// Raw document type code (e.g. `"PROFORMA_INVOICE"`, `"FAKTURA"`, `"AGREEMENT"`).
    pub doc_type: String,
    /// Localized human-readable document type label.
    pub type_label: String,
    /// Display name of the document (falls back to `type_label` when absent).
    pub name: String,
    /// Original server filename, or empty if unspecified.
    pub raw_file_name: String,
    /// Display filename with localized placeholder when `raw_file_name` is empty.
    pub file_name_display: String,
    /// Associated client name or localized `"no client specified"` fallback.
    pub client_name: String,
    /// Associated seller company name or localized `"seller not specified"` fallback.
    pub company_name: String,
    /// Associated deal/order number, or `"—"` when not linked to a deal.
    pub order_number: String,
    /// Localized relation summary (e.g. client contract vs. specific deal).
    pub relation: String,
    /// Localized label indicating whether `date_text` represents creation or last update.
    pub date_label: &'static str,
    /// Formatted `DD.MM.YYYY` date string, or `"—"` if no valid timestamp was provided.
    pub date_text: String,
    /// Relative or absolute download URL returned by the backend.
    pub url: String,
}

/// Maps a backend document type code to a localized display string.
///
/// Known codes (`"PROFORMA_INVOICE"`, `"FAKTURA"`, `"AGREEMENT"`) resolve via `i18n`; non-empty
/// unknown codes are returned verbatim, and empty strings fall back to `"documents.document"`.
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

/// Parses an RFC 3339 or naive ISO-8601 timestamp string into local `DateTime<Local>`.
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

/// Formats an optional local timestamp as `DD.MM.YYYY`, returning `"—"` when `None`.
fn format_date(dt: Option<DateTime<Local>>) -> String {
    dt.map(|d| d.format("%d.%m.%Y").to_string())
        .unwrap_or_else(|| "—".to_string())
}

/// Parses the GraphQL `documents` payload into a list of `DocumentEntry` records.
///
/// Returns an error with a localized message if `data["documents"]` is missing or not an array.
/// Compares `createdAt` and `updatedAt` millisecond timestamps to choose between `"created"` and
/// `"updated"` labels.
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

/// Target field selector for searching documents in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentSearchField {
    /// Search across all searchable document attributes.
    All,
    /// Match against document name or localized type label.
    Name,
    /// Match against the displayed file name.
    File,
    /// Match against the client name.
    Client,
    /// Match against the seller company name.
    Company,
    /// Match against the order number or relation text.
    Order,
}

impl DocumentSearchField {
    /// All search field options in UI selector order.
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Name,
        Self::File,
        Self::Client,
        Self::Company,
        Self::Order,
    ];

    /// Returns the full localized label for dropdowns.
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

    /// Returns the compact localized label for narrow selector pills.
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

/// Returns `true` if `doc` satisfies the category `filter` and matches the lowercase `query`.
///
/// Callers must pass `query` already lowercased. An empty `query` matches every document that
/// passes `filter`.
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
