//! Documents archive view (`Page::Documents`) and native file-save dialog helper.
//!
//! Displays client agreements (`category == "AGREEMENT"`) and deal documents
//! (`category == "ORDER"`, i.e. proforma and final invoices) in separate cards
//! with category filters, field-targeted search highlighting, cached filter indices
//! via `DocumentsFilterCache`, and per-document download tracking.

use crate::views::shell::Page;
use crate::components::controls::{
    action_button, page_scroll, chip, divider, dropdown_menu, dropdown_option, dropdown_trigger,
    highlighted_chip, highlighted_text, item_card_surface, panel_card_surface, search_box,
    ButtonKind,
};
use crate::theme::{at, faded, label, rgb, rgba, FONT_BOLD, FONT_LIGHT};
use crate::Message;
use corevia_core::documents::{
    document_matches, DocumentEntry, DocumentFilter, DocumentSearchField,
};
use iced::alignment::Vertical;
use iced::animation::Easing;
use crate::i18n::text;
use iced::widget::{column, container, row, space};
use iced::{Animation, Background, Color, Element, Length, Padding};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// State for the documents archive view, holding raw entries, active filters,
/// active download keys, and a `RefCell` filter cache.
pub struct Documents {
    /// Complete list of agreements and order documents loaded for the current server page.
    pub raw: Vec<DocumentEntry>,
    /// Zero-based current page index.
    pub page: usize,
    /// Total matching documents reported by the server.
    pub total_elements: usize,
    /// Total number of server pages (at least 1).
    pub total_pages: usize,
    /// Active category filter (`All`, `Agreement`, or `Order`).
    pub filter: DocumentFilter,
    /// Current search query string.
    pub search_text: String,
    /// Target metadata field matched by `search_text`.
    pub search_field: DocumentSearchField,
    /// Whether the search-field dropdown menu is expanded.
    pub field_dropdown_open: bool,
    /// Whether the document list is currently loading.
    pub loading: bool,
    /// Error message from the last failed load, if any.
    pub error_message: String,
    /// Keys of documents currently being downloaded so their buttons stay disabled.
    pub downloading: HashSet<String>,
    pub(crate) content_anim: Animation<bool>,
    data_version: u64,
    filter_cache: std::cell::RefCell<DocumentsFilterCache>,
}

/// Cached partition of `Documents::raw` indices split into agreements and order
/// documents for the current `(data_version, filter, search, field)` tuple.
struct DocumentsFilterCache {
    version: u64,
    filter: DocumentFilter,
    search: String,
    query_lower: String,
    field: DocumentSearchField,
    total_count: usize,
    agreement_indices: Vec<usize>,
    order_indices: Vec<usize>,
}

impl Default for DocumentsFilterCache {
    fn default() -> Self {
        Self {
            version: u64::MAX,
            filter: DocumentFilter::All,
            search: String::new(),
            query_lower: String::new(),
            field: DocumentSearchField::All,
            total_count: 0,
            agreement_indices: Vec::new(),
            order_indices: Vec::new(),
        }
    }
}

impl Documents {
    /// Creates an empty `Documents` view state with `DocumentFilter::All`.
    pub fn new() -> Self {
        Self {
            raw: Vec::new(),
            page: 0,
            total_elements: 0,
            total_pages: 1,
            filter: DocumentFilter::All,
            search_text: String::new(),
            search_field: DocumentSearchField::All,
            field_dropdown_open: false,
            loading: false,
            error_message: String::new(),
            downloading: HashSet::new(),
            content_anim: Animation::new(true)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(260)),
            data_version: 0,
            filter_cache: std::cell::RefCell::new(DocumentsFilterCache::default()),
        }
    }

    /// Resets all loaded documents, downloads, and filters to defaults.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Marks the view as loading and clears any prior error message.
    pub fn begin_load(&mut self, now: Instant) {
        self.loading = true;
        self.error_message.clear();
        self.content_anim.go_mut(true, now);
    }

    /// Replaces `Self::raw` with the server-paginated slice in `page`.
    pub fn apply_page(
        &mut self,
        page: corevia_core::pagination::PageResult<DocumentEntry>,
        now: Instant,
    ) {
        self.loading = false;
        self.error_message.clear();
        self.total_elements = page.total_elements;
        self.total_pages = page.total_pages.max(1);
        self.page = page.zero_based_page();
        self.raw = page.content;
        self.data_version = self.data_version.wrapping_add(1);
        self.content_anim.go_mut(true, now);
    }

    /// Clears the loading flag and stores the load error string.
    pub fn apply_error(&mut self, message: String) {
        self.loading = false;
        self.error_message = message;
    }

    /// Closes the search-field dropdown on `Escape`, returning `true` if it was open.
    pub fn handle_escape(&mut self) -> bool {
        if self.field_dropdown_open {
            self.field_dropdown_open = false;
            return true;
        }
        false
    }

    /// Returns `true` while the content reveal animation is active.
    pub fn animating(&self, now: Instant) -> bool {
        self.content_anim.is_animating(now)
    }
}

