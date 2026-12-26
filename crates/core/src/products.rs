//! Product catalog models, search/sort helpers, form validation, and JSON parsing.
//!
//! This module backs the Products catalog view in Corevia Client. It defines
//! `ProductEntry`, search field and sort selectors, form validation and JSON
//! payload construction (`build_product_payload`), category extraction, and
//! backend error localization.
//!
//! # Invariants
//! - Currency codes default to `"EUR"` when omitted and are validated to be
//!   exactly 3 ASCII letters when building payloads.
//! - Prices accept `.` or `,` decimal separators, must be finite and
//!   non-negative, and are rounded to two decimal places before submission.

use crate::payments::format_price;
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// A product catalog item synchronized with the backend.
#[derive(Debug, Clone)]
pub struct ProductEntry {
    /// Unique product identifier.
    pub id: String,
    /// Stock keeping unit code (may be empty).
    pub sku: String,
    /// Product display name.
    pub name: String,
    /// Optional detailed description.
    pub description: String,
    /// Optional product category label.
    pub category: String,
    /// Unit of measure (defaults to localized `"pcs"` when omitted by the backend).
    pub unit: String,
    /// Default gross unit price.
    pub default_price: f64,
    /// Three-letter ISO currency code (defaults to `"EUR"`).
    pub currency: String,
}

/// Target field selector for filtering the product catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductSearchField {
    /// Search across SKU, name, description, category, unit, currency, and formatted price.
    All,
    /// Search only by product name.
    Name,
    /// Search only by product description.
    Description,
    /// Search only by product category.
    Category,
    /// Search only by SKU.
    Sku,
}

impl ProductSearchField {
    /// All product search field variants in UI order.
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Name,
        Self::Description,
        Self::Category,
        Self::Sku,
    ];

    /// Returns the full localized label for dropdown selectors.
    pub fn label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.search_by_all_fields"),
            Self::Name => crate::i18n::t("common.name_3"),
            Self::Description => crate::i18n::t("common.description_2"),
            Self::Category => crate::i18n::t("products.category_2"),
            Self::Sku => "SKU",
        }
    }

    /// Returns the backend GraphQL `productPage(field: ...)` key.
    pub fn api_key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Name => "name",
            Self::Description => "description",
            Self::Category => "category",
            Self::Sku => "sku",
        }
    }

    /// Returns a compact localized label for filter chips.
    pub fn short_label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.all_fields"),
            Self::Name => crate::i18n::t("common.name_3"),
            Self::Description => crate::i18n::t("common.description_2"),
            Self::Category => crate::i18n::t("products.category_2"),
            Self::Sku => "SKU",
        }
    }
}

/// Sort order options for the Products catalog list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductSort {
    /// Case-insensitive ascending alphabetical order by `name`.
    NameAsc,
    /// Case-insensitive descending alphabetical order by `name`.
    NameDesc,
    /// Highest `default_price` first.
    PriceDesc,
    /// Lowest `default_price` first.
    PriceAsc,
}

impl ProductSort {
    /// All product sort modes in UI menu order.
    pub const ALL: [Self; 4] = [
        Self::NameAsc,
        Self::NameDesc,
        Self::PriceDesc,
        Self::PriceAsc,
    ];

    /// Returns the backend GraphQL `productPage(sort: ...)` key.
    pub fn api_key(self) -> &'static str {
        match self {
            Self::NameAsc => "nameAsc",
            Self::NameDesc => "nameDesc",
            Self::PriceDesc => "priceDesc",
            Self::PriceAsc => "priceAsc",
        }
    }

    /// Returns the localized label for this sort mode.
    pub fn label(self) -> &'static str {
        match self {
            Self::NameAsc => crate::i18n::t("common.name_a_z"),
            Self::NameDesc => crate::i18n::t("common.name_z_a"),
            Self::PriceDesc => crate::i18n::t("common.price_high_to_low"),
            Self::PriceAsc => crate::i18n::t("common.price_low_to_high"),
        }
    }
}

/// Raw user input fields from the create/edit product modal.
#[derive(Debug, Clone)]
pub struct ProductFormInput {
    /// Product name input.
    pub name: String,
    /// Optional SKU input.
    pub sku: String,
    /// Raw price input text.
    pub default_price_raw: String,
    /// Three-letter currency input text (defaults to `"EUR"` when blank).
    pub currency: String,
    /// Optional category input.
    pub category: String,
    /// Optional description input.
    pub description: String,
}

/// Formats a product price with its currency via `crate::payments::format_price`.
pub fn format_product_price(price: f64, currency: &str) -> String {
    format_price(price, currency)
}

/// Collects sorted, deduplicated non-empty product categories from `products`.
pub fn unique_categories(products: &[ProductEntry]) -> Vec<String> {
    let mut set = BTreeSet::new();
    for p in products {
        let cat = p.category.trim();
        if !cat.is_empty() {
            set.insert(cat.to_string());
        }
    }
    set.into_iter().collect()
}

/// Performs a case-insensitive substring check, returning `false` if `value` is empty.
fn contains_lower(value: &str, query_lower: &str) -> bool {
    !value.is_empty() && crate::search::contains_fuzzy(value, query_lower)
}

