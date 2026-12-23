//! Shared list-view chrome: status banners, pagination, filter pills, card grids, and toolbars.
//!
//! Used across CRM directory and catalog pages (`Clients`, `Companies`, `Products`, `Orders`,
//! `Documents`, `Users`) to keep responsive grids, pagination controls, and search/sort toolbars
//! uniform.

use crate::components::controls::{action_button, ButtonKind};
use crate::theme::{faded, label, rgb, rgba, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD};
use iced::alignment::{Horizontal, Vertical};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::widget::{button, column, container, row, space, text};
use iced::{Background, Border, Color, Element, Length, Padding, Point, Rectangle, Renderer, Size, Theme};

struct EmptyInboxGlyph {
    color: Color,
}

impl<M> canvas::Program<M> for EmptyInboxGlyph {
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
        let w = bounds.width;
        let h = bounds.height;
        let s = (w.min(h) / 24.0).max(0.6);
        let cx = w * 0.5;
        let cy = h * 0.5;
        let p = |x: f32, y: f32| Point::new(cx + (x - 12.0) * s, cy + (y - 12.0) * s);

        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width((1.65 * s).max(1.1))
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        // Open tray outline (Lucide `inbox` silhouette)
        let tray = Path::new(|b| {
            b.move_to(p(4.0, 13.0));
            b.line_to(p(6.2, 6.2));
            b.quadratic_curve_to(p(6.6, 5.0), p(8.0, 5.0));
            b.line_to(p(16.0, 5.0));
            b.quadratic_curve_to(p(17.4, 5.0), p(17.8, 6.2));
            b.line_to(p(20.0, 13.0));
            b.line_to(p(20.0, 17.5));
            b.quadratic_curve_to(p(20.0, 19.0), p(18.5, 19.0));
            b.line_to(p(5.5, 19.0));
            b.quadratic_curve_to(p(4.0, 19.0), p(4.0, 17.5));
            b.close();
        });
        frame.fill(&tray, Color { a: self.color.a * 0.12, ..self.color });
        frame.stroke(&tray, stroke);

        // Inner inbox notch line
        let notch = Path::new(|b| {
            b.move_to(p(4.2, 13.0));
            b.line_to(p(8.5, 13.0));
            b.line_to(p(10.0, 15.2));
            b.line_to(p(14.0, 15.2));
            b.line_to(p(15.5, 13.0));
            b.line_to(p(19.8, 13.0));
        });
        frame.stroke(&notch, stroke);

        // Delicate 4-point sparkle floating gently inside the open top
        let star = Path::new(|b| {
            b.move_to(p(12.0, 7.2));
            b.quadratic_curve_to(p(12.6, 9.2), p(14.5, 9.8));
            b.quadratic_curve_to(p(12.6, 10.4), p(12.0, 12.3));
            b.quadratic_curve_to(p(11.4, 10.4), p(9.5, 9.8));
            b.quadratic_curve_to(p(11.4, 9.2), p(12.0, 7.2));
            b.close();
        });
        frame.fill(&star, Color { a: self.color.a * 0.85, ..self.color });

        vec![frame.into_geometry()]
    }
}

