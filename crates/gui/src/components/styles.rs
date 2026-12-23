//! Reusable Iced style closures and surface helpers for cards, inputs, and dropdowns.
//!
//! Centralizes consistent borders, focus/hover color transitions, and theme-aware
//! surface backgrounds across Corevia Client forms and lists.

use crate::theme::{faded, is_light, mix, raw_rgb, rgb, rgba};
use corevia_core::season::active_season;
use iced::widget::{button, container, mouse_area, stack, text_input};
use iced::{Background, Border, Color, Element, Length};

/// Builds a `container::Style` closure with a `1.0 px` border, rounded corners (`radius`),
/// and `bg` / `border` colors scaled by `alpha`.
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

/// Builds a `button::Style` with a `1.0 px` border, rounded corners (`radius`), and
/// `bg` / `border` colors scaled by `alpha`.
pub fn bordered_button_style(
    bg: Color,
    border: Color,
    radius: f32,
    alpha: f32,
) -> button::Style {
    button::Style {
        background: Some(Background::Color(faded(bg, alpha))),
        border: Border {
            color: faded(border, alpha),
            width: 1.0,
            radius: radius.into(),
        },
        ..button::Style::default()
    }
}

/// Returns `1.0` for opaque card and sidebar surfaces.
pub fn glass_opacity(_light_alpha: f32, _dark_alpha: f32) -> f32 {
    1.0
}

fn seasonal_card_border(base: Color, strength: f32) -> Color {
    match active_season().rim_hex() {
        Some(hex) => mix(base, faded(raw_rgb(hex), base.a.max(0.24)), strength),
        None => base,
    }
}

/// Returns the primary outer native macOS card surface style (`10.0 px` radius) used for page panels.
pub fn surface_card_style(alpha: f32) -> impl Fn(&iced::Theme) -> container::Style {
    let glass_k = glass_opacity(0.86, 0.82);
    move |_| container::Style {
        background: Some(Background::Color(faded(rgb(0x1f2226), glass_k * alpha))),
        border: Border {
            color: faded(seasonal_card_border(rgba(0xffffff1a), 0.22), alpha),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    }
}

/// Returns a slightly elevated inset macOS card style (`10.0 px` radius) for nested blocks and code.
pub fn inset_card_style(alpha: f32) -> impl Fn(&iced::Theme) -> container::Style {
    let glass_k = glass_opacity(0.84, 0.78);
    move |_| container::Style {
        background: Some(Background::Color(faded(rgb(0x212428), glass_k * alpha))),
        border: Border {
            color: faded(seasonal_card_border(rgba(0xffffff14), 0.18), alpha),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    }
}

/// Overlays the GPU cursor-spotlight sheen and click-origin ripple onto any rounded `10.0 px` card.
pub fn with_spotlight<'a, M: 'a>(
    card: impl Into<Element<'a, M>>,
    alpha: f32,
) -> Element<'a, M> {
    stack![
        card.into(),
        crate::components::spotlight::border_glow(10.0, alpha),
    ]
    .width(Length::Fill)
    .into()
}

/// Wraps `content` in a native macOS `10.0 px` card whose background stays steady on hover
/// while its border sharpens cleanly with `hover_t` (zero background shift or vertical jump).
pub fn hover_surface_card<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    padding: f32,
    hover_t: f32,
    alpha: f32,
    on_enter: M,
    on_exit: M,
) -> Element<'a, M> {
    let glass_k = glass_opacity(0.86, 0.82);
    let bg = faded(rgb(0x1f2226), glass_k);
    let border = seasonal_card_border(mix(rgba(0xffffff18), rgba(0xffffff38), hover_t), 0.24);

    let card = stack![
        container(content)
            .width(Length::Fill)
            .padding(padding)
            .style(bordered_surface_style(bg, border, 10.0, alpha)),
        crate::components::spotlight::border_glow(10.0, alpha),
    ]
    .width(Length::Fill);

    mouse_area(card)
        .on_enter(on_enter)
        .on_exit(on_exit)
        .into()
}

/// Computes a form-control `Border` using the primary accent when `active`,
/// `hover_color` when `hovered`, or `idle_color` otherwise.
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

/// Standard `text_input` style for modal and page form fields, handling focus and hover states.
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

/// Compact borderless-when-idle `text_input` style for inline numeric steppers (e.g., scheduler times).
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

/// Shared `button` style builder for dropdown trigger buttons, supporting an optional
/// accent highlight on hover (`accent_on_hover`) and customizable idle colors.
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

/// Dropdown trigger style for standard form selectors (accent border only while `open`).
pub fn field_dropdown_style(
    open: bool,
    alpha: f32,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    dropdown_trigger_style(open, false, rgb(0x1a1d21), rgba(0xffffff1a), alpha)
}

/// Dropdown trigger style that also highlights the border with the primary accent on hover.
pub fn accent_dropdown_style(
    open: bool,
    alpha: f32,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    dropdown_trigger_style(open, true, rgb(0x1a1d21), rgba(0xffffff1a), alpha)
}

/// Transparent ghost button style with a subtle surface fill on hover/press.
pub fn ghost_button_style(
    radius: f32,
    alpha: f32,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                faded(rgba(0xffffff0e), alpha)
            } else {
                Color::TRANSPARENT
            })),
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// Solid terracotta accent bar style (`2.0 px` radius) for reply quotes and blockquotes.
pub fn accent_bar_style(alpha: f32) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(faded(rgb(0xd97757), alpha))),
        border: Border {
            radius: 2.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}
