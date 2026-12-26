//! Lightweight Markdown renderer for AI assistant responses and rich detail blocks.
//!
//! Supports headings (`#`..`###`), bold (`**...**`), italic (`*...*`), inline code
//! (`` `...` ``), fenced code blocks (`` ``` ``), horizontal rules, blockquotes,
//! ordered and unordered lists, GFM-style pipe tables with column alignment,
//! collapsible `<details>`/`<summary>` sections, `[label](url)` links, and automatic
//! clickable links for CRM identifiers (`CTU-...` invoices and `ORD-...` orders).

use crate::components::controls::divider;
use crate::components::styles::{bordered_surface_style, inset_card_style};
use crate::theme::{
    faded, rgb, rgba, FONT, FONT_BOLD, FONT_ITALIC, FONT_MEDIUM, FONT_SEMIBOLD,
    FONT_SEMIBOLD_ITALIC,
};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::text::{LineHeight, Span, Wrapping};
use iced::widget::{button, column, container, rich_text, row, span, text};
use iced::{Background, Border, Color, Element, Font, Length, Padding};
use std::collections::HashSet;

/// Tokenizes a single line into styled Iced `Span` segments for bold, inline code,
/// italic, Markdown `[label](url)` links, and auto-detected `CTU-` / `ORD-` entity links.
fn parse_inline_spans<'a>(
    line: &str,
    size: f32,
    base_color: Color,
    alpha: f32,
) -> Vec<Span<'a, String>> {
    let mut out: Vec<Span<'a, String>> = Vec::new();
    let mut buf = String::new();
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut i = 0;

    let flush_plain = |buf: &mut String, out: &mut Vec<Span<'a, String>>| {
        if !buf.is_empty() {
            out.push(
                span(std::mem::take(buf))
                    .font(FONT)
                    .size(size)
                    .color(faded(base_color, alpha)),
            );
        }
    };

    while i < n {
        if i + 2 < n
            && chars[i] == '*'
            && chars[i + 1] == '*'
            && chars[i + 2] == '*'
            && let Some(end) = find_triple(&chars, i + 3, '*')
        {
            flush_plain(&mut buf, &mut out);
            let inner: String = chars[i + 3..end].iter().collect();
            if let Some(link) = detect_entity_link(&inner) {
                out.push(
                    span(inner)
                        .font(FONT_SEMIBOLD_ITALIC)
                        .size(size)
                        .color(faded(rgb(0xd97757), alpha))
                        .underline(true)
                        .link(link),
                );
            } else {
                out.push(
                    span(inner)
                        .font(FONT_SEMIBOLD_ITALIC)
                        .size(size)
                        .color(faded(rgb(0xf7f4f0), alpha)),
                );
            }
            i = end + 3;
            continue;
        }
        if i + 1 < n
            && chars[i] == '*'
            && chars[i + 1] == '*'
            && let Some(end) = find_double(&chars, i + 2, '*')
        {
            flush_plain(&mut buf, &mut out);
            let inner: String = chars[i + 2..end].iter().collect();
            if let Some(link) = detect_entity_link(&inner) {
                out.push(
                    span(inner)
                        .font(FONT_SEMIBOLD)
                        .size(size)
                        .color(faded(rgb(0xd97757), alpha))
                        .underline(true)
                        .link(link),
                );
            } else {
                out.push(
                    span(inner)
                        .font(FONT_SEMIBOLD)
                        .size(size)
                        .color(faded(rgb(0xf7f4f0), alpha)),
                );
            }
            i = end + 2;
            continue;
        }
        if chars[i] == '`'
            && let Some(end) = find_single(&chars, i + 1, '`')
        {
            flush_plain(&mut buf, &mut out);
            let inner: String = chars[i + 1..end].iter().collect();
            if let Some(link) = detect_entity_link(&inner) {
                out.push(
                    span(inner)
                        .font(Font::MONOSPACE)
                        .size((size - 0.6).max(9.5))
                        .color(faded(rgb(0xd97757), alpha))
                        .underline(true)
                        .link(link),
                );
            } else {
                out.push(
                    span(inner)
                        .font(Font::MONOSPACE)
                        .size((size - 0.8).max(9.5))
                        .color(faded(rgb(0xf2b59c), alpha)),
                );
            }
            i = end + 1;
            continue;
        }
        if chars[i] == '*'
            && (i + 1 >= n || chars[i + 1] != ' ')
            && let Some(end) = find_single(&chars, i + 1, '*')
            && end > i + 1
        {
            flush_plain(&mut buf, &mut out);
            let inner: String = chars[i + 1..end].iter().collect();
            out.push(
                span(inner)
                    .font(FONT_ITALIC)
                    .size(size)
                    .color(faded(rgb(0xd8d3cd), alpha)),
            );
            i = end + 1;
            continue;
        }
        if chars[i] == '['
            && let Some(close_br) = find_single(&chars, i + 1, ']')
            && close_br + 1 < n
            && chars[close_br + 1] == '('
            && let Some(close_paren) = find_single(&chars, close_br + 2, ')')
        {
            flush_plain(&mut buf, &mut out);
            let label_txt: String = chars[i + 1..close_br].iter().collect();
            let url: String = chars[close_br + 2..close_paren].iter().collect();
            out.push(
                span(label_txt)
                    .font(FONT_SEMIBOLD)
                    .size(size)
                    .color(faded(rgb(0xd97757), alpha))
                    .underline(true)
                    .link(url),
            );
            i = close_paren + 1;
            continue;
        }

        if let Some((token_len, link_target)) = match_entity_token(&chars, i) {
            flush_plain(&mut buf, &mut out);
            let token: String = chars[i..i + token_len].iter().collect();
            out.push(
                span(token)
                    .font(FONT_SEMIBOLD)
                    .size(size)
                    .color(faded(rgb(0xd97757), alpha))
                    .underline(true)
                    .link(link_target),
            );
            i += token_len;
            continue;
        }

        buf.push(chars[i]);
        i += 1;
    }

    flush_plain(&mut buf, &mut out);
    if out.is_empty() {
        out.push(span(" ").size(size));
    }
    out
}

