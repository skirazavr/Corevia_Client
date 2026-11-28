use chrono::{DateTime, Local};
use serde_json::{json, Value};
use std::cmp::Ordering;

#[derive(Debug, Clone)]
pub struct OrderItemEntry {
    pub id: String,
    pub product_id: String,
    pub product_name: String,
    pub product_sku: String,
    pub product_description: String,
    pub quantity: f64,
    pub unit_price: f64,
    pub vat_rate: f64,
    pub net_amount: f64,
    pub vat_amount: f64,
    pub total_amount: f64,
}

#[derive(Debug, Clone)]
pub struct OrderEntry {
    pub id: String,
    pub company_id: String,
    pub company_name: String,
    pub client_id: String,
    pub client_name: String,
    pub order_number: String,
    pub status: String,
    pub closed: bool,
    pub net_amount: f64,
    pub vat_amount: f64,
    pub total_amount: f64,
    pub items: Vec<OrderItemEntry>,
    pub created_at: String,
    pub updated_at: String,
    pub created_display: String,
    pub created_date_only: String,
    pub created_ts: i64,
    pub faktura_exists: bool,
    pub assigned_to_id: String,
    pub assigned_to_name: String,
}

impl OrderEntry {
    pub fn is_cancelled(&self) -> bool {
        self.status == "CANCELLED"
    }

    pub fn is_active(&self) -> bool {
        !self.closed && !self.is_cancelled()
    }

    pub fn status_badge(&self) -> &'static str {
        if self.is_cancelled() {
            crate::i18n::t("shell.cancelled")
        } else if self.closed {
            crate::i18n::t("orders.closed")
        } else {
            crate::i18n::t("orders.active")
        }
    }
}

