//! Shared layout primitives for CRUD entity cards, detail modals, and modal overlay stacks.
//!
//! Provides consistent key/value rows with search highlighting, read-only detail field
//! boxes, standardized view/edit/delete footers, and full-screen modal stacking.

use crate::components::controls::{action_button, highlighted_text, ButtonKind};
use crate::theme::{faded, rgb, rgba, FONT_LIGHT};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, space, stack, text};
use iced::{Background, Border, Element, Length};

/// Renders a compact inline `caption: value` row with search-term highlighting,
/// substituting the localized `fallback` string when `value` is blank.
pub fn kv_line_with_fallback<'a, M: 'a>(
    caption: &'a str,
    value: &'a str,
    fallback: &'a str,
    query_lower: &str,
    highlight_active: bool,
    alpha: f32,
) -> Element<'a, M> {
    let empty = value.trim().is_empty();
    let display = if empty {
        crate::i18n::lookup(fallback).unwrap_or(fallback)
    } else {
        value.trim()
    };
    let hl = highlight_active && !empty;

    row![
        text(crate::i18n::t_str(caption))
            .font(FONT_LIGHT)
            .size(9.5)
            .color(faded(rgb(0x7d8286), alpha)),
        container(highlighted_text(
            display,
            query_lower,
            hl,
            10.0,
            if empty {
                rgb(0x787c80)
            } else {
                rgb(0xd8d4cf)
            },
            alpha,
        ))
        .width(Length::Fill),
    ]
    .spacing(6.0)
    .align_y(Vertical::Center)
    .width(Length::Fill)
    .into()
}

/// Shorthand for `kv_line_with_fallback` using `"common.not_specified"` as the empty fallback.
pub fn kv_line<'a, M: 'a>(
    caption: &'a str,
    value: &'a str,
    query_lower: &str,
    highlight_active: bool,
    alpha: f32,
) -> Element<'a, M> {
    kv_line_with_fallback(caption, value, "common.not_specified", query_lower, highlight_active, alpha)
}

/// Renders a bordered read-only field card displaying a localized `caption` above `value`,
/// falling back to `fallback` (in muted text) when `value` is empty or whitespace.
pub fn detail_field_with_fallback<'a, M: 'a>(
    caption: &'a str,
    value: &str,
    fallback: &str,
    alpha: f32,
) -> Element<'a, M> {
    let empty = value.trim().is_empty();
    let display = if empty {
        crate::i18n::t_str(fallback).into_owned()
    } else {
        value.trim().to_string()
    };

    container(
        column![
            text(crate::i18n::t_str(caption))
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x898d91), alpha))
                .width(Length::Fill),
            text(display)
                .font(FONT_LIGHT)
                .size(11.5)
                .color(faded(
                    if empty { rgb(0x787c80) } else { rgb(0xf0ece8) },
                    alpha,
                ))
                .width(Length::Fill),
        ]
        .spacing(4.0)
        .width(Length::Fill),
    )
    .padding(12.0)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgb(0x202327), alpha))),
        border: Border {
            color: faded(rgba(0xffffff14), alpha),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// Shorthand for `detail_field_with_fallback` using `"common.not_specified"` when `value` is blank.
pub fn detail_field<'a, M: 'a>(
    caption: &'a str,
    value: &str,
    _feminine_empty: bool,
    alpha: f32,
) -> Element<'a, M> {
    detail_field_with_fallback(caption, value, "common.not_specified", alpha)
}