/// Renders a fixed-height inline error message line in muted crimson.
pub fn error_line<'a, M: 'a>(message: &'a str, alpha: f32) -> Element<'a, M> {
    container(label(message, 10.0, faded(rgb(0xe18b79), alpha)).font(FONT_MEDIUM))
        .width(Length::Fill)
        .height(24.0)
        .into()
}

struct ShimmerListRowCanvas {
    w1: f32,
    w2: f32,
    pill_w: f32,
    phase: f32,
    alpha: f32,
}

impl<M> canvas::Program<M> for ShimmerListRowCanvas {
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
        let w = bounds.width.max(1.0);
        let h = bounds.height.max(1.0);
        let is_light = crate::theme::is_light();

        let base_col = if is_light {
            faded(Color::from_rgb8(0x00, 0x00, 0x00), 0.06 * self.alpha)
        } else {
            faded(Color::from_rgb8(0xff, 0xff, 0xff), 0.055 * self.alpha)
        };
        let sub_col = if is_light {
            faded(Color::from_rgb8(0x00, 0x00, 0x00), 0.038 * self.alpha)
        } else {
            faded(Color::from_rgb8(0xff, 0xff, 0xff), 0.032 * self.alpha)
        };

        // Avatar circle
        frame.fill(&Path::circle(Point::new(17.0, h * 0.5), 16.0), base_col);

        // Two text bars
        let text_x = 46.0;
        let max_text_w = (w - text_x - self.pill_w - 24.0).max(40.0);
        let w1 = self.w1.min(max_text_w);
        let w2 = self.w2.min(max_text_w);
        frame.fill(
            &Path::rounded_rectangle(Point::new(text_x, h * 0.5 - 12.0), Size::new(w1, 10.5), 5.0.into()),
            base_col,
        );
        frame.fill(
            &Path::rounded_rectangle(Point::new(text_x, h * 0.5 + 3.5), Size::new(w2, 8.0), 4.0.into()),
            sub_col,
        );

        // Right status pill
        frame.fill(
            &Path::rounded_rectangle(
                Point::new((w - self.pill_w).max(text_x), h * 0.5 - 10.0),
                Size::new(self.pill_w, 20.0),
                10.0.into(),
            ),
            sub_col,
        );

        // Moving shimmer wave
        let t = (crate::theme::frame_time_s() * 0.65 + self.phase).fract();
        let wave_x = (-0.30 + t * 1.60) * w;
        let wave_w = (w * 0.26).max(80.0);
        let sheen_peak = if is_light { 0.085 } else { 0.06 };
        for step in 0..8 {
            let frac = step as f32 / 7.0;
            let bell = (frac * std::f32::consts::PI).sin();
            let sx = wave_x - wave_w * 0.5 + frac * wave_w;
            let sw = wave_w / 7.0 + 1.0;
            let x0 = sx.max(0.0);
            let x1 = (sx + sw).min(w);
            if x1 > x0 {
                frame.fill_rectangle(
                    Point::new(x0, 0.0),
                    Size::new(x1 - x0, h),
                    faded(Color::WHITE, sheen_peak * bell * self.alpha),
                );
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Renders an animated shimmer skeleton-loader surface card with 3 placeholder rows and a subtle localized `caption`.
pub fn loading_state_card<'a, M: 'a>(caption: &'a str, alpha: f32) -> Element<'a, M> {
    let row_item = |w1: f32, w2: f32, pill_w: f32, phase: f32| -> Element<'a, M> {
        Canvas::new(ShimmerListRowCanvas {
            w1,
            w2,
            pill_w,
            phase,
            alpha,
        })
        .width(Length::Fill)
        .height(40.0)
        .into()
    };

    let pad = crate::theme::density(18.0, 12.0);
    container(
        column![
            row_item(190.0, 130.0, 74.0, 0.0),
            crate::components::controls::divider(rgba(0xffffff10), alpha),
            row_item(230.0, 150.0, 62.0, 0.14),
            crate::components::controls::divider(rgba(0xffffff10), alpha),
            row_item(165.0, 110.0, 82.0, 0.28),
            container(
                label(crate::i18n::t_str(caption), 10.0, faded(rgb(0x898d91), alpha))
                    .font(FONT_LIGHT)
                    .align_x(Horizontal::Center),
            )
            .width(Length::Fill)
            .padding(Padding { top: 4.0, ..Padding::ZERO }),
        ]
        .spacing(crate::theme::density(12.0, 8.0))
        .width(Length::Fill),
    )
    .padding(pad)
    .width(Length::Fill)
    .style(crate::components::styles::surface_card_style(alpha))
    .into()
}

/// Renders a centered illustrated empty-state card with a localized `title` and `subtitle`.
pub fn empty_state_card<'a, M: 'a>(
    title: &'a str,
    subtitle: &'a str,
    alpha: f32,
) -> Element<'a, M> {
    let accent = crate::theme::seasonal_accent_color();
    let badge = container(
        Canvas::new(EmptyInboxGlyph {
            color: faded(accent, alpha * 0.94),
        })
        .width(24.0)
        .height(24.0),
    )
    .width(48.0)
    .height(48.0)
    .align_x(Horizontal::Center)
    .align_y(Vertical::Center)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(accent, 0.12 * alpha))),
        border: Border {
            color: faded(accent, alpha * 0.32),
            width: 1.0,
            radius: 24.0.into(),
        },
        ..container::Style::default()
    });

    container(
        column![
            container(badge)
                .width(Length::Fill)
                .align_x(Horizontal::Center),
            text(crate::i18n::t_str(title))
                .font(FONT_SEMIBOLD)
                .size(15.0)
                .color(faded(rgb(0xf0ece8), alpha))
                .width(Length::Fill)
                .align_x(Horizontal::Center)
                .wrapping(iced::widget::text::Wrapping::Word),
            container(
                text(crate::i18n::t_str(subtitle))
                    .font(FONT_LIGHT)
                    .size(11.5)
                    .color(faded(rgb(0x898d91), alpha))
                    .width(Length::Fill)
                    .align_x(Horizontal::Center)
                    .wrapping(iced::widget::text::Wrapping::Word),
            )
            .max_width(440.0)
            .width(Length::Fill)
            .align_x(Horizontal::Center),
        ]
        .spacing(8.0)
        .align_x(Horizontal::Center)
        .width(Length::Fill),
    )
    .padding(Padding {
        top: crate::theme::density(30.0, 22.0),
        bottom: crate::theme::density(30.0, 22.0),
        left: 24.0,
        right: 24.0,
    })
    .width(Length::Fill)
    .align_x(Horizontal::Center)
    .style(crate::components::styles::surface_card_style(alpha))
    .into()
}

