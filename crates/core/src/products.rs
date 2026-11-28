use crate::payments::format_price;
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
pub struct ProductEntry {
    pub id: String,
    pub sku: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub unit: String,
    pub default_price: f64,
    pub currency: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductSearchField {
    All,
    Name,
    Description,
    Category,
    Sku,
}

impl ProductSearchField {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Name,
        Self::Description,
        Self::Category,
        Self::Sku,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.search_by_all_fields"),
            Self::Name => crate::i18n::t("common.name_3"),
            Self::Description => crate::i18n::t("common.description_2"),
            Self::Category => crate::i18n::t("products.category_2"),
            Self::Sku => "SKU",
        }
    }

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductSort {
    NameAsc,
    NameDesc,
    PriceDesc,
    PriceAsc,
}

impl ProductSort {
    pub const ALL: [Self; 4] = [
        Self::NameAsc,
        Self::NameDesc,
        Self::PriceDesc,
        Self::PriceAsc,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::NameAsc => crate::i18n::t("common.name_a_z"),
            Self::NameDesc => crate::i18n::t("common.name_z_a"),
            Self::PriceDesc => crate::i18n::t("common.price_high_to_low"),
            Self::PriceAsc => crate::i18n::t("common.price_low_to_high"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProductFormInput {
    pub name: String,
    pub sku: String,
    pub default_price_raw: String,
    pub currency: String,
    pub category: String,
    pub description: String,
}

pub fn format_product_price(price: f64, currency: &str) -> String {
    format_price(price, currency)
}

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

fn contains_lower(value: &str, query_lower: &str) -> bool {
    !value.is_empty() && value.to_lowercase().contains(query_lower)
}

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

pub fn parse_products(data: &Value) -> Vec<ProductEntry> {
    data.get("products")
        .and_then(Value::as_array)
        .map(|list| list.iter().map(parse_product).collect())
        .unwrap_or_default()
}
