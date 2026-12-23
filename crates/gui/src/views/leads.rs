//! Sales leads pipeline view (`Page::Leads`) and lead creation modal.
//!
//! Displays pipeline KPI cards (total leads, pipeline value, won count, conversion
//! rate), stage filter pills, free-text search, individual lead cards with stage
//! advancement / client conversion / deletion actions, and a modal dialog for
//! creating new leads.

use crate::components::animation::{content_anim, modal_anim, restart_content_anim};
use crate::components::controls::{
    action_button, chip, filter_pill, inline_error, modal_dialog, page_scroll,
    paged_header_layout, ButtonKind,
};
use crate::components::styles::{bordered_surface_style, form_input_style, surface_card_style};
use crate::i18n::text;
use crate::theme::{at, faded, label, rgb, rgba, FONT, FONT_BOLD, FONT_LIGHT, FONT_SEMIBOLD};
use crate::views::shell::Page;
use crate::Message;
use corevia_core::growth::{lead_stage_label, next_lead_stage, LeadEntry, PipelineSummary, LEAD_STAGES};
use corevia_core::payments::format_price;
use iced::alignment::Vertical;
use iced::widget::{column, container, mouse_area, row, space, text_input};
use iced::{Animation, Color, Element, Length, Size};
use std::time::Instant;

/// State for the sales leads pipeline page and its creation modal.
pub struct Leads {
    /// Loaded lead records shown in the current server page.
    pub items: Vec<LeadEntry>,
    /// Zero-based current page index.
    pub page: usize,
    /// Total matching leads reported by the server.
    pub total_elements: usize,
    /// Total number of server pages (at least 1).
    pub total_pages: usize,
    /// Aggregated pipeline KPI metrics (counts, value, conversion rate).
    pub pipeline: PipelineSummary,
    /// Whether the leads list or pipeline summary is currently loading.
    pub loading: bool,
    /// Whether a mutation (create, advance stage, convert, delete) is in flight.
    pub busy: bool,
    /// Error message from the most recent failed load or mutation.
    pub error: String,
    /// Optional stage filter (`None` shows all stages).
    pub stage_filter: Option<&'static str>,
    /// Free-text search query matching title, company, contact, or email.
    pub search: String,
    /// When `true`, renders the leads pipeline as a multi-column Kanban board.
    pub kanban_view: bool,
    /// Selected lead IDs for bulk operations (bulk advance, bulk delete).
    pub selected_ids: std::collections::HashSet<i64>,
    /// User-saved custom filter presets: `(label, stage_filter, search_query)`.
    pub saved_presets: Vec<(String, Option<&'static str>, String)>,
    /// Lead ID currently being dragged across Kanban columns.
    pub dragging_lead_id: Option<i64>,
    /// Kanban stage currently hovered during a drag operation.
    pub drag_over_stage: Option<&'static str>,
    /// Whether the create-lead modal dialog is logically open.
    pub create_open: bool,
    /// Open/close interpolation animation for the create-lead modal.
    pub create_anim: Animation<bool>,
    /// Draft lead title input.
    pub form_title: String,
    /// Draft contact person name input.
    pub form_contact: String,
    /// Draft company name input.
    pub form_company: String,
    /// Draft email address input.
    pub form_email: String,
    /// Draft phone number input.
    pub form_phone: String,
    /// Draft lead acquisition source input.
    pub form_source: String,
    /// Draft expected deal value string input.
    pub form_value: String,
    /// Draft currency code (defaults to `"EUR"`).
    pub form_currency: String,
    /// Draft free-form notes input.
    pub form_notes: String,
    /// Validation or submission error displayed inside the create modal.
    pub form_error: String,
    pub(crate) content_anim: Animation<bool>,
}

impl Leads {
    /// Creates an empty `Leads` state defaulting currency to `"EUR"`.
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            page: 0,
            total_elements: 0,
            total_pages: 1,
            pipeline: PipelineSummary::default(),
            loading: false,
            busy: false,
            error: String::new(),
            stage_filter: None,
            search: String::new(),
            kanban_view: false,
            selected_ids: std::collections::HashSet::new(),
            saved_presets: Vec::new(),
            dragging_lead_id: None,
            drag_over_stage: None,
            create_open: false,
            create_anim: modal_anim(),
            form_title: String::new(),
            form_contact: String::new(),
            form_company: String::new(),
            form_email: String::new(),
            form_phone: String::new(),
            form_source: String::new(),
            form_value: String::new(),
            form_currency: "EUR".to_string(),
            form_notes: String::new(),
            form_error: String::new(),
            content_anim: content_anim(),
        }
    }

    /// Resets all leads data, filters, and modal drafts to defaults.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Restarts the page body fade-in animation from `now`.
    pub fn restart_anim(&mut self, now: Instant) {
        restart_content_anim(&mut self.content_anim, 260, now);
    }

    /// Clears all draft form fields and opens the create-lead modal.
    pub fn open_create(&mut self, now: Instant) {
        self.form_title.clear();
        self.form_contact.clear();
        self.form_company.clear();
        self.form_email.clear();
        self.form_phone.clear();
        self.form_source.clear();
        self.form_value.clear();
        self.form_currency = "EUR".to_string();
        self.form_notes.clear();
        self.form_error.clear();
        self.create_open = true;
        self.create_anim.go_mut(true, now);
    }

    /// Begins closing the create-lead modal.
    pub fn close_create(&mut self, now: Instant) {
        self.create_open = false;
        self.create_anim.go_mut(false, now);
    }

    /// Closes the create-lead modal on `Escape`, returning `true` if handled.
    pub fn handle_escape(&mut self, now: Instant) -> bool {
        if self.create_open {
            self.close_create(now);
            return true;
        }
        false
    }

    /// Returns `true` if either the page content or create modal is animating.
    pub fn is_animating(&self, now: Instant) -> bool {
        self.content_anim.is_animating(now) || self.create_anim.is_animating(now)
    }

    /// Returns `true` while the create-lead modal is open or still fading out.
    pub fn has_modal(&self, now: Instant) -> bool {
        self.create_open || self.create_anim.interpolate(0.0, 1.0, now) > 0.01
    }
}

