//! Global `Ctrl+K` quick-search command palette and Client 360 timeline modal.
//!
//! Provides two mutually exclusive modal overlays:
//! - Quick CRM search (`open_search`), showing pinned favorites and up to 6
//!   recently visited items when the query is shorter than 2 characters, and
//!   live backend search results once 2+ characters are entered.
//! - Client 360 timeline (`open_timeline`), displaying deals, invoices, tasks,
//!   and manager notes for a specific client with an inline note composer.

use crate::components::animation::{any_animating, any_modal_visible, modal_anim};
use crate::components::controls::{
    action_button, chip, divider, modal_dialog, row_item_button_style, ButtonKind,
};
use crate::components::styles::{bordered_surface_style, form_input_style};
use crate::theme::{faded, rgb, rgba, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD};
use crate::Message;
use corevia_core::notifications::format_notification_date;
use corevia_core::platform::{
    localize_search_category, localize_timeline_kind, ClientTimelineEntry, GlobalSearchResult,
    UserPinEntry,
};
use iced::alignment::{Horizontal, Vertical};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::widget::text::LineHeight;
use crate::i18n::text;
use iced::widget::{button, column, container, row, space, text_input};
use iced::{Animation, Background, Border, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use std::time::Instant;

/// Widget ID used to programmatically focus the global search input on `Ctrl+K`.
pub const SEARCH_INPUT_ID: &str = "global-search-input";

const QUICK_ACTIONS: &[(&str, &str, &str)] = &[
    ("NEW_ORDER", "command_palette.act_new_order", "deal order create сделка заказ здзелка"),
    ("NEW_LEAD", "command_palette.act_new_lead", "lead pipeline лид воронка лід"),
    ("NEW_CLIENT", "command_palette.act_new_client", "client create клиент создать кліент"),
    ("NEW_TASK", "command_palette.act_new_task", "task todo задача задача"),
    ("OPEN_AI", "command_palette.act_open_ai", "ai assistant chat ии ассистент"),
    ("OPEN_DEBTORS", "command_palette.act_debtors", "debtors payments долги платежи даўгі"),
    ("OPEN_DOCUMENTS", "command_palette.act_documents", "documents invoices файлы документы дакументы"),
    ("OPEN_REPORTS", "command_palette.act_open_reports", "reports analytics charts отчёты аналитика справаздачы"),
    ("OPEN_PROFILE", "command_palette.act_open_profile", "profile account 2fa passkey профиль аккаунт профіль"),
    ("OPEN_SETTINGS", "command_palette.act_open_settings", "settings config настройки налады"),
    ("EXPORT_CLIENTS", "command_palette.act_export_clients", "export csv excel clients экспорт клиенты экспарт"),
    ("OPEN_TEMPLATES", "command_palette.act_templates", "templates docx xlsx email шаблоны письма"),
    ("OPEN_INVENTORY", "custom.tab_inventory", "inventory stock склад инвентарь"),
    ("OPEN_CURRENCY", "custom.tab_currency", "currency rates валюта курс"),
    ("OPEN_DEADLINES", "custom.tab_deadlines", "deadlines sla сроки дедлайны"),
    ("CREATE_BACKUP", "command_palette.act_backup", "backup dump db бэкап резервная копия"),
    ("SYNC_OFFLINE", "command_palette.act_sync_offline", "sync offline queue синхронизация очередь"),
    ("SWITCH_LANG", "command_palette.act_switch_lang", "language lang язык мова ru en be"),
    ("SHORTCUTS", "command_palette.act_shortcuts", "shortcuts hotkeys клавиши шорткаты"),
    ("LOCK_SCREEN", "command_palette.act_lock", "lock screen блокировка замок"),
    ("FOCUS_MODE", "command_palette.act_focus_mode", "focus zen sidebar фокус дзен боковая"),
    ("TOGGLE_THEME", "command_palette.act_toggle_theme", "theme dark light тема тэма"),
];

/// Crisp vector star glyph for pinning/favoriting Spotlight items.
struct StarGlyph {
    filled: bool,
    color: Color,
}

impl canvas::Program<Message> for StarGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let r_out = bounds.width.min(bounds.height) * 0.44;
        let r_in = r_out * 0.44;
        let star = Path::new(|b| {
            for i in 0..10 {
                let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * (std::f32::consts::PI / 5.0);
                let r = if i % 2 == 0 { r_out } else { r_in };
                let pt = Point::new(cx + angle.cos() * r, cy + angle.sin() * r);
                if i == 0 {
                    b.move_to(pt);
                } else {
                    b.line_to(pt);
                }
            }
            b.close();
        });
        if self.filled {
            frame.fill(&star, self.color);
        } else {
            frame.stroke(
                &star,
                Stroke::default()
                    .with_color(self.color)
                    .with_width(1.35)
                    .with_line_join(LineJoin::Round)
                    .with_line_cap(LineCap::Round),
            );
        }
        vec![frame.into_geometry()]
    }
}

