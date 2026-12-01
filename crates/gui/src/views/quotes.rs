//! Commercial quotes (proposals) management view.
//!
//! Displays filterable `QuoteEntry` rows with status chips (`DRAFT`, `SENT`,
//! `ACCEPTED`, `REJECTED`, `EXPIRED`), inline workflow actions (marking drafts
//! as sent, converting quotes to deals, or deleting quotes), and a modal form
//! for creating new single-line quotes from existing companies, clients, and
//! products.

use crate::components::animation::{content_anim, modal_anim, restart_content_anim};
use crate::components::controls::{
    action_button, chip, modal_dialog, page_scroll, ButtonKind,
};
use crate::components::styles::{bordered_surface_style, form_input_style, surface_card_style};
use crate::i18n::text;
use crate::theme::{at, faded, label, rgb, rgba, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD};
use crate::views::shell::Page;
use crate::Message;
use corevia_core::clients::ClientEntry;
use corevia_core::companies::CompanyEntry;
use corevia_core::growth::{quote_status_label, QuoteEntry, QUOTE_STATUSES};
use corevia_core::payments::format_price;
use corevia_core::products::ProductEntry;
use iced::alignment::Vertical;
use iced::widget::{button, column, container, row, space, text_input};
use iced::{Animation, Background, Border, Color, Element, Length, Padding, Size};
use std::time::Instant;

/// State container for the Quotes page and its quote-creation modal.
pub struct Quotes {
    pub items: Vec<QuoteEntry>,
    pub page: usize,
    pub total_elements: usize,
    pub total_pages: usize,
    pub loading: bool,
    pub busy: bool,
    pub error: String,
    pub status_filter: Option<&'static str>,
    pub create_open: bool,
    pub create_anim: Animation<bool>,
    pub selected_company_idx: usize,
    pub selected_client_idx: usize,
    pub selected_product_idx: usize,
    pub form_qty: String,
    pub form_vat: String,
    pub form_discount: String,
    pub form_notes: String,
    pub form_error: String,
    content_anim: Animation<bool>,
}

impl Quotes {
    /// Creates a new `Quotes` state with default line-item values (`qty = "1"`,
    /// `vat = "20"`, `discount = "0"`) and no active status filter.
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            page: 0,
            total_elements: 0,
            total_pages: 1,
            loading: false,
            busy: false,
            error: String::new(),
            status_filter: None,
            create_open: false,
            create_anim: modal_anim(),
            selected_company_idx: 0,
            selected_client_idx: 0,
            selected_product_idx: 0,
            form_qty: "1".to_string(),
            form_vat: "20".to_string(),
            form_discount: "0".to_string(),
            form_notes: String::new(),
            form_error: String::new(),
            content_anim: content_anim(),
        }
    }

    /// Resets all quote list items, filters, and modal fields to defaults.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Restarts the page content fade-in animation over 260 ms.
    pub fn restart_anim(&mut self, now: Instant) {
        restart_content_anim(&mut self.content_anim, 260, now);
    }

    /// Resets quote-creation inputs to defaults (`qty = "1"`, `vat = "20"`,
    /// `discount = "0"`) and opens the create-quote modal.
    pub fn open_create(&mut self, now: Instant) {
        self.form_qty = "1".to_string();
        self.form_vat = "20".to_string();
        self.form_discount = "0".to_string();
        self.form_notes.clear();
        self.form_error.clear();
        self.create_open = true;
        self.create_anim.go_mut(true, now);
    }

    /// Closes the create-quote modal and animates it out.
    pub fn close_create(&mut self, now: Instant) {
        self.create_open = false;
        self.create_anim.go_mut(false, now);
    }

    /// Handles `Escape` by closing the create-quote modal if it is open.
    ///
    /// Returns `true` when the modal was open and closed.
    pub fn handle_escape(&mut self, now: Instant) -> bool {
        if self.create_open {
            self.close_create(now);
            return true;
        }
        false
    }

    /// Returns `true` while the content or modal transition animation is running.
    pub fn is_animating(&self, now: Instant) -> bool {
        self.content_anim.is_animating(now) || self.create_anim.is_animating(now)
    }

    /// Returns `true` if the create-quote modal is open or still fading out.
    pub fn has_modal(&self, now: Instant) -> bool {
        self.create_open || self.create_anim.interpolate(0.0, 1.0, now) > 0.01
    }
}

