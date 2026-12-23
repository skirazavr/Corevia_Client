//! Custom frameless window title bar, app logo cache, and OS window controls.
//!
//! Renders the `32 px` top chrome bar across Windows, Linux, and macOS:
//! - Decodes and caches dark/light PNG app icons (`ICON_DARK_PNG` / `ICON_LIGHT_PNG`)
//!   both as Iced `image::Handle`s and raw RGBA buffers for OS window icons.
//! - On macOS, renders left-aligned traffic-light window buttons (`Close`, `Minimize`, `ToggleMaximize`).
//! - On Windows/Linux, renders vector canvas glyphs for Minimize, Maximize/Restore, and Close.
//! - When authenticated, displays the notification bell (with unread badge) and user avatar;
//!   when unauthenticated, displays the settings gear trigger.

use crate::components::controls::{brand_wordmark, person_avatar};
use crate::theme::{is_light, rgb, rgba, FONT_BOLD};
use crate::views::notifications::bell_icon;
use crate::views::settings::gear_icon;
use crate::Message;
use corevia_core::notifications::badge_text;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{button, container, image, mouse_area, row, space, stack, text};
use iced::{mouse, Point, Rectangle, Renderer, Size};
use iced::{alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Theme};
use std::sync::LazyLock;

/// Dark-mode title bar and window icon PNG bytes loaded from `assets.{dll,so,dylib}`.
fn icon_dark_png() -> &'static [u8] {
    corevia_core::assets::get("icon_dark_png")
}

/// Light-mode title bar and window icon PNG bytes loaded from `assets.{dll,so,dylib}`.
fn icon_light_png() -> &'static [u8] {
    corevia_core::assets::get("icon_light_png")
}

/// Decodes a PNG byte slice into `(width, height, rgba_bytes)`.
fn decode_png_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.is_empty() {
        return None;
    }
    let decoded = ::image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = decoded.dimensions();
    Some((w, h, decoded.into_raw()))
}

/// Lazily decoded dark-mode RGBA icon pixels used for OS window icon registration.
static LOGO_DARK_RGBA: LazyLock<Option<(u32, u32, Vec<u8>)>> =
    LazyLock::new(|| decode_png_rgba(icon_dark_png()));
/// Lazily decoded light-mode RGBA icon pixels used for OS window icon registration.
static LOGO_LIGHT_RGBA: LazyLock<Option<(u32, u32, Vec<u8>)>> =
    LazyLock::new(|| decode_png_rgba(icon_light_png()));

/// Builds an `image::Handle` from decoded RGBA pixels, falling back to raw PNG bytes if decoding failed.
fn logo_handle(rgba: &Option<(u32, u32, Vec<u8>)>, fallback: &'static [u8]) -> image::Handle {
    match rgba {
        Some((w, h, bytes)) => image::Handle::from_rgba(*w, *h, bytes.clone()),
        None => image::Handle::from_bytes(fallback),
    }
}

/// Cached dark-theme logo handle for the title bar.
static LOGO_DARK: LazyLock<image::Handle> =
    LazyLock::new(|| logo_handle(&LOGO_DARK_RGBA, icon_dark_png()));

/// Cached light-theme logo handle for the title bar.
static LOGO_LIGHT: LazyLock<image::Handle> =
    LazyLock::new(|| logo_handle(&LOGO_LIGHT_RGBA, icon_light_png()));

/// Returns the cached title bar logo handle matching the active light/dark theme.
pub fn current_logo() -> &'static image::Handle {
    if is_light() {
        &LOGO_LIGHT
    } else {
        &LOGO_DARK
    }
}

/// Returns a cloned `(width, height, rgba)` tuple for setting the OS window/taskbar icon.
pub fn logo_rgba_for(light: bool) -> Option<(u32, u32, Vec<u8>)> {
    if light {
        LOGO_LIGHT_RGBA.clone()
    } else {
        LOGO_DARK_RGBA.clone()
    }
}