/// Prompts the user with a native OS save dialog and writes `bytes` to disk.
///
/// Returns `Ok(None)` if the user cancels the dialog, `Ok(Some(file_name))` on
/// success, or an error string if writing fails.
pub async fn save_downloaded_file(
    suggested_name: String,
    bytes: Vec<u8>,
) -> Result<Option<String>, String> {
    let mut dialog = rfd::AsyncFileDialog::new().set_title(crate::i18n::t("documents.save_document"));
    if !suggested_name.is_empty() {
        dialog = dialog.set_file_name(&suggested_name);
    }

    let Some(file) = dialog.save_file().await else {
        return Ok(None);
    };

    let name = file.file_name();
    file.write(&bytes)
        .await
        .map_err(|e| format!("{}: {e}", crate::i18n::t("common.failed_to_save_file")))?;

    crate::native_platform::reveal_in_file_manager(file.path());

    Ok(Some(name))
}

/// Maps a document type identifier (`AGREEMENT`, `PROFORMA_INVOICE`, `FAKTURA`) to its chip color.
fn doc_type_color(doc_type: &str) -> Color {
    match doc_type {
        "AGREEMENT" => rgb(0xd97757),
        "PROFORMA_INVOICE" => rgb(0x7fa8d1),
        "FAKTURA" => rgb(0x8faf9a),
        _ => rgb(0xa8a39e),
    }
}

/// Renders a single numeric counter and caption inside the header summary card.
fn summary_item(count: usize, caption: &str, alpha: f32) -> Element<'_, Message> {
    column![
        text(count.to_string())
            .font(FONT_BOLD)
            .size(18.0)
            .color(faded(rgb(0xf5f2ee), alpha)),
        text(caption)
            .font(FONT_LIGHT)
            .size(9.0)
            .color(faded(rgb(0x898d91), alpha)),
    ]
    .spacing(2.0)
    .into()
}

/// Renders the summary pill showing total, agreement, and deal-document counts.
fn summary_box<'a>(
    total: usize,
    agreements: usize,
    orders: usize,
    alpha: f32,
) -> Element<'a, Message> {
    let v_div = container(space())
        .width(1.0)
        .height(30.0)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(rgba(0xffffff1e), alpha))),
            ..container::Style::default()
        });

    panel_card_surface(
        row![
            summary_item(total, "documents.total_documents", alpha),
            v_div,
            summary_item(agreements, "documents.agreements", alpha),
            summary_item(orders, "documents.deal_documents", alpha),
        ]
        .spacing(18.0)
        .align_y(Vertical::Center),
        Padding {
            top: 10.0,
            bottom: 10.0,
            left: 18.0,
            right: 18.0,
        },
        None,
        alpha,
    )
}

/// Renders a category filter pill (`All`, `Agreements`, `Deal Documents`).
fn filter_button(
    caption: &str,
    filter: DocumentFilter,
    active: bool,
    alpha: f32,
) -> Element<'_, Message> {
    crate::components::list_view::filter_pill(
        caption,
        active,
        11.0,
        16.0,
        Message::DocumentsFilterSelected(filter),
        alpha,
    )
}

/// Renders a labeled metadata cell with optional search substring highlighting.
fn meta_cell<'a>(
    caption: &'a str,
    value: &'a str,
    query_lower: &str,
    highlight_active: bool,
    alpha: f32,
) -> Element<'a, Message> {
    column![
        text(caption)
            .font(FONT_LIGHT)
            .size(9.0)
            .color(faded(rgb(0x7d8286), alpha)),
        highlighted_text(
            value,
            query_lower,
            highlight_active,
            11.0,
            rgb(0xd8d4cf),
            alpha,
        ),
    ]
    .spacing(4.0)
    .width(Length::Fill)
    .into()
}

