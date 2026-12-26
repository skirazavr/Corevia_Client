//! User account administration view (admin-only).
//!
//! Displays a searchable, field-filtered list of CRM `User` accounts with
//! protected-account guards (hiding deletion for protected users) and a shared
//! animated modal (`UsersModalMode`) supporting user creation (with role
//! selection), profile/category editing, and permanent account deletion.

use crate::views::shell::Page;
use crate::components::controls::{
    action_button, page_scroll, chevron_icon, confirm_modal, divider, dropdown_menu,
    dropdown_option, dropdown_trigger, field_caption, form_field, highlighted_owned,
    highlighted_text, item_card_surface, modal_dialog, search_box, ButtonKind,
};
use crate::theme::{at, faded, label, rgb, rgba, spaced, FONT_LIGHT, FONT_SEMIBOLD};
use crate::Message;
use corevia_core::pagination::PageResult;
use corevia_core::session::User;
use corevia_core::users::{filter_users, role_title, UserRow, UserSearchField};
use iced::alignment::{Horizontal, Vertical};
use iced::animation::Easing;
use crate::i18n::text;
use iced::widget::{button, column, container, row, space};
use iced::{Animation, Background, Border, Element, Length, Padding, Size};
use std::time::{Duration, Instant};

/// Active operation mode for the user management modal dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsersModalMode {
    /// Create a new user account with username, password, and role.
    Create,
    /// Edit an existing user's first name, last name, and categories.
    Edit,
    /// Confirm permanent deletion of a non-protected user account.
    Delete,
}

/// State container for the Users administration page and its create/edit/delete modal.
pub struct Users {
    pub raw: Vec<User>,
    pub filtered: Vec<UserRow>,
    pub page: usize,
    pub total_elements: usize,
    pub total_pages: usize,
    pub loading: bool,
    pub search_text: String,
    pub search_field: UserSearchField,
    pub field_dropdown_open: bool,

    pub modal_mode: UsersModalMode,
    pub modal_open: bool,
    modal_anim: Animation<bool>,

    pub selected_id: String,
    pub selected_username: String,
    pub username_input: String,
    pub password_input: String,
    pub role_input: String,
    pub role_expanded: bool,
    pub first_name_input: String,
    pub last_name_input: String,
    pub categories_input: String,
    /// Available custom RBAC roles loaded from the server.
    pub custom_roles: Vec<corevia_core::flexibility::CustomRoleEntry>,
    /// Selected custom RBAC role ID in the Create User role dropdown (`None` for built-in roles).
    pub selected_custom_role_id: Option<i64>,
}

