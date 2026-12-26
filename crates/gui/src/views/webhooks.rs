//! API keys and outgoing webhook subscriptions view (admin-only).
//!
//! Provides two management sections backed by `Webhooks`:
//! - **API Keys** — create new `crv_*` integration keys, display any newly
//!   created or one-time `revealed_secret` banner with a Copy button, and revoke
//!   active keys.
//! - **Webhook Subscriptions** — register outgoing HTTP target URLs with
//!   comma-separated event filters (default `"LEAD_CREATED,ORDER_CREATED"`) and
//!   delete existing subscriptions.

use crate::components::animation::{content_anim, restart_content_anim};
use crate::components::controls::{
    action_button, chip, divider, help_icon, page_scroll, paged_header_layout,
    ButtonKind,
};
use crate::components::styles::{bordered_surface_style, form_input_style, surface_card_style};
use crate::i18n::text;
use crate::theme::{at, faded, label, rgb, rgba, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD};
use crate::views::shell::Page;
use crate::Message;
use corevia_core::growth::{
    ApiKeySummary, RabbitMqOverview, WebhookDeliverySummary, WebhookEventCatalog,
    WebhookSubscriptionSummary,
};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, text_input};
use iced::{Animation, Element, Length};
use std::time::Instant;

/// State container for the Webhooks & API Keys administration page.
pub struct Webhooks {
    pub api_keys: Vec<ApiKeySummary>,
    pub subscriptions: Vec<WebhookSubscriptionSummary>,
    pub deliveries: Vec<WebhookDeliverySummary>,
    pub deliveries_page: usize,
    pub deliveries_total_elements: usize,
    pub deliveries_total_pages: usize,
    pub rabbitmq: Option<RabbitMqOverview>,
    pub event_catalog: Option<WebhookEventCatalog>,
    pub loading: bool,
    pub busy: bool,
    pub new_key_name: String,
    pub revealed_secret: Option<String>,
    pub new_sub_name: String,
    pub new_sub_url: String,
    pub new_sub_events: String,
    content_anim: Animation<bool>,
}

impl Webhooks {
    /// Creates an empty `Webhooks` state with default event filter `"crm.#"`.
    pub fn new() -> Self {
        Self {
            api_keys: Vec::new(),
            subscriptions: Vec::new(),
            deliveries: Vec::new(),
            deliveries_page: 0,
            deliveries_total_elements: 0,
            deliveries_total_pages: 1,
            rabbitmq: None,
            event_catalog: None,
            loading: false,
            busy: false,
            new_key_name: String::new(),
            revealed_secret: None,
            new_sub_name: String::new(),
            new_sub_url: String::new(),
            new_sub_events: "crm.#".to_string(),
            content_anim: content_anim(),
        }
    }

    /// Resets all API keys, webhook subscriptions, inputs, and secrets to defaults.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Restarts the page content fade-in animation over 260 ms.
    pub fn restart_anim(&mut self, now: Instant) {
        restart_content_anim(&mut self.content_anim, 260, now);
    }

    /// Returns `true` while the page content fade-in animation is running.
    pub fn is_animating(&self, now: Instant) -> bool {
        self.content_anim.is_animating(now)
    }
}

