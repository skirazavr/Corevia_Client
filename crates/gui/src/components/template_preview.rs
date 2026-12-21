//! Native document-style preview renderers for Word (DOCX A4 sheet),
//! Excel (XLSX spreadsheet grid), and HTML email templates inside Iced.

use crate::components::controls::{action_button, ButtonKind};
use crate::i18n::text;
use crate::theme::{faded, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD};
use crate::Message;
use corevia_core::flexibility::{
    PreviewDocumentBlock, PreviewSheet, RenderedTemplatePreview,
};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, scrollable, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// Paper-surface palette used for realistic document, spreadsheet, and email previews
/// regardless of the surrounding Dark/Light app theme.
fn paper_bg(alpha: f32) -> Color {
    faded(Color::from_rgb8(0xFA, 0xFA, 0xFC), alpha)
}
fn paper_ink(alpha: f32) -> Color {
    faded(Color::from_rgb8(0x1C, 0x1F, 0x24), alpha)
}
fn paper_muted(alpha: f32) -> Color {
    faded(Color::from_rgb8(0x5B, 0x62, 0x6E), alpha)
}
fn paper_border(alpha: f32) -> Color {
    faded(Color::from_rgb8(0xD5, 0xDA, 0xE2), alpha)
}
fn paper_header_bg(alpha: f32) -> Color {
    faded(Color::from_rgb8(0xEC, 0xEF, 0xF4), alpha)
}
fn excel_accent_bg(alpha: f32) -> Color {
    faded(Color::from_rgb8(0x1D, 0x6F, 0x42), alpha)
}
fn email_accent(alpha: f32) -> Color {
    faded(Color::from_rgb8(0x2B, 0x5F, 0x9E), alpha)
}

/// Renders the visual body of a `RenderedTemplatePreview` in the format matching its kind:
/// - `DOCX` -> Word-like A4 paper sheet with styled paragraphs and bordered tables
/// - `XLSX` -> Excel-like spreadsheet grid with sheet tabs, column letters, and row numbers
/// - `EMAIL_HTML` -> Browser/email-like white canvas with parsed HTML blocks + "Open in browser" button
pub fn render_visual_preview<'a>(
    prev: &'a RenderedTemplatePreview,
    busy: bool,
    mobile: bool,
    alpha: f32,
) -> Element<'a, Message> {
    if !prev.document_blocks.is_empty() {
        return render_docx_sheet(&prev.document_blocks, alpha);
    }
    if !prev.sheets.is_empty() {
        return render_xlsx_sheets(&prev.sheets, alpha);
    }
    if prev.kind == "EMAIL_HTML" || looks_like_html(prev.body.as_deref().unwrap_or("")) {
        return render_html_email(
            prev.subject.as_deref().unwrap_or(""),
            prev.body.as_deref().unwrap_or(""),
            busy,
            mobile,
            alpha,
        );
    }

    let fallback = prev
        .body
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(body) = fallback {
        let snippet: String = body.chars().take(1600).collect();
        container(
            iced::widget::text(snippet)
                .size(10.5)
                .font(FONT)
                .color(paper_ink(alpha)),
        )
        .padding([14, 16])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(paper_bg(alpha))),
            border: Border {
                color: paper_border(alpha),
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        })
        .into()
    } else {
        text("custom.tpl_preview_empty")
            .size(10.0)
            .font(FONT_LIGHT)
            .color(paper_muted(alpha))
            .into()
    }
}

/// Renders DOCX paragraphs and tables on a crisp white A4-styled document sheet.
fn render_docx_sheet<'a>(blocks: &'a [PreviewDocumentBlock], alpha: f32) -> Element<'a, Message> {
    let mut page = column![].spacing(8.0).width(Length::Fill);

    for block in blocks {
        if block.kind == "table" && !block.rows.is_empty() {
            let mut tbl = column![].spacing(0.0).width(Length::Fill);
            for (r_idx, cells) in block.rows.iter().enumerate() {
                let mut r = row![].spacing(0.0).width(Length::Fill);
                let is_header = r_idx == 0;
                for cell in cells {
                    let cell_bg = if is_header {
                        paper_header_bg(alpha)
                    } else {
                        paper_bg(alpha)
                    };
                    r = r.push(
                        container(
                            iced::widget::text(cell)
                                .size(9.5)
                                .font(if is_header { FONT_SEMIBOLD } else { FONT })
                                .color(paper_ink(alpha)),
                        )
                        .padding([5, 8])
                        .width(Length::FillPortion(1))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(cell_bg)),
                            border: Border {
                                color: paper_border(alpha),
                                width: 0.5,
                                radius: 0.0.into(),
                            },
                            ..Default::default()
                        }),
                    );
                }
                tbl = tbl.push(r);
            }
            page = page.push(
                container(tbl)
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        border: Border {
                            color: paper_border(alpha),
                            width: 1.0,
                            radius: 3.0.into(),
                        },
                        ..Default::default()
                    }),
            );
        } else if !block.text.trim().is_empty() {
            let sz = if block.font_size > 1.0 {
                (block.font_size * 0.92).clamp(9.5, 17.0)
            } else {
                10.5
            };
            let align_x = match block.align.as_str() {
                "center" => Horizontal::Center,
                "right" => Horizontal::Right,
                _ => Horizontal::Left,
            };
            let p_text = iced::widget::text(&block.text)
                .size(sz)
                .font(if block.bold || sz >= 13.0 {
                    FONT_BOLD
                } else {
                    FONT
                })
                .color(paper_ink(alpha))
                .width(Length::Fill)
                .align_x(align_x);
            page = page.push(p_text);
        }
    }

    let sheet = container(page)
        .padding([20, 24])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(paper_bg(alpha))),
            border: Border {
                color: paper_border(alpha),
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        });

    scrollable(sheet)
        .height(Length::Fixed(340.0))
        .width(Length::Fill)
        .into()
}