/// Discriminator for Windows caption control glyphs.
#[derive(Clone, Copy)]
enum ControlKind {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// Canvas program drawing crisp 1.1 px vector strokes for Windows caption buttons.
struct WindowControlGlyph {
    kind: ControlKind,
    color: Color,
}

impl canvas::Program<Message> for WindowControlGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let stroke = Stroke::default().with_color(self.color).with_width(1.1);

        match self.kind {
            ControlKind::Minimize => {
                frame.stroke(
                    &Path::line(Point::new(cx - 5.0, cy), Point::new(cx + 5.0, cy)),
                    stroke,
                );
            }
            ControlKind::Maximize => {
                frame.stroke(
                    &Path::rectangle(Point::new(cx - 4.5, cy - 4.5), Size::new(9.0, 9.0)),
                    stroke,
                );
            }
            ControlKind::Restore => {
                frame.stroke(
                    &Path::rectangle(Point::new(cx - 4.5, cy - 2.5), Size::new(7.5, 7.5)),
                    stroke,
                );
                let back = Path::new(|b| {
                    b.move_to(Point::new(cx - 2.5, cy - 2.5));
                    b.line_to(Point::new(cx - 2.5, cy - 4.5));
                    b.line_to(Point::new(cx + 5.0, cy - 4.5));
                    b.line_to(Point::new(cx + 5.0, cy + 3.0));
                    b.line_to(Point::new(cx + 3.0, cy + 3.0));
                });
                frame.stroke(&back, stroke);
            }
            ControlKind::Close => {
                frame.stroke(
                    &Path::line(
                        Point::new(cx - 4.5, cy - 4.5),
                        Point::new(cx + 4.5, cy + 4.5),
                    ),
                    stroke,
                );
                frame.stroke(
                    &Path::line(
                        Point::new(cx + 4.5, cy - 4.5),
                        Point::new(cx - 4.5, cy + 4.5),
                    ),
                    stroke,
                );
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Fixed height (in logical pixels) of the custom frameless title bar.
pub const HEIGHT: f32 = 32.0;

/// Builds a Windows title-bar caption button; `danger` applies the Windows-style crimson hover fill.
fn control(kind: ControlKind, danger: bool, message: Message) -> Element<'static, Message> {
    let icon = Canvas::new(WindowControlGlyph {
        kind,
        color: rgb(0xd8d4cf),
    })
    .width(Length::Fill)
    .height(Length::Fill);

    button(icon)
        .width(46)
        .height(HEIGHT)
        .padding(0)
        .on_press(message)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);

            button::Style {
                background: Some(Background::Color(match (hovered, danger) {
                    (true, true) => rgb(0xE81123),
                    (true, false) => rgba(0xffffff14),
                    _ => Color::TRANSPARENT,
                })),
                text_color: if hovered && danger {
                    Color::WHITE
                } else {
                    rgb(0xd8d4cf)
                },
                border: Border::default(),
                ..button::Style::default()
            }
        })
        .into()
}

/// Shared button style for title-bar icon triggers (notification bell, settings gear, avatar).
fn bar_icon_button_style(
    open: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if open {
                rgba(0xd9775722)
            } else if hovered {
                rgba(0xffffff14)
            } else {
                Color::TRANSPARENT
            })),
            border: Border::default(),
            ..button::Style::default()
        }
    }
}

