//! Unicode-aware substring match splitting for search-result highlighting.
//!
//! This module provides `split_highlight` so Corevia Client list and table
//! views can visually highlight the matching portion of a string without
//! slicing in the middle of multi-byte UTF-8 characters or altering the original
//! casing of the displayed text.
//!
//! # Invariants
//! - Returned slices `(prefix, matched, suffix)` are guaranteed to be valid UTF-8
//!   sub-slices of `text` whose concatenation equals `text`.

/// Splits `text` into `(prefix, matched, suffix)` around the first case-insensitive match of `query_lower`.
///
/// Each character in `text` is lowercased alongside its original starting byte
/// offset so Unicode case-expansion (for example `İ` -> `i\u{307}`) still maps
/// back to valid UTF-8 byte boundaries in `text`. Returns `(text, "", "")` if
/// either string is empty or no match is found.
pub fn split_highlight<'a>(text: &'a str, query_lower: &str) -> (&'a str, &'a str, &'a str) {
    let direct = split_highlight_exact(text, query_lower);
    if !direct.1.is_empty() || query_lower.is_empty() || text.is_empty() {
        return direct;
    }
    let swapped = swap_keyboard_layout(query_lower);
    if swapped != query_lower {
        return split_highlight_exact(text, &swapped);
    }
    (text, "", "")
}

fn split_highlight_exact<'a>(text: &'a str, query_lower: &str) -> (&'a str, &'a str, &'a str) {
    if query_lower.is_empty() || text.is_empty() {
        return (text, "", "");
    }

    let query_chars: Vec<char> = query_lower.chars().collect();
    if query_chars.is_empty() {
        return (text, "", "");
    }

    let mut lowered: Vec<(usize, char)> = Vec::with_capacity(text.len());
    for (byte_idx, ch) in text.char_indices() {
        for lc in ch.to_lowercase() {
            lowered.push((byte_idx, lc));
        }
    }

    let qlen = query_chars.len();
    if lowered.len() < qlen {
        return (text, "", "");
    }

    for start in 0..=(lowered.len() - qlen) {
        if (0..qlen).all(|i| lowered[start + i].1 == query_chars[i]) {
            let start_byte = lowered[start].0;
            let last_char_byte = lowered[start + qlen - 1].0;
            let end_byte = text[last_char_byte..]
                .chars()
                .next()
                .map(|c| last_char_byte + c.len_utf8())
                .unwrap_or(text.len());

            if text.is_char_boundary(start_byte) && text.is_char_boundary(end_byte) {
                return (&text[..start_byte], &text[start_byte..end_byte], &text[end_byte..]);
            }
        }
    }

    (text, "", "")
}

/// Converts characters between English QWERTY and Russian ЙЦУКЕН keyboard layouts
/// so searches succeed even when the user forgot to switch input language.
pub fn swap_keyboard_layout(input: &str) -> String {
    const EN: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,.`";
    const RU: &str = "йцукенгшщзхъфывапролджэячсмитьбюё";
    let en_chars: Vec<char> = EN.chars().collect();
    let ru_chars: Vec<char> = RU.chars().collect();

    input
        .to_lowercase()
        .chars()
        .map(|ch| {
            if let Some(pos) = en_chars.iter().position(|&c| c == ch) {
                ru_chars[pos]
            } else if let Some(pos) = ru_chars.iter().position(|&c| c == ch) {
                en_chars[pos]
            } else {
                ch
            }
        })
        .collect()
}

/// Returns `true` if `haystack` contains `query_lower` case-insensitively,
/// or contains `query_lower` mapped to the alternate EN/RU keyboard layout.
pub fn contains_fuzzy(haystack: &str, query_lower: &str) -> bool {
    if query_lower.is_empty() {
        return true;
    }
    let hay_lower = haystack.to_lowercase();
    if hay_lower.contains(query_lower) {
        return true;
    }
    let alt = swap_keyboard_layout(query_lower);
    alt != query_lower && hay_lower.contains(&alt)
}

/// Evaluates a simple binary arithmetic expression (`a+b`, `a-b`, `a*b`, `a/b`)
/// entered in numeric price/amount fields, returning `None` for plain numbers or invalid input.
pub fn eval_price_expr(raw: &str) -> Option<f64> {
    let clean: String = raw
        .trim()
        .trim_end_matches('=')
        .replace(',', ".")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    for (op_ch, op_idx) in clean.char_indices().skip(1) {
        if matches!(op_idx, '+' | '-' | '*' | '/') {
            let lhs: f64 = clean[..op_ch].parse().ok()?;
            let rhs: f64 = clean[op_ch + 1..].parse().ok()?;
            let res = match op_idx {
                '+' => lhs + rhs,
                '-' => lhs - rhs,
                '*' => lhs * rhs,
                '/' if rhs.abs() > f64::EPSILON => lhs / rhs,
                _ => return None,
            };
            if res.is_finite() && res >= 0.0 {
                return Some((res * 100.0).round() / 100.0);
            }
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_across_en_ru_keyboard_layouts() {
        assert!(contains_fuzzy("Привет, клиент", "ghbdtn"));
        assert!(contains_fuzzy("Corevia CRM", "сщкумшф"));
        assert!(!contains_fuzzy("Invoice #104", "zzzzz"));
    }

    #[test]
    fn evaluates_inline_price_expressions() {
        assert_eq!(eval_price_expr("120*3="), Some(360.0));
        assert_eq!(eval_price_expr("450 + 50,5="), Some(500.5));
        assert_eq!(eval_price_expr("1000-125.25="), Some(874.75));
        assert_eq!(eval_price_expr("90/4="), Some(22.5));
        assert_eq!(eval_price_expr("100/0="), None);
        assert_eq!(eval_price_expr("250.00"), None);
    }
}