/// Renders a compact illustrated empty-state block with an optional primary CTA button.
pub fn empty_state_with_action<'a, M: Clone + 'a>(
    subtitle: &'a str,
    action_label: &'a str,
    on_action: M,
    alpha: f32,
) -> Element<'a, M> {
    let accent = rgb(0xd97757);
    row![
        container(
            Canvas::new(EmptyInboxGlyph {
                color: faded(accent, alpha * 0.90),
            })
            .width(16.0)
            .height(16.0),
        )
        .width(30.0)
        .height(30.0)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(rgb(0x28211f), alpha))),
            border: Border {
                color: faded(accent, alpha * 0.32),
                width: 1.0,
                radius: 15.0.into(),
            },
            ..container::Style::default()
        }),
        text(crate::i18n::t_str(subtitle))
            .font(FONT_LIGHT)
            .size(11.0)
            .color(faded(rgb(0x898d91), alpha))
            .width(Length::Fill),
        container(action_button(
            action_label,
            ButtonKind::Default,
            30.0,
            false,
            on_action,
            alpha,
        ))
        .width(Length::Shrink),
    ]
    .spacing(10.0)
    .align_y(Vertical::Center)
    .width(Length::Fill)
    .into()
}

/// Renders a clickable terracotta badge showing the number of active filters (`"Filters: N ×"`)
/// that resets all active filters in one click.
pub fn active_filters_chip<'a, M: Clone + 'a>(
    active_count: usize,
    on_reset: M,
    alpha: f32,
) -> Element<'a, M> {
    let count_str = active_count.to_string();
    let caption = format!(
        "{}  ×",
        crate::i18n::tf("ui.active_filters", &[&count_str])
    );

    button(
        text(caption)
            .font(FONT_SEMIBOLD)
            .size(10.5)
            .color(faded(rgb(0xf2dcd3), alpha))
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
    )
    .height(crate::theme::density(34.0, 28.0))
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 12.0,
        right: 12.0,
    })
    .on_press(on_reset)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(faded(
                if hovered { rgb(0x3c2822) } else { rgb(0x30231f) },
                alpha,
            ))),
            text_color: faded(rgb(0xf2dcd3), alpha),
            border: Border {
                color: faded(rgb(0xd97757), alpha * if hovered { 0.85 } else { 0.55 }),
                width: 1.0,
                radius: 17.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

/// Pushes a divider and `pagination_bar` onto `rows` when `total_pages > 1`.
pub fn push_pagination<'a, M: Clone + 'a>(
    rows: &mut Vec<Element<'a, M>>,
    current_page: usize,
    total_pages: usize,
    total_items: usize,
    page_size: usize,
    on_page: fn(usize) -> M,
    alpha: f32,
) {
    if total_pages > 1 {
        rows.push(crate::components::controls::divider(rgba(0xffffff16), alpha));
        rows.push(pagination_bar(
            current_page,
            total_pages,
            total_items,
            page_size,
            on_page,
            alpha,
        ));
    }
}

/// Renders a pagination footer showing the visible `"Showing X–Y of Z"` range,
/// Back/Next buttons, and a sliding window of up to 5 page-number buttons.
pub fn pagination_bar<'a, M: Clone + 'a>(
    current_page: usize,
    total_pages: usize,
    total_items: usize,
    page_size: usize,
    on_page: fn(usize) -> M,
    alpha: f32,
) -> Element<'a, M> {
    let start = current_page * page_size + 1;
    let end = ((current_page + 1) * page_size).min(total_items);

    let mut controls: Vec<Element<'a, M>> = vec![
        text(format!(
            "{} {start}–{end} {} {total_items}",
            crate::i18n::t("ui.showing"),
            crate::i18n::t("ui.of"),
        ))
            .font(FONT_LIGHT)
            .size(10.5)
            .color(faded(rgb(0x898d91), alpha))
            .into(),
        space().width(Length::Fill).into(),
    ];

    controls.push(
        container(action_button(
            "common.back",
            ButtonKind::Default,
            34.0,
            current_page == 0,
            on_page(current_page.saturating_sub(1)),
            alpha,
        ))
        .width(86.0)
        .into(),
    );

    let window_start = current_page.saturating_sub(2);
    let window_end = (window_start + 5).min(total_pages);
    for idx in window_start..window_end {
        let active = idx == current_page;
        controls.push(
            button(
                label(
                    (idx + 1).to_string(),
                    11.0,
                    faded(if active { rgb(0x1a1d21) } else { rgb(0xe8e4df) }, alpha),
                )
                .font(if active { FONT_SEMIBOLD } else { FONT_MEDIUM })
                .align_x(Horizontal::Center),
            )
            .width(34.0)
            .height(34.0)
            .padding(0.0)
            .on_press(on_page(idx))
            .style(move |_, status| {
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if active {
                        faded(rgb(0xd97757), alpha)
                    } else if hovered {
                        faded(rgb(0x2c2f33), alpha)
                    } else {
                        faded(rgb(0x212428), alpha)
                    })),
                    border: Border {
                        color: faded(
                            if active {
                                rgb(0xd97757)
                            } else {
                                rgba(0xffffff1a)
                            },
                            alpha,
                        ),
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..button::Style::default()
                }
            })
            .into(),
        );
    }

    controls.push(
        container(action_button(
            "ui.next",
            ButtonKind::Default,
            34.0,
            current_page + 1 >= total_pages,
            on_page((current_page + 1).min(total_pages.saturating_sub(1))),
            alpha,
        ))
        .width(86.0)
        .into(),
    );

    row(controls)
        .spacing(8.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into()
}

