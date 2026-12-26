//! Task board and task management view.
//!
//! Supports switching between a 3-column Kanban layout (`To Do`, `In Progress`,
//! `Overdue`) and a time-bucketed layout (`Active`, `Later`, `Overdue`), with
//! instant search/field filtering, quick status transitions (`Start`, `Pending`,
//! `Done`), and three stacked modals for inspecting/commenting on a task,
//! creating a new task with date-time calendar picking, and reassigning owners.
//!
//! # Caching & Pickers
//! - `TasksFilterCache` memoizes filtered task indices across `active`,
//!   `upcoming`, and `overdue` buckets keyed by `data_version`, search text, and
//!   `TaskSearchField`.
//! - Only one anchored dropdown/calendar picker (`TaskPickerId`) can be open
//!   at a time (`open_picker`).

use crate::views::shell::Page;
use crate::components::controls::{
    action_button, anchored_popup, page_scroll, chevron_icon, chip, divider,
    dropdown_menu, dropdown_option, dropdown_trigger, field_caption, form_field, highlighted_text,
    interactive_card, modal_dialog, person_avatar, search_box, ButtonKind,
};
use crate::theme::{at, faded, label, rgb, rgba, spaced, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD};
use crate::Message;
use corevia_core::avatar::AVATAR_PIXEL_SIZE;
use corevia_core::tasks::{
    current_year_month, format_due, priority_text,
    status_text, task_matches, CommentEntry, CreateTaskInput, OrderOption, PersonOption,
    TaskBoard, TaskDetail, TaskEntry, TaskSearchField, PRIORITIES,
};
use iced::alignment::{Horizontal, Vertical};
use crate::i18n::text;
use iced::widget::{button, column, container, image, mouse_area, row, space};
use iced::{Animation, Background, Border, Color, Element, Length, Padding, Size};
use std::collections::HashMap;
use std::time::Instant;

/// Visual layout mode for the Tasks workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskViewMode {
    Kanban,
    List,
    Calendar,
}

/// Identifies which anchored dropdown or calendar popup is currently open across
/// the task detail, create, and reassign modals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskPickerId {
    /// Priority selector inside the task detail modal.
    ViewPriority,
    /// Deal/order selector inside the task creation modal.
    CreateOrder,
    /// Assignee selector inside the task creation modal.
    CreateAssignee,
    /// Priority selector inside the task creation modal.
    CreatePriority,
    /// Date/time calendar popup inside the task creation modal.
    CreateDue,
    /// New assignee selector inside the reassign modal.
    ReassignUser,
}

/// State container for the Tasks board, search filters, cached avatars, and
/// view/create/reassign modals.
pub struct Tasks {
    pub board: TaskBoard,
    pub loading: bool,
    pub search_text: String,
    pub search_field: TaskSearchField,
    pub field_dropdown_open: bool,

    pub people: Vec<PersonOption>,
    pub avatars: HashMap<String, image::Handle>,
    pub orders: Vec<OrderOption>,

    pub view_open: bool,
    view_anim: Animation<bool>,
    pub detail: TaskDetail,
    pub comments: Vec<CommentEntry>,
    pub comments_loading: bool,
    pub view_busy: bool,
    pub view_error: String,
    pub comment_text: String,

    pub create_open: bool,
    create_anim: Animation<bool>,
    pub create_busy: bool,
    pub create_error: String,
    pub create_title: String,
    pub create_description: String,
    pub create_order_id: String,
    pub create_order_title: String,
    pub create_assignee_id: String,
    pub create_assignee_title: String,
    pub create_priority_id: String,
    pub create_due: String,

    pub cal_year: i32,
    pub cal_month: u32,
    pub cal_day: u32,
    pub cal_hour: u32,
    pub cal_minute: u32,

    pub reassign_open: bool,
    reassign_anim: Animation<bool>,
    pub reassign_busy: bool,
    pub reassign_error: String,
    pub reassign_user_id: String,
    pub reassign_user_title: String,

    pub open_picker: Option<TaskPickerId>,
    pub view_mode: TaskViewMode,
    pub board_cal_year: i32,
    pub board_cal_month: u32,
    pub board_cal_selected_day: Option<u32>,
    pub selected_ids: std::collections::HashSet<String>,
    pub saved_presets: Vec<(String, String)>,
    pub dragging_task_id: Option<String>,
    pub drag_over_status: Option<&'static str>,
    pub check_anims: HashMap<String, Animation<bool>>,
    view_mode_anim: Animation<bool>,
    data_version: u64,
    filter_cache: std::cell::RefCell<TasksFilterCache>,
}

/// Memoized filtered indices for the `active`, `upcoming`, and `overdue` task buckets.
struct TasksFilterCache {
    version: u64,
    search: String,
    query_lower: String,
    field: TaskSearchField,
    active_indices: Vec<usize>,
    upcoming_indices: Vec<usize>,
    overdue_indices: Vec<usize>,
}

impl Default for TasksFilterCache {
    fn default() -> Self {
        Self {
            version: u64::MAX,
            search: String::new(),
            query_lower: String::new(),
            field: TaskSearchField::All,
            active_indices: Vec::new(),
            upcoming_indices: Vec::new(),
            overdue_indices: Vec::new(),
        }
    }
}

use crate::components::animation::modal_anim;

impl Tasks {
    /// Creates a `Tasks` state initialized in Kanban mode with `"NORMAL"`
    /// default priority and the current year/month for the due-date picker.
    pub fn new() -> Self {
        let (year, month) = current_year_month();

        Self {
            board: TaskBoard::default(),
            loading: false,
            search_text: String::new(),
            search_field: TaskSearchField::All,
            field_dropdown_open: false,

            people: Vec::new(),
            avatars: HashMap::new(),
            orders: Vec::new(),

            view_open: false,
            view_anim: modal_anim(),
            detail: TaskDetail::default(),
            comments: Vec::new(),
            comments_loading: false,
            view_busy: false,
            view_error: String::new(),
            comment_text: String::new(),

            create_open: false,
            create_anim: modal_anim(),
            create_busy: false,
            create_error: String::new(),
            create_title: String::new(),
            create_description: String::new(),
            create_order_id: String::new(),
            create_order_title: String::new(),
            create_assignee_id: String::new(),
            create_assignee_title: String::new(),
            create_priority_id: "NORMAL".to_string(),
            create_due: String::new(),

            cal_year: year,
            cal_month: month,
            cal_day: 0,
            cal_hour: 12,
            cal_minute: 0,

            reassign_open: false,
            reassign_anim: modal_anim(),
            reassign_busy: false,
            reassign_error: String::new(),
            reassign_user_id: String::new(),
            reassign_user_title: String::new(),

            open_picker: None,
            view_mode: TaskViewMode::Kanban,
            board_cal_year: year,
            board_cal_month: month,
            board_cal_selected_day: corevia_core::payments::parse_iso_date(&corevia_core::payments::today_iso())
                .map(|(_, _, d)| d),
            selected_ids: std::collections::HashSet::new(),
            saved_presets: Vec::new(),
            dragging_task_id: None,
            drag_over_status: None,
            check_anims: HashMap::new(),
            view_mode_anim: crate::components::animation::subtab_anim(),
            data_version: 0,
            filter_cache: std::cell::RefCell::new(TasksFilterCache::default()),
        }
    }

    /// Replaces the task board data and bumps `data_version` to invalidate `TasksFilterCache`.
    pub fn apply_board(&mut self, board: TaskBoard) {
        self.board = board;
        self.data_version = self.data_version.wrapping_add(1);
    }

    /// Resets all task board data, caches, and modal states back to defaults.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Opens the task detail modal for `detail`, clearing any stale comments and
    /// triggering async comment loading.
    pub fn open_view(&mut self, detail: TaskDetail, now: Instant) {
        self.detail = detail;
        self.view_error.clear();
        self.comment_text.clear();
        self.comments.clear();
        self.comments_loading = true;
        self.view_busy = false;
        self.open_picker = None;
        self.view_open = true;
        self.view_anim.go_mut(true, now);
    }

    /// Closes the task detail modal along with any nested reassign modal or picker.
    pub fn close_view(&mut self, now: Instant) {
        self.view_open = false;
        self.reassign_open = false;
        self.open_picker = None;
        self.view_anim.go_mut(false, now);
        self.reassign_anim.go_mut(false, now);
    }

    /// Resets creation form fields and calendar state (defaulting time to `12:00`
    /// and priority to `"NORMAL"`) and opens the task creation modal.
    pub fn open_create(&mut self, now: Instant) {
        let (year, month) = current_year_month();
        self.create_title.clear();
        self.create_description.clear();
        self.create_order_id.clear();
        self.create_order_title.clear();
        self.create_assignee_id.clear();
        self.create_assignee_title.clear();
        self.create_priority_id = "NORMAL".to_string();
        self.create_due.clear();
        self.cal_year = year;
        self.cal_month = month;
        self.cal_day = 0;
        self.cal_hour = 12;
        self.cal_minute = 0;
        self.create_error.clear();
        self.create_busy = false;
        self.open_picker = None;
        self.create_open = true;
        self.create_anim.go_mut(true, now);
    }

    /// Closes the task creation modal and clears `open_picker`.
    pub fn close_create(&mut self, now: Instant) {
        self.create_open = false;
        self.open_picker = None;
        self.create_anim.go_mut(false, now);
    }

