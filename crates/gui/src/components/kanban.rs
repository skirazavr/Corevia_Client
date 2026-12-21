//! Reusable Kanban board and card primitives for pipeline and task views.
#![allow(dead_code)]

use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Alignment, Border, Color, Element, Length, Padding};

use crate::theme::{faded, rgb, rgba, FONT_MEDIUM, FONT_SEMIBOLD};

/// A single column in a Kanban board.
pub struct KanbanColumn<'a, M> {
    pub title: String,
    pub count: usize,
    pub accent: Color,
    pub cards: Vec<Element<'a, M>>,
}

/// Renders a horizontally scrollable Kanban board from a list of columns.
pub fn kanban_board<'a, M: 'a>(
    columns: Vec<KanbanColumn<'a, M>>,
    alpha: f32,
) -> Element<'a, M> {
    let col_bg = faded(rgb(0x161b19), alpha);
    let col_bd = faded(rgba(0xffffff16), alpha);
    let fg = faded(rgb(0xeaf2ee), alpha);
    let muted = faded(rgb(0x8fa39b), alpha);

    let mut board_row = row![].spacing(12).align_y(Alignment::Start);

    for col in columns {
        let dot = container(iced::widget::Space::new().width(8).height(8)).style(move |_| {
            container::Style {
                background: Some(faded(col.accent, alpha).into()),
                border: Border {
                    radius: 4.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        });

        let count_badge = container(
            text(col.count.to_string())
                .size(11)
                .font(FONT_MEDIUM)
                .color(muted),
        )
        .padding([2, 7])
        .style(move |_| container::Style {
            background: Some(faded(rgb(0x212428), alpha).into()),
            border: Border {
                radius: 10.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });

        let header = row![
            dot,
            text(col.title)
                .size(13)
                .font(FONT_SEMIBOLD)
                .color(fg)
                .width(Length::Fill),
            count_badge,
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let mut cards_col = column![].spacing(8).width(Length::Fill);
        if col.cards.is_empty() {
            cards_col = cards_col.push(
                container(
                    crate::i18n::text("common.empty")
                        .size(12)
                        .font(FONT_MEDIUM)
                        .color(muted),
                )
                .padding([16, 8])
                .center_x(Length::Fill),
            );
        } else {
            for card in col.cards {
                cards_col = cards_col.push(card);
            }
        }

        let col_box = container(column![header, cards_col].spacing(10))
            .width(Length::Fixed(270.0))
            .padding(12)
            .style(move |_| container::Style {
                background: Some(col_bg.into()),
                border: Border {
                    color: col_bd,
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..Default::default()
            });

        board_row = board_row.push(col_box);
    }

    scrollable(board_row)
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::default(),
        ))
        .width(Length::Fill)
        .into()
}

/// Renders a clickable Kanban card with title, optional subtitle, and optional status badge.
pub fn kanban_card<'a, M: Clone + 'a>(
    title: &'a str,
    subtitle: Option<&'a str>,
    badge: Option<(&'a str, Color)>,
    on_press: M,
    alpha: f32,
) -> Element<'a, M> {
    let bg = faded(rgb(0x1b201e), alpha);
    let bd = faded(rgba(0xffffff16), alpha);
    let fg = faded(rgb(0xeaf2ee), alpha);
    let muted = faded(rgb(0x8fa39b), alpha);

    let mut content = column![text(title).size(13).font(FONT_MEDIUM).color(fg)].spacing(4);

    if let Some(sub) = subtitle {
        content = content.push(text(sub).size(11.5).font(FONT_MEDIUM).color(muted));
    }

    if let Some((label, color)) = badge {
        let badge_el = container(
            text(label)
                .size(10.5)
                .font(FONT_MEDIUM)
                .color(faded(color, alpha)),
        )
        .padding([2, 8])
        .style(move |_| container::Style {
            background: Some(
                Color {
                    a: 0.14 * alpha,
                    ..color
                }
                .into(),
            ),
            border: Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });
        content = content.push(container(badge_el).padding(Padding {
            top: 4.0,
            ..Default::default()
        }));
    }

    button(content)
        .width(Length::Fill)
        .padding(10)
        .on_press(on_press)
        .style(move |_, _| crate::components::styles::bordered_button_style(bg, bd, 8.0, alpha))
        .into()
}