/// Renders a toggleable pill button for status or category filtering, highlighting
/// `active` pills with the accent surface and border.
pub fn filter_pill<'a, M: Clone + 'a>(
    caption: &'a str,
    active: bool,
    font_size: f32,
    pad_x: f32,
    on_press: M,
    alpha: f32,
) -> Element<'a, M> {
    let text_color = if active { rgb(0xf2dcd3) } else { rgb(0xb0aaa6) };

    button(
        text(crate::i18n::t_str(caption))
            .font(if active { FONT_SEMIBOLD } else { FONT_MEDIUM })
            .size(font_size)
            .color(faded(text_color, alpha))
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
    )
    .height(crate::theme::density(40.0, 32.0))
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: pad_x,
        right: pad_x,
    })
    .on_press(on_press)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if active {
            rgb(0x30231f)
        } else if hovered {
            rgb(0x292b2e)
        } else {
            Color::TRANSPARENT
        };
        let border_color = if active {
            rgb(0x76503f)
        } else {
            Color::TRANSPARENT
        };

        button::Style {
            background: Some(Background::Color(faded(bg, alpha))),
            text_color: faded(text_color, alpha),
            border: Border {
                color: faded(border_color, alpha),
                width: 1.0,
                radius: 8.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

/// Lays out `items` into an equal-width `cols`-column grid using `render_card`,
/// padding incomplete trailing rows with equal-portion spacers so column widths stay aligned.
pub fn card_grid<'a, T, M: 'a>(
    items: &[&'a T],
    cols: usize,
    mut render_card: impl FnMut(&'a T) -> Element<'a, M>,
) -> Element<'a, M> {
    let gap = crate::theme::density(12.0, 8.0);
    let mut grid_rows: Vec<Element<'a, M>> = Vec::new();
    for chunk in items.chunks(cols) {
        let mut cells: Vec<Element<'a, M>> = Vec::with_capacity(cols);
        for &item in chunk {
            cells.push(
                container(render_card(item))
                    .width(Length::FillPortion(1))
                    .into(),
            );
        }
        for _ in chunk.len()..cols {
            cells.push(space().width(Length::FillPortion(1)).into());
        }
        grid_rows.push(row(cells).spacing(gap).width(Length::Fill).into());
    }
    column(grid_rows).spacing(gap).width(Length::Fill).into()
}

/// Wraps `card_grid` in a surface card and appends a divider + `pagination_bar`
/// whenever `total_pages > 1`.
#[allow(clippy::too_many_arguments)]
pub fn paginated_card_grid<'a, T, M: Clone + 'a>(
    items: &[&'a T],
    cols: usize,
    current_page: usize,
    total_pages: usize,
    total_items: usize,
    page_size: usize,
    on_page: fn(usize) -> M,
    alpha: f32,
    render_card: impl FnMut(&'a T) -> Element<'a, M>,
) -> Element<'a, M> {
    let mut card_inner: Vec<Element<'a, M>> = vec![card_grid(items, cols, render_card)];

    if total_pages > 1 {
        card_inner.push(crate::components::controls::divider(rgba(0xffffff16), alpha));
        card_inner.push(pagination_bar(
            current_page,
            total_pages,
            total_items,
            page_size,
            on_page,
            alpha,
        ));
    }

    let pad = crate::theme::density(16.0, 11.0);
    container(column(card_inner).spacing(pad).width(Length::Fill))
        .padding(pad)
        .width(Length::Fill)
        .style(crate::components::styles::surface_card_style(alpha))
        .into()
}

/// Builds the list-view top toolbar containing search input, search-field selector,
/// sort selector, refresh button, and optional primary create button.
///
/// When `compact` is `true` (narrow viewport), wraps the field and sort triggers onto a
/// second row so the search input keeps usable width.
#[allow(clippy::too_many_arguments)]
pub fn search_sort_toolbar<'a, M: Clone + 'a>(
    compact: bool,
    search: Element<'a, M>,
    field_trigger: Element<'a, M>,
    sort_trigger: Element<'a, M>,
    sort_width: f32,
    refresh_btn: Element<'a, M>,
    create_btn: Option<(&'a str, f32, M)>,
    alpha: f32,
) -> Element<'a, M> {
    let make_create = |caption: &'a str, width: f32, msg: M| -> Element<'a, M> {
        container(action_button(
            caption,
            ButtonKind::Primary,
            48.0,
            false,
            msg,
            alpha,
        ))
        .width(width)
        .into()
    };

    if compact {
        let mut top_row: Vec<Element<'a, M>> = vec![
            container(search).width(Length::Fill).into(),
            container(refresh_btn).width(148.0).into(),
        ];
        if let Some((caption, width, msg)) = create_btn {
            top_row.push(make_create(caption, width, msg));
        }
        column![
            row(top_row).spacing(10.0).height(48.0).width(Length::Fill),
            row![
                container(field_trigger).width(Length::FillPortion(1)),
                container(sort_trigger).width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .height(48.0)
            .width(Length::Fill),
        ]
        .spacing(8.0)
        .width(Length::Fill)
        .into()
    } else {
        let mut bar: Vec<Element<'a, M>> = vec![
            container(search).width(Length::Fill).into(),
            container(field_trigger).width(196.0).into(),
            container(sort_trigger).width(sort_width).into(),
            container(refresh_btn).width(148.0).into(),
        ];
        if let Some((caption, width, msg)) = create_btn {
            bar.push(make_create(caption, width, msg));
        }
        row(bar)
            .spacing(10.0)
            .height(48.0)
            .width(Length::Fill)
            .into()
    }
}
