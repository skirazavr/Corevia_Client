//! Customization & Recycle Bin administration view (admin-only).
//!
//! Provides three tabbed management sections backed by `Customization`:
//! - **Colored Tags** — create reusable hex-colored tags (`#22b8a6`, `#38bdf8`, `#fbbf24`,
//!   `#fb7185`, `#34d399`, `#a78bfa`) and delete unused tags.
//! - **Custom Fields** — define dynamic custom fields (`TEXT`, `NUMBER`, `DATE`, `BOOLEAN`,
//!   `SELECT`) for `CLIENT`, `LEAD`, `ORDER`, `PRODUCT`, `COMPANY`, or `QUOTE` entities.
//! - **Recycle Bin (30d)** — inspect soft-deleted Clients, Leads, and Products, restore them
//!   in one click, delete individual snapshots permanently, or purge the entire bin.

use crate::components::animation::{
    content_anim, restart_content_anim, subtab_alpha, subtab_anim, trigger_subtab_anim,
};
use crate::components::controls::{
    action_button, chip, divider, help_icon, page_scroll, ButtonKind,
};
use crate::components::styles::{bordered_surface_style, form_input_style, surface_card_style};
use crate::i18n::text;
use crate::theme::{
    at, faded, raw_rgb, rgb, rgba, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD,
};
use crate::views::shell::Page;
use crate::Message;
use corevia_core::flexibility::{
    parse_hex_color, AdminOidcProviderEntry, AutomationRuleEntry, CustomFieldDefinitionEntry,
    CustomRoleEntry, DocumentTemplateEntry, ModuleFlagEntry, PermissionDescriptor, RagStatus,
    TagEntry, TrashItemEntry,
};
use iced::alignment::Vertical;
use iced::widget::{button, column, container, row, text_input};
use iced::{Animation, Background, Border, Color, Element, Length};
use std::time::Instant;

/// Active tab inside the `Customization` administration page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomizationTab {
    /// Universal colored tags management.
    Tags,
    /// Dynamic custom field schema definitions.
    Fields,
    /// 30-day soft-delete recycle bin.
    Trash,
    /// Runtime optional platform module toggles.
    Modules,
    /// Flexible RBAC custom roles and permission matrix.
    Roles,
    /// Document (DOCX/XLSX) and email template manager.
    Templates,
    /// Event-condition-action automation rules.
    Automation,
    /// OIDC/SSO identity providers and Spring platform capabilities (MCP, RAG, Passkeys).
    Security,
    /// Product warehouse stock tracking, reservations, and low-stock monitoring.
    Inventory,
    /// Multi-currency settings, selectable exchange rate provider (NBRB/CBR/ECB/MANUAL), and rates.
    Currency,
    /// Unified deadlines calendar across tasks, unpaid invoices, and active quotes.
    Deadlines,
}

/// Curated preset colors offered when creating a new tag.
const TAG_COLOR_PRESETS: &[&str] = &[
    "#22b8a6", "#38bdf8", "#34d399", "#fbbf24", "#fb7185", "#a78bfa",
];

/// Supported CRM entity types for custom field definitions.
const ENTITY_TYPE_PRESETS: &[&str] = &["CLIENT", "LEAD", "ORDER", "PRODUCT", "COMPANY", "QUOTE"];

/// Supported custom field data types.
const FIELD_TYPE_PRESETS: &[&str] = &["TEXT", "NUMBER", "DATE", "BOOLEAN", "SELECT"];

/// Maps a canonical entity type code to its localized display label.
fn entity_type_label(code: &str) -> &'static str {
    match code {
        "CLIENT" => crate::i18n::t("custom.entity.client"),
        "LEAD" => crate::i18n::t("custom.entity.lead"),
        "ORDER" => crate::i18n::t("custom.entity.order"),
        "PRODUCT" => crate::i18n::t("custom.entity.product"),
        "COMPANY" => crate::i18n::t("custom.entity.company"),
        "QUOTE" => crate::i18n::t("custom.entity.quote"),
        _ => crate::i18n::t("custom.entity.client"),
    }
}

/// Maps a canonical custom field type code to its localized display label.
fn field_type_label(code: &str) -> &'static str {
    match code {
        "TEXT" => crate::i18n::t("custom.type.text"),
        "NUMBER" => crate::i18n::t("custom.type.number"),
        "DATE" => crate::i18n::t("custom.type.date"),
        "BOOLEAN" => crate::i18n::t("custom.type.boolean"),
        "SELECT" => crate::i18n::t("custom.type.select"),
        _ => crate::i18n::t("custom.type.text"),
    }
}

/// State container for the Customization & Recycle Bin administration page.
pub struct Customization {
    /// Currently selected sub-tab (`Tags`, `Fields`, or `Trash`).
    pub tab: CustomizationTab,
    /// All tags loaded from `GET /api/tags`.
    pub tags: Vec<TagEntry>,
    /// All custom field definitions loaded from `GET /api/custom-fields/definitions`.
    pub definitions: Vec<CustomFieldDefinitionEntry>,
    /// All recycle bin items loaded from `GET /api/trash`.
    pub trash: Vec<TrashItemEntry>,
    /// All configurable module flags loaded from `GET /api/admin/features`.
    pub modules: Vec<ModuleFlagEntry>,
    /// All system and custom RBAC roles loaded from `GET /api/admin/rbac/roles`.
    pub roles: Vec<CustomRoleEntry>,
    /// Catalog of available granular permissions.
    pub available_permissions: Vec<PermissionDescriptor>,
    /// All customizable document & email templates.
    pub templates: Vec<DocumentTemplateEntry>,
    /// Last rendered template preview, if requested.
    pub template_preview: Option<corevia_core::flexibility::RenderedTemplatePreview>,
    /// Code of the email/text template currently open in the inline editor.
    pub editing_template_code: Option<String>,
    /// Draft email subject being edited.
    pub tpl_subject_draft: String,
    /// Draft HTML/text template body being edited.
    pub tpl_body_draft: iced::widget::text_editor::Content,
    /// Monotonic sequence counter for debounced live template previews.
    pub tpl_preview_seq: u64,
    /// When `true`, renders HTML email previews at a 380 px mobile viewport width.
    pub tpl_preview_mobile: bool,
    /// Live server diagnostics snapshot (`GET /api/admin/diagnostics`).
    pub diagnostics: Option<corevia_core::flexibility::SystemDiagnostics>,
    /// Semantic RAG search query & results.
    pub rag_query: String,
    pub rag_hits: Vec<corevia_core::flexibility::RagSearchHit>,
    pub rag_busy: bool,
    /// Warehouse inventory items and stock adjustment draft.
    pub inventory: Vec<corevia_core::flexibility::InventoryItemEntry>,
    pub inventory_delta: String,
    pub inventory_reason: String,
    /// Multi-currency settings, selectable rate source, and stored rates.
    pub currency_settings: corevia_core::flexibility::CurrencySettingsEntry,
    pub exchange_rates: Vec<corevia_core::flexibility::ExchangeRateEntry>,
    pub manual_rate_base: String,
    pub manual_rate_target: String,
    pub manual_rate_value: String,
    /// All event-driven automation rules.
    pub automation_rules: Vec<AutomationRuleEntry>,
    /// Recent automation rule execution logs.
    pub automation_executions: Vec<corevia_core::flexibility::AutomationExecutionEntry>,
    /// Unified deadlines calendar events (tasks, invoices, quotes).
    pub deadlines: Vec<corevia_core::flexibility::DeadlineEventEntry>,
    pub new_auto_name: String,
    pub new_auto_trigger: String,
    pub new_auto_condition: String,
    pub new_auto_action: String,
    /// Configured OIDC/SSO providers and PGVector RAG status.
    pub oidc_providers: Vec<AdminOidcProviderEntry>,
    pub rag_status: Option<RagStatus>,
    pub new_oidc_code: String,
    pub new_oidc_name: String,
    pub new_oidc_issuer: String,
    pub new_oidc_client_id: String,
    /// Draft custom role inputs.
    pub new_role_code: String,
    pub new_role_name: String,
    pub new_role_desc: String,
    pub new_role_perms: Vec<String>,
    /// `true` while an initial or manual refresh request is in flight.
    pub loading: bool,
    /// `true` while a create/delete/restore mutation is in flight.
    pub busy: bool,
    /// Draft tag name input.
    pub new_tag_name: String,
    /// Selected tag hex color preset.
    pub new_tag_color: String,
    /// Target entity type for a new custom field definition.
    pub new_field_entity: String,
    /// Draft machine key for a new custom field definition.
    pub new_field_key: String,
    /// Draft display label for a new custom field definition.
    pub new_field_label: String,
    /// Selected value type for a new custom field definition.
    pub new_field_type: String,
    /// Optional comma-separated options for `SELECT` fields.
    pub new_field_options: String,
    content_anim: Animation<bool>,
    subtab_anim: Animation<bool>,
    pub tab_opened_at: Instant,
    pub manual_currency_anim: Animation<bool>,
}

impl Customization {
    /// Creates an empty `Customization` state defaulting to the `Tags` tab.
    pub fn new() -> Self {
        Self {
            tab: CustomizationTab::Tags,
            tags: Vec::new(),
            definitions: Vec::new(),
            trash: Vec::new(),
            modules: Vec::new(),
            roles: Vec::new(),
            available_permissions: Vec::new(),
            templates: Vec::new(),
            template_preview: None,
            editing_template_code: None,
            tpl_subject_draft: String::new(),
            tpl_body_draft: iced::widget::text_editor::Content::new(),
            tpl_preview_seq: 0,
            tpl_preview_mobile: false,
            diagnostics: None,
            rag_query: String::new(),
            rag_hits: Vec::new(),
            rag_busy: false,
            inventory: Vec::new(),
            inventory_delta: "10".to_string(),
            inventory_reason: String::new(),
            currency_settings: corevia_core::flexibility::CurrencySettingsEntry {
                base_currency: "EUR".to_string(),
                rate_source: "ECB".to_string(),
                auto_sync_enabled: false,
                last_synced_at: None,
                last_sync_error: None,
            },
            exchange_rates: Vec::new(),
            manual_rate_base: "EUR".to_string(),
            manual_rate_target: "USD".to_string(),
            manual_rate_value: "1.08".to_string(),
            automation_rules: Vec::new(),
            automation_executions: Vec::new(),
            deadlines: Vec::new(),
            new_auto_name: String::new(),
            new_auto_trigger: "crm.payment.*".to_string(),
            new_auto_condition: String::new(),
            new_auto_action: "NOTIFY_ADMINS".to_string(),
            oidc_providers: Vec::new(),
            rag_status: None,
            new_oidc_code: String::new(),
            new_oidc_name: String::new(),
            new_oidc_issuer: String::new(),
            new_oidc_client_id: String::new(),
            new_role_code: String::new(),
            new_role_name: String::new(),
            new_role_desc: String::new(),
            new_role_perms: Vec::new(),
            loading: false,
            busy: false,
            new_tag_name: String::new(),
            new_tag_color: "#22b8a6".to_string(),
            new_field_entity: "CLIENT".to_string(),
            new_field_key: String::new(),
            new_field_label: String::new(),
            new_field_type: "TEXT".to_string(),
            new_field_options: String::new(),
            content_anim: content_anim(),
            subtab_anim: subtab_anim(),
            tab_opened_at: Instant::now(),
            manual_currency_anim: Animation::new(false)
                .easing(iced::animation::Easing::EaseOutQuart)
                .duration(std::time::Duration::from_millis(260)),
        }
    }