/// Maps a quote lifecycle status string to its semantic chip color.
fn status_color(status: &str) -> Color {
    match status {
        "DRAFT" => rgb(0xa5a19d),
        "SENT" => rgb(0x7fa8d1),
        "ACCEPTED" => rgb(0x8faf9a),
        "REJECTED" | "EXPIRED" => rgb(0xe18b79),
        _ => rgb(0xa5a19d),
    }
}

/// Renders a rounded status-filter pill button for the quotes toolbar.
fn filter_pill<'a>(label_str: &'a str, active: bool, msg: Message, alpha: f32) -> Element<'a, Message> {
    button(
        text(label_str)
            .font(if active { FONT_SEMIBOLD } else { FONT })
            .size(10.0)
            .color(faded(if active { rgb(0xd97757) } else { rgb(0xa5a19d) }, alpha)),
    )
    .padding(Padding { top: 6.0, bottom: 6.0, left: 11.0, right: 11.0 })
    .on_press(msg)
    .style(move |_, _| button::Style {
        background: Some(Background::Color(faded(
            if active { rgb(0x30231f) } else { rgb(0x1f2226) },
            alpha,
        ))),
        border: Border {
            color: faded(if active { rgb(0xd97757) } else { rgba(0xffffff18) }, alpha),
            width: 1.0,
            radius: 999.0.into(),
        },
        ..button::Style::default()
    })
    .into()
}

