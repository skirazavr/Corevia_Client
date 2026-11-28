use serde_json::Value;

pub fn json_text(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

pub fn json_opt_num(value: &Value, key: &str) -> Option<f64> {
    match value.get(key) {
        Some(Value::Number(n)) => n.as_f64().filter(|v| v.is_finite()),
        Some(Value::String(s)) => s.parse::<f64>().ok().filter(|v| v.is_finite()),
        _ => None,
    }
}

pub fn json_num(value: &Value, key: &str) -> f64 {
    json_opt_num(value, key).unwrap_or(0.0)
}