    /// Resets all loaded customization data and form inputs.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Restarts the page content fade-in animation over 260 ms.
    pub fn restart_anim(&mut self, now: Instant) {
        restart_content_anim(&mut self.content_anim, 260, now);
        self.tab_opened_at = now;
    }

    /// Switches the active customization tab and triggers the staggered section entrance animation.
    pub fn select_tab(&mut self, tab: CustomizationTab, now: Instant) {
        if self.tab != tab {
            self.tab = tab;
            self.tab_opened_at = now;
            trigger_subtab_anim(&mut self.subtab_anim, now);
        }
    }

    /// Returns `true` while the page content fade-in or tab entrance animation is running.
    pub fn is_animating(&self, now: Instant) -> bool {
        self.content_anim.is_animating(now)
            || self.subtab_anim.is_animating(now)
            || self.manual_currency_anim.is_animating(now)
            || now.saturating_duration_since(self.tab_opened_at)
                < std::time::Duration::from_millis(620)
    }
}

/// Renders the Customization & Recycle Bin workspace page in the same full-height
/// split-sidebar layout as application Settings.
pub fn view(
    c: &Customization,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'_, Message> {
    let sub_w = crate::views::settings::settings_sidebar_width(ww);
    let split_layout = sub_w > 0.0;
    let right_w = (ww - sub_w).max(260.0);
    let page_padding = (right_w * 0.042).clamp(18.0, 36.0);
    let title_size = crate::theme::page_title_size(right_w);
    let tb = crate::components::title_bar::HEIGHT;
    let body_alpha =
        subtab_alpha(alpha * c.content_anim.interpolate(0.0, 1.0, now), &c.subtab_anim, now);

    let nav_groups: &[(&str, &[(&str, CustomizationTab)])] = &[
        (
            "custom.group_data",
            &[
                ("custom.tab_tags", CustomizationTab::Tags),
                ("custom.tab_fields", CustomizationTab::Fields),
                ("custom.tab_inventory", CustomizationTab::Inventory),
                ("custom.tab_currency", CustomizationTab::Currency),
                ("custom.tab_deadlines", CustomizationTab::Deadlines),
                ("custom.tab_trash", CustomizationTab::Trash),
            ],
        ),
        (
            "custom.group_automation",
            &[
                ("custom.tab_templates", CustomizationTab::Templates),
                ("custom.tab_automation", CustomizationTab::Automation),
                ("custom.tab_modules", CustomizationTab::Modules),
            ],
        ),
        (
            "custom.group_platform",
            &[
                ("custom.tab_roles", CustomizationTab::Roles),
                ("custom.tab_security", CustomizationTab::Security),
            ],
        ),
    ];

    let active_tab_key = nav_groups
        .iter()
        .flat_map(|&(_, items)| items.iter())
        .find(|&&(_, tab)| tab == c.tab)
        .map(|&(k, _)| k)
        .unwrap_or("custom.title");

    let tab_elapsed_ms = now
        .saturating_duration_since(c.tab_opened_at)
        .as_secs_f32()
        * 1000.0;
    crate::components::animation::set_page_elapsed_ms(tab_elapsed_ms);

    let (hdr_a, hdr_y) = crate::components::animation::stagger_slot(0, alpha);
    let (body_a, body_y) = crate::components::animation::stagger_slot(1, body_alpha);

    let header = crate::components::animation::stagger_slide(
        row![
            container(crate::components::controls::page_title_with_help(
                active_tab_key,
                "help.page.customization",
                title_size,
                hdr_a,
            ))
            .width(Length::Fill),
            container(crate::components::controls::refresh_button(
                34.0,
                c.loading,
                Message::CustomRefresh,
                hdr_a,
                now,
            ))
            .width(140.0),
        ]
        .spacing(12.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
        hdr_y,
        Length::Fill,
    );

    let mut tab_body = column![].spacing(16.0).width(Length::Fill);

    match c.tab {
        CustomizationTab::Tags => tab_body = tab_body.push(tags_section(c, body_a)),
        CustomizationTab::Fields => tab_body = tab_body.push(fields_section(c, body_a)),
        CustomizationTab::Trash => tab_body = tab_body.push(trash_section(c, body_a)),
        CustomizationTab::Modules => tab_body = tab_body.push(modules_section(c, body_a)),
        CustomizationTab::Roles => tab_body = tab_body.push(roles_section(c, body_a)),
        CustomizationTab::Templates => tab_body = tab_body.push(templates_section(c, body_a)),
        CustomizationTab::Automation => tab_body = tab_body.push(automation_section(c, body_a)),
        CustomizationTab::Security => tab_body = tab_body.push(security_section(c, body_a)),
        CustomizationTab::Inventory => tab_body = tab_body.push(inventory_section(c, body_a)),
        CustomizationTab::Currency => tab_body = tab_body.push(currency_section(c, body_a, now)),
        CustomizationTab::Deadlines => tab_body = tab_body.push(deadlines_section(c, body_a)),
    }

    let animated_body =
        crate::components::animation::stagger_slide(tab_body, body_y, Length::Fill);

    let right_body = container(
        column![header, animated_body]
            .spacing(18.0)
            .width(Length::Fill),
    )
    .width(Length::Fill);

    let right_scroll = container(page_scroll(
        Page::Customization,
        container(right_body).padding(iced::Padding {
            top: 24.0,
            bottom: page_padding + 20.0,
            left: page_padding,
            right: page_padding,
        }),
        4.0,
        6.0,
        12.0,
        alpha,
    ))
    .padding(iced::Padding {
        top: tb,
        bottom: 0.0,
        left: 0.0,
        right: 4.0,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    if !split_layout {
        let mut pills = row![].spacing(6.0);
        for &(_, items) in nav_groups {
            for &(label_key, tab) in items {
                pills = pills.push(tab_button(
                    label_key,
                    c.tab == tab,
                    Message::CustomSelectTab(tab),
                    body_alpha,
                ));
            }
        }
        let compact = column![
            container(pills.wrap())
                .padding(iced::Padding {
                    top: tb + 16.0,
                    bottom: 0.0,
                    left: page_padding,
                    right: page_padding,
                })
                .width(Length::Fill),
            right_scroll,
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        return at(wx, wy, ww, ph, compact);
    }

    let mut side_col = column![
        text("shell.customization")
            .font(FONT_BOLD)
            .size(19.0)
            .color(faded(rgb(0xf5f2ee), alpha)),
    ]
    .spacing(12.0)
    .width(Length::Fill);

    for &(group_key, items) in nav_groups {
        let mut g_col = column![
            text(group_key)
                .size(9.5)
                .font(FONT_SEMIBOLD)
                .color(faded(rgb(0x898d91), alpha)),
        ]
        .spacing(4.0)
        .width(Length::Fill);

        for &(label_key, tab) in items {
            let active = c.tab == tab;
            g_col = g_col.push(
                button(
                    text(label_key)
                        .size(11.5)
                        .font(if active { FONT_SEMIBOLD } else { FONT_MEDIUM })
                        .color(faded(
                            if active { rgb(0xf5f2ee) } else { rgb(0xc8c4bf) },
                            alpha,
                        ))
                        .width(Length::Fill),
                )
                .padding(iced::Padding {
                    top: 7.0,
                    bottom: 7.0,
                    left: 10.0,
                    right: 10.0,
                })
                .width(Length::Fill)
                .on_press(Message::CustomSelectTab(tab))
                .style(move |_, status| {
                    let hovered =
                        matches!(status, button::Status::Hovered | button::Status::Pressed);
                    let bg = if active {
                        Some(Background::Color(faded(rgba(0xffffff14), alpha)))
                    } else if hovered {
                        Some(Background::Color(faded(rgba(0xffffff0a), alpha)))
                    } else {
                        None
                    };
                    button::Style {
                        background: bg,
                        border: Border {
                            color: if active {
                                faded(rgba(0xffffff1e), alpha)
                            } else {
                                Color::TRANSPARENT
                            },
                            width: 1.0,
                            radius: 9.0.into(),
                        },
                        ..button::Style::default()
                    }
                }),
            );
        }
        side_col = side_col.push(g_col);
    }

    let sub_sidebar_panel = container(
        iced::widget::scrollable(side_col)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .padding(iced::Padding {
        top: tb + 22.0,
        bottom: 16.0,
        left: 14.0,
        right: 14.0,
    })
    .width(sub_w)
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(
            rgb(0x181716),
            (if crate::theme::is_light() { 0.42 } else { 0.44 }) * alpha,
        ))),
        ..container::Style::default()
    });

    let hairline = container(iced::widget::space().width(1.0).height(Length::Fill))
        .width(1.0)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(rgba(0xffffff12), alpha))),
            ..container::Style::default()
        });

    let split = row![
        sub_sidebar_panel,
        hairline,
        container(right_scroll)
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    at(wx, wy, ww, ph, split)
}

fn tab_button<'a>(
    key: &'static str,
    active: bool,
    on_press: Message,
    alpha: f32,
) -> Element<'a, Message> {
    let kind = if active {
        ButtonKind::Primary
    } else {
        ButtonKind::Default
    };
    container(action_button(key, kind, 34.0, false, on_press, alpha))
        .width(Length::Shrink)
        .into()
}