/// Renders a document row/card adapting between compact vertical and wide horizontal
/// layouts, with search match highlighting and a download button.
fn document_card<'a>(
    doc: &'a DocumentEntry,
    query_lower: &str,
    search_field: DocumentSearchField,
    downloading: bool,
    compact: bool,
    alpha: f32,
) -> Element<'a, Message> {
    let hl_name = matches!(
        search_field,
        DocumentSearchField::All | DocumentSearchField::Name
    );
    let hl_file = matches!(
        search_field,
        DocumentSearchField::All | DocumentSearchField::File
    );
    let hl_client = matches!(
        search_field,
        DocumentSearchField::All | DocumentSearchField::Client
    );
    let hl_company = matches!(
        search_field,
        DocumentSearchField::All | DocumentSearchField::Company
    );
    let hl_order = matches!(
        search_field,
        DocumentSearchField::All | DocumentSearchField::Order
    );

    let main_info = column![
        row![highlighted_chip(
            &doc.type_label,
            query_lower,
            hl_name,
            doc_type_color(&doc.doc_type),
            alpha,
        )]
        .height(22.0),
        highlighted_text(
            doc.name.as_str(),
            query_lower,
            hl_name,
            13.0,
            rgb(0xf5f2ee),
            alpha,
        ),
        highlighted_text(
            doc.file_name_display.as_str(),
            query_lower,
            hl_file,
            10.0,
            rgb(0x84898e),
            alpha,
        ),
    ]
    .spacing(6.0)
    .width(Length::Fill);

    let can_download = !doc.url.is_empty() && doc.url != "#" && !downloading;
    let download_caption = if downloading {
        "common.loading"
    } else {
        "common.download"
    };

    let btn_height = if compact { 38.0 } else { 34.0 };

    let open_btn = action_button(
        "documents.open_file",
        ButtonKind::Default,
        btn_height,
        !can_download,
        Message::DocumentOpen {
            key: doc.key.clone(),
            url: doc.url.clone(),
            file_name: doc.raw_file_name.clone(),
        },
        alpha,
    );

    let download_btn = action_button(
        download_caption,
        ButtonKind::Primary,
        btn_height,
        !can_download,
        Message::DocumentDownload {
            key: doc.key.clone(),
            url: doc.url.clone(),
            file_name: doc.raw_file_name.clone(),
        },
        alpha,
    );

    let entity_id = doc
        .key
        .rsplit(':')
        .next()
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);

    let verify_btn = {
        let caption = crate::i18n::t_owned("documents.verify_link".to_string());
        let accent = rgb(0x7fa8d1);
        iced::widget::button(
            label(caption, (btn_height * 0.31).max(11.0), faded(accent, alpha))
                .font(crate::theme::FONT_SEMIBOLD)
                .align_x(iced::alignment::Horizontal::Center),
        )
        .width(Length::Fill)
        .height(btn_height)
        .padding(Padding {
            top: 0.0,
            bottom: 0.0,
            left: 10.0,
            right: 10.0,
        })
        .on_press(Message::DocumentVerifyIssue {
            doc_type: doc.doc_type.clone(),
            entity_id,
            doc_number: doc.name.clone(),
            client_name: doc.client_name.clone(),
        })
        .style(move |_, status| {
            let hovered = matches!(
                status,
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
            );
            iced::widget::button::Style {
                background: Some(Background::Color(faded(
                    accent,
                    if hovered { 0.22 * alpha } else { 0.12 * alpha },
                ))),
                text_color: faded(accent, alpha),
                border: iced::Border {
                    color: faded(accent, if hovered { 0.72 * alpha } else { 0.45 * alpha }),
                    width: 1.0,
                    radius: 9.0.into(),
                },
                ..iced::widget::button::Style::default()
            }
        })
    };

    let revoke_btn = {
        let caption = crate::i18n::t_owned("documents.verify_revoke".to_string());
        let danger = rgb(0xe18b79);
        let h = if compact { btn_height } else { 28.0 };
        iced::widget::button(
            label(caption, if compact { 11.0 } else { 10.0 }, faded(danger, alpha))
                .font(crate::theme::FONT_SEMIBOLD)
                .align_x(iced::alignment::Horizontal::Center),
        )
        .width(Length::Fill)
        .height(h)
        .padding(Padding {
            top: 0.0,
            bottom: 0.0,
            left: 8.0,
            right: 8.0,
        })
        .on_press(Message::DocumentVerifyRevoke {
            doc_type: doc.doc_type.clone(),
            entity_id,
        })
        .style(move |_, status| {
            let hovered = matches!(
                status,
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
            );
            iced::widget::button::Style {
                background: Some(Background::Color(faded(
                    danger,
                    if hovered { 0.20 * alpha } else { 0.08 * alpha },
                ))),
                text_color: faded(danger, alpha),
                border: iced::Border {
                    color: faded(danger, if hovered { 0.65 * alpha } else { 0.32 * alpha }),
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..iced::widget::button::Style::default()
            }
        })
    };

    let content: Element<'a, Message> = if compact {
        column![
            main_info,
            divider(rgba(0xffffff16), alpha),
            row![
                container(meta_cell(
                    "common.seller_2",
                    &doc.company_name,
                    query_lower,
                    hl_company,
                    alpha,
                ))
                .width(Length::FillPortion(1)),
                container(meta_cell(
                    "common.client_2",
                    &doc.client_name,
                    query_lower,
                    hl_client,
                    alpha,
                ))
                .width(Length::FillPortion(1)),
            ]
            .spacing(12.0)
            .width(Length::Fill),
            row![
                container(meta_cell(
                    "documents.linked_to",
                    &doc.relation,
                    query_lower,
                    hl_order,
                    alpha,
                ))
                .width(Length::FillPortion(1)),
                container(meta_cell(doc.date_label, &doc.date_text, "", false, alpha))
                    .width(Length::FillPortion(1)),
            ]
            .spacing(12.0)
            .width(Length::Fill),
            row![
                container(open_btn).width(Length::FillPortion(1)),
                container(download_btn).width(Length::FillPortion(1)),
            ]
            .spacing(8.0)
            .width(Length::Fill),
            row![
                container(verify_btn).width(Length::FillPortion(1)),
                container(revoke_btn).width(Length::FillPortion(1)),
            ]
            .spacing(8.0)
            .width(Length::Fill),
        ]
        .spacing(12.0)
        .width(Length::Fill)
        .into()
    } else {
        row![
            container(main_info).width(Length::FillPortion(4)),
            container(meta_cell(
                "common.seller_2",
                &doc.company_name,
                query_lower,
                hl_company,
                alpha,
            ))
            .width(Length::FillPortion(2)),
            container(meta_cell(
                "common.client_2",
                &doc.client_name,
                query_lower,
                hl_client,
                alpha,
            ))
            .width(Length::FillPortion(2)),
            container(meta_cell(
                "documents.linked_to",
                &doc.relation,
                query_lower,
                hl_order,
                alpha,
            ))
            .width(Length::FillPortion(2)),
            container(meta_cell(doc.date_label, &doc.date_text, "", false, alpha)).width(92.0),
            column![
                row![
                    container(open_btn).width(Length::FillPortion(1)),
                    container(download_btn).width(Length::FillPortion(1)),
                ]
                .spacing(6.0)
                .width(Length::Fill),
                row![
                    container(verify_btn).width(Length::FillPortion(1)),
                    container(revoke_btn).width(Length::FillPortion(1)),
                ]
                .spacing(6.0)
                .width(Length::Fill),
            ]
            .spacing(6.0)
            .width(210.0),
        ]
        .spacing(14.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into()
    };

    item_card_surface(content, Padding::from(if compact { 16.0 } else { 18.0 }), alpha)
}