    /// Opens the reassign-task modal with an empty assignee selection.
    pub fn open_reassign(&mut self, now: Instant) {
        self.reassign_user_id.clear();
        self.reassign_user_title.clear();
        self.reassign_error.clear();
        self.reassign_busy = false;
        self.open_picker = None;
        self.reassign_open = true;
        self.reassign_anim.go_mut(true, now);
    }

    /// Closes the reassign-task modal and clears its user picker if active.
    pub fn close_reassign(&mut self, now: Instant) {
        self.reassign_open = false;
        if self.open_picker == Some(TaskPickerId::ReassignUser) {
            self.open_picker = None;
        }
        self.reassign_anim.go_mut(false, now);
    }

    /// Toggles `picker`, ensuring at most one anchored picker is open at a time.
    pub fn toggle_picker(&mut self, picker: TaskPickerId) {
        self.open_picker = if self.open_picker == Some(picker) {
            None
        } else {
            Some(picker)
        };
    }

    /// Caches an RGBA avatar image handle for person `id`.
    pub fn set_avatar(&mut self, id: String, rgba: Vec<u8>) {
        self.avatars.insert(
            id,
            image::Handle::from_rgba(AVATAR_PIXEL_SIZE, AVATAR_PIXEL_SIZE, rgba),
        );
    }

    /// Returns `true` if any of the view, create, or reassign modals is open or fading out.
    pub fn modal_visible(&self, now: Instant) -> bool {
        crate::components::animation::any_modal_visible(
            &[
                (self.view_open, &self.view_anim),
                (self.create_open, &self.create_anim),
                (self.reassign_open, &self.reassign_anim),
            ],
            now,
        )
    }

    /// Handles `Escape` by closing the topmost modal or toolbar dropdown.
    ///
    /// Returns `true` if a layer was closed.
    pub fn handle_escape(&mut self, now: Instant) -> bool {
        if self.reassign_open {
            self.close_reassign(now);
            return true;
        }
        if self.create_open {
            self.close_create(now);
            return true;
        }
        if self.view_open {
            self.close_view(now);
            return true;
        }
        if self.field_dropdown_open {
            self.field_dropdown_open = false;
            return true;
        }
        false
    }

    /// Toggles between Kanban and Bucket list view with a horizontal micro-glide animation.
    pub fn toggle_kanban(&mut self, now: Instant) {
        self.view_mode = match self.view_mode {
            TaskViewMode::Kanban => TaskViewMode::List,
            TaskViewMode::List => TaskViewMode::Calendar,
            TaskViewMode::Calendar => TaskViewMode::Kanban,
        };
        crate::components::animation::trigger_subtab_anim(&mut self.view_mode_anim, now);
    }

    pub fn board_cal_step_month(&mut self, delta: i32) {
        let mut d = self.board_cal_selected_day.unwrap_or(1);
        crate::components::calendar::step_month(
            &mut self.board_cal_year,
            &mut self.board_cal_month,
            &mut d,
            delta,
        );
        self.board_cal_selected_day = None;
    }

    pub fn board_cal_jump_today(&mut self) {
        let today = corevia_core::payments::today_iso();
        if let Some((y, m, d)) = corevia_core::payments::parse_iso_date(&today) {
            self.board_cal_year = y;
            self.board_cal_month = m;
            self.board_cal_selected_day = Some(d);
        } else {
            let (y, m) = current_year_month();
            self.board_cal_year = y;
            self.board_cal_month = m;
            self.board_cal_selected_day = None;
        }
    }

    pub fn board_cal_toggle_day(&mut self, day: u32) {
        if self.board_cal_selected_day == Some(day) {
            self.board_cal_selected_day = None;
        } else {
            self.board_cal_selected_day = Some(day);
        }
    }

    /// Triggers a smooth animated fill + checkmark transition for `task_id`'s circular checkbox.
    pub fn animate_check(&mut self, task_id: &str, done: bool, now: Instant) {
        let entry = self
            .check_anims
            .entry(task_id.to_string())
            .or_insert_with(|| {
                Animation::new(!done)
                    .easing(iced::animation::Easing::EaseOutBack)
                    .duration(std::time::Duration::from_millis(320))
            });
        entry.go_mut(done, now);
    }

    /// Returns the animated completion progress (`0.0..=1.0`) for `task_id`'s circular checkbox.
    pub fn check_progress(&self, task_id: &str, is_done: bool, now: Instant) -> f32 {
        if let Some(anim) = self.check_anims.get(task_id) {
            anim.interpolate(0.0_f32, 1.0_f32, now)
        } else if is_done {
            1.0
        } else {
            0.0
        }
    }

    /// Returns `true` while any task modal, view-mode, or circle-checkbox animation is running.
    pub fn animating(&self, now: Instant) -> bool {
        crate::components::animation::any_animating(
            &[
                &self.view_anim,
                &self.create_anim,
                &self.reassign_anim,
                &self.view_mode_anim,
            ],
            now,
        ) || self.check_anims.values().any(|a| a.is_animating(now))
    }

    /// Confirms the selected calendar date and time (`YYYY-MM-DDTHH:MM`) into
    /// `create_due` and closes the calendar picker when a day (`cal_day > 0`) is chosen.
    pub fn cal_confirm(&mut self) {
        if self.cal_day > 0 {
            self.create_due = format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}",
                self.cal_year, self.cal_month, self.cal_day, self.cal_hour, self.cal_minute
            );
            self.open_picker = None;
        }
    }

    /// Formats the selected due date/time (`DD.MM.YYYY HH:MM`), or a localized
    /// `"not specified"` placeholder when `cal_day == 0`.
    pub fn due_display(&self) -> String {
        if self.cal_day == 0 {
            crate::i18n::t("common.not_specified").to_string()
        } else {
            format!(
                "{:02}.{:02}.{:04} {:02}:{:02}",
                self.cal_day, self.cal_month, self.cal_year, self.cal_hour, self.cal_minute
            )
        }
    }

    /// Collects the task creation form inputs into a `CreateTaskInput` payload.
    pub fn create_input(&self) -> CreateTaskInput {
        CreateTaskInput {
            title: self.create_title.clone(),
            description: self.create_description.clone(),
            order_id: self.create_order_id.clone(),
            assignee_id: self.create_assignee_id.clone(),
            priority: self.create_priority_id.clone(),
            due_date: self.create_due.clone(),
        }
    }
}

crate::components::calendar::impl_calendar_nav!(Tasks);

fn status_color(status: &str) -> Color {
    match status {
        "IN_PROGRESS" => rgb(0x7fa8d1),
        "CANCELLED" => rgb(0x7d8286),
        "COMPLETED" | "DONE" => rgb(0x8faf9a),
        _ => rgb(0xa8a39e),
    }
}

fn priority_color(priority: &str) -> Color {
    match priority {
        "URGENT" => rgb(0xe18b79),
        "HIGH" => rgb(0xd8b16d),
        "LOW" => rgb(0x8faf9a),
        _ => rgb(0xa8a39e),
    }
}