impl Users {
    /// Creates an empty `Users` state with `"USER"` as the default role input.
    pub fn new() -> Self {
        Self {
            raw: Vec::new(),
            filtered: Vec::new(),
            page: 0,
            total_elements: 0,
            total_pages: 1,
            loading: false,
            search_text: String::new(),
            search_field: UserSearchField::All,
            field_dropdown_open: false,

            modal_mode: UsersModalMode::Create,
            modal_open: false,
            modal_anim: Animation::new(false)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(240)),

            selected_id: String::new(),
            selected_username: String::new(),
            username_input: String::new(),
            password_input: String::new(),
            role_input: "USER".to_string(),
            role_expanded: false,
            first_name_input: String::new(),
            last_name_input: String::new(),
            categories_input: String::new(),
            custom_roles: Vec::new(),
            selected_custom_role_id: None,
        }
    }

    /// Clears loaded users, search filters, status messages, and modal state.
    pub fn clear(&mut self) {
        self.raw.clear();
        self.filtered.clear();
        self.page = 0;
        self.total_elements = 0;
        self.total_pages = 1;
        self.loading = false;
        self.search_text.clear();
        self.search_field = UserSearchField::All;
        self.field_dropdown_open = false;
        self.modal_open = false;
        self.role_expanded = false;
        self.selected_custom_role_id = None;
        self.modal_anim = Animation::new(false)
            .easing(Easing::EaseOutQuart)
            .duration(Duration::from_millis(240));
    }

    /// Replaces the raw user list and recomputes `filtered` using the active search query.
    pub fn set_users(&mut self, list: Vec<User>) {
        self.raw = list;
        self.filtered = filter_users(&self.raw, &self.search_text, self.search_field);
    }

    /// Applies a server-paginated `PageResult<User>` and updates pagination metadata.
    pub fn set_users_page(&mut self, page_res: PageResult<User>) {
        self.page = page_res.zero_based_page();
        self.total_elements = page_res.total_elements;
        self.total_pages = page_res.total_pages.max(1);
        self.set_users(page_res.content);
    }

    /// Updates `search_text` and refreshes the `filtered` user rows.
    pub fn set_search(&mut self, query: String) {
        self.search_text = query;
        self.filtered = filter_users(&self.raw, &self.search_text, self.search_field);
    }

    /// Changes `search_field`, closes the field dropdown, and refreshes `filtered`.
    pub fn set_search_field(&mut self, field: UserSearchField) {
        self.search_field = field;
        self.field_dropdown_open = false;
        self.filtered = filter_users(&self.raw, &self.search_text, self.search_field);
    }

    /// Clears creation form inputs and opens the modal in `UsersModalMode::Create`.
    pub fn open_create(&mut self, now: Instant) {
        self.field_dropdown_open = false;
        self.modal_mode = UsersModalMode::Create;
        self.selected_id.clear();
        self.selected_username.clear();
        self.username_input.clear();
        self.password_input.clear();
        self.role_input = "USER".to_string();
        self.role_expanded = false;
        self.first_name_input.clear();
        self.last_name_input.clear();
        self.categories_input.clear();
        self.selected_custom_role_id = None;
        self.modal_open = true;
        self.modal_anim.go_mut(true, now);
    }

    /// Looks up `id` in `filtered`, populates edit inputs, and opens `UsersModalMode::Edit`.
    pub fn open_edit(&mut self, id: &str, now: Instant) {
        let Some(user) = self.filtered.iter().find(|u| u.id == id).cloned() else {
            return;
        };

        self.field_dropdown_open = false;
        self.modal_mode = UsersModalMode::Edit;
        self.selected_id = user.id;
        self.selected_username = user.username;
        self.first_name_input = user.first_name;
        self.last_name_input = user.last_name;
        self.categories_input = user.categories;
        self.role_input = user.role;
        self.role_expanded = false;
        self.modal_open = true;
        self.modal_anim.go_mut(true, now);
    }

    /// Looks up `id` in `filtered` and opens the `UsersModalMode::Delete` confirmation dialog.
    pub fn open_delete(&mut self, id: &str, now: Instant) {
        let Some(user) = self.filtered.iter().find(|u| u.id == id).cloned() else {
            return;
        };

        self.field_dropdown_open = false;
        self.modal_mode = UsersModalMode::Delete;
        self.selected_id = user.id;
        self.selected_username = user.username;
        self.role_expanded = false;
        self.modal_open = true;
        self.modal_anim.go_mut(true, now);
    }

    /// Closes the user management modal and collapses the role dropdown.
    pub fn close_modal(&mut self, now: Instant) {
        self.modal_open = false;
        self.role_expanded = false;
        self.selected_custom_role_id = None;
        self.modal_anim.go_mut(false, now);
    }

    /// Handles `Escape` by closing an open modal or the search-field dropdown.
    ///
    /// Returns `true` if a popup or modal was closed.
    pub fn handle_escape(&mut self, now: Instant) -> bool {
        if self.modal_open {
            self.close_modal(now);
            return true;
        }
        if self.field_dropdown_open {
            self.field_dropdown_open = false;
            return true;
        }
        false
    }

    /// Returns `true` if the user modal is open or still fading out.
    pub fn modal_visible(&self, now: Instant) -> bool {
        self.modal_open || self.modal_anim.interpolate(0.0, 1.0, now) > 0.001
    }

    /// Returns `true` while the modal animation is active.
    pub fn animating(&self, now: Instant) -> bool {
        self.modal_anim.is_animating(now)
    }
}