/// Maps a sales pipeline stage (`NEW`..`LOST`) to its status badge color.
fn stage_color(stage: &str) -> Color {
    match stage {
        "NEW" => rgb(0x7fa8d1),
        "QUALIFIED" => rgb(0xd97757),
        "PROPOSAL" => rgb(0xd9a857),
        "NEGOTIATION" => rgb(0xa395c4),
        "WON" => rgb(0x8faf9a),
        "LOST" => rgb(0xe18b79),
        _ => rgb(0xa5a19d),
    }
}

/// Renders a single KPI summary card in the pipeline overview row.
fn metric_card<'a>(title_key: &'static str, value: String, accent: Color, alpha: f32) -> Element<'a, Message> {
    container(
        column![
            text(title_key)
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), alpha)),
            text(value)
                .font(FONT_BOLD)
                .size(18.0)
                .color(faded(accent, alpha)),
        ]
        .spacing(4.0),
    )
    .padding(14.0)
    .width(Length::Fill)
    .style(surface_card_style(alpha))
    .into()
}

/// Renders the main sales leads pipeline page with KPI metrics, stage filter pills,
/// search input, and filtered lead cards inside the viewport bounds `(wx, wy, ww, ph)`.
pub fn view<'a>(
    l: &'a Leads,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let pad = (ww * 0.035).clamp(16.0, 34.0);
    let title_size = crate::theme::page_title_size(ww);
    let body_alpha = crate::components::animation::subtab_alpha(alpha, &l.content_anim, now);

    let header = row![
        column![
            container(crate::components::controls::page_title_with_help(
                "leads.title",
                "help.page.leads",
                title_size,
                alpha,
            ))
                .width(Length::Fill)
                .height(38.0),
            container(label("leads.subtitle", 10.0, faded(rgb(0x898d91), alpha)).font(FONT_LIGHT))
                .width(Length::Fill)
                .height(22.0),
        ]
        .width(Length::Fill),
        container(action_button(
            if l.kanban_view { "leads.view_list" } else { "leads.view_kanban" },
            ButtonKind::Default,
            36.0,
            false,
            Message::LeadsToggleKanban,
            alpha,
        ))
        .width(108.0),
        container(crate::components::controls::refresh_button(
            36.0,
            l.loading,
            Message::LeadsRefresh,
            alpha,
            now,
        ))
        .width(148.0),
        container(action_button(
            "leads.create_lead",
            ButtonKind::Primary,
            36.0,
            l.busy,
            Message::LeadOpenCreate,
            alpha,
        ))
        .width(136.0),
    ]
    .spacing(10.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let won_count = l
        .pipeline
        .stages
        .iter()
        .find(|s| s.stage == "WON")
        .map(|s| s.count)
        .unwrap_or(0);

    let kpi_row = row![
        metric_card("leads.total_leads", l.pipeline.total_leads.to_string(), rgb(0xf0ece8), body_alpha),
        metric_card("leads.pipeline_value", format_price(l.pipeline.total_value, "EUR"), rgb(0xd97757), body_alpha),
        metric_card("leads.won_leads", won_count.to_string(), rgb(0x8faf9a), body_alpha),
        metric_card("leads.conversion", format!("{:.1}%", l.pipeline.conversion_rate), rgb(0x7fa8d1), body_alpha),
    ]
    .spacing(10.0)
    .width(Length::Fill);

    let mut stage_pills: Vec<Element<'a, Message>> = Vec::new();
    let all_active = l.stage_filter.is_none();
    stage_pills.push(filter_pill("leads.all_stages", all_active, Message::LeadFilterStage(None), body_alpha));
    for stage in LEAD_STAGES {
        let active = l.stage_filter == Some(stage);
        stage_pills.push(filter_pill(
            lead_stage_label(stage),
            active,
            Message::LeadFilterStage(Some(stage)),
            body_alpha,
        ));
    }
    let active_filters = usize::from(!l.search.trim().is_empty()) + usize::from(l.stage_filter.is_some());
    if active_filters > 0 {
        stage_pills.push(crate::components::list_view::active_filters_chip(
            active_filters,
            Message::LeadsResetFilters,
            body_alpha,
        ));
        stage_pills.push(filter_pill(
            "ui.preset_save",
            false,
            Message::LeadsSavePreset,
            body_alpha,
        ));
    }

    let mut preset_pills: Vec<Element<'a, Message>> = vec![
        text("ui.presets")
            .font(FONT_LIGHT)
            .size(10.0)
            .color(faded(rgb(0x898d91), body_alpha))
            .into(),
        filter_pill(
            "ui.preset_all",
            l.stage_filter.is_none() && l.search.trim().is_empty(),
            Message::LeadsApplyPreset { stage: None, search: String::new() },
            body_alpha,
        ),
        filter_pill(
            "ui.preset_new",
            l.stage_filter == Some("NEW") && l.search.trim().is_empty(),
            Message::LeadsApplyPreset { stage: Some("NEW"), search: String::new() },
            body_alpha,
        ),
        filter_pill(
            "ui.preset_hot",
            l.stage_filter == Some("PROPOSAL") && l.search.trim().is_empty(),
            Message::LeadsApplyPreset { stage: Some("PROPOSAL"), search: String::new() },
            body_alpha,
        ),
        filter_pill(
            "ui.preset_won",
            l.stage_filter == Some("WON") && l.search.trim().is_empty(),
            Message::LeadsApplyPreset { stage: Some("WON"), search: String::new() },
            body_alpha,
        ),
    ];
    for (idx, (label, stage, search)) in l.saved_presets.iter().enumerate() {
        let is_active = l.stage_filter == *stage && l.search.trim() == search.trim();
        preset_pills.push(
            row![
                filter_pill(
                    label.as_str(),
                    is_active,
                    Message::LeadsApplyPreset { stage: *stage, search: search.clone() },
                    body_alpha,
                ),
                iced::widget::button(
                    text("×")
                        .font(FONT_BOLD)
                        .size(10.0)
                        .color(faded(rgb(0x898d91), body_alpha)),
                )
                .padding([2, 5])
                .on_press(Message::LeadsRemovePreset(idx))
                .style(crate::components::controls::row_item_button_style(false, body_alpha)),
            ]
            .spacing(2.0)
            .align_y(Vertical::Center)
            .into(),
        );
    }

    let search_bar = row![
        text_input(crate::i18n::t("leads.search"), &l.search)
            .font(FONT)
            .size(11.5)
            .padding(10.0)
            .on_input(Message::LeadSearchChanged)
            .style(form_input_style(body_alpha))
            .width(Length::Fill),
    ]
    .width(Length::Fill);

    let q = l.search.trim().to_lowercase();
    let filtered: Vec<&LeadEntry> = l
        .items
        .iter()
        .filter(|item| {
            l.stage_filter.is_none_or(|s| item.stage == s)
                && (q.is_empty()
                    || item.title.to_lowercase().contains(&q)
                    || item.company_name.as_deref().unwrap_or("").to_lowercase().contains(&q)
                    || item.contact_name.as_deref().unwrap_or("").to_lowercase().contains(&q)
                    || item.email.as_deref().unwrap_or("").to_lowercase().contains(&q))
        })
        .collect();

    let mut rows: Vec<Element<'a, Message>> = vec![
        kpi_row.into(),
        row(preset_pills).spacing(6.0).align_y(Vertical::Center).wrap().into(),
        row(stage_pills).spacing(6.0).wrap().into(),
        search_bar.into(),
    ];

    if !l.error.is_empty() {
        rows.push(inline_error(&l.error, body_alpha));
    }

    if !l.selected_ids.is_empty() {
        let count = l.selected_ids.len();
        rows.push(
            container(
                row![
                    text(format!("{} {}", crate::i18n::t("common.selected"), count))
                        .size(11.0)
                        .font(FONT_SEMIBOLD)
                        .color(faded(rgb(0xf0ece8), body_alpha))
                        .width(Length::Fill),
                    container(action_button(
                        "leads.bulk_qualified",
                        ButtonKind::Default,
                        28.0,
                        l.busy,
                        Message::LeadBulkSetStage("QUALIFIED"),
                        body_alpha,
                    ))
                    .width(122.0),
                    container(action_button(
                        "common.delete",
                        ButtonKind::Danger,
                        28.0,
                        l.busy,
                        Message::LeadBulkDelete,
                        body_alpha,
                    ))
                    .width(92.0),
                    container(action_button(
                        "common.clear",
                        ButtonKind::Default,
                        28.0,
                        false,
                        Message::LeadClearSelection,
                        body_alpha,
                    ))
                    .width(88.0),
                ]
                .spacing(8.0)
                .align_y(Vertical::Center),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .style(bordered_surface_style(rgb(0x28211f), rgb(0xd97757), 10.0, body_alpha))
            .into(),
        );
    }

    if filtered.is_empty() {
        if l.loading {
            rows.push(crate::components::controls::shimmer_skeleton_rows(4, 62.0, body_alpha));
        } else {
            rows.push(crate::components::controls::empty_state_card(
                crate::components::controls::EmptyStateKind::Leads,
                "leads.no_leads",
                None,
                Some(("leads.create_lead", Message::LeadOpenCreate)),
                body_alpha,
            ));
        }
    } else if l.kanban_view {
        let mut columns: Vec<Element<'a, Message>> = Vec::new();
        for stage in LEAD_STAGES {
            let is_hover = l.dragging_lead_id.is_some() && l.drag_over_stage == Some(stage);
            let mut col_items: Vec<Element<'a, Message>> = vec![
                row![
                    text(lead_stage_label(stage))
                        .size(11.5)
                        .font(FONT_BOLD)
                        .color(faded(rgb(0xf0ece8), body_alpha))
                        .width(Length::Fill),
                ]
                .into(),
            ];
            if is_hover {
                col_items.push(
                    container(
                        text("tasks.drag_drop_hint")
                            .size(10.0)
                            .font(FONT_SEMIBOLD)
                            .color(faded(rgb(0xd97757), body_alpha)),
                    )
                    .padding([6, 8])
                    .width(Length::Fill)
                    .style(bordered_surface_style(
                        faded(rgb(0xd97757), 0.14 * body_alpha),
                        faded(rgb(0xd97757), 0.70 * body_alpha),
                        6.0,
                        1.0,
                    ))
                    .into(),
                );
            }
            for item in filtered.iter().filter(|x| x.stage == stage) {
                let next_stage = match item.stage.as_str() {
                    "NEW" => Some("CONTACTED"),
                    "CONTACTED" => Some("QUALIFIED"),
                    "QUALIFIED" => Some("PROPOSAL"),
                    "PROPOSAL" => Some("WON"),
                    _ => None,
                };
                let is_dragging = l.dragging_lead_id == Some(item.id);
                let drag_handle = mouse_area(
                    container(
                        text("⋮⋮")
                            .size(11.0)
                            .font(FONT_BOLD)
                            .color(faded(if is_dragging { rgb(0xd97757) } else { rgb(0x898d91) }, body_alpha)),
                    )
                    .padding([1, 3]),
                )
                .on_press(Message::LeadDragStart(item.id))
                .interaction(if is_dragging {
                    iced::mouse::Interaction::Grabbing
                } else {
                    iced::mouse::Interaction::Grab
                });
                let mut card_col = column![
                    row![
                        drag_handle,
                        text(&item.title)
                            .size(11.0)
                            .font(FONT_SEMIBOLD)
                            .color(faded(rgb(0xf0ece8), body_alpha))
                            .width(Length::Fill),
                    ]
                    .spacing(6.0)
                    .align_y(Vertical::Center),
                    text(format_price(item.expected_value, &item.currency))
                        .size(10.0)
                        .font(FONT_SEMIBOLD)
                        .color(faded(rgb(0xd97757), body_alpha)),
                ]
                .spacing(4.0)
                .width(Length::Fill);
                if let Some(ns) = next_stage {
                    card_col = card_col.push(action_button(
                        "leads.advance_stage",
                        ButtonKind::Default,
                        24.0,
                        l.busy,
                        Message::LeadAdvanceStage(item.id, ns),
                        body_alpha,
                    ));
                }
                col_items.push(
                    container(card_col)
                        .padding([8, 10])
                        .width(Length::Fill)
                        .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 8.0, body_alpha))
                        .into(),
                );
            }
            let col_card = container(column(col_items).spacing(8.0).width(Length::Fill))
                .padding([10, 10])
                .width(Length::FillPortion(1))
                .style(if is_hover {
                    bordered_surface_style(
                        rgb(0x1f2226),
                        faded(rgb(0xd97757), 0.85 * body_alpha),
                        12.0,
                        body_alpha,
                    )
                } else {
                    bordered_surface_style(
                        rgb(0x1b1d20),
                        rgba(0xffffff1c),
                        12.0,
                        body_alpha,
                    )
                });
            let col_el: Element<'a, Message> = if l.dragging_lead_id.is_some() {
                mouse_area(col_card)
                    .on_enter(Message::LeadDragHover(Some(stage)))
                    .on_exit(Message::LeadDragHover(None))
                    .on_release(Message::LeadDragDrop(stage))
                    .into()
            } else {
                col_card.into()
            };
            columns.push(col_el);
        }
        rows.push(row(columns).spacing(10.0).width(Length::Fill).into());
    } else {
        for item in filtered {
            let checked = l.selected_ids.contains(&item.id);
            rows.push(lead_card(item, checked, l.busy, body_alpha));
        }
        crate::components::list_view::push_pagination(
            &mut rows,
            l.page,
            l.total_pages,
            l.total_elements,
            12,
            Message::LeadsPageSelected,
            body_alpha,
        );
    }

    let scroll = page_scroll(
        Page::Leads,
        column(crate::components::animation::stagger_items(rows, 2))
            .spacing(10.0)
            .width(Length::Fill),
        4.0,
        11.0_f32.min(pad),
        8.0,
        alpha,
    );

    at(wx, wy, ww, ph, paged_header_layout(header, scroll, pad, ww, ph))
}

