pub fn split_highlight<'a>(text: &'a str, query_lower: &str) -> (&'a str, &'a str, &'a str) {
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
