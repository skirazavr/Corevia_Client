//! Corevia UI Engine reusable widgets: Bento cards, KPI tiles, custom thin scrollbars,
//! sidebar rail, buttons (with dark text on filled accent/danger), inputs, pills, and live chart.

use crate::icon::AppIcon;
use crate::theme::{Palette, SANS, SANS_BOLD, SANS_MEDIUM, SANS_SEMIBOLD};
use iced::alignment::Vertical;
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::widget::{
    button, checkbox, column, container, progress_bar, row, scrollable, space, text, text_input,
};
use iced::{
    mouse, Background, Border, Color, Element, Length, Padding, Point, Rectangle, Renderer, Shadow,
    Theme, Vector,
};

/// Button visual intent. Filled `Primary` and `Danger` buttons always use dark foreground text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Primary,
    Secondary,
    Danger,
}

/// Wraps `content` in Corevia's sleek 4 px floating scrollbar with a transparent track
/// and smooth hover/drag thumb highlighting.
pub fn app_scroll<'a, M: 'a>(
    p: Palette,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    scrollable(
        container(content)
            .width(Length::Fill)
            .padding(Padding {
                top: 0.0,
                bottom: 0.0,
                left: 0.0,
                right: 6.0,
            }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::new()
            .width(4.0)
            .scroller_width(4.0)
            .margin(2.0),
    ))
    .style(move |theme, status| {
        let mut style = scrollable::default(theme, status);
        let scroller_color = match status {
            scrollable::Status::Dragged { .. } => p.accent,
            scrollable::Status::Hovered {
                is_vertical_scrollbar_hovered: true,
                ..
            } => p.accent_hover,
            scrollable::Status::Hovered { .. } => Color {
                a: 0.34,
                ..p.text_muted
            },
            scrollable::Status::Active { .. } => Color {
                a: 0.18,
                ..p.text_muted
            },
        };
        style.container.background = None;
        style.vertical_rail.background = None;
        style.vertical_rail.border = Border::default();
        style.vertical_rail.scroller.background = Background::Color(scroller_color);
        style.vertical_rail.scroller.border = Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 999.0.into(),
        };
        style
    })
    .into()
}

/// Corevia rounded Bento card surface with subtle hairline border and soft elevation shadow.
pub fn bento_card<'a, M: 'a>(
    p: Palette,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    container(content)
        .padding(18)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.bg_card)),
            border: Border {
                color: p.border_subtle,
                width: 1.0,
                radius: 16.0.into(),
            },
            shadow: Shadow {
                color: Color {
                    a: if p.light { 0.06 } else { 0.25 },
                    ..Color::BLACK
                },
                offset: Vector::new(0.0, 6.0),
                blur_radius: 18.0,
            },
            ..container::Style::default()
        })
        .into()
}

/// Corevia KPI metric Bento tile.
pub fn kpi_card<'a, M: 'a>(
    p: Palette,
    title: &'a str,
    value: String,
    subtitle: String,
    accent: Color,
) -> Element<'a, M> {
    bento_card(
        p,
        column![
            row![
                text(title).font(SANS_MEDIUM).size(12).color(p.text_muted),
                space().width(Length::Fill),
                status_dot(accent),
            ]
            .align_y(Vertical::Center),
            text(value).font(SANS_BOLD).size(26).color(p.text_primary),
            text(subtitle).font(SANS).size(11.5).color(p.text_muted),
        ]
        .spacing(6),
    )
}

/// Sidebar brand header displaying the real raster `AppIcon` inside a soft rounded frame.
pub fn brand_header<'a, M: 'a>(
    p: Palette,
    icon: &AppIcon,
    title: &'a str,
    subtitle: &'a str,
    compact: bool,
) -> Element<'a, M> {
    let badge = container(icon.widget(28.0)).padding(3).style(move |_| {
        container::Style {
            background: Some(Background::Color(Color {
                a: 0.12,
                ..p.accent
            })),
            border: Border {
                color: p.border_subtle,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..container::Style::default()
        }
    });

    if compact {
        container(badge)
            .width(Length::Fill)
            .center_x(Length::Fill)
            .into()
    } else {
        row![
            badge,
            column![
                text(title).font(SANS_BOLD).size(14).color(p.text_primary),
                text(subtitle).font(SANS_MEDIUM).size(10.5).color(p.accent),
            ]
            .spacing(1),
        ]
        .spacing(10)
        .align_y(Vertical::Center)
        .into()
    }
}