/// Renders an account row card with search-highlighted username, full name, and
/// role, exposing Edit and (for non-protected accounts) Delete buttons.
fn user_card<'a>(
    user: &'a UserRow,
    query_lower: &str,
    search_field: UserSearchField,
    compact: bool,
    alpha: f32,
) -> Element<'a, Message> {
    let hl_username = matches!(
        search_field,
        UserSearchField::All | UserSearchField::Username
    );
    let hl_name = matches!(search_field, UserSearchField::All | UserSearchField::Name);
    let hl_role = matches!(search_field, UserSearchField::All | UserSearchField::Role);

    let full_name = format!("{} {}", user.first_name, user.last_name).trim().to_string();
    let role_line = if user.protected_user {
        format!(
            "{} · {}",
            role_title(&user.role),
            crate::i18n::t("users.protected_account")
        )
    } else {
        role_title(&user.role).to_string()
    };

    let info = column![
        highlighted_text(
            &user.username,
            query_lower,
            hl_username,
            13.0,
            rgb(0xf5f2ee),
            alpha,
        ),
        highlighted_owned(
            if full_name.is_empty() {
                "—".to_string()
            } else {
                full_name
            },
            query_lower,
            hl_name,
            11.0,
            rgb(0xa0a3a5),
            alpha,
        ),
        highlighted_owned(
            role_line,
            query_lower,
            hl_role,
            10.0,
            rgb(0x84898e),
            alpha,
        ),
    ]
    .spacing(if compact { 4.0 } else { 5.0 })
    .width(Length::Fill);

    let edit_btn = action_button(
        "users.edit",
        ButtonKind::Default,
        if compact { 38.0 } else { 40.0 },
        false,
        Message::UsersOpenEdit(user.id.clone()),
        alpha,
    );

    if compact {
        let mut btns: Vec<Element<'a, Message>> =
            vec![container(edit_btn).width(Length::FillPortion(1)).into()];

        if !user.protected_user {
            btns.push(
                container(action_button(
                    "users.delete",
                    ButtonKind::Danger,
                    38.0,
                    false,
                    Message::UsersOpenDelete(user.id.clone()),
                    alpha,
                ))
                .width(Length::FillPortion(1))
                .into(),
            );
        }

        let inner = column![
            info,
            row(btns).spacing(8.0).height(38.0).width(Length::Fill),
        ]
        .spacing(12.0)
        .width(Length::Fill);

        item_card_surface(inner, Padding::from(16.0), alpha)
    } else {
        let mut items: Vec<Element<'a, Message>> = vec![
            container(info)
                .width(Length::Fill)
                .align_y(Vertical::Center)
                .into(),
            container(edit_btn)
                .width(120.0)
                .align_y(Vertical::Center)
                .into(),
        ];

        if !user.protected_user {
            items.push(
                container(action_button(
                    "users.delete",
                    ButtonKind::Danger,
                    40.0,
                    false,
                    Message::UsersOpenDelete(user.id.clone()),
                    alpha,
                ))
                .width(108.0)
                .align_y(Vertical::Center)
                .into(),
            );
        }

        let inner = row(items)
            .spacing(12.0)
            .align_y(Vertical::Center)
            .width(Length::Fill);

        item_card_surface(
            inner,
            Padding {
                top: 16.0,
                bottom: 16.0,
                left: 20.0,
                right: 20.0,
            },
            alpha,
        )
    }
}

