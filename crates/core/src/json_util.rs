//! Lenient JSON field extraction helpers for `serde_json::Value` payloads.
//!
//! Backend REST and GraphQL endpoints occasionally serialize numeric identifiers or monetary
//! values as either JSON numbers or JSON strings, and optional fields may be `null` or absent.
//! These helpers normalize those representations into predictable Rust types without panicking.

use serde_json::Value;

/// Extracts field `key` from a JSON object as a `String`.
///
/// String values are cloned directly, numeric values are formatted via `Display`, and any other
/// JSON type (or missing key) yields an empty `String`.
pub fn json_text(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// Extracts field `key` from a JSON object as a finite `Option<f64>`.
///
/// Accepts both JSON numbers and string-encoded numbers (such as decimal strings from BigDecimal
/// fields). Non-finite (`NaN` / infinity), unparseable, or missing values return `None`.
pub fn json_opt_num(value: &Value, key: &str) -> Option<f64> {
    match value.get(key) {
        Some(Value::Number(n)) => n.as_f64().filter(|v| v.is_finite()),
        Some(Value::String(s)) => s.parse::<f64>().ok().filter(|v| v.is_finite()),
        _ => None,
    }
}

/// Extracts field `key` from a JSON object as a finite `f64`, defaulting to `0.0`.
///
/// Delegates to `json_opt_num` and substitutes `0.0` when the field is absent, `null`,
/// unparseable, or non-finite.
pub fn json_num(value: &Value, key: &str) -> f64 {
    json_opt_num(value, key).unwrap_or(0.0)
}