/// Collapsible left navigation rail container.
pub fn sidebar_shell<'a, M: 'a>(
    p: Palette,
    width: f32,
    header: Element<'a, M>,
    nav_items: Element<'a, M>,
    footer: Element<'a, M>,
) -> Element<'a, M> {
    container(
        column![header, nav_items, space().height(Length::Fill), footer]
            .spacing(14)
            .padding(Padding::from([14, 10])),
    )
    .width(Length::Fixed(width))
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(Color {
            a: 0.85,
            ..p.bg_sidebar
        })),
        border: Border {
            color: p.border_divider,
            width: 1.0,
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

/// Sidebar navigation button accepting any icon widget (raster or vector).
pub fn nav_item<'a, M: Clone + 'a>(
    p: Palette,
    label: &'a str,
    icon: Element<'a, M>,
    is_active: bool,
    compact: bool,
    on_press: M,
) -> Element<'a, M> {
    let content: Element<'a, M> = if compact {
        container(icon)
            .width(Length::Fill)
            .center_x(Length::Fill)
            .into()
    } else {
        row![
            icon,
            text(label)
                .font(if is_active { SANS_SEMIBOLD } else { SANS })
                .size(13)
                .color(if is_active {
                    p.text_primary
                } else {
                    p.text_secondary
                }),
        ]
        .spacing(10)
        .align_y(Vertical::Center)
        .into()
    };

    button(content)
        .padding([10, 12])
        .width(Length::Fill)
        .on_press(on_press)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered);
            button::Style {
                background: Some(Background::Color(if is_active {
                    Color {
                        a: 0.16,
                        ..p.accent
                    }
                } else if hovered {
                    p.bg_elevated
                } else {
                    Color::TRANSPARENT
                })),
                text_color: if is_active {
                    p.text_primary
                } else {
                    p.text_secondary
                },
                border: Border {
                    color: if is_active {
                        Color {
                            a: 0.35,
                            ..p.accent
                        }
                    } else {
                        Color::TRANSPARENT
                    },
                    width: 1.0,
                    radius: 11.0.into(),
                },
                ..button::Style::default()
            }
        })
        .into()
}

/// Rounded pill selector button for presets, filters, or segmented options.
pub fn pill_btn<'a, M: Clone + 'a>(
    p: Palette,
    label: &'a str,
    selected: bool,
    on_press: M,
) -> Element<'a, M> {
    button(
        text(label)
            .font(if selected { SANS_SEMIBOLD } else { SANS })
            .size(12),
    )
    .padding([6, 13])
    .on_press(on_press)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if selected {
                Color {
                    a: 0.22,
                    ..p.accent
                }
            } else if hovered {
                p.bg_elevated
            } else {
                p.bg_card
            })),
            text_color: if selected {
                p.text_primary
            } else {
                p.text_secondary
            },
            border: Border {
                color: if selected {
                    p.accent
                } else {
                    p.border_subtle
                },
                width: 1.0,
                radius: 999.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

/// Corevia styled action button (`Primary`, `Secondary`, `Danger`).
pub fn action_btn<'a, M: Clone + 'a>(
    p: Palette,
    label: &'a str,
    kind: BtnKind,
    on_press: Option<M>,
) -> Element<'a, M> {
    let mut b = button(text(label).font(SANS_BOLD).size(12.5))
        .padding([10, 18])
        .style(move |_, status| {
            let (bg, border, fg) = match (kind, status) {
                (BtnKind::Primary, button::Status::Hovered) => {
                    (p.accent_hover, p.accent_hover, p.accent_text)
                }
                (BtnKind::Primary, button::Status::Pressed) => {
                    (p.accent_dark, p.accent_dark, p.accent_text)
                }
                (BtnKind::Primary, button::Status::Disabled) => {
                    (p.bg_elevated, p.border_subtle, p.text_dim)
                }
                (BtnKind::Primary, _) => (p.accent, p.accent, p.accent_text),

                (BtnKind::Danger, button::Status::Hovered) => {
                    (p.rose_hover, p.rose_hover, p.accent_text)
                }
                (BtnKind::Danger, button::Status::Disabled) => {
                    (p.bg_elevated, p.border_subtle, p.text_dim)
                }
                (BtnKind::Danger, _) => (p.rose, p.rose, p.accent_text),

                (BtnKind::Secondary, button::Status::Hovered) => {
                    (p.bg_elevated, p.border_strong, p.text_primary)
                }
                (BtnKind::Secondary, button::Status::Disabled) => {
                    (p.bg_input, p.border_divider, p.text_dim)
                }
                (BtnKind::Secondary, _) => (p.bg_card, p.border_subtle, p.text_primary),
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: fg,
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 11.0.into(),
                },
                ..button::Style::default()
            }
        });
    if let Some(m) = on_press {
        b = b.on_press(m);
    }
    b.into()
}