/// Renders the Users administration page with search toolbar, scrollable account
/// list, and inline error/success status footers.
pub fn view<'a>(
    u: &'a Users,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let compact = ww < 860.0;
    let page_padding = (ww * 0.035).clamp(16.0, 34.0);
    let content_w = (ww - page_padding * 2.0).max(0.0);
    let content_h = (ph - page_padding * 2.0).max(0.0);
    let title_size = crate::theme::page_title_size(ww);
    let query_lower = u.search_text.trim().to_lowercase();

    let field_trigger = dropdown_menu(
        dropdown_trigger(
            u.search_field.label(),
            u.field_dropdown_open,
            Message::UsersToggleFieldDropdown,
            alpha,
        ),
        u.field_dropdown_open,
        || {
            UserSearchField::ALL
                .into_iter()
                .map(|f| {
                    dropdown_option(
                        f.short_label(),
                        u.search_field == f,
                        Message::UsersFieldSelected(f),
                        alpha,
                    )
                })
                .collect()
        },
        240.0,
        alpha,
        Message::UsersToggleFieldDropdown,
    );

    let toolbar: Element<'a, Message> = if compact {
        column![
            row![
                container(search_box(
                    "users.search_users",
                    &u.search_text,
                    Message::UsersSearchChanged,
                    alpha,
                ))
                .width(Length::Fill),
                container(field_trigger).width(184.0),
            ]
            .spacing(8.0)
            .height(48.0)
            .width(Length::Fill),
            row![
                container(crate::components::controls::refresh_button(
                    44.0,
                    u.loading,
                    Message::UsersRefresh,
                    alpha,
                    now,
                ))
                .width(Length::FillPortion(1)),
                container(action_button(
                    "users.create_user_2",
                    ButtonKind::Primary,
                    44.0,
                    false,
                    Message::UsersOpenCreate,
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
                "users.search_users",
                &u.search_text,
                Message::UsersSearchChanged,
                alpha,
            ))
            .width(Length::Fill),
            container(field_trigger).width(196.0),
            container(crate::components::controls::refresh_button(
                48.0,
                u.loading,
                Message::UsersRefresh,
                alpha,
                now,
            ))
            .width(148.0),
            container(action_button(
                "users.create_user_2",
                ButtonKind::Primary,
                48.0,
                false,
                Message::UsersOpenCreate,
                alpha,
            ))
            .width(196.0),
        ]
        .spacing(10.0)
        .height(48.0)
        .width(Length::Fill)
        .into()
    };

    let section_bar = row![
        text(spaced("users.accounts", 1.0, 10.0))
            .font(FONT_SEMIBOLD)
            .size(10.0)
            .color(faded(rgb(0xa7a29d), alpha))
            .height(Length::Fill)
            .align_y(Vertical::Center),
        container(divider(rgba(0xffffff1e), alpha))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    ]
    .spacing(14.0)
    .height(34.0)
    .width(Length::Fill);

    let mut list_items: Vec<Element<'a, Message>> = u
        .filtered
        .iter()
        .map(|user| user_card(user, &query_lower, u.search_field, compact, alpha))
        .collect();

    if u.filtered.is_empty() && !u.loading {
        list_items.push(
            container(
                label("users.no_users_found", 11.0, faded(rgb(0x92969a), alpha))
                    .font(FONT_LIGHT)
                    .align_x(Horizontal::Center),
            )
            .width(Length::Fill)
            .height(76.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(rgb(0x1c1e21), alpha))),
                border: Border {
                    color: faded(rgba(0xffffff16), alpha),
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..container::Style::default()
            })
            .into(),
        );
    }

    if u.total_pages > 1 {
        list_items.push(crate::components::list_view::pagination_bar(
            u.page,
            u.total_pages,
            u.total_elements,
            18,
            Message::UsersPageSelected,
            alpha,
        ));
    }

    if u.loading && u.filtered.is_empty() {
        list_items.push(
            container(
                label("users.loading_users", 10.0, faded(rgb(0xa5a19d), alpha))
                    .font(FONT_LIGHT)
                    .align_x(Horizontal::Center),
            )
            .width(Length::Fill)
            .height(54.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(rgb(0x1c1e21), alpha))),
                border: Border {
                    radius: 12.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into(),
        );
    }

    let scroll_extra = 11.0_f32.min(page_padding);
    let scroll_list = page_scroll(Page::Users, 
        column(crate::components::animation::stagger_items(list_items, 1))
            .spacing(10.0)
            .width(Length::Fill),
        4.0,
        scroll_extra,
        8.0,
        alpha,
    );

    let page_rows: Vec<Element<'a, Message>> = vec![
        container(
            column![
                container(crate::components::controls::page_title_with_help(
                    "common.users",
                    "help.page.users",
                    title_size,
                    alpha,
                ))
                    .width(Length::Fill)
                    .height(38.0),
                container(
                    label(
                        "users.manage_user_accounts_and_access_permissions",
                        10.0,
                        faded(rgb(0x898d91), alpha),
                    )
                    .font(FONT_LIGHT),
                )
                .width(Length::Fill)
                .height(25.0),
                space().height(17.0),
                toolbar,
                space().height(18.0),
                section_bar,
            ]
            .width(Length::Fill),
        )
        .width(content_w)
        .into(),
        container(scroll_list)
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
    ];

    let body = container(column(page_rows).width(Length::Fill).height(content_h))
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