/// Renders a task card with search highlighting, status/priority/overdue chips,
/// assignee, due date, and one-click quick status transition buttons.
#[allow(clippy::too_many_arguments)]
fn task_card<'a>(
    task: &'a TaskEntry,
    query_lower: &str,
    search_field: TaskSearchField,
    overdue: bool,
    selected: bool,
    dragging: bool,
    check_progress: f32,
    alpha: f32,
) -> Element<'a, Message> {
    let hl_title = matches!(search_field, TaskSearchField::All | TaskSearchField::Title);
    let hl_order = matches!(search_field, TaskSearchField::All | TaskSearchField::Order);
    let hl_client = matches!(search_field, TaskSearchField::All | TaskSearchField::Client);
    let hl_desc = matches!(
        search_field,
        TaskSearchField::All | TaskSearchField::Description
    );
    let hl_assignee = matches!(
        search_field,
        TaskSearchField::All | TaskSearchField::Assignee
    );

    let title = if task.title.is_empty() {
        "common.untitled"
    } else {
        task.title.as_str()
    };
    let order = if task.order_number.is_empty() {
        "tasks.no_deal_specified"
    } else {
        task.order_number.as_str()
    };
    let client = if task.client_name.is_empty() {
        "common.no_client_specified"
    } else {
        task.client_name.as_str()
    };
    let assignee = if task.assignee.is_empty() {
        "common.unassigned"
    } else {
        task.assignee.as_str()
    };
    let due = format_due(&task.due_date);

    let select_btn = button(
        label(
            if selected { "✓" } else { "" },
            10.5,
            faded(if selected { rgb(0x181a1d) } else { rgb(0x898d91) }, alpha),
        )
        .font(FONT_BOLD)
        .align_x(Horizontal::Center),
    )
    .width(20.0)
    .height(20.0)
    .padding(0)
    .on_press(Message::TaskToggleSelect(task.id.clone()))
    .style(move |_, _| button::Style {
        background: Some(Background::Color(faded(
            if selected { rgb(0xd97757) } else { rgb(0x1f2226) },
            alpha,
        ))),
        border: Border {
            color: faded(
                if selected { rgb(0xd97757) } else { rgba(0xffffff30) },
                alpha,
            ),
            width: 1.0,
            radius: 5.0.into(),
        },
        ..button::Style::default()
    });

    let drag_handle = mouse_area(
        container(label("⋮⋮", 11.5, faded(if dragging { rgb(0xd97757) } else { rgb(0x898d91) }, alpha)).font(FONT_BOLD))
            .padding(Padding {
                top: 1.0,
                bottom: 1.0,
                left: 3.0,
                right: 3.0,
            }),
    )
    .on_press(Message::TaskDragStart(task.id.clone()))
    .interaction(if dragging {
        iced::mouse::Interaction::Grabbing
    } else {
        iced::mouse::Interaction::Grab
    });

    let is_done = matches!(task.status.as_str(), "COMPLETED" | "DONE");
    let circle_check = crate::components::controls::animated_circle_checkbox(
        check_progress,
        priority_color(&task.priority),
        Message::TaskQuickStatus(
            task.id.clone(),
            if is_done { "TODO" } else { "COMPLETED" }.to_string(),
        ),
        alpha,
    );

    let body = column![
        row![
            drag_handle,
            circle_check,
            container(highlighted_text(
                title,
                query_lower,
                hl_title && !task.title.is_empty(),
                12.0,
                if is_done { rgb(0x898d91) } else { rgb(0xf5f2ee) },
                alpha,
            ))
            .width(Length::Fill)
            .height(22.0)
            .align_y(Vertical::Center),
            select_btn,
        ]
        .spacing(8.0)
        .align_y(Vertical::Center)
        .height(24.0)
        .width(Length::Fill),
        container(highlighted_text(
            order,
            query_lower,
            hl_order && !task.order_number.is_empty(),
            10.0,
            rgb(0xa0a3a5),
            alpha,
        ))
        .width(Length::Fill)
        .height(16.0)
        .align_y(Vertical::Center),
        container(highlighted_text(
            client,
            query_lower,
            hl_client && !task.client_name.is_empty(),
            10.0,
            rgb(0xa0a3a5),
            alpha,
        ))
        .width(Length::Fill)
        .height(16.0)
        .align_y(Vertical::Center),
        container(highlighted_text(
            task.description.as_str(),
            query_lower,
            hl_desc,
            10.0,
            rgb(0x7d8286),
            alpha,
        ))
        .width(Length::Fill)
        .height(16.0)
        .align_y(Vertical::Center),
        row![
            chip(
                priority_text(&task.priority),
                priority_color(&task.priority),
                alpha
            ),
            if overdue {
                chip("common.overdue_2", rgb(0xe18b79), alpha)
            } else {
                space().width(0.0).into()
            },
        ]
        .spacing(6.0)
        .height(22.0)
        .width(Length::Fill),
        row![
            container(highlighted_text(
                assignee,
                query_lower,
                hl_assignee && !task.assignee.is_empty(),
                10.0,
                rgb(0xb5b0aa),
                alpha,
            ))
            .width(Length::Fill)
            .height(18.0)
            .align_y(Vertical::Center),
            text(due)
                .font(FONT_MEDIUM)
                .size(10.0)
                .color(faded(
                    if overdue { rgb(0xe18b79) } else { rgb(0x898d91) },
                    alpha
                ))
                .height(18.0)
                .align_y(Vertical::Center),
        ]
        .spacing(8.0)
        .height(18.0)
        .width(Length::Fill),
        row![
            chip(
                status_text(&task.status),
                status_color(&task.status),
                alpha,
            ),
            space().width(Length::Fill),
            crate::components::controls::vector_icon_button(
                if task.status == "IN_PROGRESS" {
                    crate::components::controls::ActionIconKind::Restore
                } else {
                    crate::components::controls::ActionIconKind::Check
                },
                ButtonKind::Default,
                false,
                Message::TaskQuickStatus(
                    task.id.clone(),
                    if task.status == "IN_PROGRESS" {
                        "TODO"
                    } else {
                        "IN_PROGRESS"
                    }
                    .to_string(),
                ),
                alpha,
            ),
            crate::components::controls::vector_icon_button(
                crate::components::controls::ActionIconKind::Open,
                ButtonKind::Default,
                false,
                Message::TaskClicked(task.id.clone()),
                alpha,
            ),
        ]
        .spacing(6.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
    ]
    .spacing(6.0)
    .width(Length::Fill);

    interactive_card(
        body,
        14.0,
        None,
        overdue,
        Message::TaskClicked(task.id.clone()),
        alpha,
    )
}

#[allow(clippy::too_many_arguments)]
fn task_column<'a>(
    t: &'a Tasks,
    title: &'a str,
    empty_text: &'a str,
    tasks: &[&'a TaskEntry],
    selected_ids: &std::collections::HashSet<String>,
    dragging_task_id: Option<&str>,
    drop_status: Option<&'static str>,
    is_drop_hover: bool,
    query_lower: &str,
    search_field: TaskSearchField,
    overdue: bool,
    accent: Color,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let mut items: Vec<Element<'a, Message>> = vec![
        row![
            container(label(title, 13.0, faded(rgb(0xf0ece8), alpha)).font(FONT_SEMIBOLD))
                .width(Length::Fill)
                .height(26.0),
            chip(tasks.len().to_string(), accent, alpha),
        ]
        .spacing(10.0)
        .height(26.0)
        .width(Length::Fill)
        .into(),
        divider(rgba(0xffffff1c), alpha),
    ];

    if dragging_task_id.is_some() && is_drop_hover && drop_status.is_some() {
        items.push(
            container(
                label("tasks.drag_drop_hint", 10.5, faded(accent, alpha))
                    .font(FONT_SEMIBOLD)
                    .align_x(Horizontal::Center),
            )
            .padding(8.0)
            .width(Length::Fill)
            .style(crate::components::styles::bordered_surface_style(
                faded(accent, 0.14 * alpha),
                faded(accent, 0.70 * alpha),
                8.0,
                1.0,
            ))
            .into(),
        );
    }

    if tasks.is_empty() {
        items.push(
            container(
                label(empty_text, 10.0, faded(rgb(0x7d8286), alpha))
                    .font(FONT_LIGHT)
                    .align_x(Horizontal::Center),
            )
            .width(Length::Fill)
            .height(64.0)
            .into(),
        );
    } else {
        for task in tasks {
            let is_done = matches!(task.status.as_str(), "COMPLETED" | "DONE");
            items.push(task_card(
                task,
                query_lower,
                search_field,
                overdue,
                selected_ids.contains(&task.id),
                dragging_task_id == Some(task.id.as_str()),
                t.check_progress(&task.id, is_done, now),
                alpha,
            ));
        }
    }

    let col_surface = container(column(items).spacing(10.0).width(Length::Fill))
        .padding(16.0)
        .width(Length::Fill)
        .style(if dragging_task_id.is_some() && is_drop_hover && drop_status.is_some() {
            crate::components::styles::bordered_surface_style(
                rgb(0x1f2226),
                faded(accent, 0.85 * alpha),
                12.0,
                alpha,
            )
        } else {
            crate::components::styles::bordered_surface_style(
                rgb(0x1b1d20),
                rgba(0xffffff1c),
                12.0,
                alpha,
            )
        });

    if let Some(st) = drop_status
        && dragging_task_id.is_some()
    {
        return mouse_area(col_surface)
            .on_enter(Message::TaskDragHover(Some(st)))
            .on_exit(Message::TaskDragHover(None))
            .on_release(Message::TaskDragDrop(st))
            .into();
    }

    col_surface.into()
}

