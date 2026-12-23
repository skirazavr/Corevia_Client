//! Financial and entity audit log view (`Page::Audit`).
//!
//! Displays a filterable, searchable feed of backend audit events (`AuditEntry`)
//! with entity-type pill filters, localized action/entity chips, old-to-new value
//! diffs, and Excel export triggers. Caps rendered cards at 150 items per pass to
//! keep Iced layout responsive on large logs.

use crate::components::animation::content_anim;
use crate::components::controls::{
    action_button, chip, divider, page_scroll, search_box, ButtonKind,
};
use crate::components::list_view::pagination_bar;
use crate::components::styles::{bordered_surface_style, surface_card_style};
use crate::theme::{
    at, faded, label, rgb, rgba, FONT, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD,
};
use crate::views::shell::Page;
use crate::Message;
use corevia_core::audit::{localize_audit_action, localize_audit_entity, AuditEntry};
use corevia_core::pagination::PageResult;
use iced::alignment::Vertical;
use iced::widget::text::LineHeight;
use crate::i18n::text;
use iced::widget::{button, column, container, row, space};
use iced::{Animation, Background, Border, Color, Element, Length, Padding};
use std::time::Instant;

const ENTITY_FILTERS: &[(&str, &str)] = &[
    ("", "common.all"),
    ("PAYMENT", "common.payments"),
    ("INVOICE", "common.invoices"),
    ("ORDER", "common.deals"),
    ("CLIENT", "common.clients"),
    ("USER", "common.users"),
];

pub const AUDIT_PAGE_SIZE: usize = 25;

/// State for the audit log view, holding loaded audit entries, active filters,
/// server pagination metadata, and the page fade-in animation.
pub struct Audit {
    /// Chronological audit entries for the current server page.
    pub items: Vec<AuditEntry>,
    /// Zero-based current page index.
    pub page: usize,
    /// Total matching audit events reported by the server.
    pub total_elements: usize,
    /// Total number of pages reported by the server (at least 1).
    pub total_pages: usize,
    /// Whether an audit refresh request is currently in flight.
    pub loading: bool,
    /// Non-empty when the last audit fetch failed.
    pub error: String,
    /// Active entity-type filter code (`""` means all entities).
    pub entity_filter: String,
    /// Current case-insensitive search substring across actor, action, entity, and diffs.
    pub search_text: String,
    pub(crate) content_anim: Animation<bool>,
}

impl Audit {
    /// Creates an empty `Audit` view state with no active filters.
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            page: 0,
            total_elements: 0,
            total_pages: 1,
            loading: false,
            error: String::new(),
            entity_filter: String::new(),
            search_text: String::new(),
            content_anim: content_anim(),
        }
    }

    /// Resets the audit view back to its initial state (used on logout).
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Stores a newly fetched server page of audit entries, clears any previous error, and ends loading.
    pub fn apply_page(&mut self, page: PageResult<AuditEntry>) {
        self.total_elements = page.total_elements;
        self.total_pages = page.total_pages.max(1);
        self.page = page.zero_based_page();
        self.items = page.content;
        self.loading = false;
        self.error.clear();
    }

    /// Records a fetch error and clears the loading indicator.
    pub fn apply_error(&mut self, error: String) {
        self.loading = false;
        self.error = error;
    }

    /// Returns `true` while the view's entrance animation is still transitioning.
    pub fn animating(&self, now: Instant) -> bool {
        self.content_anim.is_animating(now)
    }
}

/// Formats an ISO-8601 timestamp (`YYYY-MM-DDTHH:MM:SS...`) into `DD.MM.YYYY · HH:MM:SS`.
fn format_timestamp(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 19 {
        let date = &trimmed[..10];
        let time = &trimmed[11..19];
        let parts: Vec<&str> = date.split('-').collect();
        if parts.len() == 3 {
            return format!("{}.{}.{} · {}", parts[2], parts[1], parts[0], time);
        }
    }
    trimmed.to_string()
}