/// Renders a grouped section card (Agreements or Deal Documents) with a count badge.
#[allow(clippy::too_many_arguments)]
fn section_block<'a>(
    title: &'a str,
    subtitle: &'a str,
    accent: Color,
    docs: &[&'a DocumentEntry],
    query_lower: &str,
    search_field: DocumentSearchField,
    downloading: &HashSet<String>,
    compact: bool,
    alpha: f32,
) -> Element<'a, Message> {
    let mut items: Vec<Element<'a, Message>> = vec![
        row![
            column![
                row![
                    text(title)
                        .font(FONT_BOLD)
                        .size(16.0)
                        .color(faded(rgb(0xf0ece8), alpha)),
                    chip(docs.len().to_string(), accent, alpha),
                ]
                .spacing(10.0)
                .align_y(Vertical::Center),
                text(subtitle)
                    .font(FONT_LIGHT)
                    .size(10.0)
                    .color(faded(rgb(0x898d91), alpha)),
            ]
            .spacing(3.0)
            .width(Length::Fill),
        ]
        .width(Length::Fill)
        .into(),
        divider(rgba(0xffffff1c), alpha),
    ];

    for doc in docs {
        items.push(document_card(
            doc,
            query_lower,
            search_field,
            downloading.contains(&doc.key),
            compact,
            alpha,
        ));
    }

    container(column(items).spacing(12.0).width(Length::Fill))
        .padding(if compact { 16.0 } else { 20.0 })
        .width(Length::Fill)
        .style(crate::components::styles::surface_card_style(alpha))
        .into()
}