/// Renders the Tasks workspace page with search/mode toolbar and either 3-column
/// desktop layout or stacked mobile columns in Kanban or schedule-bucket mode.
pub fn view<'a>(
    t: &'a Tasks,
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
    let stacked = content_w < 900.0;
    let compact_toolbar = content_w < 900.0;
    let title_size = crate::theme::page_title_size(ww);
    let (query, active_idx, upcoming_idx, overdue_idx) = {
        let mut cache = t.filter_cache.borrow_mut();
        if cache.version != t.data_version
            || cache.search != t.search_text
            || cache.field != t.search_field
        {
            let q = t.search_text.trim().to_lowercase();
            cache.active_indices = t
                .board
                .active
                .iter()
                .enumerate()
                .filter(|(_, task)| task_matches(task, &q, t.search_field))
                .map(|(i, _)| i)
                .collect();
            cache.upcoming_indices = t
                .board
                .upcoming
                .iter()
                .enumerate()
                .filter(|(_, task)| task_matches(task, &q, t.search_field))
                .map(|(i, _)| i)
                .collect();
            cache.overdue_indices = t
                .board
                .overdue
                .iter()
                .enumerate()
                .filter(|(_, task)| task_matches(task, &q, t.search_field))
                .map(|(i, _)| i)
                .collect();
            cache.query_lower = q;
            cache.search = t.search_text.clone();
            cache.field = t.search_field;
            cache.version = t.data_version;
        }
        (
            cache.query_lower.clone(),
            cache.active_indices.clone(),
            cache.upcoming_indices.clone(),
            cache.overdue_indices.clone(),
        )
    };

    let active: Vec<&TaskEntry> = active_idx.into_iter().map(|i| &t.board.active[i]).collect();
    let upcoming: Vec<&TaskEntry> = upcoming_idx
        .into_iter()
        .map(|i| &t.board.upcoming[i])
        .collect();
    let overdue: Vec<&TaskEntry> = overdue_idx
        .into_iter()
        .map(|i| &t.board.overdue[i])
        .collect();

    let field_trigger = dropdown_menu(
        dropdown_trigger(
            t.search_field.label(),
            t.field_dropdown_open,
            Message::TasksToggleFieldDropdown,
            alpha,
        ),
        t.field_dropdown_open,
        || {
            TaskSearchField::ALL
                .into_iter()
                .map(|f| {
                    dropdown_option(
                        f.short_label(),
                        t.search_field == f,
                        Message::TasksFieldSelected(f),
                        alpha,
                    )
                })
                .collect()
        },
        260.0,
        alpha,
        Message::TasksToggleFieldDropdown,
    );

    let toolbar: Element<'a, Message> = if compact_toolbar {
        column![
            row![
                container(search_box(
                    "tasks.search_tasks",
                    &t.search_text,
                    Message::TasksSearchChanged,
                    alpha,
                ))
                .width(Length::Fill),
                container(field_trigger).width(184.0),
            ]
            .spacing(8.0)
            .height(48.0)
            .width(Length::Fill),
            row![
                container(action_button(
                    match t.view_mode {
                        TaskViewMode::Kanban => "tasks.view_kanban",
                        TaskViewMode::List => "tasks.view_list",
                        TaskViewMode::Calendar => "tasks.view_calendar",
                    },
                    ButtonKind::Default,
                    44.0,
                    false,
                    Message::TasksToggleKanban,
                    alpha,
                ))
                .width(Length::FillPortion(1)),
                container(crate::components::controls::refresh_button(
                    44.0,
                    t.loading,
                    Message::TasksRefresh,
                    alpha,
                    now,
                ))
                .width(Length::FillPortion(1)),
                container(action_button(
                    "tasks.create_task",
                    ButtonKind::Primary,
                    44.0,
                    false,
                    Message::TasksOpenCreate,
                    alpha,
                ))
                .width(Length::FillPortion(2)),
            ]
            .spacing(8.0)
            .height(44.0)
            .width(Length::Fill),
        ]
        .spacing(8.0)
        .width(Length::Fill)
        .into()
    } else {
        row![
            container(search_box(
                "tasks.search_tasks",
                &t.search_text,
                Message::TasksSearchChanged,
                alpha,
            ))
            .width(Length::Fill),
            container(field_trigger).width(196.0),
            container(action_button(
                match t.view_mode {
                    TaskViewMode::Kanban => "tasks.view_kanban",
                    TaskViewMode::List => "tasks.view_list",
                    TaskViewMode::Calendar => "tasks.view_calendar",
                },
                ButtonKind::Default,
                48.0,
                false,
                Message::TasksToggleKanban,
                alpha,
            ))
            .width(142.0),
            container(crate::components::controls::refresh_button(
                48.0,
                t.loading,
                Message::TasksRefresh,
                alpha,
                now,
            ))
            .width(148.0),
            container(action_button(
                "tasks.create_task",
                ButtonKind::Primary,
                48.0,
                false,
                Message::TasksOpenCreate,
                alpha,
            ))
            .width(176.0),
        ]
        .spacing(10.0)
        .height(48.0)
        .width(Length::Fill)
        .into()
    };

    let mut scroll_items: Vec<Element<'a, Message>> = Vec::new();

    {
        let mut preset_pills: Vec<Element<'a, Message>> = vec![
            text("ui.presets")
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), alpha))
                .into(),
            crate::components::controls::filter_pill(
                "ui.preset_all",
                t.search_text.trim().is_empty(),
                Message::TasksSearchChanged(String::new()),
                alpha,
            ),
            crate::components::controls::filter_pill(
                "ui.preset_high_priority",
                t.search_text.eq_ignore_ascii_case("HIGH"),
                Message::TasksSearchChanged("HIGH".to_string()),
                alpha,
            ),
            crate::components::controls::filter_pill(
                "ui.preset_in_progress",
                t.search_text.eq_ignore_ascii_case("IN_PROGRESS"),
                Message::TasksSearchChanged("IN_PROGRESS".to_string()),
                alpha,
            ),
        ];
        for (idx, (label, query)) in t.saved_presets.iter().enumerate() {
            let is_active = t.search_text.trim() == query.trim();
            preset_pills.push(
                row![
                    crate::components::controls::filter_pill(
                        label.as_str(),
                        is_active,
                        Message::TasksSearchChanged(query.clone()),
                        alpha,
                    ),
                    button(
                        text("×")
                            .font(FONT_BOLD)
                            .size(10.0)
                            .color(faded(rgb(0x898d91), alpha)),
                    )
                    .padding([2, 5])
                    .on_press(Message::TasksRemovePreset(idx))
                    .style(crate::components::controls::row_item_button_style(false, alpha)),
                ]
                .spacing(2.0)
                .align_y(Vertical::Center)
                .into(),
            );
        }
        if !t.search_text.trim().is_empty() {
            preset_pills.push(crate::components::controls::filter_pill(
                "ui.preset_save",
                false,
                Message::TasksSavePreset,
                alpha,
            ));
        }
        scroll_items.push(
            row(preset_pills)
                .spacing(6.0)
                .align_y(Vertical::Center)
                .wrap()
                .into(),
        );
    }

    if t.loading
        && t.board.active.is_empty()
        && t.board.upcoming.is_empty()
        && t.board.overdue.is_empty()
    {
        scroll_items.push(crate::components::controls::shimmer_skeleton_rows(4, 60.0, alpha));
    }

    if !t.selected_ids.is_empty() {
        let count_text = format!(
            "{}: {}",
            crate::i18n::t("tasks.bulk_selected"),
            t.selected_ids.len()
        );
        scroll_items.push(
            container(
                row![
                    label(count_text, 11.0, faded(rgb(0xf0ece8), alpha))
                        .font(FONT_SEMIBOLD)
                        .width(Length::Fill),
                    container(action_button(
                        "tasks.bulk_start",
                        ButtonKind::Default,
                        34.0,
                        t.loading,
                        Message::TasksBulkStatus("IN_PROGRESS"),
                        alpha,
                    ))
                    .width(120.0),
                    container(action_button(
                        "tasks.bulk_done",
                        ButtonKind::Primary,
                        34.0,
                        t.loading,
                        Message::TasksBulkStatus("DONE"),
                        alpha,
                    ))
                    .width(132.0),
                    container(action_button(
                        "common.clear",
                        ButtonKind::Default,
                        34.0,
                        false,
                        Message::TasksBulkClear,
                        alpha,
                    ))
                    .width(104.0),
                ]
                .spacing(10.0)
                .align_y(Vertical::Center)
                .width(Length::Fill),
            )
            .padding(12.0)
            .width(Length::Fill)
            .style(crate::components::styles::surface_card_style(alpha))
            .into(),
        );
    }

    if t.dragging_task_id.is_some() {
        let done_hover = t.drag_over_status == Some("DONE");
        let done_accent = rgb(0x8faf9a);
        scroll_items.push(
            mouse_area(
                container(
                    label("tasks.drag_drop_done", 12.0, faded(done_accent, alpha))
                        .font(FONT_BOLD)
                        .align_x(Horizontal::Center),
                )
                .padding(14.0)
                .width(Length::Fill)
                .style(crate::components::styles::bordered_surface_style(
                    faded(done_accent, if done_hover { 0.24 * alpha } else { 0.10 * alpha }),
                    faded(done_accent, if done_hover { 0.90 * alpha } else { 0.45 * alpha }),
                    12.0,
                    1.0,
                )),
            )
            .on_enter(Message::TaskDragHover(Some("DONE")))
            .on_exit(Message::TaskDragHover(None))
            .on_release(Message::TaskDragDrop("DONE"))
            .into(),
        );
    }

    if t.view_mode == TaskViewMode::Calendar {
        scroll_items.push(tasks_calendar_view(
            t,
            &active,
            &upcoming,
            &overdue,
            &query,
            alpha,
            now,
        ));
    } else {
        let (col_active, col_upcoming, col_overdue) = if t.view_mode == TaskViewMode::Kanban {
            let mut todo_tasks: Vec<&TaskEntry> = Vec::new();
            let mut progress_tasks: Vec<&TaskEntry> = Vec::new();
            for task in active.iter().chain(upcoming.iter()) {
                if task.status == "IN_PROGRESS" {
                    progress_tasks.push(task);
                } else {
                    todo_tasks.push(task);
                }
            }
            (
                task_column(
                    t,
                    "tasks.to_do",
                    "tasks.no_pending_tasks",
                    &todo_tasks,
                    &t.selected_ids,
                    t.dragging_task_id.as_deref(),
                    Some("TODO"),
                    t.drag_over_status == Some("TODO"),
                    &query,
                    t.search_field,
                    false,
                    rgb(0x7fa8d1),
                    alpha,
                    now,
                ),
                task_column(
                    t,
                    "common.in_progress",
                    "tasks.no_tasks_in_progress",
                    &progress_tasks,
                    &t.selected_ids,
                    t.dragging_task_id.as_deref(),
                    Some("IN_PROGRESS"),
                    t.drag_over_status == Some("IN_PROGRESS"),
                    &query,
                    t.search_field,
                    false,
                    rgb(0xd97757),
                    alpha,
                    now,
                ),
                task_column(
                    t,
                    "common.overdue_2",
                    "tasks.no_overdue_tasks",
                    &overdue,
                    &t.selected_ids,
                    t.dragging_task_id.as_deref(),
                    None,
                    false,
                    &query,
                    t.search_field,
                    true,
                    rgb(0xe18b79),
                    alpha,
                    now,
                ),
            )
        } else {
            (
                task_column(
                    t,
                    "common.active",
                    "tasks.no_active_tasks",
                    &active,
                    &t.selected_ids,
                    t.dragging_task_id.as_deref(),
                    None,
                    false,
                    &query,
                    t.search_field,
                    false,
                    rgb(0xd97757),
                    alpha,
                    now,
                ),
                task_column(
                    t,
                    "tasks.later",
                    "tasks.no_scheduled_tasks",
                    &upcoming,
                    &t.selected_ids,
                    t.dragging_task_id.as_deref(),
                    None,
                    false,
                    &query,
                    t.search_field,
                    false,
                    rgb(0x7fa8d1),
                    alpha,
                    now,
                ),
                task_column(
                    t,
                    "common.overdue_2",
                    "tasks.no_overdue_tasks",
                    &overdue,
                    &t.selected_ids,
                    t.dragging_task_id.as_deref(),
                    None,
                    false,
                    &query,
                    t.search_field,
                    true,
                    rgb(0xe18b79),
                    alpha,
                    now,
                ),
            )
        };

        if stacked {
            scroll_items.push(col_active);
            scroll_items.push(col_upcoming);
            scroll_items.push(col_overdue);
        } else {
            scroll_items.push(
                row![
                    container(col_active).width(Length::FillPortion(1)),
                    container(col_upcoming).width(Length::FillPortion(1)),
                    container(col_overdue).width(Length::FillPortion(1)),
                ]
                .spacing(16.0)
                .width(Length::Fill)
                .into(),
            );
        }
    }

    let scroll_extra = 11.0_f32.min(page_padding);
    let board_scroll = page_scroll(
        Page::Tasks,
        column(crate::components::animation::stagger_items(scroll_items, 1))
            .spacing(14.0)
            .width(Length::Fill),
        4.0,
        scroll_extra,
        8.0,
        crate::components::animation::subtab_alpha(alpha, &t.view_mode_anim, now),
    );

    let body = container(
        column![
            container(
                column![
                    container(crate::components::controls::page_title_with_help(
                        "common.tasks",
                        "help.page.tasks",
                        title_size,
                        alpha,
                    ))
                        .width(Length::Fill)
                        .height(38.0),
                    container(
                        label(
                            "tasks.active_scheduled_and_overdue_tasks",
                            10.0,
                            faded(rgb(0x898d91), alpha),
                        )
                        .font(FONT_LIGHT),
                    )
                    .width(Length::Fill)
                    .height(25.0),
                    space().height(17.0),
                    toolbar,
                    space().height(16.0),
                ]
                .width(Length::Fill),
            )
            .width(content_w),
            container(board_scroll)
                .width(Length::Fill)
                .height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(content_h),
    )
    .padding(Padding {
        top: 24.0,
        bottom: page_padding,
        left: page_padding,
        right: (page_padding - scroll_extra).max(0.0),
    })
    .width(ww)
    .height(ph);

    at(wx, wy, ww, ph, body)
}