/// Renders the Quotes workspace page with status filter pills and quote rows.
pub fn view<'a>(
    q: &'a Quotes,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let pad = (ww * 0.035).clamp(16.0, 34.0);
    let title_size = (ww * 0.025).clamp(20.0, 28.0);
    let body_alpha = alpha * q.content_anim.interpolate(0.0, 1.0, now);

    let header = row![
        column![
            container(label("quotes.title", title_size, faded(rgb(0xf0ece8), alpha)).font(FONT_BOLD))
                .width(Length::Fill)
                .height(38.0),
            container(label("quotes.subtitle", 10.0, faded(rgb(0x898d91), alpha)).font(FONT_LIGHT))
                .width(Length::Fill)
                .height(22.0),
        ]
        .width(Length::Fill),
        container(action_button("common.refresh", ButtonKind::Default, 36.0, q.loading, Message::QuotesRefresh, alpha)).width(104.0),
        container(action_button("quotes.create_quote", ButtonKind::Primary, 36.0, q.busy, Message::QuoteOpenCreate, alpha)).width(136.0),
    ]
    .spacing(10.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let mut pills: Vec<Element<'a, Message>> = vec![filter_pill(
        "quotes.all_statuses",
        q.status_filter.is_none(),
        Message::QuoteFilterStatus(None),
        body_alpha,
    )];
    for st in QUOTE_STATUSES {
        pills.push(filter_pill(
            quote_status_label(st),
            q.status_filter == Some(st),
            Message::QuoteFilterStatus(Some(st)),
            body_alpha,
        ));
    }

    let mut rows: Vec<Element<'a, Message>> = vec![row(pills).spacing(6.0).into()];

    if !q.error.is_empty() {
        rows.push(
            text(&q.error)
                .font(FONT_MEDIUM)
                .size(11.0)
                .color(faded(rgb(0xe18b79), body_alpha))
                .into(),
        );
    }

    let filtered: Vec<&QuoteEntry> = q
        .items
        .iter()
        .filter(|item| q.status_filter.is_none_or(|s| item.status == s))
        .collect();

    if filtered.is_empty() {
        rows.push(
            container(
                text(if q.loading { "common.loading" } else { "quotes.no_quotes" })
                    .font(FONT_LIGHT)
                    .size(11.5)
                    .color(faded(rgb(0x898d91), body_alpha)),
            )
            .padding(24.0)
            .width(Length::Fill)
            .style(surface_card_style(body_alpha))
            .into(),
        );
    } else {
        for item in filtered {
            let mut actions: Vec<Element<'a, Message>> = Vec::new();
            actions.push(
                container(action_button(
                    "portal.copy_link",
                    ButtonKind::Default,
                    32.0,
                    q.busy,
                    Message::QuoteCopyPortalLink(item.id),
                    body_alpha,
                ))
                .width(104.0)
                .into(),
            );
            actions.push(
                container(action_button(
                    "mail.send_email",
                    ButtonKind::Default,
                    32.0,
                    q.busy,
                    Message::QuoteSendEmail(item.id),
                    body_alpha,
                ))
                .width(102.0)
                .into(),
            );
            if item.status == "DRAFT" {
                actions.push(
                    container(action_button(
                        "quotes.mark_sent",
                        ButtonKind::Default,
                        32.0,
                        q.busy,
                        Message::QuoteSetStatus(item.id, "SENT"),
                        body_alpha,
                    ))
                    .width(106.0)
                    .into(),
                );
            }
            if item.converted_order_id.is_none() && item.status != "REJECTED" {
                actions.push(
                    container(action_button(
                        "quotes.convert_to_deal",
                        ButtonKind::Primary,
                        32.0,
                        q.busy,
                        Message::QuoteConvertToOrder(item.id),
                        body_alpha,
                    ))
                    .width(126.0)
                    .into(),
                );
            } else if item.converted_order_id.is_some() {
                actions.push(chip("quotes.converted", rgb(0x8faf9a), body_alpha));
            }
            actions.push(
                container(action_button(
                    "common.delete",
                    ButtonKind::Danger,
                    32.0,
                    q.busy,
                    Message::QuoteDelete(item.id),
                    body_alpha,
                ))
                .width(90.0)
                .into(),
            );

            let valid_str = item
                .valid_until
                .as_deref()
                .map(|d| format!("{} {d}", crate::i18n::t("quotes.valid_until")))
                .unwrap_or_default();
            let discount_str = if item.discount_percent > 0.0 {
                format!(" · -{}%", item.discount_percent)
            } else {
                String::new()
            };
            let meta = format!(
                "{}  ·  {}  ·  {}{}",
                item.client_name,
                corevia_core::i18n::plural_items(item.items.len()),
                valid_str,
                discount_str
            );

            let mut left_col_items: Vec<Element<'a, Message>> = vec![
                row![
                    text(&item.quote_number)
                        .font(FONT_SEMIBOLD)
                        .size(13.0)
                        .color(faded(rgb(0xf0ece8), body_alpha)),
                    chip(quote_status_label(&item.status), status_color(&item.status), body_alpha),
                ]
                .spacing(8.0)
                .align_y(Vertical::Center)
                .into(),
                text(meta)
                    .font(FONT_LIGHT)
                    .size(10.5)
                    .color(faded(rgb(0x898d91), body_alpha))
                    .into(),
            ];
            if let Some(fb) = item.client_feedback.as_deref().filter(|s| !s.trim().is_empty()) {
                left_col_items.push(
                    text(format!("{}: {}", crate::i18n::t("portal.client_feedback"), fb.trim()))
                        .font(FONT_MEDIUM)
                        .size(10.0)
                        .color(faded(rgb(0x8faf9a), body_alpha))
                        .into(),
                );
            }

            rows.push(
                container(
                    row![
                        column(left_col_items)
                            .spacing(4.0)
                            .width(Length::Fill),
                        text(format_price(
                            item.total_amount,
                            if item.currency.is_empty() { "EUR" } else { &item.currency }
                        ))
                        .font(FONT_BOLD)
                        .size(13.0)
                        .color(faded(rgb(0xd97757), body_alpha)),
                        row(actions).spacing(6.0).align_y(Vertical::Center),
                    ]
                    .spacing(14.0)
                    .align_y(Vertical::Center)
                    .width(Length::Fill),
                )
                .padding(14.0)
                .width(Length::Fill)
                .style(bordered_surface_style(rgb(0x1f2226), rgba(0xffffff14), 12.0, body_alpha))
                .into(),
            );
        }
        if q.total_pages > 1 {
            rows.push(crate::components::controls::divider(rgba(0xffffff16), body_alpha));
            rows.push(crate::components::list_view::pagination_bar(
                q.page,
                q.total_pages,
                q.total_elements,
                12,
                Message::QuotesPageSelected,
                body_alpha,
            ));
        }
    }

    let scroll = page_scroll(
        Page::Quotes,
        column(rows).spacing(10.0).width(Length::Fill),
        4.0,
        11.0_f32.min(pad),
        8.0,
        alpha,
    );

    let layout = column![
        container(header)
            .padding(Padding { top: 22.0, bottom: 14.0, left: pad, right: pad })
            .width(Length::Fill),
        container(scroll)
            .padding(Padding { top: 0.0, bottom: 16.0, left: pad, right: pad - 11.0_f32.min(pad) })
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .width(ww)
    .height(ph);

    at(wx, wy, ww, ph, layout)
}