fn tags_section(c: &Customization, alpha: f32) -> Element<'_, Message> {
    let mut color_row = row![].spacing(6.0).align_y(Vertical::Center);
    for &hex in TAG_COLOR_PRESETS {
        let swatch_color = raw_rgb(parse_hex_color(hex));
        let selected = c.new_tag_color.eq_ignore_ascii_case(hex);
        let swatch = button(container(text("")).width(18.0).height(18.0))
            .padding(2)
            .on_press(Message::CustomTagColorChanged(hex.to_string()))
            .style(move |_, _| button::Style {
                background: Some(Background::Color(Color { a: alpha, ..swatch_color })),
                border: Border {
                    color: if selected {
                        faded(rgb(0xf5f2ee), alpha)
                    } else {
                        faded(rgba(0xffffff22), alpha)
                    },
                    width: if selected { 2.0 } else { 1.0 },
                    radius: 9.0.into(),
                },
                ..button::Style::default()
            });
        color_row = color_row.push(swatch);
    }

    let create_row = row![
        text_input(crate::i18n::t("custom.tag_name"), &c.new_tag_name)
            .on_input(Message::CustomTagNameChanged)
            .on_submit(Message::CustomCreateTag)
            .font(FONT)
            .size(12.0)
            .padding([8, 12])
            .width(Length::Fill)
            .style(form_input_style(alpha)),
        color_row,
        container(action_button(
            "custom.create_tag",
            ButtonKind::Primary,
            34.0,
            c.busy || c.new_tag_name.trim().is_empty(),
            Message::CustomCreateTag,
            alpha,
        ))
        .width(128.0),
    ]
    .spacing(10.0)
    .align_y(Vertical::Center);

    let mut list = column![].spacing(8.0).width(Length::Fill);
    if c.tags.is_empty() {
        list = list.push(
            text("custom.no_tags")
                .size(11.5)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
        );
    } else {
        for tag in &c.tags {
            let dot_color = raw_rgb(parse_hex_color(&tag.color_hex));
            let dot = container(text(""))
                .width(12.0)
                .height(12.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color { a: alpha, ..dot_color })),
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                });
            let tag_row = container(
                row![
                    dot,
                    text(&tag.name)
                        .size(12.5)
                        .font(FONT_SEMIBOLD)
                        .color(faded(rgb(0xf0ece8), alpha))
                        .width(Length::Fill),
                    text(&tag.color_hex)
                        .size(10.5)
                        .font(FONT_LIGHT)
                        .color(faded(rgb(0x898d91), alpha)),
                    container(action_button(
                        "common.delete",
                        ButtonKind::Danger,
                        30.0,
                        c.busy,
                        Message::CustomDeleteTag(tag.id),
                        alpha,
                    ))
                    .width(96.0),
                ]
                .spacing(10.0)
                .align_y(Vertical::Center),
            )
            .padding([10, 14])
            .width(Length::Fill)
            .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 10.0, alpha));
            list = list.push(tag_row);
        }
    }

    container(
        column![
            text("custom.tab_tags")
                .size(14.0)
                .font(FONT_BOLD)
                .color(faded(rgb(0xf0ece8), alpha)),
            create_row,
            list,
        ]
        .spacing(12.0)
        .width(Length::Fill),
    )
    .padding([16, 18])
    .width(Length::Fill)
    .style(surface_card_style(alpha))
    .into()
}

fn fields_section(c: &Customization, alpha: f32) -> Element<'_, Message> {
    let preset_pill = |label_str: &'static str, active: bool, msg: Message| -> Element<'_, Message> {
        button(
            text(label_str)
                .size(10.5)
                .font(FONT_SEMIBOLD)
                .color(if active {
                    faded(rgb(0x111315), alpha)
                } else {
                    faded(rgb(0xc8c4bf), alpha)
                }),
        )
        .padding([5, 10])
        .on_press(msg)
        .style(move |_, _| button::Style {
            background: Some(Background::Color(if active {
                faded(rgb(0xd97757), alpha)
            } else {
                faded(rgb(0x24272b), alpha)
            })),
            border: Border {
                radius: 8.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .into()
    };

    let mut entity_pills = row![].spacing(6.0);
    for &et in ENTITY_TYPE_PRESETS {
        let active = c.new_field_entity.eq_ignore_ascii_case(et);
        entity_pills = entity_pills.push(preset_pill(
            entity_type_label(et),
            active,
            Message::CustomFieldEntityChanged(et.to_string()),
        ));
    }

    let mut type_pills = row![].spacing(6.0);
    for &ft in FIELD_TYPE_PRESETS {
        let active = c.new_field_type.eq_ignore_ascii_case(ft);
        type_pills = type_pills.push(preset_pill(
            field_type_label(ft),
            active,
            Message::CustomFieldTypeChanged(ft.to_string()),
        ));
    }

    let form_row = row![
        text_input(crate::i18n::t("custom.field_key"), &c.new_field_key)
            .on_input(Message::CustomFieldKeyChanged)
            .font(FONT)
            .size(12.0)
            .padding([8, 12])
            .width(Length::FillPortion(2))
            .style(form_input_style(alpha)),
        text_input(crate::i18n::t("custom.field_label"), &c.new_field_label)
            .on_input(Message::CustomFieldLabelChanged)
            .on_submit(Message::CustomCreateField)
            .font(FONT)
            .size(12.0)
            .padding([8, 12])
            .width(Length::FillPortion(3))
            .style(form_input_style(alpha)),
        container(action_button(
            "custom.create_field",
            ButtonKind::Primary,
            34.0,
            c.busy || c.new_field_key.trim().is_empty() || c.new_field_label.trim().is_empty(),
            Message::CustomCreateField,
            alpha,
        ))
        .width(120.0),
    ]
    .spacing(8.0)
    .align_y(Vertical::Center);

    let mut form_col = column![
        row![
            text("custom.field_entity")
                .size(10.5)
                .font(FONT_MEDIUM)
                .color(faded(rgb(0x898d91), alpha)),
            entity_pills,
        ]
        .spacing(10.0)
        .align_y(Vertical::Center),
        row![
            text("custom.field_type")
                .size(10.5)
                .font(FONT_MEDIUM)
                .color(faded(rgb(0x898d91), alpha)),
            type_pills,
        ]
        .spacing(10.0)
        .align_y(Vertical::Center),
        form_row,
    ]
    .spacing(8.0)
    .width(Length::Fill);

    if c.new_field_type == "SELECT" {
        form_col = form_col.push(
            text_input(
                crate::i18n::t("custom.field_options"),
                &c.new_field_options,
            )
            .on_input(Message::CustomFieldOptionsChanged)
            .font(FONT)
            .size(11.5)
            .padding([7, 12])
            .width(Length::Fill)
            .style(form_input_style(alpha)),
        );
    }

    let mut list = column![].spacing(8.0).width(Length::Fill);
    if c.definitions.is_empty() {
        list = list.push(
            text("custom.no_fields")
                .size(11.5)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
        );
    } else {
        for def in &c.definitions {
            let def_row = container(
                row![
                    chip(entity_type_label(&def.entity_type), rgb(0xd97757), alpha),
                    chip(field_type_label(&def.field_type), rgb(0x7fa8d1), alpha),
                    column![
                        text(&def.label)
                            .size(12.5)
                            .font(FONT_SEMIBOLD)
                            .color(faded(rgb(0xf0ece8), alpha)),
                        text(&def.field_key)
                            .size(10.0)
                            .font(FONT_LIGHT)
                            .color(faded(rgb(0x898d91), alpha)),
                    ]
                    .spacing(2.0)
                    .width(Length::Fill),
                    container(action_button(
                        "common.delete",
                        ButtonKind::Danger,
                        30.0,
                        c.busy,
                        Message::CustomDeleteField(def.id),
                        alpha,
                    ))
                    .width(96.0),
                ]
                .spacing(10.0)
                .align_y(Vertical::Center),
            )
            .padding([10, 14])
            .width(Length::Fill)
            .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 10.0, alpha));
            list = list.push(def_row);
        }
    }

    container(
        column![
            text("custom.tab_fields")
                .size(14.0)
                .font(FONT_BOLD)
                .color(faded(rgb(0xf0ece8), alpha)),
            form_col,
            list,
        ]
        .spacing(12.0)
        .width(Length::Fill),
    )
    .padding([16, 18])
    .width(Length::Fill)
    .style(surface_card_style(alpha))
    .into()
}

fn trash_section(c: &Customization, alpha: f32) -> Element<'_, Message> {
    let header_row = row![
        text("custom.tab_trash")
            .size(14.0)
            .font(FONT_BOLD)
            .color(faded(rgb(0xf0ece8), alpha))
            .width(Length::Fill),
        container(action_button(
            "custom.trash_purge",
            ButtonKind::Danger,
            32.0,
            c.busy || c.trash.is_empty(),
            Message::CustomPurgeTrash,
            alpha,
        ))
        .width(164.0),
    ]
    .spacing(10.0)
    .align_y(Vertical::Center);

    let mut list = column![].spacing(8.0).width(Length::Fill);
    if c.trash.is_empty() {
        list = list.push(
            text("custom.trash_empty")
                .size(11.5)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
        );
    } else {
        for item in &c.trash {
            let actor = item.deleted_by.as_deref().unwrap_or("system");
            let meta = format!(
                "{} · {}",
                crate::i18n::tf("custom.deleted_by", &[actor]),
                item.deleted_at.get(..16).unwrap_or(&item.deleted_at)
            );
            let row_card = container(
                row![
                    chip(entity_type_label(&item.entity_type), rgb(0xe18b79), alpha),
                    column![
                        text(&item.display_name)
                            .size(12.5)
                            .font(FONT_SEMIBOLD)
                            .color(faded(rgb(0xf0ece8), alpha)),
                        text(meta)
                            .size(10.0)
                            .font(FONT_LIGHT)
                            .color(faded(rgb(0x898d91), alpha)),
                    ]
                    .spacing(2.0)
                    .width(Length::Fill),
                    container(action_button(
                        "custom.trash_restore",
                        ButtonKind::Primary,
                        30.0,
                        c.busy,
                        Message::CustomRestoreTrash(item.id),
                        alpha,
                    ))
                    .width(116.0),
                    container(action_button(
                        "custom.trash_delete",
                        ButtonKind::Danger,
                        30.0,
                        c.busy,
                        Message::CustomDeleteTrash(item.id),
                        alpha,
                    ))
                    .width(128.0),
                ]
                .spacing(8.0)
                .align_y(Vertical::Center),
            )
            .padding([10, 14])
            .width(Length::Fill)
            .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 10.0, alpha));
            list = list.push(row_card);
        }
    }

    container(
        column![header_row, list]
            .spacing(12.0)
            .width(Length::Fill),
    )
    .padding([16, 18])
    .width(Length::Fill)
    .style(surface_card_style(alpha))
    .into()
}

fn module_label(key: &str) -> &str {
    match key {
        "ai" => crate::i18n::t("custom.mod.ai"),
        "portal" => crate::i18n::t("custom.mod.portal"),
        "leads" => crate::i18n::t("custom.mod.leads"),
        "quotes" => crate::i18n::t("custom.mod.quotes"),
        "webhooks" => crate::i18n::t("custom.mod.webhooks"),
        "chats" => crate::i18n::t("custom.mod.chats"),
        "reports" => crate::i18n::t("custom.mod.reports"),
        other => other,
    }
}

fn module_description<'a>(key: &str, fallback: &'a str) -> &'a str {
    match key {
        "ai" => crate::i18n::t("custom.mod_desc.ai"),
        "portal" => crate::i18n::t("custom.mod_desc.portal"),
        "leads" => crate::i18n::t("custom.mod_desc.leads"),
        "quotes" => crate::i18n::t("custom.mod_desc.quotes"),
        "webhooks" => crate::i18n::t("custom.mod_desc.webhooks"),
        "chats" => crate::i18n::t("custom.mod_desc.chats"),
        "reports" => crate::i18n::t("custom.mod_desc.reports"),
        _ => fallback,
    }
}