/// Returns Corevia's rounded `text_input::Style`.
pub fn input_style(p: Palette, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    let hovered = matches!(status, text_input::Status::Hovered);
    text_input::Style {
        background: Background::Color(if focused {
            p.bg_input_focus
        } else {
            p.bg_input
        }),
        border: Border {
            color: if focused {
                p.accent
            } else if hovered {
                p.border_strong
            } else {
                p.border_subtle
            },
            width: 1.0,
            radius: 10.0.into(),
        },
        icon: Color::TRANSPARENT,
        placeholder: p.text_dim,
        value: p.text_primary,
        selection: Color {
            a: 0.35,
            ..p.accent
        },
    }
}

/// Labeled text input field styled with Corevia Merriweather typography.
pub fn labeled_input<'a, M: Clone + 'a>(
    p: Palette,
    label_txt: &'a str,
    placeholder: &'a str,
    value: &'a str,
    secure: bool,
    on_input: fn(String) -> M,
) -> Element<'a, M> {
    column![
        text(label_txt)
            .font(SANS_MEDIUM)
            .size(11.5)
            .color(p.text_muted),
        text_input(placeholder, value)
            .font(SANS)
            .secure(secure)
            .on_input(on_input)
            .padding([9, 12])
            .size(12.5)
            .style(move |_, status| input_style(p, status)),
    ]
    .spacing(5)
    .width(Length::Fill)
    .into()
}

/// Corevia styled checkbox with accent fill and dark check icon.
pub fn styled_checkbox<'a, M: Clone + 'a>(
    p: Palette,
    label_txt: &'a str,
    checked: bool,
    on_toggle: fn(bool) -> M,
) -> Element<'a, M> {
    checkbox(checked)
        .label(label_txt)
        .font(SANS)
        .text_size(12.5)
        .on_toggle(on_toggle)
        .style(move |_, status| {
            let is_checked = matches!(
                status,
                checkbox::Status::Active { is_checked: true }
                    | checkbox::Status::Hovered { is_checked: true }
                    | checkbox::Status::Disabled { is_checked: true }
            );
            checkbox::Style {
                background: Background::Color(if is_checked { p.accent } else { p.bg_input }),
                icon_color: p.accent_text,
                border: Border {
                    color: if is_checked {
                        p.accent
                    } else {
                        p.border_strong
                    },
                    width: 1.0,
                    radius: 6.0.into(),
                },
                text_color: Some(p.text_secondary),
            }
        })
        .into()
}

/// Rounded 6 px Corevia progress bar.
pub fn styled_progress_bar<'a, M: 'a>(
    p: Palette,
    value: f32,
    bar_color: Color,
) -> Element<'a, M> {
    progress_bar(0.0..=1.0, value)
        .girth(6.0)
        .style(move |_| progress_bar::Style {
            background: Background::Color(p.bg_input),
            bar: Background::Color(bar_color),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
        })
        .into()
}