/// Converts a 0-based column index into an Excel column label (`0 -> A`, `25 -> Z`, `26 -> AA`).
fn col_letter(mut idx: usize) -> String {
    let mut chars = Vec::new();
    loop {
        chars.push((b'A' + (idx % 26) as u8) as char);
        if idx < 26 {
            break;
        }
        idx = idx / 26 - 1;
    }
    chars.into_iter().rev().collect()
}

/// Renders XLSX sheets as an Excel-style spreadsheet grid with column headers and row numbers.
fn render_xlsx_sheets<'a>(sheets: &'a [PreviewSheet], alpha: f32) -> Element<'a, Message> {
    let mut stack_col = column![].spacing(10.0).width(Length::Fill);

    for sheet in sheets {
        let col_count = sheet.max_cols.clamp(1, 10);

        let tab_bar = container(
            row![
                text("custom.tpl_sheet_label")
                    .size(9.5)
                    .font(FONT_MEDIUM)
                    .color(faded(Color::WHITE, alpha)),
                iced::widget::text(&sheet.name)
                    .size(10.0)
                    .font(FONT_BOLD)
                    .color(faded(Color::WHITE, alpha)),
            ]
            .spacing(6.0)
            .align_y(Vertical::Center),
        )
        .padding([5, 10])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(excel_accent_bg(alpha))),
            border: Border {
                radius: iced::border::Radius {
                    top_left: 6.0,
                    top_right: 6.0,
                    bottom_right: 0.0,
                    bottom_left: 0.0,
                },
                ..Default::default()
            },
            ..Default::default()
        });

        // Header row: corner + A, B, C...
        let mut header_row = row![
            container(Space::new())
                .width(34.0)
                .height(22.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(paper_header_bg(alpha))),
                    border: Border {
                        color: paper_border(alpha),
                        width: 0.5,
                        radius: 0.0.into(),
                    },
                    ..Default::default()
                })
        ]
        .spacing(0.0);

        for c in 0..col_count {
            header_row = header_row.push(
                container(
                    iced::widget::text(col_letter(c))
                        .size(9.0)
                        .font(FONT_SEMIBOLD)
                        .color(paper_muted(alpha))
                        .width(Length::Fill)
                        .align_x(Horizontal::Center),
                )
                .padding([3, 6])
                .width(Length::Fixed(112.0))
                .height(22.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(paper_header_bg(alpha))),
                    border: Border {
                        color: paper_border(alpha),
                        width: 0.5,
                        radius: 0.0.into(),
                    },
                    ..Default::default()
                }),
            );
        }

        let mut grid = column![header_row].spacing(0.0);

        for (r_idx, cells) in sheet.rows.iter().enumerate() {
            let mut r = row![
                container(
                    iced::widget::text(format!("{}", r_idx + 1))
                        .size(9.0)
                        .font(FONT_MEDIUM)
                        .color(paper_muted(alpha))
                        .width(Length::Fill)
                        .align_x(Horizontal::Center),
                )
                .padding([4, 4])
                .width(34.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(paper_header_bg(alpha))),
                    border: Border {
                        color: paper_border(alpha),
                        width: 0.5,
                        radius: 0.0.into(),
                    },
                    ..Default::default()
                })
            ]
            .spacing(0.0);

            for c in 0..col_count {
                let cell = cells.get(c);
                let val = cell.map(|x| x.value.as_str()).unwrap_or("");
                let bold = cell.map(|x| x.bold).unwrap_or(false);
                let align_x = match cell.map(|x| x.align.as_str()).unwrap_or("left") {
                    "center" => Horizontal::Center,
                    "right" => Horizontal::Right,
                    _ => Horizontal::Left,
                };
                r = r.push(
                    container(
                        iced::widget::text(val)
                            .size(9.2)
                            .font(if bold { FONT_BOLD } else { FONT })
                            .color(paper_ink(alpha))
                            .width(Length::Fill)
                            .align_x(align_x),
                    )
                    .padding([4, 6])
                    .width(Length::Fixed(112.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(paper_bg(alpha))),
                        border: Border {
                            color: paper_border(alpha),
                            width: 0.5,
                            radius: 0.0.into(),
                        },
                        ..Default::default()
                    }),
                );
            }
            grid = grid.push(r);
        }

        let grid_scroll = scrollable(grid)
            .direction(scrollable::Direction::Both {
                vertical: scrollable::Scrollbar::default(),
                horizontal: scrollable::Scrollbar::default(),
            })
            .height(Length::Fixed(310.0))
            .width(Length::Fill);

        stack_col = stack_col.push(
            container(column![tab_bar, grid_scroll].spacing(0.0).width(Length::Fill))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(paper_bg(alpha))),
                    border: Border {
                        color: paper_border(alpha),
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                }),
        );
    }

    stack_col.into()
}

