use crate::components::controls::person_avatar;
use crate::theme::{is_light, rgb, rgba, FONT_BOLD};
use crate::views::notifications::bell_icon;
use crate::views::settings::gear_icon;
use crate::Message;
use corevia_core::notifications::badge_text;
#[cfg(not(target_os = "macos"))]
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{button, container, image, mouse_area, row, space, stack, text};
#[cfg(not(target_os = "macos"))]
use iced::{mouse, Point, Rectangle, Renderer, Size, Theme};
use iced::{alignment, Background, Border, Color, ContentFit, Element, Length, Padding};
use std::sync::LazyLock;

const ICON_DARK_PNG: &[u8] = include_bytes!("../../assets/icons/app_dark.png");
const ICON_LIGHT_PNG: &[u8] = include_bytes!("../../assets/icons/app_light.png");

fn decode_png_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let decoded = ::image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = decoded.dimensions();
    Some((w, h, decoded.into_raw()))
}

static LOGO_DARK_RGBA: LazyLock<Option<(u32, u32, Vec<u8>)>> =
    LazyLock::new(|| decode_png_rgba(ICON_DARK_PNG));
static LOGO_LIGHT_RGBA: LazyLock<Option<(u32, u32, Vec<u8>)>> =
    LazyLock::new(|| decode_png_rgba(ICON_LIGHT_PNG));

fn logo_handle(rgba: &Option<(u32, u32, Vec<u8>)>, fallback: &'static [u8]) -> image::Handle {
    match rgba {
        Some((w, h, bytes)) => image::Handle::from_rgba(*w, *h, bytes.clone()),
        None => image::Handle::from_bytes(fallback),
    }
}

static LOGO_DARK: LazyLock<image::Handle> =
    LazyLock::new(|| logo_handle(&LOGO_DARK_RGBA, ICON_DARK_PNG));

static LOGO_LIGHT: LazyLock<image::Handle> =
    LazyLock::new(|| logo_handle(&LOGO_LIGHT_RGBA, ICON_LIGHT_PNG));

pub fn current_logo() -> &'static image::Handle {
    if is_light() {
        &LOGO_LIGHT
    } else {
        &LOGO_DARK
    }
}

pub fn logo_rgba_for(light: bool) -> Option<(u32, u32, Vec<u8>)> {
    if light {
        LOGO_LIGHT_RGBA.clone()
    } else {
        LOGO_DARK_RGBA.clone()
    }
}

#[cfg(not(target_os = "macos"))]
#[derive(Clone, Copy)]
enum ControlKind {
    Minimize,
    Maximize,
    Restore,
    Close,
}

#[cfg(not(target_os = "macos"))]
struct WindowControlGlyph {
    kind: ControlKind,
    color: Color,
}

#[cfg(not(target_os = "macos"))]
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

pub const HEIGHT: f32 = 32.0;

#[cfg(not(target_os = "macos"))]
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

#[cfg(target_os = "macos")]
fn macos_traffic_light(fill: u32, message: Message) -> Element<'static, Message> {
    button(space())
        .width(12.0)
        .height(12.0)
        .padding(0)
        .on_press(message)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let base = rgb(fill);
            button::Style {
                background: Some(Background::Color(if hovered {
                    Color {
                        a: 0.85,
                        ..base
                    }
                } else {
                    base
                })),
                border: Border {
                    color: rgba(0x00000028),
                    width: 0.5,
                    radius: 6.0.into(),
                },
                ..button::Style::default()
            }
        })
        .into()
}

fn bar_icon_button_style(
    open: bool,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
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

pub fn view<'a>(
    maximized: bool,
    authenticated: bool,
    unread_count: usize,
    notifications_open: bool,
    settings_open: bool,
    avatar: Option<&'a image::Handle>,
    initials: &str,
) -> Element<'a, Message> {
    let logo = container(
        image(current_logo().clone())
            .width(24)
            .height(24)
            .content_fit(ContentFit::Contain),
    )
    .width(48)
    .height(HEIGHT)
    .padding(Padding {
        top: 4.0,
        left: 12.0,
        ..Padding::ZERO
    });

    let drag = mouse_area(container(space()).width(Length::Fill).height(HEIGHT))
        .on_press(Message::DragWindow)
        .on_double_click(Message::ToggleMaximize);

    #[cfg(target_os = "macos")]
    let mut items: Vec<Element<'a, Message>> = {
        let _ = maximized;
        let traffic = container(
            row![
                macos_traffic_light(0xFF5F56, Message::Close),
                macos_traffic_light(0xFFBD2E, Message::Minimize),
                macos_traffic_light(0x27C93F, Message::ToggleMaximize),
            ]
            .spacing(8.0)
            .align_y(alignment::Vertical::Center),
        )
        .height(HEIGHT)
        .padding(Padding {
            left: 12.0,
            right: 6.0,
            ..Padding::ZERO
        })
        .align_y(alignment::Vertical::Center);

        vec![traffic.into(), logo.into(), drag.into()]
    };

    #[cfg(not(target_os = "macos"))]
    let mut items: Vec<Element<'a, Message>> = vec![logo.into(), drag.into()];

    if authenticated {
        items.push(bell_button(unread_count, notifications_open));
        items.push(avatar_button(avatar, initials, settings_open));
    } else {
        items.push(settings_button(settings_open));
    }

    #[cfg(not(target_os = "macos"))]
    {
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
    }

    row(items).height(HEIGHT).into()
}