/// Renders the documents archive page with summary counters, category filters,
/// search-field dropdown, cached index partitioning, and responsive document cards.
pub fn view<'a>(
    d: &'a Documents,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let page_padding = (ww * 0.035).clamp(16.0, 34.0);
    let content_w = (ww - page_padding * 2.0).max(0.0);
    let content_h = (ph - page_padding * 2.0).max(0.0);
    let compact_toolbar = content_w < 980.0;
    let compact_cards = content_w < 1020.0;
    let title_size = (ww * 0.032).clamp(20.0, 27.0);
    let body_alpha = crate::components::animation::subtab_alpha(alpha, &d.content_anim, now);
    let body_offset = crate::components::animation::subtab_offset_x(&d.content_anim, now);

    let (query, total_filtered, agreement_indices, order_indices) = {
        let mut cache = d.filter_cache.borrow_mut();
        if cache.version != d.data_version
            || cache.filter != d.filter
            || cache.search != d.search_text
            || cache.field != d.search_field
        {
            let q = d.search_text.trim().to_lowercase();
            cache.total_count = 0;
            cache.agreement_indices.clear();
            cache.order_indices.clear();
            for (idx, doc) in d.raw.iter().enumerate() {
                if document_matches(doc, d.filter, &q, d.search_field) {
                    cache.total_count += 1;
                    if doc.category == "AGREEMENT" {
                        cache.agreement_indices.push(idx);
                    } else if doc.category == "ORDER" {
                        cache.order_indices.push(idx);
                    }
                }
            }
            cache.query_lower = q;
            cache.filter = d.filter;
            cache.search = d.search_text.clone();
            cache.field = d.search_field;
            cache.version = d.data_version;
        }
        (
            cache.query_lower.clone(),
            cache.total_count,
            cache.agreement_indices.clone(),
            cache.order_indices.clone(),
        )
    };

    let agreements: Vec<&DocumentEntry> = agreement_indices.into_iter().map(|i| &d.raw[i]).collect();
    let orders: Vec<&DocumentEntry> = order_indices.into_iter().map(|i| &d.raw[i]).collect();

    let heading_text = column![
        container(crate::components::controls::page_title_with_help(
            "common.documents",
            "help.page.documents",
            title_size,
            alpha,
        ))
            .width(Length::Fill)
            .height(38.0),
        container(
            label(
                "documents.client_agreements_proformas_and_invoices",
                10.0,
                faded(rgb(0x898d91), alpha),
            )
            .font(FONT_LIGHT),
        )
        .width(Length::Fill)
        .height(22.0),
    ]
    .width(Length::Fill);

    let summary = summary_box(total_filtered, agreements.len(), orders.len(), alpha);

    let header: Element<'a, Message> = if compact_toolbar {
        column![heading_text, summary]
            .spacing(12.0)
            .width(Length::Fill)
            .into()
    } else {
        row![heading_text, summary]
            .spacing(16.0)
            .align_y(Vertical::Center)
            .width(Length::Fill)
            .into()
    };

    let filters = container(
        row![
            filter_button(
                "common.all",
                DocumentFilter::All,
                d.filter == DocumentFilter::All,
                alpha,
            ),
            filter_button(
                "documents.agreements",
                DocumentFilter::Agreement,
                d.filter == DocumentFilter::Agreement,
                alpha,
            ),
            filter_button(
                "documents.deal_documents",
                DocumentFilter::Order,
                d.filter == DocumentFilter::Order,
                alpha,
            ),
        ]
        .spacing(4.0)
        .align_y(Vertical::Center),
    )
    .padding(4.0)
    .height(48.0)
    .style(crate::components::styles::bordered_surface_style(rgb(0x1a1d20), rgba(0xffffff18), 10.0, alpha));

    let search = search_box(
        "documents.search_documents_clients_and_deals",
        &d.search_text,
        Message::DocumentsSearchChanged,
        alpha,
    );

    let field_trigger = dropdown_menu(
        dropdown_trigger(
            d.search_field.label(),
            d.field_dropdown_open,
            Message::DocumentsToggleFieldDropdown,
            alpha,
        ),
        d.field_dropdown_open,
        || {
            DocumentSearchField::ALL
                .into_iter()
                .map(|f| {
                    dropdown_option(
                        f.short_label(),
                        d.search_field == f,
                        Message::DocumentsFieldSelected(f),
                        alpha,
                    )
                })
                .collect()
        },
        260.0,
        alpha,
        Message::DocumentsToggleFieldDropdown,
    );

    let refresh_btn = crate::components::controls::refresh_button(
        48.0,
        d.loading,
        Message::DocumentsRefresh,
        alpha,
        now,
    );

    let toolbar: Element<'a, Message> = if compact_toolbar {
        column![
            row![
                container(search).width(Length::Fill),
                container(refresh_btn).width(148.0),
            ]
            .spacing(10.0)
            .height(48.0)
            .width(Length::Fill),
            row![
                container(field_trigger).width(196.0),
                filters,
            ]
            .spacing(10.0)
            .height(48.0)
            .width(Length::Fill),
        ]
        .spacing(8.0)
        .width(Length::Fill)
        .into()
    } else {
        row![
            filters,
            container(search).width(Length::Fill),
            container(field_trigger).width(192.0),
            container(refresh_btn).width(148.0),
        ]
        .spacing(10.0)
        .height(48.0)
        .width(Length::Fill)
        .into()
    };

    let mut scroll_items: Vec<Element<'a, Message>> = Vec::new();

    if !d.error_message.is_empty() {
        scroll_items.push(
            crate::components::list_view::error_line(d.error_message.as_str(), alpha),
        );
    }

    if d.loading && d.raw.is_empty() {
        scroll_items.push(
            crate::components::list_view::loading_state_card("documents.loading_documents", alpha),
        );
    } else {
        let show_agreements = d.filter != DocumentFilter::Order && !agreements.is_empty();
        let show_orders = d.filter != DocumentFilter::Agreement && !orders.is_empty();

        if show_agreements {
            scroll_items.push(section_block(
                "documents.agreements",
                "documents.client_agreements",
                rgb(0xd97757),
                &agreements,
                &query,
                d.search_field,
                &d.downloading,
                compact_cards,
                body_alpha,
            ));
        }

        if show_orders {
            scroll_items.push(section_block(
                "documents.deal_documents",
                "common.invoices",
                rgb(0x7fa8d1),
                &orders,
                &query,
                d.search_field,
                &d.downloading,
                compact_cards,
                body_alpha,
            ));
        }

        if !show_agreements && !show_orders && !d.loading {
            scroll_items.push(
                crate::components::list_view::empty_state_card("documents.no_documents_found", "documents.no_matching_documents", body_alpha),
            );
        }

        if d.total_pages > 1 {
            scroll_items.push(divider(rgba(0xffffff16), body_alpha));
            scroll_items.push(crate::components::list_view::pagination_bar(
                d.page,
                d.total_pages,
                d.total_elements,
                12,
                Message::DocumentsPageSelected,
                body_alpha,
            ));
        }
    }

    let scroll_extra = 11.0_f32.min(page_padding);
    let scroll_body = page_scroll(
        Page::Documents,
        container(column(scroll_items).spacing(16.0).width(Length::Fill)).padding(Padding {
            left: body_offset,
            ..Padding::ZERO
        }),
        4.0,
        scroll_extra,
        8.0,
        alpha,
    );

    let body = container(
        column![
            container(
                column![
                    header,
                    space().height(16.0),
                    toolbar,
                    space().height(16.0),
                ]
                .width(Length::Fill),
            )
            .width(content_w),
            container(scroll_body)
                .width(Length::Fill)
                .height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(content_h),
    )
    .padding(Padding {
        top: page_padding,
        bottom: page_padding,
        left: page_padding,
        right: (page_padding - scroll_extra).max(0.0),
    })
    .width(ww)
    .height(ph);

    at(wx, wy, ww, ph, body)
}