fn star_icon<'a>(filled: bool, color: Color) -> Element<'a, Message> {
    Canvas::new(StarGlyph { filled, color })
        .width(14.0)
        .height(14.0)
        .into()
}

fn spotlight_row_style(
    selected: bool,
    alpha: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let accent = crate::theme::seasonal_accent_color();
        let bg = if selected {
            faded(accent, 0.16 * alpha)
        } else if hovered {
            faded(rgba(0xffffff0f), alpha)
        } else {
            faded(rgb(0x1b1d20), 0.72 * alpha)
        };
        let border_col = if selected {
            faded(accent, 0.55 * alpha)
        } else if hovered {
            faded(rgba(0xffffff26), alpha)
        } else {
            faded(rgba(0xffffff12), alpha)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: border_col,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..button::Style::default()
        }
    }
}

fn quick_action_btn<'a>(
    id: &'static str,
    i18n_key: &'static str,
    selected: bool,
    alpha: f32,
) -> Element<'a, Message> {
    action_button(
        i18n_key,
        if selected {
            ButtonKind::Primary
        } else {
            ButtonKind::Default
        },
        28.0,
        false,
        Message::PaletteQuickAction(id),
        alpha,
    )
}

/// State for the `Ctrl+K` command palette and the Client 360 timeline modal.
pub struct CommandPalette {
    /// Whether the quick-search palette is currently open.
    pub open: bool,
    /// Current search query entered into the palette input.
    pub query: String,
    /// Search hits returned by the backend for `query`.
    pub results: Vec<GlobalSearchResult>,
    /// Whether a global search request is currently running.
    pub loading: bool,
    /// Active keyboard highlight index for `↑`/`↓`/`Enter` Spotlight navigation.
    pub selected_idx: usize,
    /// User's pinned favorite CRM entities.
    pub pins: Vec<UserPinEntry>,
    /// Up to 6 most recently selected search results (most recent first).
    pub recents: Vec<GlobalSearchResult>,
    anim: Animation<bool>,

    /// Client ID whose 360 timeline modal is open (`None` when closed).
    pub timeline_client_id: Option<i64>,
    /// Display name of the client shown in the timeline modal header.
    pub timeline_client_name: String,
    /// Chronological timeline events (notes, deals, invoices, tasks) for the client.
    pub timeline_entries: Vec<ClientTimelineEntry>,
    /// Whether the client timeline is currently loading.
    pub timeline_loading: bool,
    /// Draft manager note text inside the timeline modal.
    pub note_input: String,
    /// Whether a note submission request is in flight.
    pub note_saving: bool,
    timeline_anim: Animation<bool>,
}

impl CommandPalette {
    /// Creates an empty `CommandPalette` with both modals closed.
    pub fn new() -> Self {
        Self {
            open: false,
            query: String::new(),
            results: Vec::new(),
            loading: false,
            selected_idx: 0,
            pins: Vec::new(),
            recents: Vec::new(),
            anim: modal_anim(),
            timeline_client_id: None,
            timeline_client_name: String::new(),
            timeline_entries: Vec::new(),
            timeline_loading: false,
            note_input: String::new(),
            note_saving: false,
            timeline_anim: modal_anim(),
        }
    }