/// Compact pill badge with a colored status dot.
pub fn legend_pill<'a, M: 'a>(p: Palette, label: &'a str, color: Color) -> Element<'a, M> {
    container(
        row![
            status_dot(color),
            text(label)
                .font(SANS_MEDIUM)
                .size(11)
                .color(p.text_secondary),
        ]
        .spacing(6)
        .align_y(Vertical::Center),
    )
    .padding([4, 10])
    .style(move |_| container::Style {
        background: Some(Background::Color(p.bg_elevated)),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: 999.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// 8 px circular status indicator dot.
pub fn status_dot<'a, M: 'a>(color: Color) -> Element<'a, M> {
    container(space().width(Length::Fixed(8.0)).height(Length::Fixed(8.0)))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// Theme-reactive shimmer loading skeleton (`G5`) driven by a normalized `phase` in `0.0..=1.0`.
pub fn shimmer_skeleton<'a, M: 'a>(
    p: Palette,
    width: impl Into<Length>,
    height: f32,
    radius: f32,
    phase: f32,
) -> Element<'a, M> {
    let wave = ((phase * std::f32::consts::TAU).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
    let mix = 0.06 + wave * 0.12;
    let bg = Color {
        r: p.bg_elevated.r + (p.accent.r - p.bg_elevated.r) * mix,
        g: p.bg_elevated.g + (p.accent.g - p.bg_elevated.g) * mix,
        b: p.bg_elevated.b + (p.accent.b - p.bg_elevated.b) * mix,
        a: 0.72 + wave * 0.22,
    };
    container(space().width(Length::Fill).height(Length::Fixed(height)))
        .width(width)
        .height(Length::Fixed(height))
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: p.border_subtle,
                width: 1.0,
                radius: radius.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// Dual-series live telemetry area & line chart with a breathing endpoint halo
/// and interactive hover crosshair + value tooltip (`X2`).
pub struct TelemetryChart<'a> {
    pub primary: &'a [f64],
    pub secondary: &'a [f64],
    pub p: Palette,
    pub pulse: f32,
}

impl<M> canvas::Program<M> for TelemetryChart<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;

        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 12.0.into()),
            self.p.bg_input,
        );
        for i in 1..4 {
            let y = h * (i as f32 / 4.0);
            frame.stroke(
                &Path::line(Point::new(0.0, y), Point::new(w, y)),
                Stroke::default()
                    .with_width(1.0)
                    .with_color(self.p.border_divider),
            );
        }

        draw_series(&mut frame, w, h, self.primary, self.p.accent_hover, self.pulse);
        draw_series(&mut frame, w, h, self.secondary, self.p.amber, self.pulse);

        // Interactive hover crosshair & floating value pill (`X2`)
        if let Some(pos) = cursor.position_in(bounds)
            && self.primary.len() >= 2
        {
            let max_idx = self.primary.len() - 1;
            let idx = ((pos.x / w.max(1.0)) * max_idx as f32)
                .round()
                .clamp(0.0, max_idx as f32) as usize;
            let x = (idx as f32 / max_idx as f32) * w;

            frame.stroke(
                &Path::line(Point::new(x, 6.0), Point::new(x, h - 6.0)),
                Stroke::default()
                    .with_width(1.0)
                    .with_color(Color { a: 0.45, ..self.p.accent }),
            );

            let pad_y = 16.0;
            let usable_h = (h - pad_y * 2.0).max(1.0);
            let p_val = self.primary[idx];
            let p_max = self.primary.iter().copied().fold(1.0_f64, f64::max);
            let p_y = h - pad_y - (p_val / p_max).clamp(0.0, 1.0) as f32 * usable_h;
            frame.fill(&Path::circle(Point::new(x, p_y), 4.5), self.p.accent_hover);
            frame.stroke(
                &Path::circle(Point::new(x, p_y), 6.5),
                Stroke::default()
                    .with_width(1.2)
                    .with_color(Color { a: 0.55, ..self.p.text_primary }),
            );

            let s_val = self.secondary.get(idx).copied();
            let tooltip_text = match s_val {
                Some(sv) => format!("{p_val:.1}  |  {sv:.1}"),
                None => format!("{p_val:.1}"),
            };
            let pill_w = (tooltip_text.len() as f32 * 6.8 + 18.0).max(68.0);
            let pill_h = 24.0;
            let pill_x = if x + 10.0 + pill_w > w - 6.0 {
                (x - pill_w - 10.0).max(6.0)
            } else {
                x + 10.0
            };
            let pill_y = (p_y - pill_h * 0.5).clamp(6.0, (h - pill_h - 6.0).max(6.0));

            let pill_rect = Path::rounded_rectangle(
                Point::new(pill_x, pill_y),
                iced::Size::new(pill_w, pill_h),
                7.0.into(),
            );
            frame.fill(&pill_rect, Color { a: 0.92, ..self.p.bg_card });
            frame.stroke(
                &pill_rect,
                Stroke::default().with_width(1.0).with_color(self.p.border_strong),
            );
            frame.fill_text(canvas::Text {
                content: tooltip_text,
                position: Point::new(pill_x + 9.0, pill_y + 5.5),
                color: self.p.text_primary,
                size: 11.0.into(),
                font: SANS_SEMIBOLD,
                ..canvas::Text::default()
            });
        }

        vec![frame.into_geometry()]
    }
}