/// Renders an HTML email template as a clean browser/mail-client preview card
/// with an "Open in browser" button for full CSS inspection.
fn render_html_email<'a>(
    subject: &'a str,
    html_body: &'a str,
    busy: bool,
    mobile: bool,
    alpha: f32,
) -> Element<'a, Message> {
    let header_bar = container(
        row![
            row![
                text("custom.tpl_email_subject_prefix")
                    .size(10.0)
                    .font(FONT_MEDIUM)
                    .color(paper_muted(alpha)),
                iced::widget::text(subject)
                    .size(11.0)
                    .font(FONT_BOLD)
                    .color(paper_ink(alpha)),
            ]
            .spacing(6.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
            container(action_button(
                if mobile {
                    "custom.tpl_view_desktop"
                } else {
                    "custom.tpl_view_mobile"
                },
                ButtonKind::Default,
                26.0,
                false,
                Message::CustomToggleTemplatePreviewMobile,
                alpha,
            ))
            .width(96.0),
            container(action_button(
                "custom.tpl_open_browser",
                ButtonKind::Default,
                26.0,
                busy,
                Message::CustomOpenTemplateInBrowser,
                alpha,
            ))
            .width(150.0),
        ]
        .spacing(6.0)
        .align_y(Vertical::Center),
    )
    .padding([8, 12])
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(paper_header_bg(alpha))),
        border: Border {
            color: paper_border(alpha),
            width: 0.5,
            radius: iced::border::Radius {
                top_left: 6.0,
                top_right: 6.0,
                bottom_right: 0.0,
                bottom_left: 0.0,
            },
        },
        ..Default::default()
    });

    let blocks = parse_simple_html_blocks(html_body);
    let mut body_col = column![].spacing(8.0).width(Length::Fill);

    if blocks.is_empty() {
        body_col = body_col.push(
            text("custom.tpl_preview_empty")
                .size(10.0)
                .font(FONT_LIGHT)
                .color(paper_muted(alpha)),
        );
    } else {
        for blk in blocks {
            match blk {
                HtmlBlock::Heading(level, txt) => {
                    let sz = match level {
                        1 => 16.5,
                        2 => 14.0,
                        _ => 12.0,
                    };
                    body_col = body_col.push(
                        iced::widget::text(txt)
                            .size(sz)
                            .font(FONT_BOLD)
                            .color(paper_ink(alpha)),
                    );
                }
                HtmlBlock::Paragraph(txt) => {
                    body_col = body_col.push(
                        iced::widget::text(txt)
                            .size(10.8)
                            .font(FONT)
                            .color(paper_ink(alpha)),
                    );
                }
                HtmlBlock::ListItem(txt) => {
                    body_col = body_col.push(
                        row![
                            iced::widget::text("•")
                                .size(11.0)
                                .font(FONT_BOLD)
                                .color(email_accent(alpha)),
                            iced::widget::text(txt)
                                .size(10.5)
                                .font(FONT)
                                .color(paper_ink(alpha)),
                        ]
                        .spacing(6.0),
                    );
                }
                HtmlBlock::Link(txt) => {
                    body_col = body_col.push(
                        container(
                            iced::widget::text(txt)
                                .size(10.5)
                                .font(FONT_SEMIBOLD)
                                .color(faded(Color::WHITE, alpha)),
                        )
                        .padding(Padding {
                            top: 6.0,
                            bottom: 6.0,
                            left: 12.0,
                            right: 12.0,
                        })
                        .style(move |_| container::Style {
                            background: Some(Background::Color(email_accent(alpha))),
                            border: Border {
                                radius: 6.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                    );
                }
                HtmlBlock::Rule => {
                    body_col = body_col.push(
                        container(Space::new().height(1.0).width(Length::Fill)).style(move |_| {
                            container::Style {
                                background: Some(Background::Color(paper_border(alpha))),
                                ..Default::default()
                            }
                        }),
                    );
                }
            }
        }
    }

    let canvas = scrollable(
        container(body_col)
            .padding([16, 18])
            .width(Length::Fill),
    )
    .height(Length::Fixed(270.0))
    .width(Length::Fill);

    let email_card = container(column![header_bar, canvas].spacing(0.0).width(Length::Fill))
        .width(if mobile {
            Length::Fixed(380.0)
        } else {
            Length::Fill
        })
        .style(move |_| container::Style {
            background: Some(Background::Color(paper_bg(alpha))),
            border: Border {
                color: paper_border(alpha),
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        });

    if mobile {
        container(email_card)
            .width(Length::Fill)
            .center_x(Length::Fill)
            .into()
    } else {
        email_card.into()
    }
}

#[derive(Debug, Clone)]
enum HtmlBlock {
    Heading(u8, String),
    Paragraph(String),
    ListItem(String),
    Link(String),
    Rule,
}

fn looks_like_html(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.contains("<p")
        || lower.contains("<div")
        || lower.contains("<h1")
        || lower.contains("<h2")
        || lower.contains("<br")
        || lower.contains("<a ")
        || lower.contains("<html")
}

/// Lightweight HTML-to-block parser for CRM email previews (strips `<style>`/`<script>`,
/// splits headings, paragraphs, list items, CTA links, and rules, and decodes HTML entities).
fn parse_simple_html_blocks(html: &str) -> Vec<HtmlBlock> {
    let cleaned = strip_tag_with_content(&strip_tag_with_content(html, "style"), "script");
    let mut blocks = Vec::new();
    let mut cursor = cleaned.as_str();

    // Split on block-level tags while keeping lightweight structure.
    let mut buf = String::new();
    let mut current_kind: u8 = 0; // 0 = p, 1..3 = h1..h3, 4 = li, 5 = a
    while !cursor.is_empty() {
        if let Some(lt) = cursor.find('<') {
            if lt > 0 {
                buf.push_str(&cursor[..lt]);
            }
            let rest = &cursor[lt + 1..];
            if let Some(gt) = rest.find('>') {
                let tag_raw = rest[..gt].trim();
                let tag_lower = tag_raw.to_ascii_lowercase();
                let tag_name = tag_lower
                    .trim_start_matches('/')
                    .split_whitespace()
                    .next()
                    .unwrap_or("");
                let is_closing = tag_lower.starts_with('/');

                match tag_name {
                    "h1" | "h2" | "h3" | "p" | "div" | "li" | "tr" | "br" | "hr" | "a" => {
                        flush_html_block(&mut blocks, &mut buf, current_kind);
                        if tag_name == "hr" {
                            blocks.push(HtmlBlock::Rule);
                            current_kind = 0;
                        } else if !is_closing {
                            current_kind = match tag_name {
                                "h1" => 1,
                                "h2" => 2,
                                "h3" => 3,
                                "li" => 4,
                                "a" => 5,
                                _ => 0,
                            };
                        } else {
                            current_kind = 0;
                        }
                    }
                    _ => {}
                }
                cursor = &rest[gt + 1..];
            } else {
                buf.push_str(cursor);
                break;
            }
        } else {
            buf.push_str(cursor);
            break;
        }
    }
    flush_html_block(&mut blocks, &mut buf, current_kind);
    blocks
}

fn flush_html_block(blocks: &mut Vec<HtmlBlock>, buf: &mut String, kind: u8) {
    let decoded = decode_entities(buf);
    let collapsed = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    buf.clear();
    if collapsed.is_empty() {
        return;
    }
    match kind {
        1..=3 => blocks.push(HtmlBlock::Heading(kind, collapsed)),
        4 => blocks.push(HtmlBlock::ListItem(collapsed)),
        5 => blocks.push(HtmlBlock::Link(collapsed)),
        _ => blocks.push(HtmlBlock::Paragraph(collapsed)),
    }
}

fn strip_tag_with_content(input: &str, tag: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = String::with_capacity(input.len());
    let mut idx = 0;
    while idx < input.len() {
        if let Some(rel_start) = lower[idx..].find(&open) {
            let start = idx + rel_start;
            out.push_str(&input[idx..start]);
            if let Some(rel_end) = lower[start..].find(&close) {
                idx = start + rel_end + close.len();
            } else {
                break;
            }
        } else {
            out.push_str(&input[idx..]);
            break;
        }
    }
    out
}

fn decode_entities(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
}