#[allow(clippy::too_many_arguments)]
fn picker_field<'a>(
    caption: &str,
    display: &'a str,
    placeholder: &'a str,
    picker: TaskPickerId,
    is_open: bool,
    avatar: Option<(Option<&'a image::Handle>, &'a str)>,
    options: impl FnOnce() -> Vec<Element<'a, Message>>,
    max_height: f32,
    alpha: f32,
) -> Element<'a, Message> {
    let text_str = if display.is_empty() {
        placeholder
    } else {
        display
    };
    let text_color = if display.is_empty() {
        rgb(0x5a5e62)
    } else {
        rgb(0xf3f0ec)
    };

    let mut content_row: Vec<Element<'a, Message>> = Vec::new();
    push_avatar_slot(&mut content_row, avatar, alpha);
    content_row.push(
        label(text_str, 12.0, faded(text_color, alpha))
            .font(FONT)
            .into(),
    );
    content_row.push(
        container(chevron_icon(
            is_open,
            faded(if is_open { rgb(0xd97757) } else { rgb(0xa5a19d) }, alpha),
        ))
        .height(Length::Fill)
        .align_y(Vertical::Center)
        .into(),
    );

    let btn = button(
        row(content_row)
            .spacing(10.0)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(54.0)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: if avatar.is_some() { 12.0 } else { 16.0 },
        right: 18.0,
    })
    .on_press(Message::TaskTogglePicker(picker))
    .style(crate::components::styles::field_dropdown_style(
        is_open, alpha,
    ));

    let anchored = dropdown_menu(
        btn,
        is_open,
        options,
        max_height,
        alpha,
        Message::TaskTogglePicker(picker),
    );

    column![
        field_caption(caption, alpha),
        space().height(8.0),
        anchored,
    ]
    .width(Length::Fill)
    .into()
}

fn push_avatar_slot<'a>(
    parts: &mut Vec<Element<'a, Message>>,
    avatar: Option<(Option<&'a image::Handle>, &'a str)>,
    alpha: f32,
) {
    if let Some((photo, initials)) = avatar {
        parts.push(
            container(person_avatar(30.0, photo, initials, alpha))
                .height(Length::Fill)
                .align_y(Vertical::Center)
                .into(),
        );
    }
}

fn picker_option_row<'a>(
    title: &'a str,
    subtitle: &'a str,
    selected: bool,
    avatar: Option<(Option<&'a image::Handle>, &'a str)>,
    on_press: Message,
    alpha: f32,
) -> Element<'a, Message> {
    let mut parts: Vec<Element<'a, Message>> = Vec::new();
    push_avatar_slot(&mut parts, avatar, alpha);

    let title_label = crate::components::controls::dropdown_option_label(title, selected, alpha);
    let text_col: Element<'a, Message> = if subtitle.is_empty() {
        container(title_label)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        container(
            column![
                title_label,
                label(subtitle, 9.0, faded(rgb(0x7d8286), alpha))
                    .font(if selected { FONT_SEMIBOLD } else { FONT }),
            ]
            .spacing(2.0)
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Vertical::Center)
        .into()
    };

    parts.push(text_col);
    crate::components::controls::push_dropdown_check(&mut parts, selected, alpha);

    button(row(parts).spacing(10.0).width(Length::Fill).height(Length::Fill))
        .width(Length::Fill)
        .height(44.0)
        .padding(Padding {
            top: 0.0,
            bottom: 0.0,
            left: if avatar.is_some() { 8.0 } else { 12.0 },
            right: 12.0,
        })
        .on_press(on_press)
        .style(crate::components::controls::dropdown_option_style(
            selected, alpha,
        ))
        .into()
}

fn meta_row<'a>(k: &'a str, v: &'a str, value_color: Color, alpha: f32) -> Element<'a, Message> {
    row![
        container(label(k, 10.0, faded(rgb(0x7d8286), alpha)).font(FONT_LIGHT))
            .width(90.0)
            .height(20.0),
        container(label(v, 11.0, faded(value_color, alpha)).font(FONT_LIGHT))
            .width(Length::Fill)
            .height(20.0),
    ]
    .spacing(12.0)
    .height(20.0)
    .width(Length::Fill)
    .into()
}

/// Renders the due-date calendar grid plus hour/15-minute steppers inside an
/// anchored popup.
fn calendar_popup<'a>(t: &'a Tasks, alpha: f32) -> Element<'a, Message> {
    let calendar_body = crate::components::calendar::calendar_grid_body(
        t.cal_year,
        t.cal_month,
        t.cal_day,
        Message::TaskCalYear,
        Message::TaskCalMonth,
        Message::TaskCalDay,
        alpha,
    );

    let step_btn = |glyph: &'static str, msg: Message| -> Element<'a, Message> {
        button(
            label(glyph, 14.0, faded(rgb(0xc8c4bf), alpha))
                .font(FONT_SEMIBOLD)
                .align_x(Horizontal::Center),
        )
        .width(28.0)
        .height(28.0)
        .padding(0.0)
        .on_press(msg)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if hovered {
                    faded(rgb(0x2c2f33), alpha)
                } else {
                    Color::TRANSPARENT
                })),
                border: Border {
                    radius: 4.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        })
        .into()
    };

    let time_box = |value: u32, dec: Message, inc: Message| -> Element<'a, Message> {
        container(
            row![
                step_btn("−", dec),
                container(
                    label(format!("{value:02}"), 13.0, faded(rgb(0xf3f0ec), alpha))
                        .font(FONT_SEMIBOLD)
                        .align_x(Horizontal::Center),
                )
                .width(Length::Fill)
                .height(28.0),
                step_btn("+", inc),
            ]
            .spacing(4.0)
            .width(Length::Fill),
        )
        .padding(8.0)
        .width(Length::FillPortion(1))
        .height(44.0)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(rgb(0x1a1d20), alpha))),
            border: Border {
                color: faded(rgba(0xffffff14), alpha),
                width: 1.0,
                radius: 8.0.into(),
            },
            ..container::Style::default()
        })
        .into()
    };

    let time_row = row![
        container(label("tasks.time", 10.0, faded(rgb(0xa8a39e), alpha)).font(FONT))
            .width(60.0)
            .height(44.0),
        time_box(t.cal_hour, Message::TaskCalHour(-1), Message::TaskCalHour(1)),
        container(
            label(":", 16.0, faded(rgb(0xa8a39e), alpha))
                .font(FONT_BOLD)
                .align_x(Horizontal::Center),
        )
        .width(12.0)
        .height(44.0),
        time_box(
            t.cal_minute,
            Message::TaskCalMinute(-15),
            Message::TaskCalMinute(15),
        ),
    ]
    .spacing(8.0)
    .height(44.0)
    .width(Length::Fill);

    let confirm_btn = action_button(
        "tasks.select",
        ButtonKind::Primary,
        40.0,
        t.cal_day == 0,
        Message::TaskCalConfirm,
        alpha,
    );

    container(
        column![calendar_body, time_row, confirm_btn]
            .spacing(10.0)
            .width(Length::Fill),
    )
    .padding(14.0)
    .width(Length::Fill)
    .into()
}