/// Recognizes CRM invoice (`CTU-...`) and order (`ORD-...`) tokens and converts them
/// into internal `invoice:<id>` or `order:<id>` link targets.
fn detect_entity_link(token: &str) -> Option<String> {
    let t = token.trim().trim_start_matches('#');
    if t.starts_with("CTU-") && t.len() >= 8 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Some(format!("invoice:{t}"));
    }
    if t.starts_with("ORD-") && t.len() >= 6 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Some(format!("order:{t}"));
    }
    None
}

/// Attempts to match a standalone (non-mid-word) entity reference starting at character
/// index `start`, returning `(consumed_char_len, link_target)`.
fn match_entity_token(chars: &[char], start: usize) -> Option<(usize, String)> {
    if start > 0 && chars[start - 1].is_alphanumeric() {
        return None;
    }
    let mut end = start;
    if end < chars.len() && chars[end] == '#' {
        end += 1;
    }
    let prefix_start = end;
    while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '-') {
        end += 1;
    }
    if end <= prefix_start + 5 {
        return None;
    }
    let slice: String = chars[prefix_start..end].iter().collect();
    let link = detect_entity_link(&slice)?;
    Some((end - start, link))
}

/// Finds the next occurrence of a single `target` delimiter starting at `start`.
fn find_single(chars: &[char], start: usize, target: char) -> Option<usize> {
    (start..chars.len()).find(|&idx| chars[idx] == target)
}

/// Finds the next double-character delimiter (`target`, `target`) starting at `start`.
fn find_triple(chars: &[char], start: usize, target: char) -> Option<usize> {
    let mut idx = start;
    while idx + 2 < chars.len() {
        if chars[idx] == target && chars[idx + 1] == target && chars[idx + 2] == target {
            return Some(idx);
        }
        idx += 1;
    }
    None
}