    /// Resets all palette and timeline state back to defaults.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Returns `true` if `(entity_type, entity_id)` is present in `Self::pins`.
    pub fn is_pinned(&self, entity_type: &str, entity_id: &str) -> bool {
        self.pins
            .iter()
            .any(|p| p.entity_type.eq_ignore_ascii_case(entity_type) && p.entity_id == entity_id)
    }

    /// Deduplicates and prepends `item` to `Self::recents`, capping history at 6 entries.
    pub fn push_recent(&mut self, item: GlobalSearchResult) {
        self.recents
            .retain(|r| !(r.category == item.category && r.id == item.id));
        self.recents.insert(0, item);
        self.recents.truncate(6);
    }

    /// Opens the quick-search palette and closes any open client timeline modal.
    pub fn open_search(&mut self, now: Instant) {
        self.timeline_client_id = None;
        self.timeline_anim.go_mut(false, now);
        self.selected_idx = 0;
        self.open = true;
        self.anim.go_mut(true, now);
    }

    /// Returns the ordered list of keyboard-selectable Spotlight actions for the current query.
    fn selectable_messages(&self) -> Vec<Message> {
        let mut out = Vec::new();
        let trimmed = self.query.trim();
        if trimmed.starts_with('>') {
            let filter = trimmed.trim_start_matches('>').trim().to_lowercase();
            for &(id, key, keywords) in QUICK_ACTIONS {
                if filter.is_empty()
                    || crate::i18n::t(key).to_lowercase().contains(&filter)
                    || keywords.to_lowercase().contains(&filter)
                    || id.to_lowercase().contains(&filter)
                {
                    out.push(Message::PaletteQuickAction(id));
                }
            }
        } else if trimmed.len() < 2 {
            for pin in self.pins.iter().take(6) {
                out.push(Message::PinOpen(pin.clone()));
            }
            for rec in &self.recents {
                out.push(Message::GlobalSearchSelect(rec.clone()));
            }
            if out.is_empty() {
                for &(id, _, _) in QUICK_ACTIONS.iter().take(6) {
                    out.push(Message::PaletteQuickAction(id));
                }
            }
        } else {
            let q_lower = trimmed.to_lowercase();
            for &(id, _, _) in QUICK_ACTIONS
                .iter()
                .filter(|(_, key, kw)| {
                    crate::i18n::t(key).to_lowercase().contains(&q_lower)
                        || kw.contains(q_lower.as_str())
                })
                .take(5)
            {
                out.push(Message::PaletteQuickAction(id));
            }
            for res in &self.results {
                out.push(Message::GlobalSearchSelect(res.clone()));
            }
        }
        out
    }

    /// Moves the Spotlight keyboard highlight up or down with wrap-around.
    pub fn step_selection(&mut self, delta: isize) {
        let len = self.selectable_messages().len();
        if len == 0 {
            self.selected_idx = 0;
            return;
        }
        let cur = (self.selected_idx.min(len - 1)) as isize;
        self.selected_idx = (cur + delta).rem_euclid(len as isize) as usize;
    }

    /// Returns the `Message` for the currently highlighted Spotlight item (`Enter`).
    pub fn activate_selected(&self) -> Option<Message> {
        let list = self.selectable_messages();
        if list.is_empty() {
            return None;
        }
        let idx = self.selected_idx.min(list.len() - 1);
        list.into_iter().nth(idx)
    }

    /// Begins closing the quick-search palette.
    pub fn close_search(&mut self, now: Instant) {
        self.open = false;
        self.anim.go_mut(false, now);
    }