/// Renders the task detail modal with metadata, priority picker, description,
/// comment thread, comment composer, and reassign/delete/complete actions.
fn view_modal<'a>(t: &'a Tasks, size: Size, now: Instant, shell_alpha: f32) -> Element<'a, Message> {
    let progress = t.view_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let d = &t.detail;
    let prio_open = t.open_picker == Some(TaskPickerId::ViewPriority);

    let prio_col = picker_field(
        "tasks.priority",
        priority_text(&d.priority_key),
        "tasks.normal",
        TaskPickerId::ViewPriority,
        prio_open,
        None,
        || {
            PRIORITIES
                .into_iter()
                .map(|(id, title)| {
                    picker_option_row(
                        title,
                        "",
                        d.priority_key == id,
                        None,
                        Message::TaskPrioritySelected(id.to_string()),
                        alpha,
                    )
                })
                .collect()
        },
        200.0,
        alpha,
    );

    let desc_text = if d.description.is_empty() {
        "common.no_description"
    } else {
        d.description.as_str()
    };
    let desc_color = if d.description.is_empty() {
        rgb(0x5a5e62)
    } else {
        rgb(0xc8c4bf)
    };

    let mut comment_items: Vec<Element<'a, Message>> = vec![container(
        label(spaced("tasks.comments", 0.5, 10.0), 10.0, faded(rgb(0xa8a39e), alpha)).font(FONT_SEMIBOLD),
    )
    .width(Length::Fill)
    .height(16.0)
    .into()];

    if t.comments_loading {
        comment_items.push(
            container(label("tasks.loading_comments", 10.0, faded(rgb(0x7d8286), alpha)).font(FONT_LIGHT))
                .width(Length::Fill)
                .height(24.0)
                .into(),
        );
    } else if t.comments.is_empty() {
        comment_items.push(
            container(label("tasks.no_comments_yet", 10.0, faded(rgb(0x7d8286), alpha)).font(FONT_LIGHT))
                .width(Length::Fill)
                .height(24.0)
                .into(),
        );
    } else {
        for c in &t.comments {
            comment_items.push(
                container(
                    column![
                        row![
                            container(label(c.author.as_str(), 10.0, faded(rgb(0xd8d4cf), alpha)).font(FONT))
                                .width(Length::Fill)
                                .height(18.0),
                            text(c.date_text.as_str())
                                .font(FONT_LIGHT)
                                .size(9.0)
                                .color(faded(rgb(0x7d8286), alpha))
                                .height(18.0)
                                .align_y(Vertical::Center),
                        ]
                        .spacing(8.0)
                        .height(18.0)
                        .width(Length::Fill),
                        text(c.text.as_str())
                            .font(FONT)
                            .size(10.0)
                            .color(faded(rgb(0xb5b0aa), alpha))
                            .width(Length::Fill),
                    ]
                    .spacing(6.0)
                    .width(Length::Fill),
                )
                .padding(12.0)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(faded(rgb(0x212428), alpha))),
                    border: Border {
                        color: faded(rgba(0xffffff14), alpha),
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..container::Style::default()
                })
                .into(),
            );
        }
    }

    comment_items.push(
        column![
            form_field(
                "tasks.new_comment",
                "tasks.write_a_comment",
                &t.comment_text,
                false,
                Message::TaskCommentInput,
                alpha,
            ),
            container(action_button(
                "common.add",
                ButtonKind::Default,
                34.0,
                t.comment_text.trim().is_empty() || t.view_busy,
                Message::TaskAddComment,
                alpha,
            ))
            .width(160.0),
        ]
        .spacing(8.0)
        .width(Length::Fill)
        .into(),
    );

    let scroll_body: Element<'a, Message> = column![
        column![
            meta_row("common.deal", &d.order_number, rgb(0xe8e4df), alpha),
            meta_row("common.client_2", &d.client_name, rgb(0xe8e4df), alpha),
            meta_row("common.company", &d.company_name, rgb(0xe8e4df), alpha),
            meta_row("tasks.deal_amount", &d.amount_text, rgb(0xe8e4df), alpha),
            meta_row("tasks.assignee_2", &d.assignee, rgb(0xe8e4df), alpha),
            meta_row("tasks.created_by", &d.creator, rgb(0xe8e4df), alpha),
            meta_row(
                "tasks.due_by",
                &d.due_text,
                if d.overdue { rgb(0xe18b79) } else { rgb(0xe8e4df) },
                alpha
            ),
        ]
        .spacing(8.0)
        .width(Length::Fill),
        prio_col,
        column![
            container(
                label(spaced("common.description", 0.5, 10.0), 10.0, faded(rgb(0xa8a39e), alpha))
                    .font(FONT_SEMIBOLD)
            )
            .width(Length::Fill)
            .height(16.0),
            text(desc_text)
                .font(FONT)
                .size(11.0)
                .color(faded(desc_color, alpha))
                .width(Length::Fill),
        ]
        .spacing(8.0)
        .width(Length::Fill),
        column(comment_items).spacing(10.0).width(Length::Fill),
    ]
    .spacing(12.0)
    .width(Length::Fill)
    .into();

    let mut footer_items: Vec<Element<'a, Message>> = Vec::new();
    if d.can_reassign {
        footer_items.push(
            container(action_button(
                "tasks.reassign",
                ButtonKind::Default,
                44.0,
                t.view_busy,
                Message::TaskOpenReassign,
                alpha,
            ))
            .width(140.0)
            .into(),
        );
    }
    footer_items.push(space().width(Length::Fill).into());
    if d.can_delete {
        footer_items.push(
            container(action_button(
                "common.delete",
                ButtonKind::Danger,
                44.0,
                t.view_busy,
                Message::TaskDelete,
                alpha,
            ))
            .width(100.0)
            .into(),
        );
    }
    if d.can_complete {
        footer_items.push(
            container(action_button(
                "common.complete",
                ButtonKind::Primary,
                44.0,
                t.view_busy,
                Message::TaskComplete,
                alpha,
            ))
            .width(120.0)
            .into(),
        );
    }

    let footer = row(footer_items)
        .spacing(10.0)
        .height(44.0)
        .width(Length::Fill)
        .into();

    modal_dialog(
        size,
        840.0,
        860.0,
        progress,
        shell_alpha,
        d.title.as_str(),
        None,
        Some(chip(&d.status_text, status_color(&d.status_key), alpha)),
        scroll_body,
        Some(t.view_error.as_str()),
        footer,
        Message::TaskCloseView,
        Message::Noop,
    )
}