/// Maps an audit entity type (`PAYMENT`, `INVOICE`, `ORDER`, `USER`) to its badge accent color.
fn entity_accent(entity: &str) -> Color {
    match entity.trim().to_ascii_uppercase().as_str() {
        "PAYMENT" => rgb(0x8faf9a),
        "INVOICE" => rgb(0x7fa8d1),
        "ORDER" => rgb(0xd97757),
        "USER" => rgb(0xd9a857),
        _ => rgb(0xa5a19d),
    }
}

/// Renders an entity-type filter pill that dispatches `Message::AuditFilterChanged`.
fn filter_pill<'a>(
    value: &'a str,
    title: &'a str,
    active: bool,
    alpha: f32,
) -> Element<'a, Message> {
    button(
        text(title)
            .font(if active { FONT_SEMIBOLD } else { FONT_MEDIUM })
            .size(10.5)
            .color(faded(
                if active { rgb(0xf5f2ee) } else { rgb(0xa5a19d) },
                alpha,
            )),
    )
    .padding(Padding {
        top: 7.0,
        bottom: 7.0,
        left: 13.0,
        right: 13.0,
    })
    .on_press(Message::AuditFilterChanged(value.to_string()))
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(faded(
                if active {
                    rgba(0xd9775728)
                } else if hovered {
                    rgba(0xffffff0e)
                } else {
                    rgba(0xffffff06)
                },
                alpha,
            ))),
            border: Border {
                color: faded(
                    if active {
                        rgba(0xd9775777)
                    } else if hovered {
                        rgba(0xffffff24)
                    } else {
                        rgba(0xffffff14)
                    },
                    alpha,
                ),
                width: 1.0,
                radius: 9.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

/// Renders a single audit entry card with entity chip, localized action, actor,
/// formatted timestamp, and optional `old_value -> new_value` diff block.
fn audit_card<'a>(entry: &'a AuditEntry, alpha: f32) -> Element<'a, Message> {
    let accent = entity_accent(&entry.entity_type);
    let entity_ru = localize_audit_entity(&entry.entity_type);
    let action_ru = localize_audit_action(&entry.action);
    let ts = format_timestamp(&entry.created_at);
    let actor = if entry.actor_username.is_empty() {
        "SYSTEM".to_string()
    } else {
        format!("@{}", entry.actor_username)
    };

    let mut rows: Vec<Element<'a, Message>> = vec![
        row![
            chip(entity_ru, accent, alpha),
            text(action_ru)
                .font(FONT_SEMIBOLD)
                .size(12.0)
                .color(faded(rgb(0xf5f2ee), alpha)),
            space().width(Length::Fill),
            text(actor)
                .font(FONT_MEDIUM)
                .size(10.5)
                .color(faded(rgb(0xd97757), alpha)),
            text(ts)
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), alpha)),
        ]
        .spacing(10.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into(),
    ];

    if !entry.old_value.is_empty() || !entry.new_value.is_empty() {
        rows.push(divider(rgba(0xffffff10), alpha));
        let details = if !entry.old_value.is_empty() && !entry.new_value.is_empty() {
            format!("{}  →  {}", entry.old_value, entry.new_value)
        } else if !entry.new_value.is_empty() {
            entry.new_value.clone()
        } else {
            entry.old_value.clone()
        };
        rows.push(
            text(details)
                .font(FONT)
                .size(11.0)
                .line_height(LineHeight::Relative(1.4))
                .color(faded(rgb(0xc8c4bf), alpha))
                .into(),
        );
    }

    container(column(rows).spacing(8.0).width(Length::Fill))
        .padding(14.0)
        .width(Length::Fill)
        .style(surface_card_style(alpha))
        .into()
}