    /// Opens the Client 360 timeline modal for `client_id` and dismisses the search palette.
    pub fn open_timeline(&mut self, client_id: i64, client_name: String, now: Instant) {
        self.open = false;
        self.anim.go_mut(false, now);
        self.timeline_client_id = Some(client_id);
        self.timeline_client_name = client_name;
        self.timeline_entries.clear();
        self.timeline_loading = true;
        self.note_input.clear();
        self.timeline_anim.go_mut(true, now);
    }

    /// Begins closing the Client 360 timeline modal.
    pub fn close_timeline(&mut self, now: Instant) {
        self.timeline_client_id = None;
        self.timeline_anim.go_mut(false, now);
    }

    /// Returns `true` if either the search palette or timeline modal is open or animating out.
    pub fn modal_visible(&self, now: Instant) -> bool {
        any_modal_visible(
            &[
                (self.open, &self.anim),
                (self.timeline_client_id.is_some(), &self.timeline_anim),
            ],
            now,
        )
    }

    /// Dismisses the active palette or timeline modal on `Escape`, returning `true` if handled.
    pub fn handle_escape(&mut self, now: Instant) -> bool {
        if self.open {
            self.close_search(now);
            return true;
        }
        if self.timeline_client_id.is_some() {
            self.close_timeline(now);
            return true;
        }
        false
    }

    /// Returns `true` while either modal animation is in progress.
    pub fn animating(&self, now: Instant) -> bool {
        any_animating(&[&self.anim, &self.timeline_anim], now)
    }
}