/// Renders the modal form for creating a new task with deal, assignee,
/// priority, and due-date/time pickers.
fn create_modal<'a>(t: &'a Tasks, size: Size, now: Instant, shell_alpha: f32) -> Element<'a, Message> {
    let progress = t.create_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let order_open = t.open_picker == Some(TaskPickerId::CreateOrder);
    let assignee_open = t.open_picker == Some(TaskPickerId::CreateAssignee);
    let prio_open = t.open_picker == Some(TaskPickerId::CreatePriority);
    let due_open = t.open_picker == Some(TaskPickerId::CreateDue);

    let selected_person = t
        .people
        .iter()
        .find(|p| p.id == t.create_assignee_id);

    let assignee_avatar = selected_person.map(|p| (t.avatars.get(&p.id), p.initials.as_str()));

    let mut form_items: Vec<Element<'a, Message>> = vec![
        form_field(
            "common.name_2",
            "tasks.short_task_title",
            &t.create_title,
            false,
            Message::TaskCreateTitle,
            alpha,
        ),
        form_field(
            "common.description",
            "tasks.task_details",
            &t.create_description,
            false,
            Message::TaskCreateDescription,
            alpha,
        ),
        picker_field(
            "tasks.deal",
            &t.create_order_title,
            "tasks.not_linked",
            TaskPickerId::CreateOrder,
            order_open,
            None,
            || {
                let mut opts: Vec<Element<'a, Message>> = vec![picker_option_row(
                    "tasks.not_linked",
                    "",
                    t.create_order_id.is_empty(),
                    None,
                    Message::TaskCreateSelectOrder(String::new(), String::new()),
                    alpha,
                )];
                for order in &t.orders {
                    opts.push(picker_option_row(
                        &order.title,
                        "",
                        t.create_order_id == order.id,
                        None,
                        Message::TaskCreateSelectOrder(order.id.clone(), order.title.clone()),
                        alpha,
                    ));
                }
                opts
            },
            220.0,
            alpha,
        ),
        picker_field(
            "tasks.assignee",
            &t.create_assignee_title,
            "common.unassigned",
            TaskPickerId::CreateAssignee,
            assignee_open,
            assignee_avatar,
            || {
                let mut opts: Vec<Element<'a, Message>> = vec![picker_option_row(
                    "common.unassigned",
                    "",
                    t.create_assignee_id.is_empty(),
                    Some((None, "?")),
                    Message::TaskCreateSelectAssignee(String::new(), String::new()),
                    alpha,
                )];
                for person in &t.people {
                    opts.push(picker_option_row(
                        &person.title,
                        &person.subtitle,
                        t.create_assignee_id == person.id,
                        Some((t.avatars.get(&person.id), person.initials.as_str())),
                        Message::TaskCreateSelectAssignee(person.id.clone(), person.title.clone()),
                        alpha,
                    ));
                }
                opts
            },
            240.0,
            alpha,
        ),
        picker_field(
            "tasks.priority",
            priority_text(&t.create_priority_id),
            "tasks.normal",
            TaskPickerId::CreatePriority,
            prio_open,
            None,
            || {
                PRIORITIES
                    .into_iter()
                    .map(|(id, title)| {
                        picker_option_row(
                            title,
                            "",
                            t.create_priority_id == id,
                            None,
                            Message::TaskCreateSelectPriority(id.to_string()),
                            alpha,
                        )
                    })
                    .collect()
            },
            200.0,
            alpha,
        ),
    ];

    let due_text = t.due_display();
    let due_trigger = button(
        row![
            label(
                due_text,
                12.0,
                faded(
                    if t.cal_day == 0 {
                        rgb(0x5a5e62)
                    } else {
                        rgb(0xf3f0ec)
                    },
                    alpha,
                ),
            )
            .font(FONT_LIGHT),
            container(chevron_icon(
                due_open,
                faded(if due_open { rgb(0xd97757) } else { rgb(0xa5a19d) }, alpha),
            ))
            .height(Length::Fill)
            .align_y(Vertical::Center),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(54.0)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 16.0,
        right: 18.0,
    })
    .on_press(Message::TaskTogglePicker(TaskPickerId::CreateDue))
    .style(crate::components::styles::field_dropdown_style(
        due_open, alpha,
    ));

    let due_anchored = anchored_popup(
        due_trigger,
        due_open,
        || calendar_popup(t, alpha),
        320.0,
        440.0,
        alpha,
        Message::TaskTogglePicker(TaskPickerId::CreateDue),
    );

    form_items.push(
        {
            let preset_btn = |key: &'static str, msg: Message| -> Element<'a, Message> {
                button(
                    text(key)
                        .font(FONT_MEDIUM)
                        .size(9.5)
                        .color(faded(rgb(0xd8d4cf), alpha)),
                )
                .padding([3.0, 9.0])
                .on_press(msg)
                .style(move |_, status| {
                    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                    button::Style {
                        background: Some(Background::Color(faded(
                            if hovered { rgba(0xffffff1a) } else { rgba(0xffffff0a) },
                            alpha,
                        ))),
                        border: Border {
                            color: faded(rgba(0xffffff18), alpha),
                            width: 1.0,
                            radius: 7.0.into(),
                        },
                        ..button::Style::default()
                    }
                })
                .into()
            };

            column![
                container(
                    label(
                        spaced("tasks.due_date", 0.5, 10.0),
                        10.0,
                        faded(rgb(0xa8a39e), alpha),
                    )
                    .font(FONT_SEMIBOLD)
                )
                .width(Length::Fill)
                .height(16.0),
                space().height(8.0),
                due_anchored,
                space().height(6.0),
                row![
                    preset_btn("date.today", Message::TaskDuePresetDays(0)),
                    preset_btn("date.plus_7d", Message::TaskDuePresetDays(7)),
                    preset_btn("date.plus_14d", Message::TaskDuePresetDays(14)),
                    preset_btn("date.end_of_month", Message::TaskDuePresetEndOfMonth),
                ]
                .spacing(6.0)
                .wrap(),
            ]
            .width(Length::Fill)
            .into()
        },
    );

    let scroll_form: Element<'a, Message> =
        column(form_items).spacing(12.0).width(Length::Fill).into();

    let footer = row![
        container(action_button(
            "common.cancel",
            ButtonKind::Default,
            44.0,
            t.create_busy,
            Message::TasksCloseCreate,
            alpha,
        ))
        .width(Length::FillPortion(1)),
        container(action_button(
            "common.create",
            ButtonKind::Primary,
            44.0,
            t.create_title.trim().is_empty() || t.create_busy,
            Message::TaskCreateSubmit,
            alpha,
        ))
        .width(Length::FillPortion(1)),
    ]
    .spacing(10.0)
    .height(44.0)
    .width(Length::Fill)
    .into();

    modal_dialog(
        size,
        660.0,
        760.0,
        progress,
        shell_alpha,
        "tasks.create_task",
        None,
        None,
        scroll_form,
        Some(t.create_error.as_str()),
        footer,
        Message::TasksCloseCreate,
        Message::Noop,
    )
}

/// Renders the modal for reassigning the currently inspected task to another
/// employee (excluding the current assignee).
fn reassign_modal(
    t: &Tasks,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'_, Message> {
    let progress = t.reassign_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let open = t.open_picker == Some(TaskPickerId::ReassignUser);
    let selected_person = t.people.iter().find(|p| p.id == t.reassign_user_id);
    let sel_avatar = selected_person.map(|p| (t.avatars.get(&p.id), p.initials.as_str()));

    let body = picker_field(
        "tasks.new_assignee",
        &t.reassign_user_title,
        "common.select_employee",
        TaskPickerId::ReassignUser,
        open,
        sel_avatar,
        || {
            t.people
                .iter()
                .filter(|p| p.id != t.detail.assignee_id)
                .map(|person| {
                    picker_option_row(
                        &person.title,
                        &person.subtitle,
                        t.reassign_user_id == person.id,
                        Some((t.avatars.get(&person.id), person.initials.as_str())),
                        Message::TaskReassignSelect(person.id.clone(), person.title.clone()),
                        alpha,
                    )
                })
                .collect()
        },
        220.0,
        alpha,
    );

    let footer = row![
        container(action_button(
            "common.cancel",
            ButtonKind::Default,
            44.0,
            t.reassign_busy,
            Message::TaskCloseReassign,
            alpha,
        ))
        .width(Length::FillPortion(1)),
        container(action_button(
            "tasks.reassign",
            ButtonKind::Primary,
            44.0,
            t.reassign_user_id.is_empty() || t.reassign_busy,
            Message::TaskReassignSubmit,
            alpha,
        ))
        .width(Length::FillPortion(1)),
    ]
    .spacing(10.0)
    .height(44.0)
    .width(Length::Fill)
    .into();

    modal_dialog(
        size,
        520.0,
        420.0,
        progress,
        shell_alpha,
        "tasks.reassign_task",
        None,
        None,
        body,
        Some(t.reassign_error.as_str()),
        footer,
        Message::TaskCloseReassign,
        Message::Noop,
    )
}

/// Renders all active and transitioning task modals (detail, create, and
/// reassign) in z-order.
pub fn modal_view<'a>(
    t: &'a Tasks,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let mut layers: Vec<Element<'a, Message>> = Vec::new();

    if t.view_open || t.view_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(view_modal(t, size, now, shell_alpha));
    }

    if t.create_open || t.create_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(create_modal(t, size, now, shell_alpha));
    }

    if t.reassign_open || t.reassign_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(reassign_modal(t, size, now, shell_alpha));
    }

    crate::components::crud_modal::modal_layers(layers)
}

/// Extracts `(year, month, day)` from an ISO timestamp or `YYYY-MM-DD` due date string.
fn parse_task_ymd(raw: &str) -> Option<(i32, u32, u32)> {
    let prefix = raw.trim().get(..10)?;
    corevia_core::payments::parse_iso_date(prefix)
}

