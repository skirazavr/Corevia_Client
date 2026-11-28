use crate::components::controls::{action_button, highlighted_text, ButtonKind};
use crate::theme::{faded, rgb, rgba, FONT_LIGHT};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, space, stack, text};
use iced::{Background, Border, Element, Length};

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

pub fn kv_line<'a, M: 'a>(
    caption: &'a str,
    value: &'a str,
    query_lower: &str,
    highlight_active: bool,
    alpha: f32,
) -> Element<'a, M> {
    kv_line_with_fallback(caption, value, "common.not_specified", query_lower, highlight_active, alpha)
}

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

pub fn detail_field<'a, M: 'a>(
    caption: &'a str,
    value: &str,
    _feminine_empty: bool,
    alpha: f32,
) -> Element<'a, M> {
    detail_field_with_fallback(caption, value, "common.not_specified", alpha)
}

pub struct DetailFooterActions<M> {
    pub on_cancel_edit: M,
    pub on_save_edit: M,
    pub on_delete: M,
    pub on_start_edit: M,
    pub on_close: M,
}

impl<M> DetailFooterActions<M> {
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

pub fn modal_layers<'a, M: 'a>(layers: Vec<Element<'a, M>>) -> Element<'a, M> {
    if layers.is_empty() {
        space().into()
    } else {
        stack(layers).width(Length::Fill).height(Length::Fill).into()
    }
}