/// Renders the modal dialog for creating a new quote by cycling through
/// `companies`, `clients`, and `products` and entering quantity, VAT, discount,
/// and notes.
pub fn modal_view<'a>(
    q: &'a Quotes,
    companies: &'a [CompanyEntry],
    clients: &'a [ClientEntry],
    products: &'a [ProductEntry],
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let progress = q.create_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.01 {
        return space().into();
    }

    let company_name = companies
        .get(q.selected_company_idx)
        .map(|c| c.name.as_str())
        .unwrap_or("—");
    let client_name = clients
        .get(q.selected_client_idx)
        .map(|c| c.name.as_str())
        .unwrap_or("—");
    let product_name = products
        .get(q.selected_product_idx)
        .map(|p| p.name.as_str())
        .unwrap_or("—");

    let cycle_row = |caption_key: &'static str, value: &'a str, msg: Message| {
        row![
            text(caption_key)
                .font(FONT_LIGHT)
                .size(10.5)
                .color(faded(rgb(0x898d91), alpha))
                .width(110.0),
            button(
                text(value)
                    .font(FONT_MEDIUM)
                    .size(11.5)
                    .color(faded(rgb(0xf0ece8), alpha)),
            )
            .padding(10.0)
            .width(Length::Fill)
            .on_press(msg)
            .style(move |_, _| button::Style {
                background: Some(Background::Color(faded(rgb(0x1f2226), alpha))),
                border: Border {
                    color: faded(rgba(0xffffff1c), alpha),
                    width: 1.0,
                    radius: 9.0.into(),
                },
                ..button::Style::default()
            }),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center)
    };

    let body = column![
        cycle_row("common.seller", company_name, Message::QuoteCycleCompany),
        cycle_row("common.client", client_name, Message::QuoteCycleClient),
        cycle_row("common.product", product_name, Message::QuoteCycleProduct),
        row![
            text_input(crate::i18n::t("common.quantity"), &q.form_qty)
                .font(FONT)
                .size(12)
                .padding(10.0)
                .on_input(Message::QuoteFormQty)
                .style(form_input_style(alpha)),
            text_input(crate::i18n::t("quotes.vat_percent"), &q.form_vat)
                .font(FONT)
                .size(12)
                .padding(10.0)
                .on_input(Message::QuoteFormVat)
                .style(form_input_style(alpha)),
            text_input(crate::i18n::t("quotes.discount"), &q.form_discount)
                .font(FONT)
                .size(12)
                .padding(10.0)
                .on_input(Message::QuoteFormDiscount)
                .style(form_input_style(alpha)),
        ]
        .spacing(8.0),
        text_input(crate::i18n::t("common.notes"), &q.form_notes)
            .font(FONT)
            .size(12)
            .padding(10.0)
            .on_input(Message::QuoteFormNotes)
            .style(form_input_style(alpha)),
    ]
    .spacing(10.0)
    .width(Length::Fill)
    .into();

    let footer = row![
        container(action_button("common.cancel", ButtonKind::Default, 40.0, false, Message::QuoteCloseCreate, alpha)).width(120.0),
        space().width(Length::Fill),
        container(action_button("common.create", ButtonKind::Primary, 40.0, q.busy, Message::QuoteSubmitCreate, alpha)).width(136.0),
    ]
    .align_y(Vertical::Center)
    .width(Length::Fill)
    .into();

    modal_dialog(
        size,
        540.0,
        440.0,
        progress,
        shell_alpha,
        "quotes.create_quote",
        Some(crate::i18n::t("quotes.subtitle").to_string()),
        None,
        body,
        (!q.form_error.is_empty()).then_some(q.form_error.as_str()),
        footer,
        Message::QuoteCloseCreate,
        Message::Noop,
    )
}