fn permission_label(code: &str) -> &str {
    match code {
        "CLIENTS_READ" => crate::i18n::t("custom.perm.clients_read"),
        "CLIENTS_WRITE" => crate::i18n::t("custom.perm.clients_write"),
        "CLIENTS_DELETE" => crate::i18n::t("custom.perm.clients_delete"),
        "ORDERS_READ" => crate::i18n::t("custom.perm.orders_read"),
        "ORDERS_WRITE" => crate::i18n::t("custom.perm.orders_write"),
        "ORDERS_DELETE" => crate::i18n::t("custom.perm.orders_delete"),
        "LEADS_MANAGE" => crate::i18n::t("custom.perm.leads_manage"),
        "QUOTES_MANAGE" => crate::i18n::t("custom.perm.quotes_manage"),
        "PRODUCTS_MANAGE" => crate::i18n::t("custom.perm.products_manage"),
        "FINANCE_READ" => crate::i18n::t("custom.perm.finance_read"),
        "FINANCE_WRITE" => crate::i18n::t("custom.perm.finance_write"),
        "REPORTS_VIEW" => crate::i18n::t("custom.perm.reports_view"),
        "REPORTS_GENERATE" => crate::i18n::t("custom.perm.reports_generate"),
        "TASKS_MANAGE" => crate::i18n::t("custom.perm.tasks_manage"),
        "DOCUMENTS_MANAGE" => crate::i18n::t("custom.perm.documents_manage"),
        "AI_USE" => crate::i18n::t("custom.perm.ai_use"),
        "WEBHOOKS_MANAGE" => crate::i18n::t("custom.perm.webhooks_manage"),
        "AUDIT_VIEW" => crate::i18n::t("custom.perm.audit_view"),
        "USERS_MANAGE" => crate::i18n::t("custom.perm.users_manage"),
        "SETTINGS_MANAGE" => crate::i18n::t("custom.perm.settings_manage"),
        other => other,
    }
}

fn role_display_name<'a>(code: &str, fallback: &'a str) -> &'a str {
    match code {
        "ADMIN" => crate::i18n::t("custom.role_preset.admin"),
        "MANAGER" => crate::i18n::t("custom.role_preset.manager"),
        "USER" => crate::i18n::t("custom.role_preset.user"),
        "ACCOUNTANT" => crate::i18n::t("custom.role_preset.accountant"),
        "SUPPORT" => crate::i18n::t("custom.role_preset.support"),
        _ => fallback,
    }
}

fn template_kind_label(kind: &str) -> &str {
    match kind {
        "EMAIL_HTML" => crate::i18n::t("custom.tpl_kind.email_html"),
        "EMAIL_TEXT" => crate::i18n::t("custom.tpl_kind.email_text"),
        other => other,
    }
}

fn template_display_name<'a>(code: &str, fallback: &'a str) -> &'a str {
    match code {
        "PROFORMA_INVOICE" => crate::i18n::t("custom.tpl_name.proforma_invoice"),
        "CLIENT_CONTRACT" => crate::i18n::t("custom.tpl_name.client_contract"),
        "EMAIL_INVOICE_REMINDER" => crate::i18n::t("custom.tpl_name.email_invoice_reminder"),
        "EMAIL_QUOTE_SENT" => crate::i18n::t("custom.tpl_name.email_quote_sent"),
        "EMAIL_PORTAL_LINK" => crate::i18n::t("custom.tpl_name.email_portal_link"),
        _ => fallback,
    }
}

fn auto_action_label(act: &str) -> &str {
    match act {
        "NOTIFY_ADMINS" => crate::i18n::t("custom.auto.act.notify_admins"),
        "EMIT_WEBHOOK" => crate::i18n::t("custom.auto.act.emit_webhook"),
        "LOG_ONLY" => crate::i18n::t("custom.auto.act.log_only"),
        other => other,
    }
}

fn modules_section(c: &Customization, alpha: f32) -> Element<'_, Message> {
    let mut list = column![
        row![
            text("custom.modules_title")
                .size(13.5)
                .font(FONT_BOLD)
                .color(faded(rgb(0xf0ece8), alpha)),
            help_icon("help.card.modules", alpha),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center),
        text("custom.modules_hint")
            .size(10.5)
            .font(FONT_LIGHT)
            .color(faded(rgb(0x898d91), alpha)),
        divider(rgba(0xffffff12), alpha),
    ]
    .spacing(10.0)
    .width(Length::Fill);

    for flag in &c.modules {
        let status_chip = if flag.locked_by_env {
            chip("custom.module_locked_env", rgb(0xe18b79), alpha)
        } else if flag.enabled {
            chip("custom.module_enabled", rgb(0x8faf9a), alpha)
        } else {
            chip("custom.module_disabled", rgb(0x898d91), alpha)
        };
        let (btn_label, btn_kind) = if flag.enabled {
            ("custom.module_disable", ButtonKind::Default)
        } else {
            ("custom.module_enable", ButtonKind::Primary)
        };
        let row_card = container(
            row![
                column![
                    row![
                        text(module_label(&flag.module_key))
                            .size(12.5)
                            .font(FONT_SEMIBOLD)
                            .color(faded(rgb(0xf0ece8), alpha)),
                        status_chip,
                    ]
                    .spacing(8.0)
                    .align_y(Vertical::Center),
                    text(module_description(&flag.module_key, &flag.description))
                        .size(10.0)
                        .font(FONT_LIGHT)
                        .color(faded(rgb(0x898d91), alpha)),
                ]
                .spacing(2.0)
                .width(Length::Fill),
                container(action_button(
                    btn_label,
                    btn_kind,
                    30.0,
                    c.busy || flag.locked_by_env,
                    Message::CustomToggleModule(flag.module_key.clone(), !flag.enabled),
                    alpha,
                ))
                .width(116.0),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center),
        )
        .padding([10, 14])
        .width(Length::Fill)
        .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 10.0, alpha));
        list = list.push(row_card);
    }

    container(list)
        .padding([16, 18])
        .width(Length::Fill)
        .style(surface_card_style(alpha))
        .into()
}

fn roles_section(c: &Customization, alpha: f32) -> Element<'_, Message> {
    let mut perm_rows = column![].spacing(6.0).width(Length::Fill);
    for chunk in c.available_permissions.chunks(4) {
        let mut r = row![].spacing(6.0).align_y(Vertical::Center);
        for perm in chunk {
            let active = c.new_role_perms.iter().any(|p| p == &perm.code);
            let code = perm.code.clone();
            let pill = crate::components::controls::pill_toggle(
                permission_label(&perm.code),
                active,
                Message::CustomRoleTogglePerm(code),
                alpha,
            );
            r = r.push(pill);
        }
        perm_rows = perm_rows.push(r);
    }

    let create_card = container(
        column![
            row![
                text("custom.roles_title")
                    .size(13.5)
                    .font(FONT_BOLD)
                    .color(faded(rgb(0xf0ece8), alpha)),
                help_icon("help.card.roles", alpha),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center),
            text("custom.roles_hint")
                .size(10.5)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
            row![
                text_input(crate::i18n::t("custom.role_code"), &c.new_role_code)
                    .font(FONT)
                    .size(11.5)
                    .padding(10.0)
                    .on_input(Message::CustomRoleCodeChanged)
                    .style(form_input_style(alpha)),
                text_input(crate::i18n::t("custom.role_name"), &c.new_role_name)
                    .font(FONT)
                    .size(11.5)
                    .padding(10.0)
                    .on_input(Message::CustomRoleNameChanged)
                    .style(form_input_style(alpha)),
                text_input(crate::i18n::t("custom.role_desc"), &c.new_role_desc)
                    .font(FONT)
                    .size(11.5)
                    .padding(10.0)
                    .on_input(Message::CustomRoleDescChanged)
                    .style(form_input_style(alpha)),
            ]
            .spacing(8.0),
            text("custom.role_permissions")
                .size(10.5)
                .font(FONT_MEDIUM)
                .color(faded(rgb(0xa8a39e), alpha)),
            perm_rows,
            container(action_button(
                "custom.role_create",
                ButtonKind::Primary,
                34.0,
                c.busy || c.new_role_code.trim().is_empty() || c.new_role_name.trim().is_empty(),
                Message::CustomCreateRole,
                alpha,
            ))
            .width(148.0),
        ]
        .spacing(10.0)
        .width(Length::Fill),
    )
    .padding([16, 18])
    .width(Length::Fill)
    .style(surface_card_style(alpha));

    let mut roles_list = column![].spacing(8.0).width(Length::Fill);
    for role in &c.roles {
        let kind_chip = if role.system_role {
            chip("custom.role_system", rgb(0x898d91), alpha)
        } else {
            chip("custom.role_custom", rgb(0xd97757), alpha)
        };
        let perms_preview = if role.permissions.is_empty() {
            "—".to_string()
        } else {
            role.permissions
                .iter()
                .map(|p| permission_label(p))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut r = row![
            column![
                row![
                    text(role_display_name(&role.code, &role.name))
                        .size(12.5)
                        .font(FONT_SEMIBOLD)
                        .color(faded(rgb(0xf0ece8), alpha)),
                    text(format!("({})", role.code))
                        .size(10.5)
                        .font(FONT_LIGHT)
                        .color(faded(rgb(0x898d91), alpha)),
                    kind_chip,
                ]
                .spacing(8.0)
                .align_y(Vertical::Center),
                text(&role.description)
                    .size(10.0)
                    .font(FONT_LIGHT)
                    .color(faded(rgb(0x898d91), alpha)),
                text(perms_preview)
                    .size(9.5)
                    .font(FONT_LIGHT)
                    .color(faded(rgb(0xa8a39e), alpha)),
            ]
            .spacing(3.0)
            .width(Length::Fill),
        ]
        .spacing(10.0)
        .align_y(Vertical::Center);

        if !role.system_role {
            r = r.push(
                container(action_button(
                    "common.delete",
                    ButtonKind::Danger,
                    28.0,
                    c.busy,
                    Message::CustomDeleteRole(role.id),
                    alpha,
                ))
                .width(92.0),
            );
        }

        roles_list = roles_list.push(
            container(r)
                .padding([10, 14])
                .width(Length::Fill)
                .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 10.0, alpha)),
        );
    }

    column![
        create_card,
        container(roles_list)
            .padding([16, 18])
            .width(Length::Fill)
            .style(surface_card_style(alpha)),
    ]
    .spacing(14.0)
    .width(Length::Fill)
    .into()
}