#[derive(Debug, Clone)]
pub struct OrderManagerOption {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub initials: String,
    pub has_avatar: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderSearchField {
    All,
    OrderNumber,
    Company,
    Client,
    CreatedAt,
}

impl OrderSearchField {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::OrderNumber,
        Self::Company,
        Self::Client,
        Self::CreatedAt,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.search_by_all_fields"),
            Self::OrderNumber => crate::i18n::t("orders.deal_number"),
            Self::Company => crate::i18n::t("common.seller_2"),
            Self::Client => crate::i18n::t("orders.buyer_3"),
            Self::CreatedAt => crate::i18n::t("orders.created_date"),
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.all_fields"),
            Self::OrderNumber => crate::i18n::t("orders.deal_number"),
            Self::Company => crate::i18n::t("common.seller_2"),
            Self::Client => crate::i18n::t("orders.buyer_3"),
            Self::CreatedAt => crate::i18n::t("orders.created_date"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderStatusFilter {
    Active,
    Cancelled,
    Closed,
    All,
}

impl OrderStatusFilter {
    pub const ALL: [Self; 4] = [Self::Active, Self::Cancelled, Self::Closed, Self::All];

    pub fn label(self) -> &'static str {
        match self {
            Self::Active => crate::i18n::t("shell.active_deals"),
            Self::Cancelled => crate::i18n::t("common.cancelled_deals"),
            Self::Closed => crate::i18n::t("orders.closed_deals"),
            Self::All => crate::i18n::t("orders.all_deals"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderSort {
    CreatedDesc,
    CreatedAsc,
    TotalDesc,
    TotalAsc,
    NumberAsc,
    NumberDesc,
}

impl OrderSort {
    pub const ALL: [Self; 6] = [
        Self::CreatedDesc,
        Self::CreatedAsc,
        Self::TotalDesc,
        Self::TotalAsc,
        Self::NumberAsc,
        Self::NumberDesc,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CreatedDesc => crate::i18n::t("orders.newest_first"),
            Self::CreatedAsc => crate::i18n::t("orders.oldest_first"),
            Self::TotalDesc => crate::i18n::t("common.price_high_to_low"),
            Self::TotalAsc => crate::i18n::t("common.price_low_to_high"),
            Self::NumberAsc => crate::i18n::t("orders.deal_number_a_z"),
            Self::NumberDesc => crate::i18n::t("orders.deal_number_z_a"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct OrderItemDraft {
    pub product_id: String,
    pub quantity: String,
    pub unit_price: String,
    pub vat_rate: String,
}

impl OrderItemDraft {
    pub fn new_for_create() -> Self {
        Self {
            product_id: String::new(),
            quantity: "1".to_string(),
            unit_price: "0.00".to_string(),
            vat_rate: "21".to_string(),
        }
    }

    pub fn new_for_edit() -> Self {
        Self {
            product_id: String::new(),
            quantity: "1".to_string(),
            unit_price: "0.00".to_string(),
            vat_rate: "0".to_string(),
        }
    }

    pub fn from_item(item: &OrderItemEntry) -> Self {
        Self {
            product_id: item.product_id.clone(),
            quantity: format_number_input(item.quantity),
            unit_price: format!("{:.2}", item.unit_price),
            vat_rate: format_number_input(item.vat_rate),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CreateOrderInput {
    pub company_id: String,
    pub client_id: String,
    pub assigned_to_id: Option<String>,
    pub items: Vec<OrderItemDraft>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct OrderTotals {
    pub net: f64,
    pub vat: f64,
    pub total: f64,
}

fn parse_decimal(raw: &str) -> Option<f64> {
    let norm = raw.trim().replace(',', ".");
    norm.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn compute_row_total(item: &OrderItemDraft) -> f64 {
    let qty = parse_decimal(&item.quantity).unwrap_or(0.0).max(0.0);
    let price = parse_decimal(&item.unit_price).unwrap_or(0.0).max(0.0);
    qty * price
}

pub fn compute_draft_totals(items: &[OrderItemDraft]) -> OrderTotals {
    let mut totals = OrderTotals::default();
    for item in items {
        let qty = parse_decimal(&item.quantity).unwrap_or(0.0);
        let price = parse_decimal(&item.unit_price).unwrap_or(0.0);
        let vat_rate = parse_decimal(&item.vat_rate).unwrap_or(0.0);
        if qty < 0.0 || price < 0.0 || vat_rate < 0.0 {
            continue;
        }
        let row_total = qty * price;
        let row_net = if vat_rate == 0.0 {
            row_total
        } else {
            row_total / (1.0 + vat_rate / 100.0)
        };
        let row_vat = row_total - row_net;
        totals.total += row_total;
        totals.net += row_net;
        totals.vat += row_vat;
    }
    totals
}

pub fn format_eur(value: f64) -> String {
    if !value.is_finite() {
        return "0.00 €".to_string();
    }
    format!("{value:.2} €")
}

pub fn format_number_input(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    if (value - value.round()).abs() < 1e-6 {
        format!("{:.0}", value.round())
    } else {
        let s = format!("{value:.4}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

pub fn items_count_label(count: usize) -> String {
    crate::i18n::plural_items(count)
}

fn contains_lower(value: &str, query_lower: &str) -> bool {
    !value.is_empty() && value.to_lowercase().contains(query_lower)
}

pub fn order_matches(
    order: &OrderEntry,
    status_filter: OrderStatusFilter,
    query_lower: &str,
    field: OrderSearchField,
) -> bool {
    let cancelled = order.is_cancelled();
    match status_filter {
        OrderStatusFilter::Active if order.closed || cancelled => return false,
        OrderStatusFilter::Closed if !order.closed || cancelled => return false,
        OrderStatusFilter::Cancelled if !cancelled => return false,
        _ => {}
    }

    if query_lower.is_empty() {
        return true;
    }

    match field {
        OrderSearchField::All => {
            contains_lower(&order.order_number, query_lower)
                || contains_lower(&order.company_name, query_lower)
                || contains_lower(&order.client_name, query_lower)
                || contains_lower(&order.created_display, query_lower)
                || contains_lower(&order.created_date_only, query_lower)
        }
        OrderSearchField::OrderNumber => contains_lower(&order.order_number, query_lower),
        OrderSearchField::Company => contains_lower(&order.company_name, query_lower),
        OrderSearchField::Client => contains_lower(&order.client_name, query_lower),
        OrderSearchField::CreatedAt => {
            contains_lower(&order.created_display, query_lower)
                || contains_lower(&order.created_date_only, query_lower)
        }
    }
}

fn cmp_natural(a: &str, b: &str) -> Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();

    loop {
        match (ai.peek(), bi.peek()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ac), Some(bc)) if ac.is_ascii_digit() && bc.is_ascii_digit() => {
                let mut an = String::new();
                while let Some(&c) = ai.peek() {
                    if c.is_ascii_digit() {
                        an.push(c);
                        ai.next();
                    } else {
                        break;
                    }
                }
                let mut bn = String::new();
                while let Some(&c) = bi.peek() {
                    if c.is_ascii_digit() {
                        bn.push(c);
                        bi.next();
                    } else {
                        break;
                    }
                }
                let ord = an
                    .trim_start_matches('0')
                    .len()
                    .cmp(&bn.trim_start_matches('0').len())
                    .then_with(|| an.trim_start_matches('0').cmp(bn.trim_start_matches('0')))
                    .then_with(|| an.len().cmp(&bn.len()));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(_), Some(_)) => {
                let ac = ai.next().unwrap().to_lowercase().to_string();
                let bc = bi.next().unwrap().to_lowercase().to_string();
                let ord = ac.cmp(&bc);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

pub fn filter_and_sort_orders<'a>(
    orders: &'a [OrderEntry],
    status_filter: OrderStatusFilter,
    query_lower: &str,
    field: OrderSearchField,
    sort: OrderSort,
) -> Vec<&'a OrderEntry> {
    let mut list: Vec<&'a OrderEntry> = orders
        .iter()
        .filter(|o| order_matches(o, status_filter, query_lower, field))
        .collect();

    list.sort_by(|a, b| match sort {
        OrderSort::CreatedDesc => b.created_ts.cmp(&a.created_ts),
        OrderSort::CreatedAsc => a.created_ts.cmp(&b.created_ts),
        OrderSort::TotalDesc => b
            .total_amount
            .partial_cmp(&a.total_amount)
            .unwrap_or(Ordering::Equal),
        OrderSort::TotalAsc => a
            .total_amount
            .partial_cmp(&b.total_amount)
            .unwrap_or(Ordering::Equal),
        OrderSort::NumberAsc => cmp_natural(&a.order_number, &b.order_number),
        OrderSort::NumberDesc => cmp_natural(&b.order_number, &a.order_number),
    });

    list
}

pub fn build_create_order_payload(input: &CreateOrderInput) -> Result<Value, String> {
    let company_id: i64 = input
        .company_id
        .trim()
        .parse()
        .map_err(|_| crate::i18n::t("common.select_seller").to_string())?;
    let client_id: i64 = input
        .client_id
        .trim()
        .parse()
        .map_err(|_| crate::i18n::t("orders.select_buyer").to_string())?;

    if input.items.is_empty() {
        return Err(crate::i18n::t("orders.add_at_least_one_product").to_string());
    }

    let mut items_json = Vec::with_capacity(input.items.len());
    for item in &input.items {
        let product_id: i64 = item
            .product_id
            .trim()
            .parse()
            .map_err(|_| crate::i18n::t("orders.check_selected_products_quantity_and_vat_rate").to_string())?;
        let quantity = parse_decimal(&item.quantity)
            .filter(|&v| v > 0.0)
            .ok_or_else(|| crate::i18n::t("orders.quantity_must_be_greater_than_zero").to_string())?;
        let vat_rate = parse_decimal(&item.vat_rate)
            .filter(|&v| (0.0..=100.0).contains(&v))
            .ok_or_else(|| crate::i18n::t("orders.vat_rate_must_be_between_0_and_100").to_string())?;

        items_json.push(json!({
            "productId": product_id,
            "quantity": quantity,
            "vatRate": vat_rate,
        }));
    }

    let assigned_to = match input
        .assigned_to_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => json!(raw
            .parse::<i64>()
            .map_err(|_| crate::i18n::t("orders.invalid_assigned_manager").to_string())?),
        None => Value::Null,
    };

    Ok(json!({
        "companyId": company_id,
        "clientId": client_id,
        "items": items_json,
        "assignedToId": assigned_to,
    }))
}

pub fn build_update_order_payload(items: &[OrderItemDraft]) -> Result<Value, String> {
    if items.is_empty() {
        return Err(crate::i18n::t("orders.deal_must_contain_at_least_one_product").to_string());
    }

    let mut items_json = Vec::with_capacity(items.len());
    for item in items {
        let product_id: i64 = item
            .product_id
            .trim()
            .parse()
            .map_err(|_| crate::i18n::t("orders.no_product_selected").to_string())?;
        let quantity = parse_decimal(&item.quantity)
            .filter(|&v| v > 0.0)
            .ok_or_else(|| crate::i18n::t("orders.quantity_must_be_greater_than_zero").to_string())?;
        let unit_price = parse_decimal(&item.unit_price)
            .filter(|&v| v >= 0.0)
            .ok_or_else(|| crate::i18n::t("orders.price_cannot_be_negative").to_string())?;
        let vat_rate = parse_decimal(&item.vat_rate)
            .filter(|&v| (0.0..=100.0).contains(&v))
            .ok_or_else(|| crate::i18n::t("orders.vat_rate_must_be_between_0_and_100").to_string())?;

        items_json.push(json!({
            "productId": product_id,
            "quantity": quantity,
            "unitPrice": unit_price,
            "vatRate": vat_rate,
        }));
    }

    Ok(json!({ "items": items_json }))
}

pub fn translate_order_error(message: &str) -> String {
    let text = message.trim().trim_end_matches('.');
    let lower = text.to_lowercase();

    if lower.starts_with("order with id ") && lower.ends_with(" not found") {
        return crate::i18n::t("orders.deal_not_found").to_string();
    }
    if lower.starts_with("client with id ") && lower.ends_with(" not found") {
        return crate::i18n::t("common.client_not_found").to_string();
    }
    if lower.starts_with("company with id ") && lower.ends_with(" not found") {
        return crate::i18n::t("common.company_not_found").to_string();
    }
    if lower.starts_with("product with id ") && lower.ends_with(" not found") {
        return crate::i18n::t("common.product_not_found").to_string();
    }
    if lower.starts_with("order ") && lower.ends_with(" is closed") {
        return crate::i18n::t("orders.deal_is_already_closed").to_string();
    }
    if lower.starts_with("order ") && lower.ends_with(" is cancelled") {
        return crate::i18n::t("app.deal_cancelled").to_string();
    }
    if lower.starts_with("invoice already exists for order") {
        return crate::i18n::t("orders.an_invoice_for_this_deal_already_exists").to_string();
    }
    if lower.starts_with("invoice for order ") && lower.ends_with(" not found") {
        return crate::i18n::t("orders.no_invoice_found_for_this_deal").to_string();
    }
    if lower.contains("cannot create invoice for an order without items") {
        return crate::i18n::t("orders.cannot_create_an_invoice_for_a_deal_without_item").to_string();
    }

    text.to_string()
}

use crate::json_util::{json_num, json_text};

fn format_instant_pair(raw: &str) -> (String, String, i64) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ("—".to_string(), "—".to_string(), 0);
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        let local = dt.with_timezone(&Local);
        return (
            local.format("%d.%m.%Y, %H:%M").to_string(),
            local.format("%d.%m.%Y").to_string(),
            dt.timestamp_millis(),
        );
    }
    (trimmed.to_string(), trimmed.to_string(), 0)
}

pub fn parse_order_item(item: &Value) -> OrderItemEntry {
    OrderItemEntry {
        id: json_text(item, "id"),
        product_id: json_text(item, "productId"),
        product_name: json_text(item, "productName"),
        product_sku: json_text(item, "productSku"),
        product_description: json_text(item, "productDescription"),
        quantity: json_num(item, "quantity"),
        unit_price: json_num(item, "unitPrice"),
        vat_rate: json_num(item, "vatRate"),
        net_amount: json_num(item, "netAmount"),
        vat_amount: json_num(item, "vatAmount"),
        total_amount: json_num(item, "totalAmount"),
    }
}

pub fn parse_order(item: &Value) -> OrderEntry {
    let created_at = json_text(item, "createdAt");
    let (created_display, created_date_only, created_ts) = format_instant_pair(&created_at);

    let items = item
        .get("items")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().map(parse_order_item).collect())
        .unwrap_or_default();

    OrderEntry {
        id: json_text(item, "id"),
        company_id: json_text(item, "companyId"),
        company_name: json_text(item, "companyName"),
        client_id: json_text(item, "clientId"),
        client_name: json_text(item, "clientName"),
        order_number: json_text(item, "orderNumber"),
        status: json_text(item, "status"),
        closed: item.get("closed").and_then(Value::as_bool).unwrap_or(false),
        net_amount: json_num(item, "netAmount"),
        vat_amount: json_num(item, "vatAmount"),
        total_amount: json_num(item, "totalAmount"),
        items,
        created_at,
        updated_at: json_text(item, "updatedAt"),
        created_display,
        created_date_only,
        created_ts,
        faktura_exists: item
            .get("fakturaExists")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        assigned_to_id: json_text(item, "assignedToId"),
        assigned_to_name: json_text(item, "assignedToName"),
    }
}

pub fn parse_orders(data: &Value) -> Vec<OrderEntry> {
    data.get("orders")
        .and_then(Value::as_array)
        .map(|list| list.iter().map(parse_order).collect())
        .unwrap_or_default()
}

pub fn parse_managers(data: &Value) -> Vec<OrderManagerOption> {
    data.get("users")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|item| {
                    let role = json_text(item, "role");
                    if role != "MANAGER" && role != "ADMIN" {
                        return None;
                    }
                    let id = json_text(item, "id");
                    if id.is_empty() {
                        return None;
                    }
                    let username = json_text(item, "username");
                    let first = json_text(item, "firstName");
                    let last = json_text(item, "lastName");
                    let full = format!("{} {}", first.trim(), last.trim()).trim().to_string();
                    let display_name = if full.is_empty() {
                        username.clone()
                    } else {
                        full
                    };
                    let initials = match (first.trim().chars().next(), last.trim().chars().next()) {
                        (Some(a), Some(b)) => format!("{a}{b}").to_uppercase(),
                        (Some(a), None) => a.to_uppercase().to_string(),
                        _ => username.chars().take(2).collect::<String>().to_uppercase(),
                    };
                    Some(OrderManagerOption {
                        id,
                        username,
                        display_name,
                        initials: if initials.is_empty() {
                            "?".to_string()
                        } else {
                            initials
                        },
                        has_avatar: item
                            .get("hasAvatar")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_invoice_for_order(data: &Value) -> Option<(String, String)> {
    let inv = data.get("invoiceByOrder")?;
    let id = json_text(inv, "id");
    if id.is_empty() {
        return None;
    }
    let number = json_text(inv, "invoiceNumber");
    Some((id, number))
}