/// Renders the notification bell trigger with an overlaid unread-count pill when `unread > 0`.
fn bell_button<'a>(unread: usize, open: bool) -> Element<'a, Message> {
    let icon_color = if open || unread > 0 {
        rgb(0xd97757)
    } else {
        rgb(0xc8c4bf)
    };

    let mut layers: Vec<Element<'a, Message>> = vec![container(bell_icon(icon_color, 17.0))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(alignment::Horizontal::Center)
        .align_y(alignment::Vertical::Center)
        .into()];

    if unread > 0 {
        let badge = container(
            text(badge_text(unread))
                .font(FONT_BOLD)
                .size(8.0)
                .color(rgb(0x1a1d21))
                .align_x(alignment::Horizontal::Center)
                .align_y(alignment::Vertical::Center),
        )
        .height(14.0)
        .padding(Padding {
            top: 0.0,
            bottom: 0.0,
            left: 4.0,
            right: 4.0,
        })
        .align_y(alignment::Vertical::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(rgb(0xd97757))),
            border: Border {
                radius: 7.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });

        layers.push(
            container(badge)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: 3.0,
                    right: 5.0,
                    bottom: 0.0,
                    left: 0.0,
                })
                .align_x(alignment::Horizontal::Right)
                .align_y(alignment::Vertical::Top)
                .into(),
        );
    }

    button(stack(layers).width(Length::Fill).height(Length::Fill))
        .width(46)
        .height(HEIGHT)
        .padding(0)
        .on_press(Message::NotificationsTogglePanel)
        .style(bar_icon_button_style(open))
        .into()
}

/// Renders the settings gear trigger shown in the title bar before authentication.
fn settings_button<'a>(open: bool) -> Element<'a, Message> {
    let icon_color = if open { rgb(0xd97757) } else { rgb(0xc8c4bf) };

    button(
        container(gear_icon(icon_color, 16.5))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(alignment::Horizontal::Center)
            .align_y(alignment::Vertical::Center),
    )
    .width(46)
    .height(HEIGHT)
    .padding(0)
    .on_press(Message::SettingsTogglePanel)
    .style(bar_icon_button_style(open))
    .into()
}

/// Renders the authenticated user's avatar trigger (with an accent ring while the account panel is open).
fn avatar_button<'a>(
    avatar: Option<&'a image::Handle>,
    initials: &str,
    open: bool,
) -> Element<'a, Message> {
    let ring = container(person_avatar(22.0, avatar, initials, 1.0))
        .padding(1.0)
        .style(move |_| container::Style {
            border: Border {
                color: if open {
                    rgb(0xd97757)
                } else {
                    Color::TRANSPARENT
                },
                width: if open { 1.5 } else { 0.0 },
                radius: 13.0.into(),
            },
            ..container::Style::default()
        });

    button(
        container(ring)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(alignment::Horizontal::Center)
            .align_y(alignment::Vertical::Center),
    )
    .width(46)
    .height(HEIGHT)
    .padding(0)
    .on_press(Message::SettingsTogglePanel)
    .style(bar_icon_button_style(open))
    .into()
}

/// Canvas program drawing a crisp sidebar collapse/expand toggle glyph.
struct SidebarToggleGlyph {
    collapsed: bool,
    color: Color,
}

impl canvas::Program<Message> for SidebarToggleGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width(1.25)
            .with_line_cap(canvas::LineCap::Round)
            .with_line_join(canvas::LineJoin::Round);

        // Outer rounded panel frame (14 x 11 px)
        let x = cx - 7.0;
        let y = cy - 5.5;
        let w = 14.0;
        let h = 11.0;
        let r = 2.2;
        let box_path = Path::new(|b| {
            b.move_to(Point::new(x + r, y));
            b.line_to(Point::new(x + w - r, y));
            b.quadratic_curve_to(Point::new(x + w, y), Point::new(x + w, y + r));
            b.line_to(Point::new(x + w, y + h - r));
            b.quadratic_curve_to(Point::new(x + w, y + h), Point::new(x + w - r, y + h));
            b.line_to(Point::new(x + r, y + h));
            b.quadratic_curve_to(Point::new(x, y + h), Point::new(x, y + h - r));
            b.line_to(Point::new(x, y + r));
            b.quadratic_curve_to(Point::new(x, y), Point::new(x + r, y));
            b.close();
        });
        frame.stroke(&box_path, stroke);

        // Inner sidebar rail divider
        let rail_x = if self.collapsed { x + 3.6 } else { x + 5.0 };
        frame.stroke(
            &Path::line(Point::new(rail_x, y + 0.6), Point::new(rail_x, y + h - 0.6)),
            stroke,
        );

        // Directional chevron on the right pane
        let chev_x = x + w - 4.2;
        let chevron = Path::new(|b| {
            if self.collapsed {
                b.move_to(Point::new(chev_x - 1.2, cy - 2.2));
                b.line_to(Point::new(chev_x + 1.2, cy));
                b.line_to(Point::new(chev_x - 1.2, cy + 2.2));
            } else {
                b.move_to(Point::new(chev_x + 1.2, cy - 2.2));
                b.line_to(Point::new(chev_x - 1.2, cy));
                b.line_to(Point::new(chev_x + 1.2, cy + 2.2));
            }
        });
        frame.stroke(&chevron, stroke);

        vec![frame.into_geometry()]
    }
}