/// Renders the Webhooks & API Keys workspace page, including any one-time
/// revealed secret banner, API key management card, and webhook subscriptions card.
pub fn view<'a>(
    w: &'a Webhooks,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let pad = (ww * 0.035).clamp(16.0, 34.0);
    let title_size = crate::theme::page_title_size(ww);
    let body_alpha = alpha * w.content_anim.interpolate(0.0, 1.0, now);

    let header = row![
        column![
            container(crate::components::controls::page_title_with_help(
                "webhooks.title",
                "help.page.webhooks",
                title_size,
                alpha,
            ))
            .width(Length::Fill)
            .height(38.0),
            container(label("webhooks.subtitle", 10.0, faded(rgb(0x898d91), alpha)).font(FONT_LIGHT))
                .width(Length::Fill)
                .height(22.0),
        ]
        .width(Length::Fill),
        container(crate::components::controls::refresh_button(
            36.0,
            w.loading,
            Message::WebhooksRefresh,
            alpha,
            now,
        ))
        .width(148.0),
    ]
    .spacing(10.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let mut sections: Vec<Element<'a, Message>> = Vec::new();
    let section_card = |items: Vec<Element<'a, Message>>| -> Element<'a, Message> {
        container(column(items).spacing(10.0).width(Length::Fill))
            .padding(18.0)
            .width(Length::Fill)
            .style(surface_card_style(body_alpha))
            .into()
    };

    if let Some(secret) = &w.revealed_secret {
        sections.push(
            container(
                row![
                    column![
                        text("webhooks.copy_once")
                            .font(FONT_SEMIBOLD)
                            .size(10.5)
                            .color(faded(rgb(0xd97757), body_alpha)),
                        text(secret)
                            .font(FONT_BOLD)
                            .size(12.0)
                            .color(faded(rgb(0xf0ece8), body_alpha)),
                    ]
                    .spacing(3.0)
                    .width(Length::Fill),
                    container(action_button(
                        "chats.copy",
                        ButtonKind::Primary,
                        32.0,
                        false,
                        Message::WebhookCopySecret(secret.clone()),
                        body_alpha,
                    ))
                    .width(100.0),
                ]
                .spacing(10.0)
                .align_y(Vertical::Center),
            )
            .padding(14.0)
            .width(Length::Fill)
            .style(bordered_surface_style(rgb(0x30231f), rgb(0xd97757), 12.0, body_alpha))
            .into(),
        );
    }

    // ── Section 1: API Keys ──
    let mut key_items: Vec<Element<'a, Message>> = vec![
        row![
            text("webhooks.api_keys")
                .font(FONT_BOLD)
                .size(14.0)
                .color(faded(rgb(0xf0ece8), body_alpha)),
            help_icon("help.card.api_keys", body_alpha),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center)
        .into(),
        text("webhooks.endpoint_hint")
            .font(FONT_LIGHT)
            .size(10.0)
            .color(faded(rgb(0x898d91), body_alpha))
            .into(),
        row![
            text_input(crate::i18n::t("webhooks.key_name"), &w.new_key_name)
                .font(FONT)
                .size(11.5)
                .padding(10.0)
                .on_input(Message::WebhookKeyNameChanged)
                .style(form_input_style(body_alpha))
                .width(Length::Fill),
            container(action_button(
                "webhooks.create_key",
                ButtonKind::Primary,
                38.0,
                w.busy || w.new_key_name.trim().is_empty(),
                Message::WebhookCreateKey,
                body_alpha,
            ))
            .width(140.0),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center)
        .into(),
        divider(rgba(0xffffff12), body_alpha),
    ];

    if w.api_keys.is_empty() {
        key_items.push(
            text("webhooks.no_keys")
                .font(FONT_LIGHT)
                .size(10.5)
                .color(faded(rgb(0x898d91), body_alpha))
                .into(),
        );
    } else {
        for k in &w.api_keys {
            let status_chip = if k.active {
                chip("orders.active", rgb(0x8faf9a), body_alpha)
            } else {
                chip("webhooks.revoked", rgb(0xe18b79), body_alpha)
            };
            let mut r = row![
                column![
                    row![
                        text(&k.name)
                            .font(FONT_SEMIBOLD)
                            .size(12.0)
                            .color(faded(rgb(0xf0ece8), body_alpha)),
                        status_chip,
                    ]
                    .spacing(8.0)
                    .align_y(Vertical::Center),
                    text(format!("{}...", k.key_prefix))
                        .font(FONT_LIGHT)
                        .size(10.0)
                        .color(faded(rgb(0x898d91), body_alpha)),
                ]
                .spacing(2.0)
                .width(Length::Fill),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center);
            if k.active {
                r = r.push(
                    container(action_button(
                        "webhooks.revoke",
                        ButtonKind::Danger,
                        30.0,
                        w.busy,
                        Message::WebhookRevokeKey(k.id),
                        body_alpha,
                    ))
                    .width(96.0),
                );
            }
            key_items.push(
                container(r)
                    .padding(10.0)
                    .width(Length::Fill)
                    .style(bordered_surface_style(rgb(0x212428), rgba(0xffffff12), 10.0, body_alpha))
                    .into(),
            );
        }
    }

    sections.push(section_card(key_items));

    // ── Section 2: Outgoing Webhooks ──
    let mut sub_items: Vec<Element<'a, Message>> = vec![
        row![
            text("webhooks.subscriptions")
                .font(FONT_BOLD)
                .size(14.0)
                .color(faded(rgb(0xf0ece8), body_alpha)),
            help_icon("help.card.webhooks", body_alpha),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center)
        .into(),
        row![
            text_input(crate::i18n::t("webhooks.sub_name"), &w.new_sub_name)
                .font(FONT)
                .size(11.5)
                .padding(10.0)
                .on_input(Message::WebhookSubNameChanged)
                .style(form_input_style(body_alpha)),
            text_input(crate::i18n::t("webhooks.target_url"), &w.new_sub_url)
                .font(FONT)
                .size(11.5)
                .padding(10.0)
                .on_input(Message::WebhookSubUrlChanged)
                .style(form_input_style(body_alpha)),
        ]
        .spacing(8.0)
        .into(),
        row![
            text_input(crate::i18n::t("webhooks.events"), &w.new_sub_events)
                .font(FONT)
                .size(11.5)
                .padding(10.0)
                .on_input(Message::WebhookSubEventsChanged)
                .style(form_input_style(body_alpha))
                .width(Length::Fill),
            container(action_button(
                "webhooks.create_sub",
                ButtonKind::Primary,
                38.0,
                w.busy || w.new_sub_name.trim().is_empty() || w.new_sub_url.trim().is_empty(),
                Message::WebhookCreateSub,
                body_alpha,
            ))
            .width(150.0),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center)
        .into(),
        divider(rgba(0xffffff12), body_alpha),
    ];

    if w.subscriptions.is_empty() {
        sub_items.push(
            text("webhooks.no_subs")
                .font(FONT_LIGHT)
                .size(10.5)
                .color(faded(rgb(0x898d91), body_alpha))
                .into(),
        );
    } else {
        for sub in &w.subscriptions {
            let status_chip = if sub.active {
                chip("orders.active", rgb(0x8faf9a), body_alpha)
            } else {
                chip("webhooks.disabled", rgb(0xe18b79), body_alpha)
            };
            sub_items.push(
                container(
                    row![
                        column![
                            row![
                                text(&sub.name)
                                    .font(FONT_SEMIBOLD)
                                    .size(12.0)
                                    .color(faded(rgb(0xf0ece8), body_alpha)),
                                status_chip,
                            ]
                            .spacing(8.0)
                            .align_y(Vertical::Center),
                            text(format!("{}  ·  {}", sub.target_url, sub.events))
                                .font(FONT_LIGHT)
                                .size(10.0)
                                .color(faded(rgb(0x898d91), body_alpha)),
                        ]
                        .spacing(2.0)
                        .width(Length::Fill),
                        container(action_button(
                            "webhooks.test",
                            ButtonKind::Default,
                            30.0,
                            w.busy,
                            Message::WebhookTestSub(sub.id),
                            body_alpha,
                        ))
                        .width(80.0),
                        container(action_button(
                            "common.delete",
                            ButtonKind::Danger,
                            30.0,
                            w.busy,
                            Message::WebhookDeleteSub(sub.id),
                            body_alpha,
                        ))
                        .width(90.0),
                    ]
                    .spacing(10.0)
                    .align_y(Vertical::Center),
                )
                .padding(10.0)
                .width(Length::Fill)
                .style(bordered_surface_style(rgb(0x212428), rgba(0xffffff12), 10.0, body_alpha))
                .into(),
            );
        }
    }

    sections.push(section_card(sub_items));

    // ── Section 2.5: Webhook Event Catalog & OpenAPI ──
    if let Some(catalog) = &w.event_catalog {
        let mut catalog_items: Vec<Element<'a, Message>> = vec![
            row![
                text("webhooks.event_catalog")
                    .font(FONT_BOLD)
                    .size(14.0)
                    .color(faded(rgb(0xf0ece8), body_alpha)),
                help_icon("help.card.event_catalog", body_alpha),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center)
            .into(),
            text("webhooks.event_catalog_hint")
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), body_alpha))
                .into(),
            text(format!(
                "{}: {} ({})",
                crate::i18n::t("webhooks.signature_label"),
                catalog.signature_header,
                catalog.signature_algorithm
            ))
            .font(FONT_LIGHT)
            .size(10.0)
            .color(faded(rgb(0x898d91), body_alpha))
            .into(),
            text(format!(
                "{}: {}",
                crate::i18n::t("webhooks.retry_label"),
                catalog.retry_schedule
            ))
            .font(FONT_LIGHT)
            .size(10.0)
            .color(faded(rgb(0x898d91), body_alpha))
            .into(),
            divider(rgba(0xffffff12), body_alpha),
        ];

        for ev in &catalog.events {
            let cat_label = match ev.category.as_str() {
                "payment" => crate::i18n::t("webhooks.cat.payment"),
                "invoice" => crate::i18n::t("webhooks.cat.invoice"),
                "security" => crate::i18n::t("webhooks.cat.security"),
                "system" => crate::i18n::t("webhooks.cat.system"),
                other => other,
            };
            let desc_label = match ev.event_type.as_str() {
                "crm.payment.payment_registered" => crate::i18n::t("webhooks.ev.payment_registered"),
                "crm.payment.advance_redeemed" => crate::i18n::t("webhooks.ev.advance_redeemed"),
                "crm.payment.payment_voided" => crate::i18n::t("webhooks.ev.payment_voided"),
                "crm.invoice.due_date_updated" => crate::i18n::t("webhooks.ev.due_date_updated"),
                "crm.ai_security.prompt_injection" => crate::i18n::t("webhooks.ev.prompt_injection"),
                "crm.webhook.test" => crate::i18n::t("webhooks.ev.webhook_test"),
                _ => ev.description.as_str(),
            };
            catalog_items.push(
                container(
                    row![
                        column![
                            row![
                                text(&ev.event_type)
                                    .font(FONT_SEMIBOLD)
                                    .size(11.5)
                                    .color(faded(rgb(0xf0ece8), body_alpha)),
                                chip(cat_label, rgb(0xd97757), body_alpha),
                            ]
                            .spacing(8.0)
                            .align_y(Vertical::Center),
                            text(desc_label)
                                .font(FONT_LIGHT)
                                .size(10.0)
                                .color(faded(rgb(0x898d91), body_alpha)),
                        ]
                        .spacing(2.0)
                        .width(Length::Fill),
                        container(action_button(
                            "webhooks.add_event",
                            ButtonKind::Default,
                            28.0,
                            w.busy,
                            Message::WebhookAppendEvent(ev.event_type.clone()),
                            body_alpha,
                        ))
                        .width(88.0),
                    ]
                    .spacing(10.0)
                    .align_y(Vertical::Center),
                )
                .padding(10.0)
                .width(Length::Fill)
                .style(bordered_surface_style(rgb(0x212428), rgba(0xffffff12), 10.0, body_alpha))
                .into(),
            );
        }

        sections.push(section_card(catalog_items));
    }

    // ── Section 3: Recent Webhook Deliveries ──
    let mut delivery_items: Vec<Element<'a, Message>> = vec![
        row![
            text("webhooks.deliveries")
                .font(FONT_BOLD)
                .size(14.0)
                .color(faded(rgb(0xf0ece8), body_alpha)),
            help_icon("help.card.deliveries", body_alpha),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center)
        .into(),
        divider(rgba(0xffffff12), body_alpha),
    ];

    if w.deliveries.is_empty() {
        delivery_items.push(
            text("webhooks.no_deliveries")
                .font(FONT_LIGHT)
                .size(10.5)
                .color(faded(rgb(0x898d91), body_alpha))
                .into(),
        );
    } else {
        for d in w.deliveries.iter().take(15) {
            let (status_key, status_color) = match d.status.as_str() {
                "DELIVERED" => ("webhooks.status.delivered", rgb(0x8faf9a)),
                "RETRYING" => ("webhooks.status.retrying", rgb(0xd97757)),
                "PENDING" => ("webhooks.status.pending", rgb(0xd97757)),
                _ => ("webhooks.status.failed", rgb(0xe18b79)),
            };
            let http_label = d
                .http_status
                .map(|s| format!("HTTP {s}"))
                .unwrap_or_else(|| crate::i18n::t(status_key).to_string());
            let mut detail_line = format!("{}  ·  #{}  ·  {}", d.target_url, d.attempt, http_label);
            if let Some(err) = &d.last_error
                && !err.is_empty()
            {
                detail_line.push_str("  ·  ");
                detail_line.push_str(err);
            }
            let mut r = row![
                column![
                    row![
                        text(format!("{} · {}", d.subscription_name, d.event_type))
                            .font(FONT_SEMIBOLD)
                            .size(11.5)
                            .color(faded(rgb(0xf0ece8), body_alpha)),
                        chip(status_key, status_color, body_alpha),
                    ]
                    .spacing(8.0)
                    .align_y(Vertical::Center),
                    text(detail_line)
                        .font(FONT_LIGHT)
                        .size(9.5)
                        .color(faded(rgb(0x898d91), body_alpha)),
                ]
                .spacing(2.0)
                .width(Length::Fill),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center);

            if d.status != "DELIVERED" {
                r = r.push(
                    container(action_button(
                        "webhooks.retry",
                        ButtonKind::Default,
                        28.0,
                        w.busy,
                        Message::WebhookRetryDelivery(d.id),
                        body_alpha,
                    ))
                    .width(96.0),
                );
            }

            delivery_items.push(
                container(r)
                    .padding(10.0)
                    .width(Length::Fill)
                    .style(bordered_surface_style(rgb(0x212428), rgba(0xffffff12), 10.0, body_alpha))
                    .into(),
            );
        }
        if w.deliveries_total_pages > 1 {
            delivery_items.push(divider(rgba(0xffffff16), body_alpha));
            delivery_items.push(crate::components::list_view::pagination_bar(
                w.deliveries_page,
                w.deliveries_total_pages,
                w.deliveries_total_elements,
                15,
                Message::WebhookDeliveriesPageSelected,
                body_alpha,
            ));
        }
    }

    sections.push(section_card(delivery_items));

    // ── Section 4: RabbitMQ Queues, Outbox & DLQ Monitor ──
    if let Some(rmq) = &w.rabbitmq {
        let total_dlq: i64 = rmq
            .queues
            .iter()
            .filter(|q| q.dlq || q.name.ends_with(".dlq"))
            .map(|q| q.message_count.max(0))
            .sum();

        let mut status_badges = row![
            chip(
                if rmq.broker_available {
                    "rabbitmq.broker_online"
                } else {
                    "rabbitmq.broker_offline"
                },
                if rmq.broker_available {
                    rgb(0x8faf9a)
                } else {
                    rgb(0xe18b79)
                },
                body_alpha,
            ),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center);

        if total_dlq > 0 {
            status_badges = status_badges.push(chip(
                format!("DLQ: {total_dlq}"),
                rgb(0xe18b79),
                body_alpha,
            ));
        }
        if rmq.quorum_queues_enabled {
            status_badges = status_badges.push(chip("rabbitmq.quorum_on", rgb(0x8faf9a), body_alpha));
        }
        if rmq.stomp_relay_enabled {
            status_badges = status_badges.push(chip("rabbitmq.stomp_relay_on", rgb(0x8faf9a), body_alpha));
        }

        let mut rmq_items: Vec<Element<'a, Message>> = vec![
            row![
                column![
                    text("rabbitmq.title")
                        .font(FONT_BOLD)
                        .size(14.0)
                        .color(faded(rgb(0xf0ece8), body_alpha)),
                    text("rabbitmq.subtitle")
                        .font(FONT_LIGHT)
                        .size(10.0)
                        .color(faded(rgb(0x898d91), body_alpha)),
                ]
                .spacing(2.0)
                .width(Length::Fill),
                status_badges,
            ]
            .spacing(10.0)
            .align_y(Vertical::Center)
            .into(),
            row![
                text(format!(
                    "{}: {}   ·   {}: {}   ·   {}: {}",
                    crate::i18n::t("rabbitmq.outbox_pending"),
                    rmq.outbox.new_count,
                    crate::i18n::t("rabbitmq.outbox_published"),
                    rmq.outbox.published_count,
                    crate::i18n::t("rabbitmq.outbox_failed"),
                    rmq.outbox.failed_count,
                ))
                .font(FONT_MEDIUM)
                .size(11.0)
                .color(faded(rgb(0xf0ece8), body_alpha))
                .width(Length::Fill),
                crate::components::controls::hover_hint(
                    container(action_button(
                        "rabbitmq.retry_outbox",
                        ButtonKind::Default,
                        30.0,
                        w.busy || rmq.outbox.failed_count == 0,
                        Message::RabbitMqRetryOutbox,
                        body_alpha,
                    ))
                    .width(156.0),
                    "tip.rmq_retry_outbox",
                    body_alpha,
                ),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center)
            .into(),
            divider(rgba(0xffffff12), body_alpha),
        ];

        // Sort queues so DLQ queues with pending messages appear first.
        let mut sorted_queues: Vec<&corevia_core::growth::RabbitMqQueueStats> =
            rmq.queues.iter().collect();
        sorted_queues.sort_by_key(|q| {
            let is_dlq = q.dlq || q.name.ends_with(".dlq");
            (if is_dlq && q.message_count > 0 { 0 } else if is_dlq { 1 } else { 2 }, &q.name)
        });

        for q in sorted_queues {
            let is_dlq = q.dlq || q.name.ends_with(".dlq");
            let count_color = if is_dlq && q.message_count > 0 {
                rgb(0xe18b79)
            } else if q.retry_queue && q.message_count > 0 {
                rgb(0xd97757)
            } else {
                rgb(0x8faf9a)
            };

            let queue_title = queue_display_name(&q.name);
            let msg_str = q.message_count.to_string();
            let cons_str = q.consumer_count.to_string();
            let stats_line = format!(
                "{}  ·  {}",
                q.name,
                crate::i18n::tf("rabbitmq.queue_stats", &[&msg_str, &cons_str]),
            );

            let mut r = row![
                column![
                    text(queue_title)
                        .font(FONT_SEMIBOLD)
                        .size(11.5)
                        .color(faded(rgb(0xf0ece8), body_alpha)),
                    text(stats_line)
                        .font(FONT_LIGHT)
                        .size(9.5)
                        .color(faded(count_color, body_alpha)),
                ]
                .spacing(2.0)
                .width(Length::Fill),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center);

            if is_dlq {
                r = r
                    .push(crate::components::controls::hover_hint(
                        container(action_button(
                            "rabbitmq.replay",
                            ButtonKind::Primary,
                            30.0,
                            w.busy || q.message_count <= 0,
                            Message::RabbitMqReplayDlq(q.name.clone()),
                            body_alpha,
                        ))
                        .width(118.0),
                        "tip.rmq_replay_dlq",
                        body_alpha,
                    ))
                    .push(crate::components::controls::hover_hint(
                        container(action_button(
                            "rabbitmq.purge",
                            ButtonKind::Danger,
                            30.0,
                            w.busy || q.message_count <= 0,
                            Message::RabbitMqPurgeDlq(q.name.clone()),
                            body_alpha,
                        ))
                        .width(106.0),
                        "tip.rmq_purge_dlq",
                        body_alpha,
                    ));
            }

            rmq_items.push(
                container(r)
                    .padding(10.0)
                    .width(Length::Fill)
                    .style(bordered_surface_style(rgb(0x212428), rgba(0xffffff12), 10.0, body_alpha))
                    .into(),
            );
        }

        let rmq_card = section_card(rmq_items);
        if total_dlq > 0 {
            sections.insert(0, rmq_card);
        } else {
            sections.push(rmq_card);
        }
    } else {
        sections.push(section_card(vec![
            row![
                column![
                    text("rabbitmq.title")
                        .font(FONT_BOLD)
                        .size(14.0)
                        .color(faded(rgb(0xf0ece8), body_alpha)),
                    text("rabbitmq.subtitle")
                        .font(FONT_LIGHT)
                        .size(10.0)
                        .color(faded(rgb(0x898d91), body_alpha)),
                ]
                .spacing(2.0)
                .width(Length::Fill),
                chip("rabbitmq.broker_offline", rgb(0xe18b79), body_alpha),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center)
            .into(),
        ]));
    }

    let scroll = page_scroll(
        Page::Webhooks,
        column(crate::components::animation::stagger_items(sections, 2))
            .spacing(14.0)
            .width(Length::Fill),
        4.0,
        11.0_f32.min(pad),
        8.0,
        alpha,
    );

    at(wx, wy, ww, ph, paged_header_layout(header, scroll, pad, ww, ph))
}