/// Returns `true` if `product` matches the lowercase `query_lower` within `field`.
pub fn product_matches(
    product: &ProductEntry,
    query_lower: &str,
    field: ProductSearchField,
) -> bool {
    if query_lower.is_empty() {
        return true;
    }

    match field {
        ProductSearchField::All => {
            contains_lower(&product.sku, query_lower)
                || contains_lower(&product.name, query_lower)
                || contains_lower(&product.description, query_lower)
                || contains_lower(&product.category, query_lower)
                || contains_lower(&product.unit, query_lower)
                || contains_lower(&product.currency, query_lower)
                || format!("{:.2}", product.default_price).contains(query_lower)
        }
        ProductSearchField::Name => contains_lower(&product.name, query_lower),
        ProductSearchField::Description => contains_lower(&product.description, query_lower),
        ProductSearchField::Category => contains_lower(&product.category, query_lower),
        ProductSearchField::Sku => contains_lower(&product.sku, query_lower),
    }
}

/// Filters `products` by `query_lower` in `field` and sorts the matches according to `sort`.
pub fn filter_and_sort_products<'a>(
    products: &'a [ProductEntry],
    query_lower: &str,
    field: ProductSearchField,
    sort: ProductSort,
) -> Vec<&'a ProductEntry> {
    let mut list: Vec<&'a ProductEntry> = products
        .iter()
        .filter(|p| product_matches(p, query_lower, field))
        .collect();

    list.sort_by(|a, b| match sort {
        ProductSort::NameAsc => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        ProductSort::NameDesc => b.name.to_lowercase().cmp(&a.name.to_lowercase()),
        ProductSort::PriceAsc => a
            .default_price
            .partial_cmp(&b.default_price)
            .unwrap_or(std::cmp::Ordering::Equal),
        ProductSort::PriceDesc => b
            .default_price
            .partial_cmp(&a.default_price)
            .unwrap_or(std::cmp::Ordering::Equal),
    });

    list
}

/// Validates `ProductFormInput` and builds the JSON request payload for creating or updating a product.
///
/// Requires a non-empty `name`, a finite non-negative price (rounded to 2
/// decimals), and either a blank currency (defaulted to `"EUR"`) or a
/// 3-letter ASCII alphabetic currency code (uppercased). Empty optional text
/// fields (`sku`, `description`, `category`) are serialized as `null`.
pub fn build_product_payload(input: &ProductFormInput) -> Result<Value, String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(crate::i18n::t("products.enter_product_name").to_string());
    }

    let normalized_price = input.default_price_raw.trim().replace(',', ".");
    let price: f64 = normalized_price
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite() && *v >= 0.0)
        .ok_or_else(|| crate::i18n::t("products.enter_a_valid_price").to_string())?;
    let rounded_price = (price * 100.0).round() / 100.0;

    let raw_cur = input.currency.trim();
    let currency = if raw_cur.is_empty() {
        "EUR".to_string()
    } else {
        raw_cur.to_uppercase()
    };
    if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_alphabetic()) {
        return Err(crate::i18n::t("products.enter_a_3_letter_currency_code_e_g_eur").to_string());
    }

    let sku = input.sku.trim();
    let description = input.description.trim();
    let category = input.category.trim();

    Ok(json!({
        "sku": if sku.is_empty() { Value::Null } else { json!(sku) },
        "name": name,
        "description": if description.is_empty() { Value::Null } else { json!(description) },
        "category": if category.is_empty() { Value::Null } else { json!(category) },
        "defaultPrice": rounded_price,
        "currency": currency,
    }))
}

/// Maps known backend product errors (duplicate SKU or not-found messages) to localized strings.
///
/// Uses `for_edit` to choose between save vs. create wording for duplicate SKU conflicts.
pub fn translate_product_error(message: &str, for_edit: bool) -> String {
    let text = message.trim().trim_end_matches('.');
    let lower = text.to_lowercase();

    if lower.contains("sku") && lower.contains("already exists") {
        return if for_edit {
            crate::i18n::t("products.cannot_save_product_sku_already_exists").to_string()
        } else {
            crate::i18n::t("products.cannot_create_product_sku_already_exists").to_string()
        };
    }

    if lower.starts_with("product with id ") && lower.ends_with(" not found") {
        return crate::i18n::t("common.product_not_found").to_string();
    }

    if lower.starts_with("product with sku ") && lower.ends_with(" not found") {
        return crate::i18n::t("products.product_with_this_sku_not_found").to_string();
    }

    text.to_string()
}

use crate::json_util::{json_num, json_text};

/// Parses a single JSON product object into a `ProductEntry`.
pub fn parse_product(item: &Value) -> ProductEntry {
    let cur = json_text(item, "currency");
    let unit = json_text(item, "unit");

    ProductEntry {
        id: json_text(item, "id"),
        sku: json_text(item, "sku"),
        name: json_text(item, "name"),
        description: json_text(item, "description"),
        category: json_text(item, "category"),
        unit: if unit.is_empty() {
            crate::i18n::t("common.pcs").to_string()
        } else {
            unit
        },
        default_price: json_num(item, "defaultPrice"),
        currency: if cur.is_empty() {
            "EUR".to_string()
        } else {
            cur
        },
    }
}

/// Parses the `products` array from a GraphQL/REST response object.
pub fn parse_products(data: &Value) -> Vec<ProductEntry> {
    data.get("products")
        .and_then(Value::as_array)
        .map(|list| list.iter().map(parse_product).collect())
        .unwrap_or_default()
}