/// Renders a read-only detail field card with a compact click-to-copy button when `value` is non-empty.
pub fn copyable_detail_field<'a, M: Clone + 'a>(
    caption: &'a str,
    value: &str,
    fallback: &str,
    on_copy: impl FnOnce(String) -> M,
    alpha: f32,
) -> Element<'a, M> {
    let trimmed = value.trim();
    let empty = trimmed.is_empty();
    let display = if empty {
        crate::i18n::t_str(fallback).into_owned()
    } else {
        trimmed.to_string()
    };

    let mut value_row = row![
        text(display)
            .font(FONT_LIGHT)
            .size(11.5)
            .color(faded(
                if empty { rgb(0x787c80) } else { rgb(0xf0ece8) },
                alpha,
            ))
            .width(Length::Fill),
    ]
    .spacing(6.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    if !empty {
        let msg = on_copy(trimmed.to_string());
        value_row = value_row.push(
            iced::widget::button(
                text(crate::i18n::t("ui.copy"))
                    .font(FONT_LIGHT)
                    .size(9.5)
                    .color(faded(rgb(0xd97757), alpha)),
            )
            .padding([2, 7])
            .on_press(msg)
            .style(move |_, status| {
                let hovered = matches!(
                    status,
                    iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
                );
                iced::widget::button::Style {
                    background: Some(Background::Color(faded(
                        if hovered {
                            rgba(0xd9775728)
                        } else {
                            rgba(0xffffff0a)
                        },
                        alpha,
                    ))),
                    text_color: faded(rgb(0xd97757), alpha),
                    border: Border {
                        color: faded(rgba(0xd9775740), alpha),
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                }
            }),
        );
    }

    container(
        column![
            text(crate::i18n::t_str(caption))
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x898d91), alpha))
                .width(Length::Fill),
            value_row,
        ]
        .spacing(4.0)
        .width(Length::Fill),
    )
    .padding(12.0)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgb(0x202327), alpha))),
        border: Border {
            color: faded(rgba(0xffffff14), alpha),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// Message bundle for `detail_modal_footer`, covering both view and edit states.
pub struct DetailFooterActions<M> {
    /// Dispatched when cancelling in-place editing without saving.
    pub on_cancel_edit: M,
    /// Dispatched when submitting in-place edits.
    pub on_save_edit: M,
    /// Dispatched when opening the delete confirmation modal from view mode.
    pub on_delete: M,
    /// Dispatched when switching from view mode into edit mode.
    pub on_start_edit: M,
    /// Dispatched when closing the detail modal.
    pub on_close: M,
}

impl<M> DetailFooterActions<M> {
    /// Constructs a `DetailFooterActions` value from the five modal action messages.
    pub fn new(cancel: M, save: M, delete: M, edit: M, close: M) -> Self {
        Self {
            on_cancel_edit: cancel,
            on_save_edit: save,
            on_delete: delete,
            on_start_edit: edit,
            on_close: close,
        }
    }
}

/// Builds the footer action bar for CRUD detail modals.
///
/// In `editing` mode, displays right-aligned Cancel and Save/Saving buttons (disabled while
/// `edit_busy` is `true`). Otherwise displays optional Delete, `extra_left`, Edit, and Close buttons.
#[allow(clippy::too_many_arguments)]
pub fn detail_modal_footer<'a, M: Clone + 'a>(
    editing: bool,
    edit_busy: bool,
    can_edit: bool,
    can_delete: bool,
    extra_left: Option<Element<'a, M>>,
    actions: DetailFooterActions<M>,
    alpha: f32,
) -> Element<'a, M> {
    let mut footer_items: Vec<Element<'a, M>> = Vec::new();

    if editing {
        footer_items.push(space().width(Length::Fill).into());
        footer_items.push(
            container(action_button(
                "common.cancel",
                ButtonKind::Default,
                44.0,
                edit_busy,
                actions.on_cancel_edit,
                alpha,
            ))
            .width(120.0)
            .into(),
        );
        footer_items.push(
            container(action_button(
                if edit_busy {
                    "common.saving"
                } else {
                    "common.save"
                },
                ButtonKind::Primary,
                44.0,
                edit_busy,
                actions.on_save_edit,
                alpha,
            ))
            .width(146.0)
            .into(),
        );
    } else {
        if can_delete {
            footer_items.push(
                container(action_button(
                    "common.delete",
                    ButtonKind::Danger,
                    44.0,
                    false,
                    actions.on_delete,
                    alpha,
                ))
                .width(116.0)
                .into(),
            );
        }
        if let Some(extra) = extra_left {
            footer_items.push(extra);
        }
        footer_items.push(space().width(Length::Fill).into());
        if can_edit {
            footer_items.push(
                container(action_button(
                    "common.edit",
                    ButtonKind::Primary,
                    44.0,
                    false,
                    actions.on_start_edit,
                    alpha,
                ))
                .width(154.0)
                .into(),
            );
        }
        footer_items.push(
            container(action_button(
                "common.close",
                ButtonKind::Default,
                44.0,
                false,
                actions.on_close,
                alpha,
            ))
            .width(110.0)
            .into(),
        );
    }

    row(footer_items)
        .spacing(10.0)
        .height(44.0)
        .width(Length::Fill)
        .into()
}

