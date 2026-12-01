//! Generic server-side pagination response model shared across Corevia API and GUI crates.
//!
//! Mirrors the backend `CatalogPage<T>` contract (`content`, `totalElements`, `totalPages`,
//! `currentPage`, `size`) where `current_page` is one-based (`>= 1`).

use serde::Deserialize;
use serde_json::Value;

/// Server-paginated slice returned by GraphQL `*Page` queries and REST `*/page` endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageResult<T> {
    /// Items belonging to the requested page.
    #[serde(default)]
    pub content: Vec<T>,
    /// Total number of matching records across all pages.
    #[serde(default)]
    pub total_elements: usize,
    /// Total number of available pages (clamped to at least `1`).
    #[serde(default = "default_one")]
    pub total_pages: usize,
    /// One-based index of the returned page (`>= 1`).
    #[serde(default = "default_one")]
    pub current_page: usize,
    /// Page size configured on the server for this response.
    #[serde(default = "default_page_size")]
    pub size: usize,
}

const fn default_one() -> usize {
    1
}

const fn default_page_size() -> usize {
    12
}

impl<T> Default for PageResult<T> {
    fn default() -> Self {
        Self {
            content: Vec::new(),
            total_elements: 0,
            total_pages: 1,
            current_page: 1,
            size: 12,
        }
    }
}

impl<T> PageResult<T> {
    /// Returns the zero-based page index suitable for Iced `pagination_bar`.
    pub fn zero_based_page(&self) -> usize {
        self.current_page.saturating_sub(1)
    }
}

/// Parses a GraphQL or REST `CatalogPage<T>` JSON object using a custom item parser function.
///
/// `page_value` should be the JSON object containing `content`, `totalElements`, `totalPages`,
/// `currentPage`, and `size`.
pub fn parse_page<T>(page_value: &Value, parse_items: impl FnOnce(&Value) -> Vec<T>) -> PageResult<T> {
    let content = page_value
        .get("content")
        .map(parse_items)
        .unwrap_or_default();
    let total_elements = page_value
        .get("totalElements")
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .unwrap_or(content.len());
    let total_pages = page_value
        .get("totalPages")
        .and_then(Value::as_u64)
        .map(|v| (v as usize).max(1))
        .unwrap_or(1);
    let current_page = page_value
        .get("currentPage")
        .and_then(Value::as_u64)
        .map(|v| (v as usize).max(1))
        .unwrap_or(1);
    let size = page_value
        .get("size")
        .and_then(Value::as_u64)
        .map(|v| (v as usize).max(1))
        .unwrap_or(12);

    PageResult {
        content,
        total_elements,
        total_pages,
        current_page,
        size,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_page_extracts_metadata_and_clamps_defaults() {
        let raw = json!({
            "content": ["a", "b"],
            "totalElements": 25,
            "totalPages": 3,
            "currentPage": 2,
            "size": 12
        });
        let parsed = parse_page(&raw, |v| {
            v.as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default()
        });
        assert_eq!(parsed.content, vec!["a", "b"]);
        assert_eq!(parsed.total_elements, 25);
        assert_eq!(parsed.total_pages, 3);
        assert_eq!(parsed.current_page, 2);
        assert_eq!(parsed.zero_based_page(), 1);
        assert_eq!(parsed.size, 12);
    }
}