/// Renders either the `Ctrl+K` quick-search modal or the Client 360 timeline modal
/// when active or animating out, returning an empty spacer otherwise.
pub fn modal_view<'a>(
    p: &'a CommandPalette,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let sp = p.anim.interpolate(0.0, 1.0, now);
    if p.open || sp > 0.01 {
        let alpha = sp * shell_alpha;
        let mut items: Vec<Element<'a, Message>> = vec![
            text_input(
                crate::i18n::t("command_palette.search_clients_deals_tasks_products_companies"),
                &p.query,
            )
            .id(SEARCH_INPUT_ID)
            .font(FONT)
            .size(12)
            .padding(12.0)
            .on_input(Message::GlobalSearchChanged)
            .on_submit(Message::GlobalSearchConfirm)
            .style(form_input_style(alpha))
            .into(),
        ];

        let mut nav_idx = 0usize;
        let sel_idx = p.selected_idx;

        if p.loading {
            items.push(
                crate::components::controls::shimmer_skeleton_rows(3, 44.0, alpha),
            );
        } else if p.query.trim().starts_with('>') {
            let filter = p.query.trim().trim_start_matches('>').trim().to_lowercase();
            let matched: Vec<Element<'a, Message>> = QUICK_ACTIONS
                .iter()
                .filter(|(id, key, keywords)| {
                    if filter.is_empty() {
                        return true;
                    }
                    let label = crate::i18n::t(key).to_lowercase();
                    label.contains(&filter)
                        || keywords.to_lowercase().contains(&filter)
                        || id.to_lowercase().contains(&filter)
                })
                .map(|(id, key, _)| {
                    let is_sel = nav_idx == sel_idx;
                    nav_idx += 1;
                    quick_action_btn(id, key, is_sel, alpha)
                })
                .collect();
            items.push(
                text("command_palette.quick_actions")
                    .font(FONT_SEMIBOLD)
                    .size(9.5)
                    .color(faded(rgb(0xd97757), alpha))
                    .into(),
            );
            items.push(row(matched).spacing(6.0).wrap().into());
        } else if p.query.trim().len() < 2 {
            let has_nav_rows = !p.pins.is_empty() || !p.recents.is_empty();
            items.push(
                text("command_palette.quick_actions")
                    .font(FONT_SEMIBOLD)
                    .size(9.5)
                    .color(faded(rgb(0xd97757), alpha))
                    .into(),
            );
            items.push(
                row(QUICK_ACTIONS
                    .iter()
                    .enumerate()
                    .map(|(i, (id, key, _))| {
                        let is_sel = !has_nav_rows && i < 6 && i == sel_idx;
                        quick_action_btn(id, key, is_sel, alpha)
                    })
                    .collect::<Vec<_>>())
                .spacing(6.0)
                .wrap()
                .into(),
            );
            if !p.pins.is_empty() {
                items.push(
                    text("common.favorites")
                        .font(FONT_SEMIBOLD)
                        .size(9.5)
                        .color(faded(rgb(0xd9a857), alpha))
                        .into(),
                );
                for pin in p.pins.iter().take(6) {
                    let is_sel = nav_idx == sel_idx;
                    nav_idx += 1;
                    items.push(
                        row![
                            button(
                                row![
                                    chip(
                                        localize_search_category(&pin.entity_type),
                                        rgb(0xd9a857),
                                        alpha
                                    ),
                                    column![
                                        text(&pin.title)
                                            .font(FONT_SEMIBOLD)
                                            .size(11.0)
                                            .color(faded(rgb(0xf0ece8), alpha)),
                                        text(&pin.subtitle)
                                            .font(FONT_LIGHT)
                                            .size(9.5)
                                            .color(faded(rgb(0x898d91), alpha)),
                                    ]
                                    .spacing(2.0)
                                    .width(Length::Fill),
                                ]
                                .spacing(10.0)
                                .align_y(Vertical::Center),
                            )
                            .padding(9.0)
                            .width(Length::Fill)
                            .on_press(Message::PinOpen(pin.clone()))
                            .style(spotlight_row_style(is_sel, alpha)),
                            button(
                                container(star_icon(true, faded(rgb(0xd9a857), alpha)))
                                    .align_x(Horizontal::Center)
                                    .align_y(Vertical::Center),
                            )
                            .padding(9.0)
                            .on_press(Message::PinToggle {
                                entity_type: pin.entity_type.clone(),
                                entity_id: pin.entity_id.clone(),
                                title: pin.title.clone(),
                                subtitle: pin.subtitle.clone(),
                            })
                            .style(row_item_button_style(true, alpha)),
                        ]
                        .spacing(6.0)
                        .align_y(Vertical::Center)
                        .into(),
                    );
                }
            }
            if !p.recents.is_empty() {
                items.push(
                    text("command_palette.recents")
                        .font(FONT_SEMIBOLD)
                        .size(9.5)
                        .color(faded(rgb(0x7fa8d1), alpha))
                        .into(),
                );
                for rec in &p.recents {
                    let is_sel = nav_idx == sel_idx;
                    nav_idx += 1;
                    items.push(
                        button(
                            row![
                                chip(
                                    localize_search_category(&rec.category),
                                    rgb(0x7fa8d1),
                                    alpha
                                ),
                                text(&rec.title)
                                    .font(FONT_MEDIUM)
                                    .size(11.0)
                                    .color(faded(rgb(0xf0ece8), alpha))
                                    .width(Length::Fill),
                                text("common.open")
                                    .font(FONT_LIGHT)
                                    .size(9.5)
                                    .color(faded(rgb(0x898d91), alpha)),
                            ]
                            .spacing(10.0)
                            .align_y(Vertical::Center),
                        )
                        .padding(9.0)
                        .width(Length::Fill)
                        .on_press(Message::GlobalSearchSelect(rec.clone()))
                        .style(spotlight_row_style(is_sel, alpha))
                        .into(),
                    );
                }
            }
            if p.pins.is_empty() && p.recents.is_empty() {
                items.push(
                    text("command_palette.type_at_least_2_characters_to_search_esc_to_clos")
                        .font(FONT_LIGHT)
                        .size(10.5)
                        .color(faded(rgb(0x898d91), alpha))
                        .into(),
                );
            }
        } else {
            let q_lower = p.query.trim().to_lowercase();
            let matched_actions: Vec<_> = QUICK_ACTIONS
                .iter()
                .filter(|(_, key, kw)| {
                    crate::i18n::t(key).to_lowercase().contains(&q_lower)
                        || kw.contains(q_lower.as_str())
                })
                .collect();

            if !matched_actions.is_empty() {
                items.push(
                    text("command_palette.quick_actions")
                        .font(FONT_SEMIBOLD)
                        .size(9.5)
                        .color(faded(rgb(0xd97757), alpha))
                        .into(),
                );
                items.push(
                    row(matched_actions
                        .into_iter()
                        .take(5)
                        .map(|(id, key, _)| {
                            let is_sel = nav_idx == sel_idx;
                            nav_idx += 1;
                            quick_action_btn(id, key, is_sel, alpha)
                        })
                        .collect::<Vec<_>>())
                    .spacing(6.0)
                    .into(),
                );
            }

            if p.results.is_empty() {
                if items.len() <= 1 {
                    items.push(
                        crate::components::controls::empty_state_card(
                            crate::components::controls::EmptyStateKind::Search,
                            "command_palette.nothing_found",
                            None,
                            None,
                            alpha,
                        ),
                    );
                }
            } else {
            for res in &p.results {
                let is_sel = nav_idx == sel_idx;
                nav_idx += 1;
                let accent = match res.category.as_str() {
                    "CLIENT" => rgb(0x8faf9a),
                    "ORDER" => rgb(0xd97757),
                    "TASK" => rgb(0x7fa8d1),
                    _ => rgb(0xd9a857),
                };
                let pinned = p.is_pinned(&res.category, &res.id);
                items.push(
                    row![
                        button(
                            row![
                                chip(localize_search_category(&res.category), accent, alpha),
                                column![
                                    text(&res.title)
                                        .font(FONT_SEMIBOLD)
                                        .size(11.5)
                                        .color(faded(rgb(0xf0ece8), alpha)),
                                    text(&res.subtitle)
                                        .font(FONT_LIGHT)
                                        .size(9.5)
                                        .color(faded(rgb(0x898d91), alpha)),
                                ]
                                .spacing(2.0)
                                .width(Length::Fill),
                                text("command_palette.go_to")
                                    .font(FONT_MEDIUM)
                                    .size(10.0)
                                    .color(faded(rgb(0xd97757), alpha)),
                            ]
                            .spacing(10.0)
                            .align_y(Vertical::Center),
                        )
                        .padding(10.0)
                        .width(Length::Fill)
                        .on_press(Message::GlobalSearchSelect(res.clone()))
                        .style(spotlight_row_style(is_sel, alpha)),
                        button(
                            container(star_icon(
                                pinned,
                                faded(if pinned { rgb(0xd9a857) } else { rgb(0x898d91) }, alpha),
                            ))
                            .align_x(Horizontal::Center)
                            .align_y(Vertical::Center),
                        )
                        .padding(10.0)
                        .on_press(Message::PinToggle {
                            entity_type: res.category.clone(),
                            entity_id: res.id.clone(),
                            title: res.title.clone(),
                            subtitle: res.subtitle.clone(),
                        })
                        .style(row_item_button_style(true, alpha)),
                    ]
                    .spacing(6.0)
                    .align_y(Vertical::Center)
                    .into(),
                );
            }
            }
        }

        let footer = row![
            text("command_palette.tip_press_ctrl_k_from_any_page")
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x898d91), alpha)),
            space().width(Length::Fill),
            container(action_button(
                "common.close",
                ButtonKind::Default,
                38.0,
                false,
                Message::GlobalSearchClose,
                alpha,
            ))
            .width(112.0),
        ]
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into();

        return modal_dialog(
            size,
            620.0,
            520.0,
            sp,
            shell_alpha,
            "command_palette.quick_crm_search",
            Some(crate::i18n::t("command_palette.jump_instantly_to_clients_deals_tasks_and_produc").to_string()),
            Some(chip("Ctrl+K", rgb(0xd97757), alpha)),
            column(items).spacing(8.0).width(Length::Fill).into(),
            None,
            footer,
            Message::GlobalSearchClose,
            Message::Noop,
        );
    }

    let tp = p.timeline_anim.interpolate(0.0, 1.0, now);
    if p.timeline_client_id.is_some() || tp > 0.01 {
        let alpha = tp * shell_alpha;
        let can_add = !p.note_saving && !p.note_input.trim().is_empty();
        let mut items: Vec<Element<'a, Message>> = vec![
            row![
                container(
                    text_input(crate::i18n::t("command_palette.add_a_note_about_this_client"), &p.note_input)
                        .font(FONT)
                        .size(11.5)
                        .padding(10.0)
                        .on_input(Message::ClientNoteInputChanged)
                        .on_submit(Message::ClientNoteSubmit)
                        .style(form_input_style(alpha)),
                )
                .width(Length::Fill),
                container(action_button(
                    if p.note_saving { "..." } else { "common.add" },
                    ButtonKind::Primary,
                    38.0,
                    !can_add,
                    Message::ClientNoteSubmit,
                    alpha,
                ))
                .width(116.0),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center)
            .into(),
            divider(rgba(0xffffff14), alpha),
        ];

        if p.timeline_loading {
            items.push(
                text("command_palette.loading_client_timeline")
                    .font(FONT_LIGHT)
                    .size(11.0)
                    .color(faded(rgb(0x898d91), alpha))
                    .into(),
            );
        } else if p.timeline_entries.is_empty() {
            items.push(
                text("command_palette.no_timeline_events_yet")
                    .font(FONT_LIGHT)
                    .size(11.0)
                    .color(faded(rgb(0x898d91), alpha))
                    .into(),
            );
        } else {
            for e in &p.timeline_entries {
                let accent = match e.kind.as_str() {
                    "NOTE" => rgb(0xd97757),
                    "ORDER" => rgb(0x8faf9a),
                    "INVOICE" => rgb(0xd9a857),
                    _ => rgb(0x7fa8d1),
                };
                items.push(
                    container(
                        column![
                            row![
                                chip(localize_timeline_kind(&e.kind), accent, alpha),
                                text(&e.title)
                                    .font(FONT_BOLD)
                                    .size(11.0)
                                    .color(faded(rgb(0xf0ece8), alpha)),
                                space().width(Length::Fill),
                                text(format_notification_date(&e.timestamp))
                                    .font(FONT_LIGHT)
                                    .size(9.5)
                                    .color(faded(rgb(0x898d91), alpha)),
                            ]
                            .spacing(8.0)
                            .align_y(Vertical::Center),
                            text(&e.details)
                                .font(FONT)
                                .size(10.5)
                                .line_height(LineHeight::Relative(1.4))
                                .color(faded(rgb(0xc8c4bf), alpha)),
                        ]
                        .spacing(5.0)
                        .width(Length::Fill),
                    )
                    .padding(11.0)
                    .width(Length::Fill)
                    .style(bordered_surface_style(
                        rgba(0xffffff06),
                        rgba(0xffffff14),
                        10.0,
                        alpha,
                    ))
                    .into(),
                );
            }
        }

        let footer = row![
            space().width(Length::Fill),
            container(action_button(
                "common.close",
                ButtonKind::Default,
                38.0,
                false,
                Message::ClientTimelineClose,
                alpha,
            ))
            .width(120.0),
        ]
        .width(Length::Fill)
        .into();

        return modal_dialog(
            size,
            680.0,
            580.0,
            tp,
            shell_alpha,
            format!("{} · {}", crate::i18n::t("command_palette.360_timeline"), p.timeline_client_name),
            Some(crate::i18n::t("command_palette.deals_invoices_tasks_and_manager_notes_for_this").to_string()),
            Some(chip(
                format!("{}", p.timeline_entries.len()),
                rgb(0xd97757),
                alpha,
            )),
            column(items).spacing(8.0).width(Length::Fill).into(),
            None,
            footer,
            Message::ClientTimelineClose,
            Message::Noop,
        );
    }

    space().into()
}