fn find_double(chars: &[char], start: usize, target: char) -> Option<usize> {
    let mut idx = start;
    while idx + 1 < chars.len() {
        if chars[idx] == target && chars[idx + 1] == target {
            return Some(idx);
        }
        idx += 1;
    }
    None
}

/// Wraps `parse_inline_spans` in a word/glyph-wrapping `rich_text` element wired to `on_link`.
fn rich_line<'a, M: Clone + 'a>(
    line: &str,
    size: f32,
    base_color: Color,
    alpha: f32,
    on_link: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    rich_text(parse_inline_spans(line, size, base_color, alpha))
        .on_link_click(on_link)
        .line_height(LineHeight::Relative(1.48))
        .wrapping(Wrapping::WordOrGlyph)
        .into()
}

/// Parses an ordered list prefix (`1. `, `2. `, up to 3 digits) and returns `(number, remainder)`.
fn parse_ordered_prefix(trimmed: &str) -> Option<(&str, &str)> {
    let dot = trimmed.find(". ")?;
    if dot == 0 || dot > 3 {
        return None;
    }
    let num = &trimmed[..dot];
    if num.chars().all(|c| c.is_ascii_digit()) {
        Some((num, trimmed[dot + 2..].trim()))
    } else {
        None
    }
}

/// Returns `true` if `line` is a Markdown table delimiter row containing `|`, `-`, `:`, and whitespace.
fn is_table_separator(line: &str) -> bool {
    let t = line.trim();
    t.contains('|')
        && t.contains('-')
        && t.chars()
            .all(|c| c == '|' || c == '-' || c == ':' || c.is_whitespace())
}

/// Splits a pipe-delimited Markdown table row into trimmed cell strings.
fn split_table_cells(line: &str) -> Vec<String> {
    let t = line.trim().trim_matches('|');
    t.split('|').map(|cell| cell.trim().to_string()).collect()
}

/// Strips `**` and `` ` `` markers so plain text measurements and headings render cleanly.
fn strip_inline_markers(s: &str) -> String {
    s.replace("**", "").replace('`', "").trim().to_string()
}

/// Extracts per-column horizontal alignments (`Left`, `Center`, `Right`) from a GFM separator row.
fn parse_column_alignments(separator_line: &str, col_count: usize) -> Vec<Horizontal> {
    let raw = split_table_cells(separator_line);
    (0..col_count)
        .map(|idx| {
            let cell = raw.get(idx).map(|s| s.trim()).unwrap_or("");
            let left = cell.starts_with(':');
            let right = cell.ends_with(':');
            match (left, right) {
                (true, true) => Horizontal::Center,
                (false, true) => Horizontal::Right,
                _ => Horizontal::Left,
            }
        })
        .collect()
}

/// Computes proportional `FillPortion` weights (`5..=26`) per column from maximum content length.
fn compute_column_weights(headers: &[String], body_rows: &[Vec<String>], col_count: usize) -> Vec<u16> {
    let mut weights = Vec::with_capacity(col_count);
    for col in 0..col_count {
        let header_len = headers
            .get(col)
            .map(|h| strip_inline_markers(h).chars().count())
            .unwrap_or(0);
        let mut max_len = header_len;
        for row_cells in body_rows {
            if let Some(cell) = row_cells.get(col) {
                let len = strip_inline_markers(cell).chars().count();
                if len > max_len {
                    max_len = len;
                }
            }
        }
        let weight = max_len.clamp(5, 26) as u16;
        weights.push(weight);
    }
    weights
}

