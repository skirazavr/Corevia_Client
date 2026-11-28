use crate::theme::{faded, is_light, mix, rgb, rgba};
use iced::widget::{button, container, mouse_area, text_input};
use iced::{Background, Border, Color, Element, Length};

pub fn bordered_surface_style(
    bg: Color,
    border: Color,
    radius: f32,
    alpha: f32,
) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(faded(bg, alpha))),
        border: Border {
            color: faded(border, alpha),
            width: 1.0,
            radius: radius.into(),
        },
        ..container::Style::default()
    }
}

pub fn surface_card_style(alpha: f32) -> impl Fn(&iced::Theme) -> container::Style {
    bordered_surface_style(rgb(0x1b1d20), rgba(0xffffff20), 12.0, alpha)
}

pub fn inset_card_style(alpha: f32) -> impl Fn(&iced::Theme) -> container::Style {
    bordered_surface_style(rgb(0x212428), rgba(0xffffff16), 10.0, alpha)
}

pub fn hover_surface_card<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    padding: f32,
    hover_t: f32,
    alpha: f32,
    on_enter: M,
    on_exit: M,
) -> Element<'a, M> {
    let bg = mix(rgb(0x1b1d20), rgb(0x23262a), hover_t);
    let border = mix(rgba(0xffffff20), rgba(0xffffff38), hover_t);

    let card = container(content)
        .width(Length::Fill)
        .padding(padding)
        .style(bordered_surface_style(bg, border, 12.0, alpha));

    mouse_area(card)
        .on_enter(on_enter)
        .on_exit(on_exit)
        .into()
}

pub fn field_border(
    active: bool,
    hovered: bool,
    hover_color: Color,
    idle_color: Color,
    width: f32,
    radius: f32,
    alpha: f32,
) -> Border {
    Border {
        color: faded(
            if active {
                rgb(0xd97757)
            } else if hovered {
                hover_color
            } else {
                idle_color
            },
            alpha,
        ),
        width,
        radius: radius.into(),
    }
}

pub fn form_input_style(
    alpha: f32,
) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        let hovered = matches!(status, text_input::Status::Hovered);

        text_input::Style {
            background: Background::Color(faded(
                if focused {
                    if is_light() { rgb(0x1b1d20) } else { rgb(0x26292d) }
                } else if hovered {
                    if is_light() { rgb(0x1b1d20) } else { rgb(0x202327) }
                } else if is_light() {
                    rgb(0x1a1d20)
                } else {
                    rgb(0x1a1d21)
                },
                alpha,
            )),
            border: field_border(
                focused,
                hovered,
                rgba(0xffffff32),
                rgba(0xffffff1a),
                1.0,
                10.0,
                alpha,
            ),
            icon: Color::TRANSPARENT,
            placeholder: faded(rgb(0x5a5e62), alpha),
            value: faded(rgb(0xf3f0ec), alpha),
            selection: rgba(0xd9775755),
        }
    }
}

pub fn inline_stepper_input_style(
    disabled: bool,
    alpha: f32,
) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        let hovered = !disabled && matches!(status, text_input::Status::Hovered);

        text_input::Style {
            background: Background::Color(if focused {
                faded(rgb(0x26292d), alpha)
            } else if hovered {
                faded(rgb(0x222529), alpha)
            } else {
                Color::TRANSPARENT
            }),
            border: field_border(
                focused,
                hovered,
                rgba(0xffffff2c),
                Color::TRANSPARENT,
                1.0,
                6.0,
                alpha,
            ),
            icon: Color::TRANSPARENT,
            placeholder: faded(rgb(0x5a5e62), alpha),
            value: faded(
                if disabled { rgb(0x7d8286) } else { rgb(0xf3f0ec) },
                alpha,
            ),
            selection: rgba(0xd9775755),
        }
    }
}

pub fn dropdown_trigger_style(
    open: bool,
    accent_on_hover: bool,
    idle_bg: Color,
    idle_border: Color,
    alpha: f32,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let active = if accent_on_hover { open || hovered } else { open };
        button::Style {
            background: Some(Background::Color(faded(
                if hovered || open {
                    rgb(0x26292d)
                } else {
                    idle_bg
                },
                alpha,
            ))),
            border: field_border(
                active,
                hovered,
                rgba(0xffffff32),
                idle_border,
                1.0,
                10.0,
                alpha,
            ),
            ..button::Style::default()
        }
    }
}

pub fn field_dropdown_style(
    open: bool,
    alpha: f32,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    dropdown_trigger_style(open, false, rgb(0x1a1d21), rgba(0xffffff1a), alpha)
}

pub fn accent_dropdown_style(
    open: bool,
    alpha: f32,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    dropdown_trigger_style(open, true, rgb(0x1a1d21), rgba(0xffffff1a), alpha)
}