/// Renders the unified role dropdown selector (built-in + custom RBAC roles)
/// used when creating a new user account.
fn role_field(u: &Users, alpha: f32) -> Element<'_, Message> {
    let selected_label: &str = u
        .selected_custom_role_id
        .and_then(|cid| u.custom_roles.iter().find(|r| r.id == cid))
        .map(|r| {
            if r.name.trim().is_empty() {
                r.code.as_str()
            } else {
                r.name.as_str()
            }
        })
        .unwrap_or_else(|| role_title(&u.role_input));

    let expanded = u.role_expanded;
    let trigger = button(
        row![
            label(selected_label, 12.0, faded(rgb(0xf3f0ec), alpha)).font(FONT_SEMIBOLD),
            container(chevron_icon(
                expanded,
                faded(if expanded { rgb(0xd97757) } else { rgb(0xa5a19d) }, alpha),
            ))
            .height(Length::Fill)
            .align_y(Vertical::Center),
        ]
        .spacing(12.0)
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
    .on_press(Message::UsersToggleRoleDropdown)
    .style(crate::components::styles::field_dropdown_style(
        expanded, alpha,
    ));

    let anchored = dropdown_menu(
        trigger,
        expanded,
        || {
            let mut opts: Vec<Element<'_, Message>> = ["USER", "MANAGER", "ADMIN"]
                .into_iter()
                .map(|role| {
                    dropdown_option(
                        role_title(role),
                        u.selected_custom_role_id.is_none() && u.role_input == role,
                        Message::UsersRoleSelected(role.to_string()),
                        alpha,
                    )
                })
                .collect();

            let custom: Vec<&corevia_core::flexibility::CustomRoleEntry> = u
                .custom_roles
                .iter()
                .filter(|r| !r.system_role)
                .collect();

            if !custom.is_empty() {
                opts.push(
                    container(divider(rgba(0xffffff18), alpha))
                        .padding(Padding {
                            top: 4.0,
                            bottom: 4.0,
                            left: 8.0,
                            right: 8.0,
                        })
                        .width(Length::Fill)
                        .into(),
                );
                for role in custom {
                    let caption = if role.name.trim().is_empty() {
                        role.code.as_str()
                    } else {
                        role.name.as_str()
                    };
                    opts.push(dropdown_option(
                        caption,
                        u.selected_custom_role_id == Some(role.id),
                        Message::UsersCustomRoleSelected(role.id),
                        alpha,
                    ));
                }
            }

            opts
        },
        260.0,
        alpha,
        Message::UsersToggleRoleDropdown,
    );

    column![
        field_caption("users.role", alpha),
        space().height(8.0),
        anchored,
    ]
    .width(Length::Fill)
    .into()
}