fn templates_section(c: &Customization, alpha: f32) -> Element<'_, Message> {
    let mut list = column![
        row![
            text("custom.templates_title")
                .size(13.5)
                .font(FONT_BOLD)
                .color(faded(rgb(0xf0ece8), alpha)),
            help_icon("help.card.templates", alpha),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center),
        text("custom.templates_hint")
            .size(10.5)
            .font(FONT_LIGHT)
            .color(faded(rgb(0x898d91), alpha)),
        divider(rgba(0xffffff12), alpha),
    ]
    .spacing(10.0)
    .width(Length::Fill);

    for tpl in &c.templates {
        let kind_chip = chip(template_kind_label(&tpl.kind), rgb(0xd97757), alpha);
        let source_chip = if tpl.kind == "DOCX" || tpl.kind == "XLSX" {
            if tpl.has_custom_binary {
                Some(chip("custom.tpl_custom", rgb(0x8faf9a), alpha))
            } else {
                Some(chip("custom.tpl_builtin", rgb(0x898d91), alpha))
            }
        } else {
            None
        };

        let mut title_row = row![
            text(template_display_name(&tpl.code, &tpl.name))
                .size(12.5)
                .font(FONT_SEMIBOLD)
                .color(faded(rgb(0xf0ece8), alpha)),
            text(format!("({})", tpl.code))
                .size(10.0)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
            kind_chip,
        ]
        .spacing(8.0)
        .align_y(Vertical::Center);

        if let Some(sc) = source_chip {
            title_row = title_row.push(sc);
        }

        let mut info = column![title_row].spacing(3.0).width(Length::Fill);
        if let Some(subj) = &tpl.subject_template
            && !subj.is_empty()
        {
            info = info.push(
                text(subj)
                    .size(10.5)
                    .font(FONT_MEDIUM)
                    .color(faded(rgb(0xa8a39e), alpha)),
            );
        }
        if !tpl.available_variables.is_empty() {
            if tpl.kind == "DOCX" || tpl.kind == "XLSX" {
                let mut copy_row = row![
                    text("custom.tpl_copy_hint")
                        .size(9.5)
                        .font(FONT_LIGHT)
                        .color(faded(rgb(0x898d91), alpha)),
                ]
                .spacing(5.0)
                .align_y(Vertical::Center);
                for var in tpl
                    .available_variables
                    .split(',')
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                {
                    let token = format!("{{{{{var}}}}}");
                    copy_row = copy_row.push(
                        button(
                            iced::widget::text(token.clone())
                                .size(9.0)
                                .font(FONT_MEDIUM)
                                .color(faded(rgb(0xf2dcd3), alpha)),
                        )
                        .padding([2, 6])
                        .on_press(Message::CustomTemplateCopyVar(token))
                        .style(move |_, _| {
                            crate::components::styles::bordered_button_style(
                                rgb(0x28211f),
                                rgba(0xd9775740),
                                5.0,
                                alpha,
                            )
                        }),
                    );
                }
                info = info.push(copy_row.wrap());
            } else {
                info = info.push(
                    text(format!("{{{{ {} }}}}", tpl.available_variables))
                        .size(9.5)
                        .font(FONT_LIGHT)
                        .color(faded(rgb(0x898d91), alpha)),
                );
            }
        }

        let mut r = row![info].spacing(8.0).align_y(Vertical::Center);
        if tpl.kind == "DOCX" || tpl.kind == "XLSX" {
            r = r.push(
                container(action_button(
                    "custom.tpl_test_render",
                    ButtonKind::Primary,
                    28.0,
                    c.busy,
                    Message::CustomTestRenderTemplateBinary(tpl.code.clone()),
                    alpha,
                ))
                .width(96.0),
            );
            r = r.push(
                container(action_button(
                    "custom.tpl_download",
                    ButtonKind::Default,
                    28.0,
                    c.busy,
                    Message::CustomDownloadTemplateBinary(tpl.code.clone()),
                    alpha,
                ))
                .width(96.0),
            );
            r = r.push(
                container(action_button(
                    "custom.tpl_upload",
                    ButtonKind::Default,
                    28.0,
                    c.busy,
                    Message::CustomUploadTemplatePick(tpl.code.clone()),
                    alpha,
                ))
                .width(100.0),
            );
        } else {
            r = r.push(
                container(action_button(
                    "custom.tpl_edit",
                    ButtonKind::Primary,
                    28.0,
                    c.busy,
                    Message::CustomEditTemplate(tpl.code.clone()),
                    alpha,
                ))
                .width(118.0),
            );
        }
        r = r.push(
            container(action_button(
                "custom.tpl_preview",
                ButtonKind::Default,
                28.0,
                c.busy,
                Message::CustomPreviewTemplate(tpl.code.clone()),
                alpha,
            ))
            .width(104.0),
        );
        if tpl.has_custom_binary {
            r = r.push(
                container(action_button(
                    "custom.tpl_reset",
                    ButtonKind::Default,
                    28.0,
                    c.busy,
                    Message::CustomResetTemplateBinary(tpl.code.clone()),
                    alpha,
                ))
                .width(110.0),
            );
        }

        list = list.push(
            container(r)
                .padding([10, 14])
                .width(Length::Fill)
                .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 10.0, alpha)),
        );
    }

    if let Some(edit_code) = &c.editing_template_code
        && let Some(tpl) = c.templates.iter().find(|t| t.code == *edit_code)
    {
        let mut var_row = row![
            text("custom.tpl_variables_hint")
                .size(10.0)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
        ]
        .spacing(6.0)
        .align_y(Vertical::Center);
        for var in tpl
            .available_variables
            .split(',')
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            let token = format!("{{{{{var}}}}}");
            var_row = var_row.push(
                button(
                    iced::widget::text(token.clone())
                        .size(9.5)
                        .font(FONT_MEDIUM)
                        .color(faded(rgb(0xf2dcd3), alpha)),
                )
                .padding([3, 8])
                .on_press(Message::CustomTemplateInsertVar(token))
                .style(move |_, _| {
                    crate::components::styles::bordered_button_style(
                        rgb(0x30231f),
                        rgba(0xd9775748),
                        6.0,
                        alpha,
                    )
                }),
            );
        }

        let is_dirty = c.tpl_subject_draft != tpl.subject_template.as_deref().unwrap_or("")
            || c.tpl_body_draft.text() != tpl.body_template.as_deref().unwrap_or("");

        let mut editor_title_row = row![
            text(template_display_name(&tpl.code, &tpl.name))
                .size(12.5)
                .font(FONT_BOLD)
                .color(faded(rgb(0xf0ece8), alpha)),
            text(format!("({})", tpl.code))
                .size(10.0)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
        ]
        .spacing(6.0)
        .align_y(Vertical::Center);
        if is_dirty {
            editor_title_row = editor_title_row.push(chip("custom.tpl_unsaved", rgb(0xd97757), alpha));
        }

        let editor_pane = column![
            editor_title_row,
            text("custom.tpl_subject_label")
                .size(10.5)
                .font(FONT_MEDIUM)
                .color(faded(rgb(0xa8a39e), alpha)),
            text_input(
                crate::i18n::t("custom.tpl_subject_label"),
                &c.tpl_subject_draft,
            )
            .font(FONT)
            .size(11.5)
            .padding([8, 12])
            .on_input(Message::CustomTemplateSubjectChanged)
            .width(Length::Fill)
            .style(form_input_style(alpha)),
            var_row.wrap(),
            text("custom.tpl_body_label")
                .size(10.5)
                .font(FONT_MEDIUM)
                .color(faded(rgb(0xa8a39e), alpha)),
            iced::widget::text_editor(&c.tpl_body_draft)
                .font(FONT)
                .size(11.0)
                .padding(10.0)
                .height(200.0)
                .on_action(Message::CustomTemplateBodyAction),
            row![
                container(action_button(
                    "common.save",
                    ButtonKind::Primary,
                    32.0,
                    c.busy,
                    Message::CustomSaveTemplate,
                    alpha,
                ))
                .width(120.0),
                container(action_button(
                    "custom.tpl_preview",
                    ButtonKind::Default,
                    32.0,
                    c.busy,
                    Message::CustomPreviewTemplate(tpl.code.clone()),
                    alpha,
                ))
                .width(124.0),
                container(action_button(
                    "custom.tpl_close_editor",
                    ButtonKind::Default,
                    32.0,
                    c.busy,
                    Message::CustomCloseTemplateEditor,
                    alpha,
                ))
                .width(100.0),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center),
        ]
        .spacing(8.0)
        .width(Length::FillPortion(1));

        let preview_pane = template_preview_card(
            c.template_preview.as_ref(),
            c.busy,
            c.tpl_preview_mobile,
            alpha,
        );

        list = list.push(
            container(
                row![editor_pane, preview_pane]
                    .spacing(14.0)
                    .width(Length::Fill),
            )
            .padding([14, 16])
            .width(Length::Fill)
            .style(bordered_surface_style(rgb(0x1b1e22), rgba(0xd9775766), 10.0, alpha)),
        );
    } else if let Some(prev) = &c.template_preview {
        list = list.push(template_preview_card(
            Some(prev),
            c.busy,
            c.tpl_preview_mobile,
            alpha,
        ));
    }

    container(list)
        .padding([16, 18])
        .width(Length::Fill)
        .style(surface_card_style(alpha))
        .into()
}

fn template_preview_card<'a>(
    preview: Option<&'a corevia_core::flexibility::RenderedTemplatePreview>,
    busy: bool,
    mobile: bool,
    alpha: f32,
) -> Element<'a, Message> {
    let Some(prev) = preview else {
        return container(
            text("custom.tpl_preview_empty")
                .size(10.5)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
        )
        .padding([12, 14])
        .width(Length::FillPortion(1))
        .style(bordered_surface_style(rgb(0x171a1e), rgb(0x2c2f33), 10.0, alpha))
        .into();
    };

    let mut prev_col = column![
        text(format!("{} — {}", crate::i18n::t("custom.tpl_preview"), prev.code))
            .size(11.5)
            .font(FONT_SEMIBOLD)
            .color(faded(rgb(0xd97757), alpha)),
    ]
    .spacing(8.0)
    .width(Length::Fill);

    if !prev.found_variables.is_empty() {
        let mut found_row = row![
            text("custom.tpl_found_vars")
                .size(9.5)
                .font(FONT_MEDIUM)
                .color(faded(rgb(0x8faf9a), alpha)),
        ]
        .spacing(4.0)
        .align_y(Vertical::Center);
        for v in &prev.found_variables {
            found_row = found_row.push(chip(v, rgb(0x8faf9a), alpha));
        }
        prev_col = prev_col.push(found_row.wrap());
    }

    if !prev.unknown_variables.is_empty() {
        let mut unk_row = row![
            text("custom.tpl_unknown_vars")
                .size(9.5)
                .font(FONT_MEDIUM)
                .color(faded(rgb(0xe18b79), alpha)),
        ]
        .spacing(4.0)
        .align_y(Vertical::Center);
        for v in &prev.unknown_variables {
            unk_row = unk_row.push(chip(v, rgb(0xe18b79), alpha));
        }
        prev_col = prev_col.push(unk_row.wrap());
    }

    prev_col = prev_col.push(crate::components::template_preview::render_visual_preview(
        prev, busy, mobile, alpha,
    ));

    container(prev_col)
        .padding([12, 14])
        .width(Length::FillPortion(1))
        .style(bordered_surface_style(rgb(0x171a1e), rgba(0xd9775755), 10.0, alpha))
        .into()
}

