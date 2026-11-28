//! Interactive calendar date-picker grid and calendar state navigation helpers.
//!
//! Used by Tasks, Payments, and Client Agreements modals to select dates while
//! automatically clamping the selected day when stepping across months of different
//! lengths or leap years.

use crate::theme::{faded, label, rgb, rgba, FONT, FONT_LIGHT, FONT_SEMIBOLD};
use corevia_core::tasks::{days_in_month, first_weekday_offset};
use iced::alignment::Horizontal;
use iced::widget::{button, column, container, row, space};
use iced::{Background, Border, Color, Element, Length};

/// Advances or rewinds `(year, month)` by one month according to the sign of `delta`,
/// wrapping across year boundaries and clamping `day` to `days_in_month`.
pub fn step_month(year: &mut i32, month: &mut u32, day: &mut u32, delta: i32) {
    if delta < 0 {
        if *month == 1 {
            *month = 12;
            *year -= 1;
        } else {
            *month -= 1;
        }
    } else if *month == 12 {
        *month = 1;
        *year += 1;
    } else {
        *month += 1;
    }
    let max_d = days_in_month(*year, *month);
    if *day > max_d {
        *day = max_d;
    }
}

/// Shifts `year` by `delta` years and clamps `day` (e.g. Feb 29 -> Feb 28 on non-leap years).
pub fn step_year(year: &mut i32, month: u32, day: &mut u32, delta: i32) {
    *year += delta;
    let max_d = days_in_month(*year, month);
    if *day > max_d {
        *day = max_d;
    }
}

/// Generates `cal_step_month` and `cal_step_year` methods on view state structs that
/// expose `cal_year: i32`, `cal_month: u32`, and `cal_day: u32` fields.
macro_rules! impl_calendar_nav {
    ($ty:ty) => {
        impl $ty {
            pub fn cal_step_month(&mut self, delta: i32) {
                crate::components::calendar::step_month(
                    &mut self.cal_year,
                    &mut self.cal_month,
                    &mut self.cal_day,
                    delta,
                );
            }

            pub fn cal_step_year(&mut self, delta: i32) {
                crate::components::calendar::step_year(
                    &mut self.cal_year,
                    self.cal_month,
                    &mut self.cal_day,
                    delta,
                );
            }
        }
    };
}
pub(crate) use impl_calendar_nav;

/// Renders the unframed calendar body: year/month navigation header, localized weekday
/// strip, and a 6×7 grid of selectable day buttons highlighting `selected_day`.
#[allow(clippy::too_many_arguments)]
pub fn calendar_grid_body<'a, M: Clone + 'a>(
    year: i32,
    month: u32,
    selected_day: u32,
    on_year: fn(i32) -> M,
    on_month: fn(i32) -> M,
    on_day: fn(u32) -> M,
    alpha: f32,
) -> Element<'a, M> {
    let nav_btn = |glyph: &'static str, msg: M| -> Element<'a, M> {
        button(
            label(glyph, 14.0, faded(rgb(0xa8a39e), alpha))
                .font(FONT_SEMIBOLD)
                .align_x(Horizontal::Center),
        )
        .width(30.0)
        .height(30.0)
        .padding(0.0)
        .on_press(msg)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if hovered {
                    faded(rgb(0x2c2f33), alpha)
                } else {
                    Color::TRANSPARENT
                })),
                border: Border {
                    radius: 6.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        })
        .into()
    };

    let month_idx = (month.saturating_sub(1) as usize).min(11);
    let month_title = format!("{} {year}", crate::i18n::calendar_month(month_idx));

    let header = row![
        nav_btn("«", on_year(-1)),
        nav_btn("‹", on_month(-1)),
        container(
            label(month_title, 12.0, faded(rgb(0xe8e4df), alpha))
                .font(FONT_SEMIBOLD)
                .align_x(Horizontal::Center),
        )
        .width(Length::Fill)
        .height(30.0),
        nav_btn("›", on_month(1)),
        nav_btn("»", on_year(1)),
    ]
    .spacing(6.0)
    .height(30.0)
    .width(Length::Fill);

    let weekdays: Vec<Element<'a, M>> = crate::i18n::calendar_weekdays()
        .into_iter()
        .map(|wd| {
            container(
                label(wd, 9.0, faded(rgb(0x7d8286), alpha))
                    .font(FONT_LIGHT)
                    .align_x(Horizontal::Center),
            )
            .width(Length::FillPortion(1))
            .height(20.0)
            .into()
        })
        .collect();

    let offset = first_weekday_offset(year, month);
    let max_days = days_in_month(year, month) as i32;

    let mut week_rows: Vec<Element<'a, M>> = Vec::with_capacity(6);
    for wk in 0..6 {
        let mut cells: Vec<Element<'a, M>> = Vec::with_capacity(7);
        for di in 0..7 {
            let dn = wk * 7 + di + 1 - offset;
            if dn >= 1 && dn <= max_days {
                let day_u = dn as u32;
                let selected = day_u == selected_day;
                cells.push(
                    button(
                        label(
                            day_u.to_string(),
                            11.0,
                            faded(if selected { rgb(0x1a1d21) } else { rgb(0xe8e4df) }, alpha),
                        )
                        .font(if selected { FONT_SEMIBOLD } else { FONT })
                        .align_x(Horizontal::Center),
                    )
                    .width(Length::FillPortion(1))
                    .height(32.0)
                    .padding(0.0)
                    .on_press(on_day(day_u))
                    .style(move |_, status| {
                        let hovered =
                            matches!(status, button::Status::Hovered | button::Status::Pressed);
                        button::Style {
                            background: Some(Background::Color(if selected {
                                faded(rgb(0xd97757), alpha)
                            } else if hovered {
                                faded(rgb(0x2c2f33), alpha)
                            } else {
                                Color::TRANSPARENT
                            })),
                            border: Border {
                                radius: 6.0.into(),
                                ..Border::default()
                            },
                            ..button::Style::default()
                        }
                    })
                    .into(),
                );
            } else {
                cells.push(space().width(Length::FillPortion(1)).height(32.0).into());
            }
        }
        week_rows.push(row(cells).spacing(4.0).width(Length::Fill).into());
    }

    column![
        header,
        row(weekdays).spacing(4.0).width(Length::Fill),
        column(week_rows).spacing(4.0).width(Length::Fill),
    ]
    .spacing(8.0)
    .width(Length::Fill)
    .into()
}

/// Renders `calendar_grid_body` inside a padded, bordered surface card container.
#[allow(clippy::too_many_arguments)]
pub fn calendar_grid<'a, M: Clone + 'a>(
    year: i32,
    month: u32,
    selected_day: u32,
    on_year: fn(i32) -> M,
    on_month: fn(i32) -> M,
    on_day: fn(u32) -> M,
    alpha: f32,
) -> Element<'a, M> {
    container(calendar_grid_body(
        year,
        month,
        selected_day,
        on_year,
        on_month,
        on_day,
        alpha,
    ))
    .padding(12.0)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgb(0x1a1d20), alpha))),
        border: Border {
            color: faded(rgba(0xffffff1a), alpha),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}