/// Renders a bordered, zebra-striped GFM table with proportional columns and clickable inline links.
fn render_table<'a, M: Clone + 'a>(
    headers: Vec<String>,
    separator_line: &str,
    body_rows: Vec<Vec<String>>,
    base_color: Color,
    alpha: f32,
    on_link: impl Fn(String) -> M + Copy + 'a,
) -> Element<'a, M> {
    let mut col_count = headers.len();
    for r in &body_rows {
        if r.len() > col_count {
            col_count = r.len();
        }
    }
    if col_count == 0 {
        return column(Vec::<Element<'a, M>>::new()).into();
    }

    let alignments = parse_column_alignments(separator_line, col_count);
    let weights = compute_column_weights(&headers, &body_rows, col_count);

    let mut table_rows: Vec<Element<'a, M>> = Vec::with_capacity(body_rows.len() * 2 + 2);

    let header_cells: Vec<Element<'a, M>> = (0..col_count)
        .map(|col| {
            let title = headers
                .get(col)
                .map(|h| strip_inline_markers(h))
                .unwrap_or_default();
            container(
                text(title)
                    .font(FONT_SEMIBOLD)
                    .size(10.0)
                    .line_height(LineHeight::Relative(1.3))
                    .wrapping(Wrapping::WordOrGlyph)
                    .color(faded(rgb(0xe8997b), alpha)),
            )
            .width(Length::FillPortion(weights[col]))
            .align_x(alignments[col])
            .into()
        })
        .collect();

    table_rows.push(
        container(
            row(header_cells)
                .spacing(12.0)
                .align_y(Vertical::Center)
                .width(Length::Fill),
        )
        .padding(Padding {
            top: 9.0,
            bottom: 9.0,
            left: 12.0,
            right: 12.0,
        })
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(rgba(0xffffff0a), alpha))),
            ..container::Style::default()
        })
        .into(),
    );
    table_rows.push(divider(rgba(0xffffff1a), alpha));

    for (row_idx, cells) in body_rows.into_iter().enumerate() {
        let row_els: Vec<Element<'a, M>> = (0..col_count)
            .map(|col| {
                let cell_text = cells.get(col).map(String::as_str).unwrap_or("—");
                let display = if cell_text.trim().is_empty() {
                    "—"
                } else {
                    cell_text.trim()
                };
                container(
                    rich_text(parse_inline_spans(display, 10.5, base_color, alpha))
                        .on_link_click(on_link)
                        .line_height(LineHeight::Relative(1.38))
                        .wrapping(Wrapping::WordOrGlyph),
                )
                .width(Length::FillPortion(weights[col]))
                .align_x(alignments[col])
                .into()
            })
            .collect();

        let stripe_bg = if row_idx % 2 == 1 {
            Some(Background::Color(faded(rgba(0xffffff04), alpha)))
        } else {
            None
        };

        table_rows.push(
            container(
                row(row_els)
                    .spacing(12.0)
                    .align_y(Vertical::Center)
                    .width(Length::Fill),
            )
            .padding(Padding {
                top: 7.0,
                bottom: 7.0,
                left: 12.0,
                right: 12.0,
            })
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: stripe_bg,
                ..container::Style::default()
            })
            .into(),
        );

        table_rows.push(divider(rgba(0xffffff0c), alpha));
    }

    if table_rows.len() > 2 {
        table_rows.pop();
    }

    container(column(table_rows).spacing(0.0).width(Length::Fill))
        .padding(Padding {
            top: 2.0,
            bottom: 2.0,
            left: 0.0,
            right: 0.0,
        })
        .width(Length::Fill)
        .style(bordered_surface_style(
            rgb(0x181a1d),
            rgba(0xffffff1c),
            10.0,
            alpha,
        ))
        .into()
}