const AUTO_ACTIONS: &[&str] = &["NOTIFY_ADMINS", "EMIT_WEBHOOK", "LOG_ONLY"];

fn automation_section(c: &Customization, alpha: f32) -> Element<'_, Message> {
    let mut action_row = row![].spacing(6.0).align_y(Vertical::Center);
    for &act in AUTO_ACTIONS {
        let active = c.new_auto_action == act;
        action_row = action_row.push(crate::components::controls::pill_toggle(
            auto_action_label(act),
            active,
            Message::CustomAutoActionChanged(act.to_string()),
            alpha,
        ));
    }

    let create_card = container(
        column![
            row![
                text("custom.auto_title")
                    .size(13.5)
                    .font(FONT_BOLD)
                    .color(faded(rgb(0xf0ece8), alpha)),
                help_icon("help.card.automation", alpha),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center),
            text("custom.auto_hint")
                .size(10.5)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
            row![
                text_input(crate::i18n::t("custom.auto_name"), &c.new_auto_name)
                    .font(FONT)
                    .size(11.5)
                    .padding(10.0)
                    .on_input(Message::CustomAutoNameChanged)
                    .style(form_input_style(alpha)),
                text_input(crate::i18n::t("custom.auto_trigger"), &c.new_auto_trigger)
                    .font(FONT)
                    .size(11.5)
                    .padding(10.0)
                    .on_input(Message::CustomAutoTriggerChanged)
                    .style(form_input_style(alpha)),
                text_input(crate::i18n::t("custom.auto_condition"), &c.new_auto_condition)
                    .font(FONT)
                    .size(11.5)
                    .padding(10.0)
                    .on_input(Message::CustomAutoConditionChanged)
                    .style(form_input_style(alpha)),
            ]
            .spacing(8.0),
            row![
                action_row,
                container(action_button(
                    "custom.auto_create",
                    ButtonKind::Primary,
                    32.0,
                    c.busy
                        || c.new_auto_name.trim().is_empty()
                        || c.new_auto_trigger.trim().is_empty(),
                    Message::CustomCreateAutoRule,
                    alpha,
                ))
                .width(148.0),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center),
        ]
        .spacing(10.0)
        .width(Length::Fill),
    )
    .padding([16, 18])
    .width(Length::Fill)
    .style(surface_card_style(alpha));

    let mut rules_list = column![].spacing(8.0).width(Length::Fill);
    if c.automation_rules.is_empty() {
        rules_list = rules_list.push(
            text("custom.auto_empty")
                .size(11.0)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
        );
    } else {
        for rule in &c.automation_rules {
            let status_chip = if rule.enabled {
                chip("custom.module_enabled", rgb(0x8faf9a), alpha)
            } else {
                chip("custom.module_disabled", rgb(0x898d91), alpha)
            };
            let meta = format!(
                "{}  ->  {}  ·  {} {}",
                rule.trigger_event,
                auto_action_label(&rule.action_type),
                rule.execution_count,
                crate::i18n::t("custom.auto_runs")
            );
            let r = row![
                column![
                    row![
                        text(&rule.name)
                            .size(12.5)
                            .font(FONT_SEMIBOLD)
                            .color(faded(rgb(0xf0ece8), alpha)),
                        status_chip,
                    ]
                    .spacing(8.0)
                    .align_y(Vertical::Center),
                    text(meta)
                        .size(10.0)
                        .font(FONT_LIGHT)
                        .color(faded(rgb(0x898d91), alpha)),
                ]
                .spacing(2.0)
                .width(Length::Fill),
                container(action_button(
                    "webhooks.test",
                    ButtonKind::Default,
                    28.0,
                    c.busy,
                    Message::CustomTestAutoRule(rule.id),
                    alpha,
                ))
                .width(76.0),
                container(action_button(
                    if rule.enabled {
                        "custom.module_disable"
                    } else {
                        "custom.module_enable"
                    },
                    ButtonKind::Default,
                    28.0,
                    c.busy,
                    Message::CustomToggleAutoRule(rule.id, !rule.enabled),
                    alpha,
                ))
                .width(104.0),
                container(action_button(
                    "common.delete",
                    ButtonKind::Danger,
                    28.0,
                    c.busy,
                    Message::CustomDeleteAutoRule(rule.id),
                    alpha,
                ))
                .width(88.0),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center);

            rules_list = rules_list.push(
                container(r)
                    .padding([10, 14])
                    .width(Length::Fill)
                    .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 10.0, alpha)),
            );
        }
    }

    let mut exec_col = column![
        row![
            text("custom.auto_executions_title")
                .size(12.5)
                .font(FONT_BOLD)
                .color(faded(rgb(0xf0ece8), alpha)),
            help_icon("help.card.auto_executions", alpha),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center),
        divider(rgba(0xffffff12), alpha),
    ]
    .spacing(6.0)
    .width(Length::Fill);

    if c.automation_executions.is_empty() {
        exec_col = exec_col.push(
            text("custom.auto_executions_empty")
                .size(10.0)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
        );
    } else {
        for ex in c.automation_executions.iter().take(12) {
            let ts = ex.executed_at.get(..16).unwrap_or(&ex.executed_at).replace('T', " ");
            let status_color = if ex.status == "SUCCESS" { rgb(0x8faf9a) } else { rgb(0xd96050) };
            exec_col = exec_col.push(
                container(
                    row![
                        column![
                            text(format!("#{} · {} · {ts}", ex.rule_id, ex.event_type))
                                .size(10.5)
                                .font(FONT_SEMIBOLD)
                                .color(faded(rgb(0xf0ece8), alpha)),
                            text(ex.summary.as_deref().unwrap_or("—"))
                                .size(9.5)
                                .font(FONT_LIGHT)
                                .color(faded(rgb(0x898d91), alpha)),
                        ]
                        .spacing(2.0)
                        .width(Length::Fill),
                        chip(&ex.status, status_color, alpha),
                    ]
                    .spacing(8.0)
                    .align_y(Vertical::Center),
                )
                .padding([8, 12])
                .width(Length::Fill)
                .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 8.0, alpha)),
            );
        }
    }

    column![
        create_card,
        container(rules_list)
            .padding([16, 18])
            .width(Length::Fill)
            .style(surface_card_style(alpha)),
        container(exec_col)
            .padding([16, 18])
            .width(Length::Fill)
            .style(surface_card_style(alpha)),
    ]
    .spacing(14.0)
    .width(Length::Fill)
    .into()
}

fn security_section(c: &Customization, alpha: f32) -> Element<'_, Message> {
    let rag_on = c.rag_status.as_ref().is_some_and(|s| s.available);
    let rag_chip = if rag_on {
        chip("custom.platform_rag_on", rgb(0x8faf9a), alpha)
    } else {
        chip("custom.platform_rag_off", rgb(0x898d91), alpha)
    };

    let diag_body: Element<'_, Message> = if let Some(d) = &c.diagnostics {
        let db_chip = chip(
            if d.database_up { "UP" } else { "DOWN" },
            if d.database_up { rgb(0x8faf9a) } else { rgb(0xe18b79) },
            alpha,
        );
        let uptime_h = d.uptime_seconds / 3600;
        let uptime_m = (d.uptime_seconds % 3600) / 60;
        row![
            row![
                text("custom.diag_db")
                    .size(10.5)
                    .font(FONT_MEDIUM)
                    .color(faded(rgb(0xa8a39e), alpha)),
                db_chip,
            ]
            .spacing(6.0)
            .align_y(Vertical::Center),
            iced::widget::text(format!(
                "{}: {} / {} MB",
                crate::i18n::t("custom.diag_jvm"),
                d.jvm_used_mb,
                d.jvm_max_mb
            ))
            .size(10.5)
            .font(FONT_MEDIUM)
            .color(faded(rgb(0xe8e4df), alpha)),
            iced::widget::text(format!(
                "{}: {} / {} GB",
                crate::i18n::t("custom.diag_disk"),
                d.disk_free_gb,
                d.disk_total_gb
            ))
            .size(10.5)
            .font(FONT_MEDIUM)
            .color(faded(rgb(0xe8e4df), alpha)),
            iced::widget::text(format!(
                "{}: {}h {}m (Java {})",
                crate::i18n::t("custom.diag_uptime"),
                uptime_h,
                uptime_m,
                d.java_version
            ))
            .size(10.5)
            .font(FONT_LIGHT)
            .color(faded(rgb(0xa8a39e), alpha)),
        ]
        .spacing(14.0)
        .align_y(Vertical::Center)
        .wrap()
        .into()
    } else {
        text("common.loading")
            .size(10.0)
            .font(FONT_LIGHT)
            .color(faded(rgb(0x898d91), alpha))
            .into()
    };

    let diag_card = container(
        column![
            row![
                text("custom.diagnostics_title")
                    .size(13.0)
                    .font(FONT_BOLD)
                    .color(faded(rgb(0xf0ece8), alpha))
                    .width(Length::Fill),
                container(action_button(
                    "custom.diagnostics_refresh",
                    ButtonKind::Default,
                    28.0,
                    c.busy,
                    Message::CustomRefreshDiagnostics,
                    alpha,
                ))
                .width(114.0),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center),
            diag_body,
        ]
        .spacing(8.0)
        .width(Length::Fill),
    )
    .padding([12, 16])
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x1f2226), rgba(0xffffff16), 10.0, alpha));

    let platform_card = container(
        column![
            diag_card,
            divider(rgba(0xffffff12), alpha),
            row![
                text("custom.platform_title")
                    .size(13.5)
                    .font(FONT_BOLD)
                    .color(faded(rgb(0xf0ece8), alpha))
                    .width(Length::Fill),
                text("custom.platform_rag")
                    .size(10.5)
                    .font(FONT_MEDIUM)
                    .color(faded(rgb(0xa8a39e), alpha)),
                help_icon("help.card.rag", alpha),
                rag_chip,
            ]
            .spacing(8.0)
            .align_y(Vertical::Center),
            text("custom.platform_mcp_hint")
                .size(10.0)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
            row![
                text_input(crate::i18n::t("custom.rag_search_placeholder"), &c.rag_query)
                    .font(FONT)
                    .size(11.0)
                    .padding([8, 12])
                    .on_input(Message::CustomRagQueryChanged)
                    .on_submit(Message::CustomRagSearch)
                    .width(Length::Fill)
                    .style(form_input_style(alpha)),
                container(action_button(
                    "custom.rag_search_btn",
                    ButtonKind::Default,
                    34.0,
                    c.rag_busy || !rag_on || c.rag_query.trim().is_empty(),
                    Message::CustomRagSearch,
                    alpha,
                ))
                .width(104.0),
                container(action_button(
                    "custom.rag_upload_btn",
                    ButtonKind::Primary,
                    34.0,
                    c.rag_busy || !rag_on,
                    Message::CustomRagUploadPick,
                    alpha,
                ))
                .width(136.0),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center),
            column(
                c.rag_hits
                    .iter()
                    .take(5)
                    .map(|hit| {
                        let snippet: String = hit.content.chars().take(180).collect();
                        container(
                            text(snippet)
                                .size(10.0)
                                .font(FONT_LIGHT)
                                .color(faded(rgb(0xc8c4bf), alpha)),
                        )
                        .padding([6, 10])
                        .width(Length::Fill)
                        .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 8.0, alpha))
                        .into()
                    })
                    .collect::<Vec<Element<'_, Message>>>(),
            )
            .spacing(6.0)
            .width(Length::Fill),
        ]
        .spacing(8.0)
        .width(Length::Fill),
    )
    .padding([16, 18])
    .width(Length::Fill)
    .style(surface_card_style(alpha));

    let oidc_form = container(
        column![
            row![
                text("custom.oidc_title")
                    .size(13.5)
                    .font(FONT_BOLD)
                    .color(faded(rgb(0xf0ece8), alpha)),
                help_icon("help.card.sso", alpha),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center),
            text("custom.oidc_hint")
                .size(10.5)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
            row![
                text_input(crate::i18n::t("custom.oidc_code"), &c.new_oidc_code)
                    .font(FONT)
                    .size(11.5)
                    .padding(10.0)
                    .on_input(Message::CustomOidcCodeChanged)
                    .style(form_input_style(alpha)),
                text_input(crate::i18n::t("custom.oidc_name"), &c.new_oidc_name)
                    .font(FONT)
                    .size(11.5)
                    .padding(10.0)
                    .on_input(Message::CustomOidcNameChanged)
                    .style(form_input_style(alpha)),
            ]
            .spacing(8.0),
            row![
                text_input(crate::i18n::t("custom.oidc_issuer"), &c.new_oidc_issuer)
                    .font(FONT)
                    .size(11.5)
                    .padding(10.0)
                    .on_input(Message::CustomOidcIssuerChanged)
                    .style(form_input_style(alpha)),
                text_input(crate::i18n::t("custom.oidc_client_id"), &c.new_oidc_client_id)
                    .font(FONT)
                    .size(11.5)
                    .padding(10.0)
                    .on_input(Message::CustomOidcClientIdChanged)
                    .style(form_input_style(alpha)),
                container(action_button(
                    "custom.oidc_save",
                    ButtonKind::Primary,
                    36.0,
                    c.busy
                        || c.new_oidc_code.trim().is_empty()
                        || c.new_oidc_name.trim().is_empty()
                        || c.new_oidc_issuer.trim().is_empty()
                        || c.new_oidc_client_id.trim().is_empty(),
                    Message::CustomSaveOidcProvider,
                    alpha,
                ))
                .width(156.0),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center),
        ]
        .spacing(10.0)
        .width(Length::Fill),
    )
    .padding([16, 18])
    .width(Length::Fill)
    .style(surface_card_style(alpha));

    let mut providers_list = column![].spacing(8.0).width(Length::Fill);
    if c.oidc_providers.is_empty() {
        providers_list = providers_list.push(
            text("custom.oidc_empty")
                .size(11.0)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
        );
    } else {
        for p in &c.oidc_providers {
            let status_chip = if p.enabled {
                chip("custom.module_enabled", rgb(0x8faf9a), alpha)
            } else {
                chip("custom.module_disabled", rgb(0x898d91), alpha)
            };
            let r = row![
                column![
                    row![
                        text(&p.display_name)
                            .size(12.5)
                            .font(FONT_SEMIBOLD)
                            .color(faded(rgb(0xf0ece8), alpha)),
                        text(format!("({})", p.code))
                            .size(10.0)
                            .font(FONT_LIGHT)
                            .color(faded(rgb(0x898d91), alpha)),
                        status_chip,
                    ]
                    .spacing(8.0)
                    .align_y(Vertical::Center),
                    text(format!("{} · client_id={}", p.issuer_uri, p.client_id))
                        .size(10.0)
                        .font(FONT_LIGHT)
                        .color(faded(rgb(0x898d91), alpha)),
                ]
                .spacing(2.0)
                .width(Length::Fill),
                container(action_button(
                    "common.delete",
                    ButtonKind::Danger,
                    28.0,
                    c.busy,
                    Message::CustomDeleteOidcProvider(p.id),
                    alpha,
                ))
                .width(92.0),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center);
            providers_list = providers_list.push(
                container(r)
                    .padding([10, 14])
                    .width(Length::Fill)
                    .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 10.0, alpha)),
            );
        }
    }

    column![
        platform_card,
        oidc_form,
        container(providers_list)
            .padding([16, 18])
            .width(Length::Fill)
            .style(surface_card_style(alpha)),
    ]
    .spacing(14.0)
    .width(Length::Fill)
    .into()
}