/// Renders the audit log page with entity filter pills, live search box, Excel
/// export, and a capped feed of up to 150 matching `AuditEntry` cards.
pub fn view<'a>(
    a: &'a Audit,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let page_padding = (ww * 0.035).clamp(16.0, 34.0);
    let title_size = crate::theme::page_title_size(ww);
    let body_alpha = crate::components::animation::subtab_alpha(alpha, &a.content_anim, now);

    let heading = row![
        column![
            container(crate::components::controls::page_title_with_help(
                "audit.audit_log",
                "help.page.audit",
                title_size,
                alpha,
            ))
            .width(Length::Fill)
            .height(38.0),
            container(
                label(
                    "audit.history_of_financial_transactions_edits_and_user",
                    10.0,
                    faded(rgb(0x898d91), alpha),
                )
                .font(FONT_LIGHT),
            )
            .width(Length::Fill)
            .height(22.0),
        ]
        .width(Length::Fill),
        container(action_button(
            "common.export_excel",
            ButtonKind::Default,
            36.0,
            a.loading,
            Message::ExportExcel("audit".to_string()),
            alpha,
        ))
        .width(132.0),
        container(crate::components::controls::refresh_button(
            36.0,
            a.loading,
            Message::AuditRefresh,
            alpha,
            now,
        ))
        .width(148.0),
    ]
    .spacing(12.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let pills: Vec<Element<'a, Message>> = ENTITY_FILTERS
        .iter()
        .map(|(val, title)| filter_pill(val, title, a.entity_filter == *val, alpha))
        .collect();

    let toolbar = column![
        row(pills).spacing(8.0).align_y(Vertical::Center),
        search_box(
            "audit.search_by_user_action_or_details",
            &a.search_text,
            Message::AuditSearchChanged,
            alpha,
        ),
    ]
    .spacing(10.0)
    .width(Length::Fill);

    let mut feed: Vec<Element<'a, Message>> = Vec::new();
    if !a.error.is_empty() {
        feed.push(
            container(
                text(a.error.as_str())
                    .font(FONT_MEDIUM)
                    .size(11.0)
                    .color(faded(rgb(0xe18b79), body_alpha)),
            )
            .padding(14.0)
            .width(Length::Fill)
            .style(bordered_surface_style(
                rgb(0x241c1b),
                rgb(0x654039),
                10.0,
                body_alpha,
            ))
            .into(),
        );
    } else if a.loading && a.items.is_empty() {
        feed.push(
            container(
                text("audit.loading_audit_events")
                    .font(FONT_LIGHT)
                    .size(11.5)
                    .color(faded(rgb(0x898d91), body_alpha)),
            )
            .padding(18.0)
            .width(Length::Fill)
            .style(surface_card_style(body_alpha))
            .into(),
        );
    } else if a.items.is_empty() {
        feed.push(
            container(
                text("audit.no_events_match_the_selected_filters")
                    .font(FONT_LIGHT)
                    .size(11.5)
                    .color(faded(rgb(0x898d91), body_alpha)),
            )
            .padding(18.0)
            .width(Length::Fill)
            .style(surface_card_style(body_alpha))
            .into(),
        );
    } else {
        for entry in &a.items {
            feed.push(audit_card(entry, body_alpha));
        }
        if a.total_pages > 1 {
            feed.push(divider(rgba(0xffffff16), body_alpha));
            feed.push(pagination_bar(
                a.page,
                a.total_pages,
                a.total_elements,
                AUDIT_PAGE_SIZE,
                Message::AuditPageSelected,
                body_alpha,
            ));
        }
    }

    let scroll_extra = 11.0_f32.min(page_padding);
    let scroll = page_scroll(
        Page::Audit,
        column(crate::components::animation::stagger_items(feed, 2))
            .spacing(10.0)
            .width(Length::Fill),
        4.0,
        scroll_extra,
        16.0,
        alpha,
    );

    let layout = column![
        container(
            column![
                crate::components::animation::stagger_block(heading, 0),
                crate::components::animation::stagger_block(toolbar, 1),
            ]
            .spacing(12.0)
            .width(Length::Fill),
        )
            .padding(Padding {
                top: 24.0,
                bottom: 12.0,
                left: page_padding,
                right: page_padding,
            })
            .width(Length::Fill),
        container(scroll)
            .padding(Padding {
                top: 0.0,
                bottom: 16.0,
                left: page_padding,
                right: page_padding - scroll_extra,
            })
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .width(ww)
    .height(ph);

    at(wx, wy, ww, ph, layout)
}