/// Renders an individual lead card showing title, stage chip, contact metadata,
/// expected deal value, and stage-advance / convert-to-client / delete actions.
fn lead_card<'a>(item: &'a LeadEntry, selected: bool, busy: bool, alpha: f32) -> Element<'a, Message> {
    let mut meta_parts: Vec<String> = Vec::new();
    if let Some(c) = &item.company_name
        && !c.is_empty()
    {
        meta_parts.push(c.clone());
    }
    if let Some(c) = &item.contact_name
        && !c.is_empty()
    {
        meta_parts.push(c.clone());
    }
    if let Some(e) = &item.email
        && !e.is_empty()
    {
        meta_parts.push(e.clone());
    }
    if let Some(s) = &item.source
        && !s.is_empty()
    {
        meta_parts.push(format!("{}: {s}", crate::i18n::t("leads.source")));
    }

    let mut actions: Vec<Element<'a, Message>> = vec![
        container(action_button(
            if selected { "✓" } else { "☐" },
            if selected { ButtonKind::Primary } else { ButtonKind::Default },
            28.0,
            false,
            Message::LeadToggleSelect(item.id),
            alpha,
        ))
        .width(34.0)
        .into(),
    ];
    if let Some(next_stage) = next_lead_stage(&item.stage) {
        actions.push(
            container(action_button(
                "leads.next_stage",
                ButtonKind::Default,
                32.0,
                busy,
                Message::LeadAdvanceStage(item.id, next_stage),
                alpha,
            ))
            .width(126.0)
            .into(),
        );
    }
    if item.converted_client_id.is_none() {
        actions.push(
            container(action_button(
                "leads.convert_to_client",
                ButtonKind::Primary,
                32.0,
                busy,
                Message::LeadConvert(item.id),
                alpha,
            ))
            .width(114.0)
            .into(),
        );
    } else {
        actions.push(chip("leads.converted", rgb(0x8faf9a), alpha));
    }
    let val_str = format!("{:.2}", item.expected_value);
    let cur_str = if item.currency.is_empty() { "EUR" } else { &item.currency };
    let lead_ai_prompt = crate::i18n::tf(
        "ai.prompt_lead_outreach",
        &[&item.title, &item.stage, &val_str, cur_str],
    );
    actions.push(
        container(action_button(
            "ai.draft_email",
            ButtonKind::Default,
            32.0,
            busy,
            Message::AiDraftFromContext(lead_ai_prompt),
            alpha,
        ))
        .width(104.0)
        .into(),
    );
    actions.push(
        container(action_button(
            "common.delete",
            ButtonKind::Danger,
            32.0,
            busy,
            Message::LeadDelete(item.id),
            alpha,
        ))
        .width(92.0)
        .into(),
    );

    let price_str = format_price(item.expected_value, if item.currency.is_empty() { "EUR" } else { &item.currency });

    container(
        row![
            column![
                row![
                    text(&item.title)
                        .font(FONT_SEMIBOLD)
                        .size(13.0)
                        .color(faded(rgb(0xf0ece8), alpha)),
                    if let Some(next_stage) = next_lead_stage(&item.stage) {
                        Element::<'a, Message>::from(
                            iced::widget::button(chip(
                                lead_stage_label(&item.stage),
                                stage_color(&item.stage),
                                alpha,
                            ))
                            .padding(0.0)
                            .on_press_maybe((!busy).then_some(Message::LeadAdvanceStage(item.id, next_stage)))
                            .style(|_, _| iced::widget::button::Style {
                                background: None,
                                ..Default::default()
                            }),
                        )
                    } else {
                        chip(lead_stage_label(&item.stage), stage_color(&item.stage), alpha)
                    },
                ]
                .spacing(8.0)
                .align_y(Vertical::Center),
                text(meta_parts.join("  ·  "))
                    .font(FONT_LIGHT)
                    .size(10.5)
                    .color(faded(rgb(0x898d91), alpha)),
            ]
            .spacing(4.0)
            .width(Length::Fill),
            text(price_str)
                .font(FONT_BOLD)
                .size(13.0)
                .color(faded(rgb(0xd97757), alpha)),
            row(actions).spacing(6.0).align_y(Vertical::Center),
        ]
        .spacing(14.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
    )
    .padding(14.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x1f2226), rgba(0xffffff14), 12.0, alpha))
    .into()
}