const CURRENCY_CODES: &[&str] = &["EUR", "USD", "BYN", "RUB", "PLN", "GBP"];
const RATE_SOURCES: &[(&str, &str)] = &[
    ("NBRB", "custom.rate_source_nbrb"),
    ("BELARUSBANK", "custom.rate_source_belarusbank"),
    ("ALFABANK_BY", "custom.rate_source_alfabank_by"),
    ("CBR", "custom.rate_source_cbr"),
    ("ECB", "custom.rate_source_ecb"),
    ("MANUAL", "custom.rate_source_manual"),
];
const MANUAL_PAIR_PRESETS: &[(&str, &str, &str)] = &[
    ("EUR", "BYN", "EUR → BYN"),
    ("USD", "BYN", "USD → BYN"),
    ("EUR", "USD", "EUR → USD"),
    ("RUB", "BYN", "RUB → BYN"),
];

fn inventory_section(c: &Customization, alpha: f32) -> Element<'_, Message> {
    let mut rows = column![
        row![
            text("custom.inventory_title")
                .size(13.5)
                .font(FONT_BOLD)
                .color(faded(rgb(0xf0ece8), alpha)),
            help_icon("help.card.inventory", alpha),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center),
        text("custom.inventory_hint")
            .size(10.5)
            .font(FONT_LIGHT)
            .color(faded(rgb(0x898d91), alpha)),
        row![
            text_input(crate::i18n::t("custom.inventory_delta"), &c.inventory_delta)
                .font(FONT)
                .size(11.0)
                .padding([8, 12])
                .on_input(Message::CustomInventoryDeltaChanged)
                .width(120.0)
                .style(form_input_style(alpha)),
            text_input(crate::i18n::t("custom.inventory_reason"), &c.inventory_reason)
                .font(FONT)
                .size(11.0)
                .padding([8, 12])
                .on_input(Message::CustomInventoryReasonChanged)
                .width(Length::Fill)
                .style(form_input_style(alpha)),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center),
        divider(rgba(0xffffff12), alpha),
    ]
    .spacing(10.0)
    .width(Length::Fill);

    if c.inventory.is_empty() {
        rows = rows.push(
            text("custom.inventory_empty")
                .size(10.5)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
        );
    } else {
        for item in &c.inventory {
            let status_chip = if !item.track_inventory {
                chip("custom.inventory_untracked", rgb(0x898d91), alpha)
            } else if item.low_stock {
                chip("custom.inventory_low", rgb(0xd96050), alpha)
            } else {
                chip("custom.inventory_ok", rgb(0x8faf9a), alpha)
            };
            let title = format!(
                "{} {}",
                item.name,
                item.sku.as_deref().map(|s| format!("({s})")).unwrap_or_default()
            );
            let stock_line = format!(
                "{}: {:.2} {} · {}: {:.2} · {}: {:.2}",
                crate::i18n::t("custom.inventory_stock"),
                item.stock_quantity,
                item.unit,
                crate::i18n::t("custom.inventory_reserved"),
                item.reserved_quantity,
                crate::i18n::t("custom.inventory_available"),
                item.available_quantity
            );
            let pid = item.product_id;
            let next_track = !item.track_inventory;
            let threshold = item.low_stock_threshold;
            let r = row![
                column![
                    row![
                        text(title)
                            .size(12.0)
                            .font(FONT_SEMIBOLD)
                            .color(faded(rgb(0xf0ece8), alpha)),
                        status_chip,
                    ]
                    .spacing(8.0)
                    .align_y(Vertical::Center),
                    text(stock_line)
                        .size(10.0)
                        .font(FONT_LIGHT)
                        .color(faded(rgb(0x898d91), alpha)),
                ]
                .spacing(3.0)
                .width(Length::Fill),
                container(action_button(
                    if item.track_inventory { "custom.inventory_untrack" } else { "custom.inventory_track" },
                    ButtonKind::Default,
                    28.0,
                    c.busy,
                    Message::CustomInventoryToggleTrack(pid, next_track, threshold),
                    alpha,
                ))
                .width(106.0),
                container(action_button(
                    "custom.inventory_apply_delta",
                    ButtonKind::Primary,
                    28.0,
                    c.busy,
                    Message::CustomInventoryAdjust(pid),
                    alpha,
                ))
                .width(108.0),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center);

            rows = rows.push(
                container(r)
                    .padding([10, 14])
                    .width(Length::Fill)
                    .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 10.0, alpha)),
            );
        }
    }

    container(rows)
        .padding([16, 18])
        .width(Length::Fill)
        .style(surface_card_style(alpha))
        .into()
}