fn draw_series(frame: &mut Frame, w: f32, h: f32, data: &[f64], color: Color, pulse: f32) {
    if data.len() < 2 {
        return;
    }
    let max_val = data.iter().copied().fold(1.0_f64, f64::max);
    let step_x = w / (data.len() - 1) as f32;
    let pad_y = 16.0;
    let usable_h = (h - pad_y * 2.0).max(1.0);

    let mut last_pt = Point::ORIGIN;
    let area = Path::new(|b| {
        b.move_to(Point::new(0.0, h));
        for (i, &val) in data.iter().enumerate() {
            let x = i as f32 * step_x;
            let norm = (val / max_val).clamp(0.0, 1.0) as f32;
            let y = h - pad_y - norm * usable_h;
            last_pt = Point::new(x, y);
            b.line_to(last_pt);
        }
        b.line_to(Point::new(w, h));
        b.close();
    });
    frame.fill(&area, Color { a: 0.13, ..color });

    let line = Path::new(|b| {
        for (i, &val) in data.iter().enumerate() {
            let x = i as f32 * step_x;
            let norm = (val / max_val).clamp(0.0, 1.0) as f32;
            let y = h - pad_y - norm * usable_h;
            if i == 0 {
                b.move_to(Point::new(x, y));
            } else {
                b.line_to(Point::new(x, y));
            }
        }
    });
    frame.stroke(&line, Stroke::default().with_width(2.2).with_color(color));

    let halo_r = 6.0 + pulse * 4.5;
    let halo_a = 0.24 - pulse * 0.10;
    frame.fill(&Path::circle(last_pt, halo_r), Color { a: halo_a, ..color });
    frame.fill(&Path::circle(last_pt, 3.0), color);
}

/// Heatmap intensity cell (`intensity` in `0.0..=1.0`) for calendars and sales activity grids.
pub fn heatmap_tile<'a, M: 'a>(
    p: Palette,
    label: impl Into<String>,
    intensity: f32,
) -> Element<'a, M> {
    let t = intensity.clamp(0.0, 1.0);
    let bg = Color {
        r: p.bg_elevated.r + (p.accent.r - p.bg_elevated.r) * (t * 0.55),
        g: p.bg_elevated.g + (p.accent.g - p.bg_elevated.g) * (t * 0.55),
        b: p.bg_elevated.b + (p.accent.b - p.bg_elevated.b) * (t * 0.55),
        a: 0.78 + t * 0.22,
    };
    let border = Color {
        a: 0.14 + t * 0.45,
        ..p.accent
    };
    container(
        text(label.into())
            .font(if t > 0.55 { SANS_SEMIBOLD } else { SANS_MEDIUM })
            .size(11.0)
            .color(p.text_primary),
    )
    .padding([6, 10])
    .style(move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// Holographic foil pill badge with subtle phase-driven pearlescent sheen for VIP / featured items.
pub fn holographic_badge<'a, M: 'a>(
    p: Palette,
    label: impl Into<String>,
    phase: f32,
) -> Element<'a, M> {
    let w = (phase * std::f32::consts::TAU).sin() * 0.5 + 0.5;
    let border = Color {
        r: (p.accent.r * (0.7 + 0.3 * w) + 0.18 * (1.0 - w)).min(1.0),
        g: (p.accent.g * (0.75 + 0.25 * (1.0 - w)) + 0.14 * w).min(1.0),
        b: (p.accent.b * 0.8 + 0.22 * w).min(1.0),
        a: 0.65,
    };
    let bg = Color {
        a: 0.16 + 0.08 * w,
        ..border
    };
    container(
        text(label.into())
            .font(SANS_SEMIBOLD)
            .size(10.5)
            .color(p.text_primary),
    )
    .padding([4, 10])
    .style(move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border,
            width: 1.1,
            radius: 999.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// Breathing radial presence halo wrapping an online colleague avatar or card badge.
pub fn presence_halo<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    color: Color,
    pulse: f32,
) -> Element<'a, M> {
    let glow_a = 0.28 + 0.42 * (pulse.sin() * 0.5 + 0.5);
    container(content)
        .padding(2)
        .style(move |_| container::Style {
            border: Border {
                color: Color { a: glow_a, ..color },
                width: 1.6,
                radius: 999.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}