/// Renders the active user management modal according to `UsersModalMode`
/// (`Create`, `Edit`, or `Delete`).
pub fn modal_view<'a>(
    u: &'a Users,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let progress = u.modal_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    if u.modal_mode == UsersModalMode::Delete {
        return confirm_modal(
            size,
            progress,
            shell_alpha,
            "users.delete_account",
            Some(u.selected_username.clone()),
            "users.this_user_will_be_permanently_deleted_this_actio",
            "common.delete",
            ButtonKind::Danger,
            false,
            Message::UsersCloseModal,
            Message::UsersConfirmDelete,
            Message::Noop,
        );
    }

    let is_create = u.modal_mode == UsersModalMode::Create;
    let title = if is_create {
        "users.create_user"
    } else {
        "users.edit_user"
    };
    let subtitle = if is_create {
        crate::i18n::t("users.fill_in_the_new_account_details").to_string()
    } else {
        u.selected_username.clone()
    };

    let user_len = u.username_input.trim().chars().count();
    let pass_len = u.password_input.chars().count();
    let create_invalid = is_create && (!(3..=100).contains(&user_len) || !(8..=255).contains(&pass_len));

    let body: Element<'a, Message> = if is_create {
        let user_hint: Element<'a, Message> = if user_len == 0 {
            space().height(0.0).into()
        } else if (3..=100).contains(&user_len) {
            text(format!("✓ {}", crate::i18n::t("users.field_valid")))
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x8faf9a), alpha))
                .into()
        } else {
            let rem = 3usize.saturating_sub(user_len).to_string();
            text(crate::i18n::tf("users.chars_remaining", &[&rem]))
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0xd9a857), alpha))
                .into()
        };

        let pass_hint: Element<'a, Message> = if pass_len == 0 {
            space().height(0.0).into()
        } else if (8..=255).contains(&pass_len) {
            text(format!("✓ {}", crate::i18n::t("users.field_valid")))
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x8faf9a), alpha))
                .into()
        } else {
            let rem = 8usize.saturating_sub(pass_len).to_string();
            text(crate::i18n::tf("users.chars_remaining", &[&rem]))
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0xd9a857), alpha))
                .into()
        };

        column![
            column![
                form_field(
                    "users.username",
                    "users.enter_username",
                    &u.username_input,
                    false,
                    Message::UsersUsernameInput,
                    alpha,
                ),
                user_hint,
            ]
            .spacing(4.0)
            .width(Length::Fill),
            column![
                form_field(
                    "common.password",
                    "common.enter_your_password",
                    &u.password_input,
                    true,
                    Message::UsersPasswordInput,
                    alpha,
                ),
                pass_hint,
            ]
            .spacing(4.0)
            .width(Length::Fill),
            role_field(u, alpha),
        ]
        .spacing(12.0)
        .width(Length::Fill)
        .into()
    } else {
        column![
            form_field(
                "common.first_name",
                "users.enter_first_name",
                &u.first_name_input,
                false,
                Message::UsersFirstNameInput,
                alpha,
            ),
            form_field(
                "common.last_name",
                "users.enter_last_name",
                &u.last_name_input,
                false,
                Message::UsersLastNameInput,
                alpha,
            ),
            form_field(
                "users.categories",
                "users.comma_separated",
                &u.categories_input,
                false,
                Message::UsersCategoriesInput,
                alpha,
            ),
        ]
        .spacing(12.0)
        .width(Length::Fill)
        .into()
    };

    let footer = row![
        container(action_button(
            "common.cancel",
            ButtonKind::Default,
            44.0,
            false,
            Message::UsersCloseModal,
            alpha,
        ))
        .width(Length::FillPortion(1)),
        container(action_button(
            if is_create { "common.create" } else { "common.save" },
            ButtonKind::Primary,
            44.0,
            create_invalid,
            Message::UsersSubmitModal,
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
        540.0,
        560.0,
        progress,
        shell_alpha,
        title,
        Some(subtitle),
        None,
        body,
        None,
        footer,
        Message::UsersCloseModal,
        Message::Noop,
    )
}