fn currency_section(c: &Customization, alpha: f32, now: Instant) -> Element<'_, Message> {
    let mut base_row = row![
        text("custom.currency_base")
            .size(11.0)
            .font(FONT_MEDIUM)
            .color(faded(rgb(0xa8a39e), alpha)),
    ]
    .spacing(6.0)
    .align_y(Vertical::Center);
    for &code in CURRENCY_CODES {
        base_row = base_row.push(crate::components::controls::pill_toggle(
            code,
            c.currency_settings.base_currency == code,
            Message::CustomCurrencyBaseChanged(code.to_string()),
            alpha,
        ));
    }

    let mut source_pills = row![
        text("custom.currency_source")
            .size(11.0)
            .font(FONT_MEDIUM)
            .color(faded(rgb(0xa8a39e), alpha)),
    ]
    .spacing(6.0)
    .align_y(Vertical::Center);
    for &(code, label) in RATE_SOURCES {
        source_pills = source_pills.push(crate::components::controls::pill_toggle(
            crate::i18n::t(label),
            c.currency_settings.rate_source == code,
            Message::CustomCurrencySourceChanged(code.to_string()),
            alpha,
        ));
    }
    let source_row = source_pills.wrap();

    let is_manual = c.currency_settings.rate_source == "MANUAL";
    let auto_sync = c.currency_settings.auto_sync_enabled;
    let mut action_bar = row![].spacing(8.0).align_y(Vertical::Center);
    if !is_manual {
        action_bar = action_bar.push(
            container(action_button(
                if auto_sync { "custom.currency_autosync_on" } else { "custom.currency_autosync_off" },
                if auto_sync { ButtonKind::Primary } else { ButtonKind::Default },
                34.0,
                c.busy,
                Message::CustomCurrencyToggleAutoSync,
                alpha,
            ))
            .width(168.0),
        );
    }
    action_bar = action_bar.push(
        container(action_button(
            "common.save",
            if is_manual { ButtonKind::Primary } else { ButtonKind::Default },
            34.0,
            c.busy,
            Message::CustomCurrencySaveSettings,
            alpha,
        ))
        .width(110.0),
    );
    if !is_manual {
        action_bar = action_bar.push(
            container(action_button(
                "custom.currency_sync_now",
                ButtonKind::Primary,
                34.0,
                c.busy,
                Message::CustomCurrencySyncNow,
                alpha,
            ))
            .width(156.0),
        );
    } else {
        action_bar = action_bar.push(
            text("custom.currency_manual_active_hint")
                .size(10.5)
                .font(FONT_MEDIUM)
                .color(faded(rgb(0xd97757), alpha)),
        );
    }

    let mut cfg_col = column![
        row![
            text("custom.currency_title")
                .size(13.5)
                .font(FONT_BOLD)
                .color(faded(rgb(0xf0ece8), alpha)),
            chip("custom.currency_indicative", rgb(0x8faf9a), alpha),
            help_icon("help.card.currency", alpha),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center),
        text("custom.currency_hint")
            .size(10.5)
            .font(FONT_LIGHT)
            .color(faded(rgb(0x898d91), alpha)),
        base_row,
        source_row,
        action_bar,
    ]
    .spacing(10.0)
    .width(Length::Fill);

    if let Some(synced) = &c.currency_settings.last_synced_at {
        let ts = synced.get(..16).unwrap_or(synced).replace('T', " ");
        cfg_col = cfg_col.push(
            text(format!("{}: {ts}", crate::i18n::t("custom.currency_last_sync")))
                .size(10.0)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x8faf9a), alpha)),
        );
    }
    if let Some(err) = &c.currency_settings.last_sync_error
        && !err.is_empty()
    {
        cfg_col = cfg_col.push(
            text(err)
                .size(10.0)
                .font(FONT_MEDIUM)
                .color(faded(rgb(0xe18b79), alpha)),
        );
    }

    let manual_progress = c.manual_currency_anim.interpolate(0.0, 1.0, now);
    let manual_card_opt: Option<Element<'_, Message>> = if manual_progress > 0.01 {
        let ma = alpha * manual_progress;
        let base_up = c.manual_rate_base.trim().to_uppercase();
        let target_up = c.manual_rate_target.trim().to_uppercase();
        let same_pair = !base_up.is_empty() && base_up == target_up;
        let parsed_rate = c
            .manual_rate_value
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|v| *v > 0.0);
        let save_disabled = c.busy
            || same_pair
            || base_up.len() != 3
            || target_up.len() != 3
            || parsed_rate.is_none();

        let mut presets_row = row![].spacing(6.0).align_y(Vertical::Center);
        for &(pb, pt, pair_label) in MANUAL_PAIR_PRESETS {
            let active = base_up == pb && target_up == pt;
            presets_row = presets_row.push(crate::components::controls::pill_toggle(
                pair_label,
                active,
                Message::CustomCurrencyManualPreset(pb, pt),
                ma,
            ));
        }

        let mut manual_col = column![
            row![
                text("custom.currency_manual_title")
                    .size(12.5)
                    .font(FONT_BOLD)
                    .color(faded(rgb(0xf0ece8), ma)),
                help_icon("help.card.currency_manual", ma),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center),
            presets_row.wrap(),
            row![
                text_input("EUR", &c.manual_rate_base)
                    .font(FONT)
                    .size(11.0)
                    .padding([8, 12])
                    .on_input(Message::CustomCurrencyManualBaseChanged)
                    .width(84.0)
                    .style(form_input_style(ma)),
                container(action_button(
                    "←→",
                    ButtonKind::Default,
                    34.0,
                    c.busy,
                    Message::CustomCurrencySwapManualPair,
                    ma,
                ))
                .width(46.0),
                text_input("BYN", &c.manual_rate_target)
                    .font(FONT)
                    .size(11.0)
                    .padding([8, 12])
                    .on_input(Message::CustomCurrencyManualTargetChanged)
                    .width(84.0)
                    .style(form_input_style(ma)),
                text_input("3.45", &c.manual_rate_value)
                    .font(FONT)
                    .size(11.0)
                    .padding([8, 12])
                    .on_input(Message::CustomCurrencyManualRateChanged)
                    .width(120.0)
                    .style(form_input_style(ma)),
                container(action_button(
                    "custom.currency_save_rate",
                    ButtonKind::Primary,
                    34.0,
                    save_disabled,
                    Message::CustomCurrencySaveManualRate,
                    ma,
                ))
                .width(136.0),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center),
        ]
        .spacing(10.0)
        .width(Length::Fill);

        if same_pair {
            manual_col = manual_col.push(
                text("custom.currency_same_pair_err")
                    .size(10.0)
                    .font(FONT_MEDIUM)
                    .color(faded(rgb(0xe18b79), ma)),
            );
        } else if let Some(rate) = parsed_rate
            && base_up.len() == 3
            && target_up.len() == 3
        {
            let inv = 1.0 / rate;
            manual_col = manual_col.push(
                text(format!(
                    "1 {base_up} = {rate:.4} {target_up}  ·  1 {target_up} = {inv:.4} {base_up}"
                ))
                .size(10.0)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x8faf9a), ma)),
            );

            if let Some(existing) = c.exchange_rates.iter().find(|r| {
                r.base_currency.eq_ignore_ascii_case(&base_up)
                    && r.target_currency.eq_ignore_ascii_case(&target_up)
                    && r.rate > 0.0
            }) {
                let ratio = (rate - existing.rate).abs() / existing.rate;
                if ratio > 0.25 {
                    manual_col = manual_col.push(
                        text("custom.currency_deviation_warn")
                            .size(10.0)
                            .font(FONT_MEDIUM)
                            .color(faded(rgb(0xd9a857), ma)),
                    );
                }
            }
        }

        Some(
            container(
                container(manual_col)
                    .padding([16, 18])
                    .width(Length::Fill)
                    .style(bordered_surface_style(rgb(0x1f1d1c), rgb(0xd97757), 12.0, ma)),
            )
            .padding(iced::Padding {
                top: ((1.0 - manual_progress) * 10.0).max(0.0),
                bottom: 0.0,
                left: 0.0,
                right: 0.0,
            })
            .width(Length::Fill)
            .into(),
        )
    } else {
        None
    };

    let mut rates_col = column![
        text("custom.currency_rates_title")
            .size(12.5)
            .font(FONT_BOLD)
            .color(faded(rgb(0xf0ece8), alpha)),
        divider(rgba(0xffffff12), alpha),
    ]
    .spacing(8.0)
    .width(Length::Fill);

    if c.exchange_rates.is_empty() {
        rates_col = rates_col.push(
            text("custom.currency_rates_empty")
                .size(10.5)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
        );
    } else {
        for r in &c.exchange_rates {
            let line = format!("1 {} = {:.4} {}", r.base_currency, r.rate, r.target_currency);
            let meta = format!("{} · {}", r.source, r.effective_date);
            let pick_msg = Message::CustomCurrencyPickRate(
                r.base_currency.clone(),
                r.target_currency.clone(),
                format!("{:.4}", r.rate),
            );
            rates_col = rates_col.push(
                container(
                    row![
                        iced::widget::mouse_area(
                            row![
                                text(line)
                                    .size(11.5)
                                    .font(FONT_SEMIBOLD)
                                    .color(faded(rgb(0xf0ece8), alpha))
                                    .width(Length::Fill),
                                text(meta)
                                    .size(10.0)
                                    .font(FONT_LIGHT)
                                    .color(faded(rgb(0x898d91), alpha)),
                            ]
                            .spacing(8.0)
                            .align_y(Vertical::Center)
                            .width(Length::Fill),
                        )
                        .on_press(pick_msg)
                        .interaction(iced::mouse::Interaction::Pointer),
                        container(action_button(
                            "common.delete",
                            ButtonKind::Danger,
                            24.0,
                            c.busy,
                            Message::CustomCurrencyDeleteRate(r.id),
                            alpha,
                        ))
                        .width(84.0),
                    ]
                    .spacing(8.0)
                    .align_y(Vertical::Center),
                )
                .padding([8, 12])
                .width(Length::Fill)
                .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 8.0, alpha)),
            );
        }
    }

    let mut page_col = column![
        container(cfg_col)
            .padding([16, 18])
            .width(Length::Fill)
            .style(surface_card_style(alpha)),
    ]
    .spacing(14.0)
    .width(Length::Fill);

    if let Some(mc) = manual_card_opt {
        page_col = page_col.push(mc);
    }

    page_col = page_col.push(
        container(rates_col)
            .padding([16, 18])
            .width(Length::Fill)
            .style(surface_card_style(alpha)),
    );

    page_col.into()
}

fn deadlines_section(c: &Customization, alpha: f32) -> Element<'_, Message> {
    let mut rows = column![
        row![
            text("custom.deadlines_title")
                .size(13.5)
                .font(FONT_BOLD)
                .color(faded(rgb(0xf0ece8), alpha)),
            help_icon("help.card.deadlines", alpha),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center),
        text("custom.deadlines_hint")
            .size(10.5)
            .font(FONT_LIGHT)
            .color(faded(rgb(0x898d91), alpha)),
        divider(rgba(0xffffff12), alpha),
    ]
    .spacing(8.0)
    .width(Length::Fill);

    if c.deadlines.is_empty() {
        rows = rows.push(
            text("custom.deadlines_empty")
                .size(10.5)
                .font(FONT_LIGHT)
                .color(faded(rgb(0x898d91), alpha)),
        );
    } else {
        for ev in &c.deadlines {
            let kind_color = match ev.kind.as_str() {
                "INVOICE" => rgb(0xd97757),
                "QUOTE" => rgb(0x7fa8d1),
                _ => rgb(0x8faf9a),
            };
            let due_color = if ev.overdue { rgb(0xd96050) } else { rgb(0xf0ece8) };
            rows = rows.push(
                container(
                    row![
                        chip(&ev.kind, kind_color, alpha),
                        column![
                            text(&ev.title)
                                .size(11.5)
                                .font(FONT_SEMIBOLD)
                                .color(faded(rgb(0xf0ece8), alpha)),
                            text(ev.status.as_deref().unwrap_or("—"))
                                .size(9.5)
                                .font(FONT_LIGHT)
                                .color(faded(rgb(0x898d91), alpha)),
                        ]
                        .spacing(2.0)
                        .width(Length::Fill),
                        text(&ev.due_date)
                            .size(11.0)
                            .font(FONT_SEMIBOLD)
                            .color(faded(due_color, alpha)),
                    ]
                    .spacing(10.0)
                    .align_y(Vertical::Center),
                )
                .padding([10, 14])
                .width(Length::Fill)
                .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 10.0, alpha)),
            );
        }
    }

    container(rows)
        .padding([16, 18])
        .width(Length::Fill)
        .style(surface_card_style(alpha))
        .into()
}