/// Resolves a localized human-readable display name for a known Corevia RabbitMQ queue.
fn queue_display_name(queue_name: &str) -> &str {
    match queue_name {
        "corevia.notification.dispatch" => crate::i18n::t("rabbitmq.queue.notification_dispatch"),
        "corevia.notification.dispatch.dlq" => crate::i18n::t("rabbitmq.queue.notification_dispatch_dlq"),
        "corevia.audit.record" => crate::i18n::t("rabbitmq.queue.audit_record"),
        "corevia.audit.record.dlq" => crate::i18n::t("rabbitmq.queue.audit_record_dlq"),
        "corevia.webhook.deliver" => crate::i18n::t("rabbitmq.queue.webhook_deliver"),
        "corevia.webhook.retry.10s" => crate::i18n::t("rabbitmq.queue.webhook_retry_10s"),
        "corevia.webhook.retry.60s" => crate::i18n::t("rabbitmq.queue.webhook_retry_60s"),
        "corevia.webhook.retry.600s" => crate::i18n::t("rabbitmq.queue.webhook_retry_600s"),
        "corevia.webhook.deliver.dlq" => crate::i18n::t("rabbitmq.queue.webhook_deliver_dlq"),
        "corevia.events.webhook.fanout" => crate::i18n::t("rabbitmq.queue.events_webhook_fanout"),
        "corevia.events.webhook.fanout.dlq" => crate::i18n::t("rabbitmq.queue.events_webhook_fanout_dlq"),
        "corevia.events.report.rebuild" => crate::i18n::t("rabbitmq.queue.events_report_rebuild"),
        "corevia.events.report.rebuild.dlq" => crate::i18n::t("rabbitmq.queue.events_report_rebuild_dlq"),
        "corevia.jobs.background" => crate::i18n::t("rabbitmq.queue.jobs_background"),
        "corevia.jobs.background.dlq" => crate::i18n::t("rabbitmq.queue.jobs_background_dlq"),
        other => other,
    }
}