/// Renders the animated create-lead modal dialog when open or fading out.
pub fn modal_view<'a>(l: &'a Leads, size: Size, now: Instant, shell_alpha: f32) -> Element<'a, Message> {
    let progress = l.create_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.01 {
        return space().into();
    }

    let field = |placeholder_key: &'static str, val: &'a str, on_in: fn(String) -> Message| {
        text_input(crate::i18n::t(placeholder_key), val)
            .font(FONT)
            .size(12)
            .padding(11.0)
            .on_input(on_in)
            .style(form_input_style(alpha))
            .width(Length::Fill)
    };

    let body = column![
        field("common.title", &l.form_title, Message::LeadFormTitle),
        row![
            field("leads.contact", &l.form_contact, Message::LeadFormContact),
            field("leads.company", &l.form_company, Message::LeadFormCompany),
        ]
        .spacing(10.0),
        row![
            field("common.email", &l.form_email, Message::LeadFormEmail),
            field("common.phone", &l.form_phone, Message::LeadFormPhone),
        ]
        .spacing(10.0),
        row![
            field("leads.source", &l.form_source, Message::LeadFormSource),
            field("leads.expected_value", &l.form_value, Message::LeadFormValue),
        ]
        .spacing(10.0),
        field("common.notes", &l.form_notes, Message::LeadFormNotes),
    ]
    .spacing(10.0)
    .width(Length::Fill)
    .into();

    let footer = row![
        container(action_button("common.cancel", ButtonKind::Default, 40.0, false, Message::LeadCloseCreate, alpha)).width(120.0),
        space().width(Length::Fill),
        container(action_button("common.create", ButtonKind::Primary, 40.0, l.busy, Message::LeadSubmitCreate, alpha)).width(136.0),
    ]
    .align_y(Vertical::Center)
    .width(Length::Fill)
    .into();

    modal_dialog(
        size,
        540.0,
        460.0,
        progress,
        shell_alpha,
        "leads.create_lead",
        Some(crate::i18n::t("leads.subtitle").to_string()),
        None,
        body,
        (!l.form_error.is_empty()).then_some(l.form_error.as_str()),
        footer,
        Message::LeadCloseCreate,
        Message::Noop,
    )
}
