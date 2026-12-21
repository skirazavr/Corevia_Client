//! Lightweight `iced::widget::canvas` charts (bar charts and sparklines) for analytics views.
#![allow(dead_code)]

use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::theme::{rgb, rgba};

/// A single bar entry for [`BarChart`].
#[derive(Debug, Clone)]
pub struct BarDatum {
    pub label: String,
    pub value: f32,
    pub color: Color,
}

/// Canvas program rendering a clean vertical bar chart with baseline grid.
pub struct BarChart {
    bars: Vec<BarDatum>,
    max_val: f32,
}

impl BarChart {
    /// Creates a new bar chart, computing a safe positive maximum value.
    pub fn new(bars: Vec<BarDatum>) -> Self {
        let max_val = bars
            .iter()
            .map(|b| b.value)
            .fold(0.0_f32, f32::max)
            .max(1.0);
        Self { bars, max_val }
    }
}

impl<M> canvas::Program<M> for BarChart {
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
        let w = bounds.width;
        let h = bounds.height;
        if w <= 0.0 || h <= 0.0 || self.bars.is_empty() {
            return vec![frame.into_geometry()];
        }

        let pad_top = 12.0;
        let pad_bottom = 24.0;
        let chart_h = (h - pad_top - pad_bottom).max(10.0);

        // Subtle horizontal baseline
        let grid_color = rgba(0xffffff16);
        let baseline = Path::line(
            Point::new(0.0, pad_top + chart_h),
            Point::new(w, pad_top + chart_h),
        );
        frame.stroke(
            &baseline,
            Stroke::default().with_color(grid_color).with_width(1.0),
        );

        let n = self.bars.len() as f32;
        let slot_w = w / n;
        let bar_w = (slot_w * 0.56).clamp(8.0, 44.0);
        let label_color = rgb(0x8fa39b);

        for (i, bar) in self.bars.iter().enumerate() {
            let ratio = (bar.value / self.max_val).clamp(0.0, 1.0);
            let bh = (chart_h * ratio).max(2.0);
            let x = i as f32 * slot_w + (slot_w - bar_w) * 0.5;
            let y = pad_top + (chart_h - bh);

            let rect = Path::rounded_rectangle(Point::new(x, y), Size::new(bar_w, bh), 4.0.into());
            frame.fill(&rect, bar.color);

            frame.fill_text(canvas::Text {
                content: bar.label.clone(),
                position: Point::new(i as f32 * slot_w + slot_w * 0.5, pad_top + chart_h + 6.0),
                color: label_color,
                size: 11.0.into(),
                align_x: iced::alignment::Horizontal::Center.into(),
                ..Default::default()
            });
        }

        vec![frame.into_geometry()]
    }
}

/// Canvas program rendering a compact sparkline trend curve.
pub struct Sparkline {
    points: Vec<f32>,
    color: Color,
}

impl Sparkline {
    pub fn new(points: Vec<f32>, color: Color) -> Self {
        Self { points, color }
    }
}

impl<M> canvas::Program<M> for Sparkline {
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
        if self.points.len() < 2 || bounds.width <= 0.0 || bounds.height <= 0.0 {
            return vec![frame.into_geometry()];
        }

        let min_v = self.points.iter().copied().fold(f32::INFINITY, f32::min);
        let max_v = self.points.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let span = (max_v - min_v).max(1.0);

        let step_x = bounds.width / (self.points.len() - 1) as f32;
        let pad = 3.0;
        let usable_h = (bounds.height - pad * 2.0).max(4.0);

        let path = Path::new(|b| {
            for (i, &val) in self.points.iter().enumerate() {
                let x = i as f32 * step_x;
                let norm = (val - min_v) / span;
                let y = pad + usable_h * (1.0 - norm);
                if i == 0 {
                    b.move_to(Point::new(x, y));
                } else {
                    b.line_to(Point::new(x, y));
                }
            }
        });

        frame.stroke(
            &path,
            Stroke::default().with_color(self.color).with_width(2.0),
        );

        vec![frame.into_geometry()]
    }
}

/// Renders a bar chart widget with fixed height and full width.
pub fn bar_chart<'a, M: 'a>(bars: Vec<BarDatum>, height: f32) -> Element<'a, M> {
    Canvas::new(BarChart::new(bars))
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .into()
}

/// Renders a compact sparkline widget.
pub fn sparkline<'a, M: 'a>(
    points: Vec<f32>,
    color: Color,
    width: f32,
    height: f32,
) -> Element<'a, M> {
    Canvas::new(Sparkline::new(points, color))
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .into()
}