/// Renders the sidebar collapse/expand toggle button in the authenticated title bar.
fn sidebar_toggle_button(collapsed: bool) -> Element<'static, Message> {
    let icon = Canvas::new(SidebarToggleGlyph {
        collapsed,
        color: if collapsed {
            rgb(0xd97757)
        } else {
            rgb(0xc8c4bf)
        },
    })
    .width(18.0)
    .height(18.0);

    button(
        container(icon)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(alignment::Horizontal::Center)
            .align_y(alignment::Vertical::Center),
    )
    .width(30.0)
    .height(24.0)
    .padding(0)
    .on_press(Message::SidebarToggleCollapse)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                rgba(0xffffff18)
            } else if collapsed {
                rgba(0xd9775720)
            } else {
                Color::TRANSPARENT
            })),
            border: Border {
                color: if hovered || collapsed {
                    rgba(0xd9775744)
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: 6.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

/// Builds the full-width frameless window title bar with drag/double-click-to-maximize region,
/// branding icon, notification/account triggers, and platform window controls.
#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    maximized: bool,
    authenticated: bool,
    sidebar_collapsed: bool,
    unread_count: usize,
    notifications_open: bool,
    settings_open: bool,
    avatar: Option<&'a image::Handle>,
    initials: &str,
) -> Element<'a, Message> {
    let logo_img = image(current_logo().clone())
        .width(22)
        .height(22)
        .content_fit(ContentFit::Contain);

    let brand_left: Element<'a, Message> = if authenticated {
        row![
            mouse_area(
                container(
                    row![logo_img, brand_wordmark(14.5, 1.0)]
                        .spacing(8.0)
                        .align_y(alignment::Vertical::Center),
                )
                .height(HEIGHT)
                .padding(Padding {
                    top: 0.0,
                    bottom: 0.0,
                    left: 12.0,
                    right: 6.0,
                })
                .align_y(alignment::Vertical::Center),
            )
            .on_press(Message::DragWindow)
            .on_double_click(Message::ToggleMaximize),
            container(sidebar_toggle_button(sidebar_collapsed))
                .height(HEIGHT)
                .align_y(alignment::Vertical::Center),
        ]
        .spacing(4.0)
        .align_y(alignment::Vertical::Center)
        .into()
    } else {
        container(logo_img)
            .width(48)
            .height(HEIGHT)
            .padding(Padding {
                top: 5.0,
                left: 12.0,
                ..Padding::ZERO
            })
            .into()
    };

    let drag = mouse_area(container(space()).width(Length::Fill).height(HEIGHT))
        .on_press(Message::DragWindow)
        .on_double_click(Message::ToggleMaximize);

    let mut items: Vec<Element<'a, Message>> = vec![brand_left, drag.into()];

    if authenticated {
        items.push(bell_button(unread_count, notifications_open));
        items.push(avatar_button(avatar, initials, settings_open));
    } else {
        items.push(settings_button(settings_open));
    }

    items.push(control(ControlKind::Minimize, false, Message::Minimize));
    items.push(control(
        if maximized {
            ControlKind::Restore
        } else {
            ControlKind::Maximize
        },
        false,
        Message::ToggleMaximize,
    ));
    items.push(control(ControlKind::Close, true, Message::Close));

    row(items).height(HEIGHT).into()
}