/// Stacks active modal overlay `layers` across the full window, or returns an empty spacer
/// when `layers` is empty.
pub fn modal_layers<'a, M: 'a>(layers: Vec<Element<'a, M>>) -> Element<'a, M> {
    if layers.is_empty() {
        space().into()
    } else {
        stack(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

/// Renders a right-edge slide-over Quick-View Drawer with a plain dark scrim,
/// smooth horizontal entrance (`t` in `0.0..=1.0`), colored initials avatar,
/// scrollable body content, and sticky action footer.
#[allow(clippy::too_many_arguments)]
pub fn quick_view_drawer<'a, M: Clone + 'a>(
    win_size: iced::Size,
    t: f32,
    shell_alpha: f32,
    title: String,
    subtitle: String,
    initials: String,
    body: Element<'a, M>,
    footer: Element<'a, M>,
    on_close: M,
) -> Element<'a, M> {
    let eff = (t * shell_alpha).clamp(0.0, 1.0);
    let drawer_w = (win_size.width * 0.36).clamp(340.0, 440.0).min(win_size.width);
    let slide_x = (1.0 - t) * 44.0;

    let scrim = iced::widget::mouse_area(
        container(space())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(rgba(0x00000078), eff))),
                ..container::Style::default()
            }),
    )
    .on_press(on_close.clone());

    let close_btn = action_button("×", ButtonKind::Default, 32.0, false, on_close, eff);

    let header = row![
        crate::components::controls::person_avatar(40.0, None, &initials, eff),
        column![
            text(title)
                .font(crate::theme::FONT_BOLD)
                .size(14.5)
                .color(faded(rgb(0xf5f2ee), eff)),
            text(subtitle)
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), eff)),
        ]
        .spacing(3.0)
        .width(Length::Fill),
        container(close_btn).width(34.0),
    ]
    .spacing(12.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let panel_inner = column![
        header,
        crate::components::controls::divider(rgba(0xffffff16), eff),
        iced::widget::scrollable(
            container(body)
                .padding(iced::Padding {
                    top: 4.0,
                    bottom: 8.0,
                    left: 0.0,
                    right: 6.0,
                })
                .width(Length::Fill),
        )
        .height(Length::Fill)
        .width(Length::Fill),
        crate::components::controls::divider(rgba(0xffffff16), eff),
        footer,
    ]
    .spacing(14.0)
    .width(Length::Fill)
    .height(Length::Fill);

    let drawer = container(panel_inner)
        .width(drawer_w)
        .height(Length::Fill)
        .padding(20.0)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(rgb(0x1b1d20), eff))),
            border: Border {
                color: faded(rgba(0xffffff1f), eff),
                width: 1.0,
                radius: iced::border::Radius {
                    top_left: 16.0,
                    top_right: 0.0,
                    bottom_right: 0.0,
                    bottom_left: 16.0,
                },
            },
            shadow: crate::theme::modal_shadow(eff),
            ..container::Style::default()
        });

    let positioned = crate::theme::at(
        (win_size.width - drawer_w + slide_x).max(0.0),
        0.0,
        drawer_w,
        win_size.height,
        drawer,
    );

    stack![scrim, positioned]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
