//! Frameless Corevia window chrome, ambient drifting backdrop, and standard window settings.

use crate::icon::AppIcon;
use crate::theme::{mix_color, palette_blended, rgb, Palette, SANS_MEDIUM};
use iced::alignment::Vertical;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{button, container, mouse_area, row, space, text};
use iced::{
    mouse, window, Background, Border, Color, Element, Length, Point, Rectangle, Renderer, Size,
    Theme,
};

/// Callbacks wired into the frameless Corevia title bar.
pub struct TitleBarActions<M> {
    pub toggle_sidebar: M,
    pub drag_window: M,
    pub toggle_theme: M,
    pub minimize: M,
    pub toggle_maximize: M,
    pub close: M,
}

/// Builds standard frameless `window::Settings` with the cached raster `AppIcon`.
pub fn window_settings(size: Size, min_size: Size, icon: &AppIcon) -> window::Settings {
    window::Settings {
        size,
        min_size: Some(min_size),
        decorations: false,
        icon: icon.window_icon(),
        ..window::Settings::default()
    }
}

/// Renders Corevia's 36 px frameless window title bar with raster app icon, drag strip,
/// Dark/Light toggle, and crisp vector window controls.
pub fn title_bar<'a, M: Clone + 'a>(
    p: Palette,
    app_title: &'a str,
    icon: &AppIcon,
    maximized: bool,
    theme_label: &'a str,
    actions: TitleBarActions<M>,
) -> Element<'a, M> {
    let sidebar_btn = button(
        Canvas::new(SidebarGlyph {
            color: p.text_secondary,
        })
        .width(15)
        .height(15),
    )
    .padding([6, 8])
    .on_press(actions.toggle_sidebar)
    .style(move |_, status| button::Style {
        background: Some(Background::Color(
            if matches!(status, button::Status::Hovered) {
                p.bg_elevated
            } else {
                Color::TRANSPARENT
            },
        )),
        border: Border {
            radius: 7.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    });

    let drag_region = mouse_area(
        row![
            space().width(Length::Fixed(10.0)),
            icon.widget(22.0),
            space().width(Length::Fixed(8.0)),
            text(app_title)
                .font(SANS_MEDIUM)
                .size(12)
                .color(p.text_secondary),
            space().width(Length::Fill),
        ]
        .align_y(Vertical::Center)
        .height(Length::Fill),
    )
    .on_press(actions.drag_window);

    let theme_btn = button(
        text(theme_label)
            .font(SANS_MEDIUM)
            .size(11)
            .color(p.text_secondary),
    )
    .padding([4, 10])
    .on_press(actions.toggle_theme)
    .style(move |_, status| button::Style {
        background: Some(Background::Color(
            if matches!(status, button::Status::Hovered) {
                p.bg_elevated
            } else {
                Color::TRANSPARENT
            },
        )),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: 999.0.into(),
        },
        ..button::Style::default()
    });

    let controls = row![
        theme_btn,
        space().width(Length::Fixed(6.0)),
        win_ctrl_btn(p, ControlKind::Minimize, false, actions.minimize),
        win_ctrl_btn(
            p,
            if maximized {
                ControlKind::Restore
            } else {
                ControlKind::Maximize
            },
            false,
            actions.toggle_maximize,
        ),
        win_ctrl_btn(p, ControlKind::Close, true, actions.close),
    ]
    .align_y(Vertical::Center);

    container(
        row![
            space().width(Length::Fixed(6.0)),
            sidebar_btn,
            drag_region,
            controls,
        ]
        .align_y(Vertical::Center)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fixed(36.0))
    .style(move |_| container::Style {
        background: Some(Background::Color(Color {
            a: 0.72,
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

/// Drifting multi-layer atmospheric obsidian/alabaster backdrop canvas.
pub struct AmbientBackdrop {
    pub light_blend: f32,
    pub time_s: f32,
}

impl<M> canvas::Program<M> for AmbientBackdrop {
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
        let p = palette_blended(self.light_blend);
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), p.bg_base);

        let glow_left = mix_color(rgb(0x4a2538), rgb(0xe8a88a), self.light_blend);
        let glow_right = mix_color(rgb(0x1b3d32), rgb(0xa8d5ba), self.light_blend);
        let t = self.time_s * 0.25;
        let left_center = Point::new(
            bounds.width * (0.16 + (t * 0.8).sin() * 0.04),
            bounds.height * (0.12 + (t * 0.6).cos() * 0.03),
        );
        let right_center = Point::new(
            bounds.width * (0.86 + (t * 0.7 + 1.2).cos() * 0.04),
            bounds.height * (0.18 + (t * 0.55 + 0.7).sin() * 0.03),
        );
        let max_alpha = 0.022 + (0.014 - 0.022) * self.light_blend;
        for i in 0..20 {
            let f = i as f32 / 20.0;
            let r = (bounds.width.max(bounds.height) * 0.42) * (1.0 - f * 0.82);
            let alpha = (1.0 - f) * max_alpha;
            frame.fill(
                &Path::circle(left_center, r),
                Color {
                    a: alpha,
                    ..glow_left
                },
            );
            frame.fill(
                &Path::circle(right_center, r),
                Color {
                    a: alpha,
                    ..glow_right
                },
            );
        }

        vec![frame.into_geometry()]
    }
}

#[derive(Clone, Copy)]
enum ControlKind {
    Minimize,
    Maximize,
    Restore,
    Close,
}

fn win_ctrl_btn<'a, M: Clone + 'a>(
    p: Palette,
    kind: ControlKind,
    is_close: bool,
    msg: M,
) -> Element<'a, M> {
    button(
        Canvas::new(WindowControlGlyph {
            kind,
            color: p.text_secondary,
        })
        .width(12)
        .height(12),
    )
    .padding([10, 15])
    .on_press(msg)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if hovered && is_close {
                rgb(0xc42b1c)
            } else if hovered {
                p.bg_elevated
            } else {
                Color::TRANSPARENT
            })),
            ..button::Style::default()
        }
    })
    .into()
}

struct WindowControlGlyph {
    kind: ControlKind,
    color: Color,
}

impl<M> canvas::Program<M> for WindowControlGlyph {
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
                    &Path::rectangle(Point::new(cx - 5.0, cy - 3.0), Size::new(7.5, 7.5)),
                    stroke,
                );
                frame.stroke(
                    &Path::line(
                        Point::new(cx - 3.0, cy - 5.0),
                        Point::new(cx + 4.5, cy - 5.0),
                    ),
                    stroke,
                );
                frame.stroke(
                    &Path::line(
                        Point::new(cx + 4.5, cy - 5.0),
                        Point::new(cx + 4.5, cy + 2.5),
                    ),
                    stroke,
                );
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

struct SidebarGlyph {
    color: Color,
}

impl<M> canvas::Program<M> for SidebarGlyph {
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
        let stroke = Stroke::default().with_color(self.color).with_width(1.2);
        frame.stroke(
            &Path::rounded_rectangle(
                Point::new(1.0, 2.0),
                Size::new(bounds.width - 2.0, bounds.height - 4.0),
                3.0.into(),
            ),
            stroke,
        );
        frame.stroke(
            &Path::line(
                Point::new(bounds.width * 0.38, 2.0),
                Point::new(bounds.width * 0.38, bounds.height - 2.0),
            ),
            stroke,
        );
        vec![frame.into_geometry()]
    }
}