/// Renders the monthly Tasks Calendar view with colored deadline dots per day and
/// an interactive task list below for the selected day (or whole month).
#[allow(clippy::too_many_arguments)]
fn tasks_calendar_view<'a>(
    t: &'a Tasks,
    active: &[&'a TaskEntry],
    upcoming: &[&'a TaskEntry],
    overdue: &[&'a TaskEntry],
    query_lower: &str,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let year = t.board_cal_year;
    let month = t.board_cal_month;
    let today = corevia_core::payments::parse_iso_date(&corevia_core::payments::today_iso());

    // Bucket tasks by day-of-month (1..=31): (task, is_overdue, accent_color)
    let mut by_day: HashMap<u32, Vec<(&'a TaskEntry, bool, Color)>> = HashMap::new();
    let mut month_tasks: Vec<(&'a TaskEntry, bool)> = Vec::new();

    for (slice, is_overdue, accent) in [
        (overdue, true, rgb(0xe18b79)),
        (active, false, rgb(0xd97757)),
        (upcoming, false, rgb(0x7fa8d1)),
    ] {
        for &task in slice {
            if let Some((y, m, d)) = parse_task_ymd(&task.due_date)
                && y == year
                && m == month
            {
                by_day.entry(d).or_default().push((task, is_overdue, accent));
                month_tasks.push((task, is_overdue));
            }
        }
    }

    let nav_btn = |glyph: &'static str, delta: i32| -> Element<'a, Message> {
        button(
            label(glyph, 14.0, faded(rgb(0xe8e4df), alpha))
                .font(FONT_SEMIBOLD)
                .align_x(Horizontal::Center),
        )
        .width(34.0)
        .height(34.0)
        .padding(0)
        .on_press(Message::TasksCalStepMonth(delta))
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(faded(
                    if hovered { rgb(0x2c2f33) } else { rgb(0x212428) },
                    alpha,
                ))),
                border: Border {
                    color: faded(rgba(0xffffff1a), alpha),
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..button::Style::default()
            }
        })
        .into()
    };

    let month_idx = (month.saturating_sub(1) as usize).min(11);
    let month_title = format!("{} {year}", crate::i18n::calendar_month(month_idx));

    let legend_dot = |col: Color, caption: &'static str| -> Element<'a, Message> {
        row![
            container(space())
                .width(8.0)
                .height(8.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(faded(col, alpha))),
                    border: Border {
                        radius: 4.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                }),
            text(caption)
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x898d91), alpha)),
        ]
        .spacing(5.0)
        .align_y(Vertical::Center)
        .into()
    };

    let header = row![
        nav_btn("‹", -1),
        nav_btn("›", 1),
        container(
            text(month_title.clone())
                .font(FONT_BOLD)
                .size(15.0)
                .color(faded(rgb(0xf5f2ee), alpha)),
        )
        .padding(Padding {
            left: 6.0,
            ..Padding::ZERO
        })
        .width(Length::Fill),
        legend_dot(rgb(0xe18b79), "common.overdue_2"),
        legend_dot(rgb(0xd97757), "common.active"),
        legend_dot(rgb(0x7fa8d1), "tasks.later"),
        container(action_button(
            "tasks.cal_today",
            ButtonKind::Default,
            32.0,
            false,
            Message::TasksCalToday,
            alpha,
        ))
        .width(96.0),
    ]
    .spacing(10.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let weekdays: Vec<Element<'a, Message>> = crate::i18n::calendar_weekdays()
        .into_iter()
        .map(|wd| {
            container(
                label(wd, 9.5, faded(rgb(0x898d91), alpha))
                    .font(FONT_MEDIUM)
                    .align_x(Horizontal::Center),
            )
            .width(Length::FillPortion(1))
            .height(22.0)
            .into()
        })
        .collect();

    let offset = corevia_core::tasks::first_weekday_offset(year, month) as usize;
    let total_days = corevia_core::tasks::days_in_month(year, month);
    let cell_h = crate::theme::density(74.0, 58.0);
    let mut week_rows: Vec<Element<'a, Message>> = Vec::new();
    let mut day_cursor: u32 = 1;

    for week in 0..6 {
        if week > 0 && day_cursor > total_days {
            break;
        }
        let mut cells: Vec<Element<'a, Message>> = Vec::with_capacity(7);
        for col in 0..7 {
            let slot = week * 7 + col;
            if slot < offset || day_cursor > total_days {
                cells.push(
                    container(space())
                        .width(Length::FillPortion(1))
                        .height(cell_h)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(faded(rgb(0x171a1e), alpha * 0.5))),
                            border: Border {
                                color: faded(rgba(0xffffff0a), alpha),
                                width: 1.0,
                                radius: 10.0.into(),
                            },
                            ..container::Style::default()
                        })
                        .into(),
                );
            } else {
                let d = day_cursor;
                day_cursor += 1;
                let is_today = today == Some((year, month, d));
                let is_selected = t.board_cal_selected_day == Some(d);
                let day_items = by_day.get(&d);
                let count = day_items.map_or(0, Vec::len);

                let mut top_bar: Vec<Element<'a, Message>> = vec![text(d.to_string())
                    .font(if is_today || is_selected {
                        FONT_BOLD
                    } else {
                        FONT_MEDIUM
                    })
                    .size(11.5)
                    .color(faded(
                        if is_today {
                            rgb(0xd97757)
                        } else if is_selected {
                            rgb(0xf5f2ee)
                        } else {
                            rgb(0xc8c4bf)
                        },
                        alpha,
                    ))
                    .width(Length::Fill)
                    .into()];

                if count > 0 {
                    top_bar.push(
                        container(
                            text(count.to_string())
                                .font(FONT_SEMIBOLD)
                                .size(9.0)
                                .color(faded(rgb(0xf2dcd3), alpha)),
                        )
                        .padding([1, 5])
                        .style(move |_| container::Style {
                            background: Some(Background::Color(faded(rgb(0x30231f), alpha))),
                            border: Border {
                                radius: 999.0.into(),
                                ..Border::default()
                            },
                            ..container::Style::default()
                        })
                        .into(),
                    );
                }

                let mut cell_col: Vec<Element<'a, Message>> = vec![
                    row(top_bar)
                        .align_y(Vertical::Center)
                        .width(Length::Fill)
                        .into(),
                ];

                if let Some(items) = day_items {
                    let dots: Vec<Element<'a, Message>> = items
                        .iter()
                        .take(5)
                        .map(|&(_, _, col)| {
                            container(space())
                                .width(6.0)
                                .height(6.0)
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(faded(col, alpha))),
                                    border: Border {
                                        radius: 3.0.into(),
                                        ..Border::default()
                                    },
                                    ..container::Style::default()
                                })
                                .into()
                        })
                        .collect();
                    cell_col.push(row(dots).spacing(4.0).into());

                    if let Some((first_task, _, _)) = items.first() {
                        let preview: String = first_task.title.chars().take(16).collect();
                        cell_col.push(
                            text(preview)
                                .font(FONT_LIGHT)
                                .size(9.0)
                                .color(faded(rgb(0x9a9691), alpha))
                                .into(),
                        );
                    }
                }

                cells.push(
                    button(
                        column(cell_col)
                            .spacing(4.0)
                            .width(Length::Fill)
                            .height(Length::Fill),
                    )
                    .width(Length::FillPortion(1))
                    .height(cell_h)
                    .padding(8.0)
                    .on_press(Message::TasksCalSelectDay(d))
                    .style(move |_, status| {
                        let hovered =
                            matches!(status, button::Status::Hovered | button::Status::Pressed);
                        let bg = if is_selected {
                            rgb(0x28211f)
                        } else if hovered {
                            rgb(0x25282c)
                        } else {
                            rgb(0x1f2226)
                        };
                        let border_col = if is_selected {
                            rgb(0xd97757)
                        } else if is_today {
                            rgba(0xd9775788)
                        } else if hovered {
                            rgba(0xffffff28)
                        } else {
                            rgba(0xffffff14)
                        };
                        button::Style {
                            background: Some(Background::Color(faded(bg, alpha))),
                            border: Border {
                                color: faded(border_col, alpha),
                                width: if is_selected || is_today { 1.4 } else { 1.0 },
                                radius: 10.0.into(),
                            },
                            ..button::Style::default()
                        }
                    })
                    .into(),
                );
            }
        }
        week_rows.push(row(cells).spacing(6.0).width(Length::Fill).into());
    }

    let cal_card = container(
        column![
            header,
            divider(rgba(0xffffff16), alpha),
            row(weekdays).spacing(6.0).width(Length::Fill),
            column(week_rows).spacing(6.0).width(Length::Fill),
        ]
        .spacing(10.0)
        .width(Length::Fill),
    )
    .padding(16.0)
    .width(Length::Fill)
    .style(crate::components::styles::surface_card_style(alpha));

    // Selected day (or whole month) task list below the calendar
    let (section_title, shown_tasks): (String, Vec<(&TaskEntry, bool)>) =
        if let Some(d) = t.board_cal_selected_day {
            let date_str = format!("{d:02}.{month:02}.{year}");
            let list = by_day
                .get(&d)
                .map(|v| v.iter().map(|&(task, ov, _)| (task, ov)).collect())
                .unwrap_or_default();
            (
                crate::i18n::tf("tasks.cal_for_day", &[&date_str]),
                list,
            )
        } else {
            (
                crate::i18n::tf("tasks.cal_for_day", &[&month_title]),
                month_tasks,
            )
        };

    let mut day_header_row: Vec<Element<'a, Message>> = vec![
        text(section_title)
            .font(FONT_BOLD)
            .size(13.5)
            .color(faded(rgb(0xf5f2ee), alpha))
            .width(Length::Fill)
            .into(),
        chip(shown_tasks.len().to_string(), rgb(0xd97757), alpha),
    ];
    if let Some(d) = t.board_cal_selected_day {
        day_header_row.push(
            container(action_button(
                "tasks.cal_whole_month",
                ButtonKind::Default,
                30.0,
                false,
                Message::TasksCalSelectDay(d),
                alpha,
            ))
            .width(126.0)
            .into(),
        );
    }

    let mut day_items_col: Vec<Element<'a, Message>> = vec![
        row(day_header_row)
            .spacing(10.0)
            .align_y(Vertical::Center)
            .width(Length::Fill)
            .into(),
        divider(rgba(0xffffff16), alpha),
    ];

    if shown_tasks.is_empty() {
        day_items_col.push(crate::components::list_view::empty_state_with_action(
            "tasks.cal_no_tasks_day",
            "tasks.create_task",
            Message::TasksOpenCreate,
            alpha,
        ));
    } else {
        for (task, is_overdue) in shown_tasks {
            let is_done = matches!(task.status.as_str(), "COMPLETED" | "DONE");
            day_items_col.push(task_card(
                task,
                query_lower,
                t.search_field,
                is_overdue,
                t.selected_ids.contains(&task.id),
                t.dragging_task_id.as_deref() == Some(task.id.as_str()),
                t.check_progress(&task.id, is_done, now),
                alpha,
            ));
        }
    }

    let day_card = container(column(day_items_col).spacing(10.0).width(Length::Fill))
        .padding(16.0)
        .width(Length::Fill)
        .style(crate::components::styles::surface_card_style(alpha));

    column![cal_card, day_card]
        .spacing(14.0)
        .width(Length::Fill)
        .into()
}