/// Parses and renders Markdown `content` into a vertical column of Iced elements.
///
/// Tracks collapsible `<details>` block state via `expanded_sections` keyed by
/// `"{section_prefix}:{index}"`, invoking `on_toggle` when a section header is clicked
/// and `on_link` when any inline link or entity token is activated.
pub fn render_markdown<'a, M: Clone + 'a>(
    content: &str,
    base_color: Color,
    alpha: f32,
    section_prefix: &str,
    expanded_sections: &HashSet<String>,
    on_toggle: impl Fn(String) -> M + Copy + 'a,
    on_link: impl Fn(String) -> M + Copy + 'a,
) -> Element<'a, M> {
    let mut blocks: Vec<Element<'a, M>> = Vec::new();
    let lines: Vec<&str> = content.lines().collect();
    let mut i = 0;
    let mut section_counter: usize = 0;

    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        if trimmed.to_ascii_lowercase().starts_with("<details") {
            let mut summary_title = crate::i18n::t("markdown.view_products").to_string();
            let mut inner_lines: Vec<&str> = Vec::new();
            i += 1;
            while i < lines.len() {
                let l = lines[i].trim();
                let lower = l.to_ascii_lowercase();
                if lower.starts_with("</details>") {
                    i += 1;
                    break;
                }
                if lower.starts_with("<summary>") {
                    let after = &l[9..];
                    let clean = if let Some(end_idx) = after.to_ascii_lowercase().find("</summary>") {
                        &after[..end_idx]
                    } else {
                        after
                    };
                    let t = strip_inline_markers(clean);
                    if !t.is_empty() {
                        summary_title = t;
                    }
                    i += 1;
                    continue;
                }
                inner_lines.push(lines[i]);
                i += 1;
            }

            let key = format!("{section_prefix}:{section_counter}");
            section_counter += 1;
            let is_open = expanded_sections.contains(&key);
            let arrow = if is_open { "▾" } else { "▸" };

            let toggle_btn = button(
                row![
                    text(arrow)
                        .font(FONT_BOLD)
                        .size(11.0)
                        .color(faded(rgb(0xd97757), alpha)),
                    text(summary_title)
                        .font(FONT_MEDIUM)
                        .size(10.5)
                        .color(faded(rgb(0xf0ece8), alpha)),
                ]
                .spacing(7.0)
                .align_y(Vertical::Center),
            )
            .padding(Padding {
                top: 7.0,
                bottom: 7.0,
                left: 11.0,
                right: 12.0,
            })
            .width(Length::Fill)
            .on_press(on_toggle(key.clone()))
            .style(move |_, status| {
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(faded(
                        if hovered {
                            rgba(0xd9775724)
                        } else if is_open {
                            rgba(0xd9775714)
                        } else {
                            rgba(0xffffff08)
                        },
                        alpha,
                    ))),
                    border: Border {
                        color: faded(
                            if hovered || is_open {
                                rgba(0xd9775755)
                            } else {
                                rgba(0xffffff18)
                            },
                            alpha,
                        ),
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..button::Style::default()
                }
            });

            if is_open {
                let inner_content = inner_lines.join("\n");
                let child_prefix = format!("{key}:in");
                let body_el = render_markdown(
                    &inner_content,
                    base_color,
                    alpha,
                    &child_prefix,
                    expanded_sections,
                    on_toggle,
                    on_link,
                );
                blocks.push(
                    column![
                        toggle_btn,
                        container(body_el)
                            .padding(Padding {
                                top: 6.0,
                                bottom: 2.0,
                                left: 4.0,
                                right: 0.0,
                            })
                            .width(Length::Fill),
                    ]
                    .spacing(4.0)
                    .width(Length::Fill)
                    .into(),
                );
            } else {
                blocks.push(toggle_btn.into());
            }
            continue;
        }

        if trimmed.starts_with("```") {
            let lang_tag = trimmed.trim_start_matches('`').trim().to_string();
            i += 1;
            let mut code_lines: Vec<&str> = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code_lines.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            let code_text = code_lines.join("\n");
            let copy_payload = format!("copy:{code_text}");
            let header_row = row![
                text(if lang_tag.is_empty() {
                    "code".to_string()
                } else {
                    lang_tag
                })
                .font(FONT_MEDIUM)
                .size(9.5)
                .color(faded(rgb(0x898d91), alpha))
                .width(Length::Fill),
                button(
                    text(crate::i18n::t("common.copy"))
                        .font(FONT_MEDIUM)
                        .size(9.5)
                        .color(faded(rgb(0xd8d4cf), alpha)),
                )
                .padding([2.0, 8.0])
                .on_press(on_link(copy_payload))
                .style(move |_, status| {
                    let hovered =
                        matches!(status, button::Status::Hovered | button::Status::Pressed);
                    button::Style {
                        background: Some(Background::Color(faded(
                            if hovered { rgba(0xffffff1a) } else { rgba(0xffffff0c) },
                            alpha,
                        ))),
                        border: Border {
                            color: faded(rgba(0xffffff18), alpha),
                            width: 1.0,
                            radius: 6.0.into(),
                        },
                        ..button::Style::default()
                    }
                }),
            ]
            .align_y(Vertical::Center)
            .width(Length::Fill);

            blocks.push(
                container(
                    column![
                        header_row,
                        divider(rgba(0xffffff12), alpha),
                        text(code_text)
                            .font(Font::MONOSPACE)
                            .size(10.5)
                            .line_height(LineHeight::Relative(1.45))
                            .color(faded(rgb(0xe8e4df), alpha)),
                    ]
                    .spacing(6.0)
                    .width(Length::Fill),
                )
                .padding(10.0)
                .width(Length::Fill)
                .style(inset_card_style(alpha))
                .into(),
            );
            continue;
        }

        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            blocks.push(divider(rgba(0xffffff18), alpha));
            i += 1;
            continue;
        }

        if trimmed.contains('|') && i + 1 < lines.len() && is_table_separator(lines[i + 1]) {
            let headers = split_table_cells(trimmed);
            let separator_line = lines[i + 1];
            i += 2;

            let mut body_rows: Vec<Vec<String>> = Vec::new();
            while i < lines.len() {
                let row_trimmed = lines[i].trim();
                if row_trimmed.is_empty() || !row_trimmed.contains('|') {
                    break;
                }
                if is_table_separator(row_trimmed) {
                    i += 1;
                    continue;
                }
                body_rows.push(split_table_cells(row_trimmed));
                i += 1;
            }

            blocks.push(render_table(
                headers,
                separator_line,
                body_rows,
                base_color,
                alpha,
                on_link,
            ));
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("### ") {
            blocks.push(
                text(rest.trim().replace("**", ""))
                    .font(FONT_SEMIBOLD)
                    .size(12.5)
                    .color(faded(rgb(0xf5f2ee), alpha))
                    .into(),
            );
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("## ") {
            blocks.push(
                text(rest.trim().replace("**", ""))
                    .font(FONT_BOLD)
                    .size(13.5)
                    .color(faded(rgb(0xf5f2ee), alpha))
                    .into(),
            );
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# ") {
            blocks.push(
                text(rest.trim().replace("**", ""))
                    .font(FONT_BOLD)
                    .size(15.0)
                    .color(faded(rgb(0xf5f2ee), alpha))
                    .into(),
            );
            i += 1;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("> ") {
            blocks.push(
                row![
                    container(iced::widget::space())
                        .width(3.0)
                        .height(Length::Fill)
                        .style(crate::components::styles::accent_bar_style(alpha)),
                    rich_line(rest.trim(), 11.5, rgb(0xc8c4bf), alpha, on_link),
                ]
                .spacing(10.0)
                .width(Length::Fill)
                .into(),
            );
            i += 1;
            continue;
        }

        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "))
        {
            blocks.push(
                row![
                    text("•")
                        .font(FONT_BOLD)
                        .size(12.0)
                        .color(faded(rgb(0xd97757), alpha)),
                    rich_line(rest.trim(), 11.8, base_color, alpha, on_link),
                ]
                .spacing(8.0)
                .width(Length::Fill)
                .into(),
            );
            i += 1;
            continue;
        }

        if let Some((num, rest)) = parse_ordered_prefix(trimmed) {
            blocks.push(
                row![
                    text(format!("{num}."))
                        .font(FONT_SEMIBOLD)
                        .size(11.5)
                        .color(faded(rgb(0xd97757), alpha)),
                    rich_line(rest, 11.8, base_color, alpha, on_link),
                ]
                .spacing(7.0)
                .width(Length::Fill)
                .into(),
            );
            i += 1;
            continue;
        }

        blocks.push(rich_line(trimmed, 12.0, base_color, alpha, on_link));
        i += 1;
    }

    column(blocks).spacing(7.0).into()
}
