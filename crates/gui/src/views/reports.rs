//! Annual analytics and financial reports view.
//!
//! Displays a year selector and report-generation trigger alongside derived KPI
//! grids, interactive SVG-style canvas line charts (`LinePlotCanvas`) for
//! activity and financial trends, a deal-status donut chart (`DonutCanvas`)
//! with toggleable series/segments, and a responsive monthly breakdown table or
//! mobile card list.
//!
//! # Caching & Animations
//! - `Reports` keeps derived view-model data in `derived`, invalidated and
//!   rebuilt alongside the three `canvas::Cache` instances whenever report data
//!   or visibility flags change.
//! - Hovering chart data points displays a floating tooltip anchored to the
//!   hovered `(chart_id, series_idx, point_idx)`.

use crate::views::shell::Page;
use crate::components::controls::{
    action_button, page_scroll, arc_polyline, chevron_icon, confirm_modal,
    dropdown_menu, panel_card_surface, ButtonKind,
};
use crate::theme::{at, faded, filled, label, rgb, rgba, FONT, FONT_BOLD, FONT_LIGHT, FONT_SEMIBOLD};
use crate::Message;
use corevia_core::reports::{
    available_years, current_year, AnnualReportData, AxisTick, ChartSeries, DonutSegment, KpiItem,
    ReportViewData, SeriesColor, TABLE_HEADERS,
};
use iced::alignment::{Horizontal, Vertical};
use iced::animation::Easing;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use crate::i18n::text;
use iced::widget::{button, column, container, mouse_area, responsive, row, space, stack};
use iced::{
    Animation, Background, Border, Color, Element, Length, Padding, Point, Rectangle, Renderer,
    Size, Theme,
};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::{Duration, Instant};

/// Maps a `SeriesColor` enum token to its concrete theme-reactive RGB display color.
fn series_color(color: SeriesColor) -> Color {
    match color {
        SeriesColor::Red => crate::theme::seasonal_accent_color(),
        SeriesColor::Grey => rgb(0x7fa8d1),
        SeriesColor::Green => rgb(0x8faf9a),
        SeriesColor::Muted => rgb(0x7d8286),
    }
}

/// State container for the Annual Reports page, derived chart data, series
/// visibility toggles, canvas caches, and regeneration confirmation modal.
pub struct Reports {
    pub year: i32,
    pub years: Vec<i32>,
    pub year_open: bool,

    pub data: AnnualReportData,
    pub derived: ReportViewData,
    pub loading: bool,
    pub generating: bool,

    pub confirm_open: bool,
    pub confirm_message: String,
    confirm_anim: Animation<bool>,

    content_anim: Animation<bool>,
    chart_reveal: Animation<bool>,

    pub activity_flags: [bool; 2],
    pub finance_flags: [bool; 2],
    pub status_flags: [bool; 3],

    pub hover_point: Option<(usize, usize, usize)>,

    chart_caches: [canvas::Cache; 2],
    donut_cache: canvas::Cache,
}

impl Reports {
    /// Creates a `Reports` state initialized to the current calendar year with
    /// all chart series and donut segments enabled.
    pub fn new() -> Self {
        let cur = current_year();

        Self {
            year: cur,
            years: available_years(cur),
            year_open: false,

            data: AnnualReportData::default(),
            derived: ReportViewData::default(),
            loading: false,
            generating: false,

            confirm_open: false,
            confirm_message: String::new(),
            confirm_anim: Animation::new(false)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(220)),

            content_anim: Animation::new(false)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(280)),
            chart_reveal: Animation::new(false)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(520)),

            activity_flags: [true; 2],
            finance_flags: [true; 2],
            status_flags: [true; 3],

            hover_point: None,

            chart_caches: [canvas::Cache::new(), canvas::Cache::new()],
            donut_cache: canvas::Cache::new(),
        }
    }

    /// Resets all report data, caches, and UI state back to defaults.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Begins loading a report by clearing any hovered point without fading existing content out.
    pub fn begin_load(&mut self, _now: Instant) {
        self.loading = true;
        self.hover_point = None;
    }

    /// Stores freshly loaded `AnnualReportData`, recomputes derived metrics and
    /// canvas caches, and triggers the content fade-in and chart reveal sweeps.
    pub fn apply_loaded(&mut self, data: AnnualReportData, now: Instant) {
        let had_data = self.data.is_present();
        self.loading = false;
        self.data = data;
        self.rebuild_derived();
        self.content_anim.go_mut(true, now);
        if !had_data {
            self.chart_reveal = Animation::new(false)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(520));
        }
        self.chart_reveal.go_mut(true, now);
    }

    /// Clears report data on fetch error and reveals the empty view state.
    pub fn apply_error(&mut self, now: Instant) {
        self.loading = false;
        self.data = AnnualReportData::default();
        self.rebuild_derived();
        self.content_anim.go_mut(true, now);
    }

    /// Opens the report-regeneration confirmation modal with `message`.
    pub fn open_confirm(&mut self, message: String, now: Instant) {
        self.confirm_message = message;
        self.confirm_open = true;
        self.confirm_anim.go_mut(true, now);
    }

    /// Closes the report-regeneration confirmation modal.
    pub fn close_confirm(&mut self, now: Instant) {
        self.confirm_open = false;
        self.confirm_anim.go_mut(false, now);
    }

    /// Toggles visibility of series `series_idx` on chart `chart_id` (`0` for
    /// activity, `1` for finance), clears hover state, and rebuilds derived data.
    pub fn toggle_line(&mut self, chart_id: usize, series_idx: usize) {
        let flags = if chart_id == 0 {
            &mut self.activity_flags
        } else {
            &mut self.finance_flags
        };
        if let Some(flag) = flags.get_mut(series_idx) {
            *flag = !*flag;
        }
        self.hover_point = None;
        self.rebuild_derived();
    }

    /// Toggles inclusion of donut segment `index` and rebuilds derived chart data.
    pub fn toggle_status(&mut self, index: usize) {
        if let Some(flag) = self.status_flags.get_mut(index) {
            *flag = !*flag;
        }
        self.rebuild_derived();
    }

    /// Returns `true` if the regeneration confirmation modal is open or fading out.
    pub fn modal_visible(&self, now: Instant) -> bool {
        self.confirm_open || self.confirm_anim.interpolate(0.0, 1.0, now) > 0.001
    }

    /// Returns `true` while content fade, chart sweep, or modal animations run.
    pub fn animating(&self, now: Instant) -> bool {
        self.content_anim.is_animating(now)
            || self.chart_reveal.is_animating(now)
            || self.confirm_anim.is_animating(now)
    }

    /// Recomputes `ReportViewData` from `data` and active visibility flags,
    /// invalidating both line-chart caches and the donut cache.
    fn rebuild_derived(&mut self) {
        self.derived = self
            .data
            .compute(self.activity_flags, self.finance_flags, self.status_flags);
        self.chart_caches[0].clear();
        self.chart_caches[1].clear();
        self.donut_cache.clear();
    }
}

fn section_title<'a>(title: &'a str, subtitle: &'a str, alpha: f32) -> Element<'a, Message> {
    if subtitle.is_empty() {
        container(label(title, 15.0, faded(rgb(0xf0ece8), alpha)).font(FONT_BOLD))
            .width(Length::Fill)
            .height(30.0)
            .into()
    } else {
        column![
            container(label(title, 15.0, faded(rgb(0xf0ece8), alpha)).font(FONT_LIGHT))
                .width(Length::Fill)
                .height(28.0),
            container(label(subtitle, 10.0, faded(rgb(0x898d91), alpha)).font(FONT_LIGHT))
                .width(Length::Fill)
                .height(18.0),
        ]
        .height(50.0)
        .width(Length::Fill)
        .into()
    }
}

fn panel<'a>(
    title: &'a str,
    subtitle: &'a str,
    fixed_height: Option<f32>,
    alpha: f32,
    body: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut items: Vec<Element<'a, Message>> = Vec::new();

    if !title.is_empty() {
        items.push(
            container(label(title, 13.0, faded(rgb(0xf5f2ee), alpha)).font(FONT_SEMIBOLD))
                .width(Length::Fill)
                .height(22.0)
                .into(),
        );
    }

    if !subtitle.is_empty() {
        items.push(
            container(label(subtitle, 10.0, faded(rgb(0x898d91), alpha)).font(FONT_LIGHT))
                .width(Length::Fill)
                .height(16.0)
                .into(),
        );
    }

    if let Some(body) = body {
        items.push(body);
    }

    let mut box_el = container(
        stack![
            container(column(items).spacing(10.0).width(Length::Fill))
                .padding(18.0)
                .width(Length::Fill)
                .height(if fixed_height.is_some() {
                    Length::Fill
                } else {
                    Length::Shrink
                })
                .style(crate::components::styles::surface_card_style(alpha)),
            crate::components::spotlight::border_glow(10.0, alpha),
        ]
        .width(Length::Fill),
    )
    .width(Length::Fill);

    if let Some(h) = fixed_height {
        box_el = box_el.height(h);
    }

    box_el.into()
}

fn kpi_card<'a>(item: &'a KpiItem, idx: usize, card_w: f32, alpha: f32) -> Element<'a, Message> {
    let val_size = ((card_w - 32.0) / 8.5).clamp(17.0, 24.0);
    let dot_col = match idx % 4 {
        0 => crate::theme::seasonal_accent_color(),
        1 => rgb(0x8faf9a),
        2 => rgb(0x7fa8d1),
        _ => rgb(0xd9a857),
    };
    let mut rows: Vec<Element<'a, Message>> = vec![
        row![
            container(space().width(6.0).height(6.0))
                .width(6.0)
                .height(6.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(faded(dot_col, alpha))),
                    border: Border {
                        radius: 999.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                }),
            container(label(item.label.as_str(), 10.0, faded(rgb(0xa8a39e), alpha)).font(FONT_SEMIBOLD))
                .width(Length::Fill)
                .height(16.0),
        ]
        .spacing(7.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into(),
        container(label(item.value.as_str(), val_size, faded(rgb(0xf5f2ee), alpha)).font(FONT_BOLD))
            .width(Length::Fill)
            .height(34.0)
            .into(),
    ];

    if !item.note.is_empty() {
        rows.push(
            container(label(item.note.as_str(), 9.5, faded(rgb(0x898d91), alpha)).font(FONT_LIGHT))
                .width(Length::Fill)
                .height(15.0)
                .into(),
        );
    }

    let inner = container(column(rows).spacing(6.0).width(Length::Fill))
        .width(Length::Fill)
        .height(82.0)
        .align_y(Vertical::Center);

    panel_card_surface(inner, Padding::from(16.0), None, alpha)
}

fn card_grid<'a>(
    items: &'a [KpiItem],
    cols: usize,
    total_w: f32,
    alpha: f32,
) -> Element<'a, Message> {
    let cols = cols.max(1);
    let card_w = ((total_w - 14.0 * (cols.saturating_sub(1) as f32)) / cols as f32).max(150.0);
    let row_count = items.len().div_ceil(cols);
    let mut rows: Vec<Element<'a, Message>> = Vec::with_capacity(row_count);

    for r in 0..row_count {
        let mut cells: Vec<Element<'a, Message>> = Vec::with_capacity(cols);
        for c in 0..cols {
            let idx = r * cols + c;
            if let Some(item) = items.get(idx) {
                cells.push(
                    container(kpi_card(item, idx, card_w, alpha))
                        .width(Length::FillPortion(1))
                        .into(),
                );
            } else {
                cells.push(space().width(Length::FillPortion(1)).height(114.0).into());
            }
        }
        rows.push(row(cells).spacing(14.0).width(Length::Fill).into());
    }

    column(rows).spacing(14.0).width(Length::Fill).into()
}

/// Canvas program rendering horizontal gridlines, clipped left-to-right reveal
/// curves, an area fill under the primary series, and point markers.
///
/// Uses `cache` only once both `reveal` and `alpha` reach `1.0`.
struct LinePlotCanvas<'a> {
    cache: &'a canvas::Cache,
    series: &'a [ChartSeries],
    ticks: &'a [AxisTick],
    pad_left: f32,
    pad_right: f32,
    pad_top: f32,
    plot_h: f32,
    reveal: f32,
    alpha: f32,
}

impl<'a> LinePlotCanvas<'a> {
    fn render_into(&self, frame: &mut Frame, bounds: Rectangle) {
        let plot_w = (bounds.width - self.pad_left - self.pad_right).max(10.0);

        for tick in self.ticks {
            let y = self.pad_top + tick.pos * self.plot_h;
            frame.stroke(
                &Path::line(
                    Point::new(self.pad_left, y),
                    Point::new(self.pad_left + plot_w, y),
                ),
                Stroke::default()
                    .with_width(1.0)
                    .with_color(faded(rgba(0xffffff14), self.alpha)),
            );
        }

        let clip_x = self.pad_left + plot_w * self.reveal.clamp(0.0, 1.0);

        for (si, s) in self.series.iter().enumerate() {
            if !s.visible || s.points.is_empty() {
                continue;
            }

            let col = series_color(s.color);
            let pts: Vec<Point> = s
                .points
                .iter()
                .map(|p| {
                    Point::new(
                        self.pad_left + p.x * plot_w,
                        self.pad_top + p.y * self.plot_h,
                    )
                })
                .collect();

            let mut revealed: Vec<Point> = Vec::with_capacity(pts.len() + 1);
            for (idx, &pt) in pts.iter().enumerate() {
                if pt.x <= clip_x {
                    revealed.push(pt);
                } else if idx > 0 {
                    let prev = pts[idx - 1];
                    if pt.x > prev.x {
                        let k = ((clip_x - prev.x) / (pt.x - prev.x)).clamp(0.0, 1.0);
                        revealed.push(Point::new(clip_x, prev.y + (pt.y - prev.y) * k));
                    }
                    break;
                } else {
                    break;
                }
            }

            if si == 0 && revealed.len() > 1 {
                let bottom_y = self.pad_top + self.plot_h;
                let area = Path::new(|b| {
                    b.move_to(Point::new(revealed[0].x, bottom_y));
                    b.line_to(revealed[0]);
                    for win in revealed.windows(2) {
                        let p0 = win[0];
                        let p1 = win[1];
                        let mx = (p0.x + p1.x) * 0.5;
                        b.bezier_curve_to(Point::new(mx, p0.y), Point::new(mx, p1.y), p1);
                    }
                    b.line_to(Point::new(revealed[revealed.len() - 1].x, bottom_y));
                    b.close();
                });
                let grad = canvas::gradient::Linear::new(
                    Point::new(self.pad_left, self.pad_top),
                    Point::new(self.pad_left, bottom_y),
                )
                .add_stop(0.0, faded(col, 0.24 * self.alpha))
                .add_stop(0.65, faded(col, 0.08 * self.alpha))
                .add_stop(1.0, faded(col, 0.0));
                frame.fill(&area, grad);
            }

            if revealed.len() > 1 {
                let line = Path::new(|b| {
                    b.move_to(revealed[0]);
                    for win in revealed.windows(2) {
                        let p0 = win[0];
                        let p1 = win[1];
                        let mx = (p0.x + p1.x) * 0.5;
                        b.bezier_curve_to(Point::new(mx, p0.y), Point::new(mx, p1.y), p1);
                    }
                });
                frame.stroke(
                    &line,
                    Stroke::default()
                        .with_width(2.6)
                        .with_color(faded(col, self.alpha))
                        .with_line_cap(LineCap::Round)
                        .with_line_join(LineJoin::Round),
                );
            }

            for (pi, &pt) in pts.iter().enumerate() {
                let point_alpha = ((self.reveal * 1.1 - s.points[pi].x) * 10.0).clamp(0.0, 1.0);
                if point_alpha <= 0.01 {
                    continue;
                }
                let a = point_alpha * self.alpha;
                frame.fill(&Path::circle(pt, 3.5), faded(rgb(0x171a1d), a));
                frame.stroke(
                    &Path::circle(pt, 3.5),
                    Stroke::default()
                        .with_width(2.0)
                        .with_color(faded(col, a)),
                );
            }
        }
    }
}

impl<'a> canvas::Program<Message> for LinePlotCanvas<'a> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let base_geom = if self.reveal >= 0.999 && self.alpha >= 0.999 {
            self.cache.draw(renderer, bounds.size(), |frame| {
                self.render_into(frame, bounds);
            })
        } else {
            let mut frame = Frame::new(renderer, bounds.size());
            self.render_into(&mut frame, bounds);
            frame.into_geometry()
        };

        let Some(pos) = cursor.position_in(bounds) else {
            return vec![base_geom];
        };

        let plot_w = (bounds.width - self.pad_left - self.pad_right).max(10.0);
        if pos.x < self.pad_left - 8.0
            || pos.x > self.pad_left + plot_w + 8.0
            || pos.y < self.pad_top - 8.0
            || pos.y > self.pad_top + self.plot_h + 8.0
        {
            return vec![base_geom];
        }

        let mut overlay = Frame::new(renderer, bounds.size());
        let norm_x = ((pos.x - self.pad_left) / plot_w).clamp(0.0, 1.0);
        let mut best_x: Option<f32> = None;
        let mut best_dist = f32::INFINITY;
        for s in self.series.iter().filter(|s| s.visible) {
            for pt in &s.points {
                let d = (pt.x - norm_x).abs();
                if d < best_dist {
                    best_dist = d;
                    best_x = Some(pt.x);
                }
            }
        }
        if let Some(snap_norm_x) = best_x {
            let sx = self.pad_left + snap_norm_x * plot_w;
            overlay.stroke(
                &Path::line(
                    Point::new(sx, self.pad_top),
                    Point::new(sx, self.pad_top + self.plot_h),
                ),
                Stroke::default()
                    .with_width(1.2)
                    .with_color(faded(crate::theme::seasonal_accent_color(), 0.45 * self.alpha)),
            );
            for s in self.series.iter().filter(|s| s.visible) {
                if let Some(pt) = s
                    .points
                    .iter()
                    .min_by(|a, b| (a.x - snap_norm_x).abs().total_cmp(&(b.x - snap_norm_x).abs()))
                {
                    let px = self.pad_left + pt.x * plot_w;
                    let py = self.pad_top + pt.y * self.plot_h;
                    let col = series_color(s.color);
                    overlay.fill(&Path::circle(Point::new(px, py), 7.5), faded(col, 0.22 * self.alpha));
                    overlay.fill(&Path::circle(Point::new(px, py), 4.2), faded(col, self.alpha));
                }
            }
        }
        vec![base_geom, overlay.into_geometry()]
    }
}

/// Renders an interactive line chart with Y-axis tick labels, month X-axis
/// labels, invisible point hover hit-targets, and a dynamic hover tooltip.
#[allow(clippy::too_many_arguments)]
fn line_chart<'a>(
    r: &'a Reports,
    chart_id: usize,
    series: &'a [ChartSeries],
    ticks: &'a [AxisTick],
    ready: bool,
    plot_h: f32,
    reveal: f32,
    alpha: f32,
) -> Element<'a, Message> {
    let pad_left = 62.0;
    let pad_right = 18.0;
    let pad_top = 12.0;
    let pad_bottom = 30.0;
    let total_h = pad_top + plot_h + pad_bottom;

    if !ready {
        return container(
            label(
                "reports.not_enough_data_to_render_chart",
                10.0,
                faded(rgb(0x7d8286), alpha),
            )
            .font(FONT_LIGHT)
            .align_x(Horizontal::Center),
        )
        .width(Length::Fill)
        .height(total_h)
        .into();
    }

    container(responsive(move |size: Size| {
        let plot_w = (size.width - pad_left - pad_right).max(10.0);

        let mut layers: Vec<Element<'a, Message>> = vec![Canvas::new(LinePlotCanvas {
            cache: &r.chart_caches[chart_id.min(1)],
            series,
            ticks,
            pad_left,
            pad_right,
            pad_top,
            plot_h,
            reveal,
            alpha,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()];

        for tick in ticks {
            layers.push(at(
                0.0,
                pad_top + tick.pos * plot_h - 8.0,
                pad_left - 10.0,
                16.0,
                label(tick.text.as_str(), 9.0, faded(rgb(0x7d8286), alpha))
                    .font(FONT_LIGHT)
                    .align_x(Horizontal::Right),
            ));
        }

        let label_count = r.derived.month_labels.len();
        for (i, lbl) in r.derived.month_labels.iter().enumerate() {
            let x = pad_left
                + if label_count <= 1 {
                    plot_w / 2.0
                } else {
                    plot_w * i as f32 / (label_count - 1) as f32
                }
                - 24.0;
            layers.push(at(
                x,
                pad_top + plot_h + 10.0,
                48.0,
                16.0,
                label(lbl.as_str(), 9.0, faded(rgb(0x7d8286), alpha))
                    .font(FONT_LIGHT)
                    .align_x(Horizontal::Center),
            ));
        }

        // Vertical hover crosshair guide when inspecting a chart point
        if let Some((h_chart, h_series, h_point)) = r.hover_point
            && h_chart == chart_id
            && let Some(pt) = series.get(h_series).and_then(|s| s.points.get(h_point))
        {
            let gx = pad_left + pt.x * plot_w;
            layers.push(at(
                gx,
                pad_top,
                1.0,
                plot_h,
                container(space())
                    .width(1.0)
                    .height(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(faded(rgba(0xffffff2c), alpha))),
                        ..container::Style::default()
                    }),
            ));
        }

        for (si, s) in series.iter().enumerate() {
            if !s.visible {
                continue;
            }
            let s_color = series_color(s.color);
            for (pi, p) in s.points.iter().enumerate() {
                if reveal * 1.1 <= p.x {
                    continue;
                }
                let is_hov = r.hover_point == Some((chart_id, si, pi));
                let cx = pad_left + p.x * plot_w - 9.0;
                let cy = pad_top + p.y * plot_h - 9.0;

                let dot = container(space())
                    .width(18.0)
                    .height(18.0)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(if is_hov {
                            faded(s_color, 0.28 * alpha)
                        } else {
                            Color::TRANSPARENT
                        })),
                        border: Border {
                            radius: 9.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    });

                layers.push(at(
                    cx,
                    cy,
                    18.0,
                    18.0,
                    mouse_area(dot)
                        .on_enter(Message::ReportsChartHover(Some((chart_id, si, pi))))
                        .on_exit(Message::ReportsChartHover(None)),
                ));
            }
        }

        if let Some((cid, si, pi)) = r.hover_point
            && cid == chart_id
                && let Some(s) = series.get(si)
                    && let Some(pt) = s.points.get(pi) {
                        let month = r.derived.month_names.get(pi).map(String::as_str).unwrap_or("");
                        let tw = 168.0;
                        let th = 58.0;
                        let tx = (pad_left + pt.x * plot_w + 14.0)
                            .min(size.width - tw - 4.0)
                            .max(4.0);
                        let ty = (pad_top + pt.y * plot_h - th - 12.0).max(2.0);
                        let s_color = series_color(s.color);

                        let tip = stack![
                            filled(
                                8.0,
                                faded(rgb(0x24272b), alpha),
                                Some((1.0, faded(s_color, 0.6 * alpha))),
                            ),
                            at(
                                12.0,
                                8.0,
                                tw - 24.0,
                                14.0,
                                label(month, 9.0, faded(rgb(0xa8a39e), alpha)).font(FONT),
                            ),
                            at(
                                12.0,
                                33.0,
                                8.0,
                                8.0,
                                filled(4.0, faded(s_color, alpha), None),
                            ),
                            at(
                                26.0,
                                28.0,
                                tw - 38.0,
                                18.0,
                                label(
                                    format!("{}: {}", s.name, pt.value_text),
                                    10.0,
                                    faded(rgb(0xf3f0ec), alpha),
                                )
                                .font(FONT),
                            ),
                        ];

                        layers.push(at(tx, ty, tw, th, tip));
                    }

        stack(layers).width(Length::Fill).height(Length::Fill).into()
    }))
    .width(Length::Fill)
    .height(total_h)
    .into()
}

/// Wraps `line_chart` inside a titled surface panel with clickable series
/// legend toggles.
#[allow(clippy::too_many_arguments)]
fn line_panel<'a>(
    r: &'a Reports,
    title: &'a str,
    subtitle: &'a str,
    chart_id: usize,
    series: &'a [ChartSeries],
    ticks: &'a [AxisTick],
    ready: bool,
    plot_h: f32,
    fixed_height: Option<f32>,
    reveal: f32,
    alpha: f32,
) -> Element<'a, Message> {
    let toggles: Vec<Element<'a, Message>> = series
        .iter()
        .enumerate()
        .map(|(si, s)| {
            let eff = if s.visible { alpha } else { 0.45 * alpha };
            let tint = series_color(s.color);

            button(
                row![
                    container(filled(4.0, faded(tint, eff), None))
                        .width(8.0)
                        .height(8.0),
                    text(s.name.as_str())
                        .font(FONT)
                        .size(10.0)
                        .color(faded(rgb(0xc8c4bf), eff))
                        .height(Length::Fill)
                        .align_y(Vertical::Center),
                ]
                .spacing(8.0)
                .align_y(Vertical::Center)
                .height(Length::Fill),
            )
            .height(28.0)
            .padding(Padding {
                top: 0.0,
                bottom: 0.0,
                left: 12.0,
                right: 12.0,
            })
            .on_press(Message::ReportsToggleLine(chart_id, si))
            .style(move |_, status| {
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if hovered {
                        faded(rgba(0xffffff12), eff)
                    } else {
                        Color::TRANSPARENT
                    })),
                    border: Border {
                        color: faded(rgba(0xffffff18), eff),
                        width: 1.0,
                        radius: 14.0.into(),
                    },
                    ..button::Style::default()
                }
            })
            .into()
        })
        .collect();

    let body = column![
        row(toggles).spacing(8.0).height(28.0).width(Length::Fill),
        line_chart(r, chart_id, series, ticks, ready, plot_h, reveal, alpha),
    ]
    .spacing(10.0)
    .width(Length::Fill)
    .into();

    panel(title, subtitle, fixed_height, alpha, Some(body))
}

/// Canvas program drawing the deal-status distribution ring using
/// `arc_polyline` segments over a subtle circular track.
struct DonutCanvas<'a> {
    cache: &'a canvas::Cache,
    segments: &'a [DonutSegment],
    alpha: f32,
}

impl<'a> DonutCanvas<'a> {
    fn hovered_segment(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<usize> {
        let pos = cursor.position_in(bounds)?;
        let center = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let dx = pos.x - center.x;
        let dy = pos.y - center.y;
        let dist = (dx * dx + dy * dy).sqrt();
        if !(46.0..=80.0).contains(&dist) {
            return None;
        }
        let mut frac = (dy.atan2(dx) + FRAC_PI_2) / TAU;
        if frac < 0.0 {
            frac += 1.0;
        }
        self.segments
            .iter()
            .position(|seg| frac >= seg.begin && frac <= seg.finish)
    }

    fn render_into(&self, frame: &mut Frame, bounds: Rectangle, hovered: Option<usize>) {
        let center = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let radius = 65.0;

        frame.stroke(
            &Path::circle(center, radius),
            Stroke::default()
                .with_width(12.0)
                .with_color(faded(rgba(0xffffff0e), self.alpha)),
        );

        for (idx, seg) in self.segments.iter().enumerate() {
            let tip = seg.finish.min(seg.begin + 0.9995);
            if tip - seg.begin <= 0.0008 {
                continue;
            }
            let a0 = seg.begin * TAU - FRAC_PI_2;
            let a1 = tip * TAU - FRAC_PI_2;
            let steps = (((tip - seg.begin) * 64.0).ceil() as usize).max(6);
            let is_hov = hovered == Some(idx);
            let dim = if hovered.is_some() && !is_hov {
                0.42
            } else {
                1.0
            };

            frame.stroke(
                &arc_polyline(center, radius, a0, a1, steps),
                Stroke::default()
                    .with_width(if is_hov { 16.0 } else { 12.0 })
                    .with_color(faded(series_color(seg.color), self.alpha * dim)),
            );
        }

        if let Some(idx) = hovered
            && let Some(seg) = self.segments.get(idx)
        {
            let pct = ((seg.finish - seg.begin) * 100.0).round() as u32;
            let pill_w = 56.0;
            let pill_h = 22.0;
            let pill_x = center.x - pill_w * 0.5;
            let pill_y = bounds.height - pill_h - 2.0;
            frame.fill_rectangle(
                Point::new(pill_x, pill_y),
                Size::new(pill_w, pill_h),
                faded(rgb(0x1f2226), self.alpha * 0.96),
            );
            frame.stroke(
                &Path::rectangle(Point::new(pill_x, pill_y), Size::new(pill_w, pill_h)),
                Stroke::default()
                    .with_width(1.0)
                    .with_color(faded(series_color(seg.color), self.alpha * 0.75)),
            );
            frame.fill_text(canvas::Text {
                content: format!("{pct}%"),
                position: Point::new(center.x, pill_y + 5.0),
                color: faded(rgb(0xf5f2ee), self.alpha),
                size: 10.5.into(),
                font: FONT_SEMIBOLD,
                align_x: iced::widget::text::Alignment::Center,
                ..canvas::Text::default()
            });
        }
    }
}

impl<'a> canvas::Program<Message> for DonutCanvas<'a> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let hovered = self.hovered_segment(bounds, cursor);
        if self.alpha >= 0.999 && hovered.is_none() {
            let geom = self.cache.draw(renderer, bounds.size(), |frame| {
                self.render_into(frame, bounds, None);
            });
            return vec![geom];
        }
        let mut frame = Frame::new(renderer, bounds.size());
        self.render_into(&mut frame, bounds, hovered);
        vec![frame.into_geometry()]
    }
}

/// Renders the deal-status donut chart panel and its toggleable legend rows.
fn status_panel<'a>(
    r: &'a Reports,
    fixed_height: Option<f32>,
    alpha: f32,
) -> Element<'a, Message> {
    let body: Element<'a, Message> = if !r.data.is_present() {
        container(
            label(
                "reports.not_enough_data_to_render_chart",
                10.0,
                faded(rgb(0x7d8286), alpha),
            )
            .font(FONT_LIGHT)
            .align_x(Horizontal::Center),
        )
        .width(Length::Fill)
        .height(90.0)
        .into()
    } else {
        let donut = stack![
            Canvas::new(DonutCanvas {
                cache: &r.donut_cache,
                segments: &r.derived.donut_segments,
                alpha,
            })
            .width(160.0)
            .height(160.0),
            at(
                0.0,
                56.0,
                160.0,
                30.0,
                label(r.derived.donut_total.as_str(), 22.0, faded(rgb(0xf5f2ee), alpha))
                    .font(FONT_BOLD)
                    .align_x(Horizontal::Center),
            ),
            at(
                0.0,
                88.0,
                160.0,
                16.0,
                label("common.deals", 10.0, faded(rgb(0x7d8286), alpha))
                    .font(FONT_LIGHT)
                    .align_x(Horizontal::Center),
            ),
        ]
        .width(160.0)
        .height(160.0);

        let legend_rows: Vec<Element<'a, Message>> = r
            .derived
            .donut_legend
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let eff = if item.enabled { alpha } else { 0.45 * alpha };
                let tint = series_color(item.color);

                button(
                    row![
                        container(filled(4.0, faded(tint, eff), None))
                            .width(8.0)
                            .height(8.0),
                        container(
                            label(item.label.as_str(), 11.0, faded(rgb(0xc8c4bf), eff)).font(FONT)
                        )
                        .width(Length::Fill)
                        .height(Length::Fill),
                        container(
                            label(item.value_text.as_str(), 11.0, faded(rgb(0xf3f0ec), eff))
                                .font(FONT)
                                .align_x(Horizontal::Right),
                        )
                        .width(116.0)
                        .height(Length::Fill),
                    ]
                    .spacing(10.0)
                    .align_y(Vertical::Center)
                    .width(Length::Fill)
                    .height(Length::Fill),
                )
                .width(Length::Fill)
                .height(36.0)
                .padding(Padding {
                    top: 0.0,
                    bottom: 0.0,
                    left: 10.0,
                    right: 10.0,
                })
                .on_press(Message::ReportsToggleStatus(i))
                .style(move |_, status| {
                    let hovered =
                        matches!(status, button::Status::Hovered | button::Status::Pressed);
                    button::Style {
                        background: Some(Background::Color(if hovered {
                            faded(rgba(0xffffff10), eff)
                        } else {
                            Color::TRANSPARENT
                        })),
                        border: Border {
                            radius: 8.0.into(),
                            ..Border::default()
                        },
                        ..button::Style::default()
                    }
                })
                .into()
            })
            .collect();

        column![
            container(donut)
                .width(Length::Fill)
                .height(168.0)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center),
            column(legend_rows).spacing(6.0).width(Length::Fill),
        ]
        .spacing(14.0)
        .width(Length::Fill)
        .into()
    };

    panel(
        "reports.deal_statuses",
        "reports.annual_distribution",
        fixed_height,
        alpha,
        Some(body),
    )
}

fn table_row<'a>(cells: &[&'a str], head: bool, zebra: bool, alpha: f32) -> Element<'a, Message> {
    let h = if head { 40.0 } else { 38.0 };
    let mut parts: Vec<Element<'a, Message>> = Vec::with_capacity(cells.len());

    for (ci, &cell) in cells.iter().enumerate() {
        let color = if head {
            rgb(0xa8a39e)
        } else if ci == 0 {
            rgb(0xf5f2ee)
        } else {
            rgb(0xd8d4cf)
        };
        let txt = label(cell, if head { 9.0 } else { 10.2 }, faded(color, alpha))
            .font(if head || ci == 0 { FONT_SEMIBOLD } else { FONT })
            .align_x(if ci == 0 {
                Horizontal::Left
            } else {
                Horizontal::Right
            });

        if ci == 0 {
            parts.push(container(txt).width(106.0).height(h).into());
        } else {
            parts.push(container(txt).width(Length::FillPortion(1)).height(h).into());
        }
    }

    let row_el = row(parts).spacing(6.0).width(Length::Fill).height(h);
    if head {
        container(row_el)
            .padding(Padding {
                top: 0.0,
                bottom: 0.0,
                left: 12.0,
                right: 10.0,
            })
            .width(Length::Fill)
            .height(h)
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(rgba(0xffffff0f), alpha))),
                border: Border {
                    radius: 8.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into()
    } else {
        button(row_el)
            .padding(Padding {
                top: 0.0,
                bottom: 0.0,
                left: 12.0,
                right: 10.0,
            })
            .width(Length::Fill)
            .height(h)
            .on_press(Message::Navigate(crate::views::shell::Page::Deals))
            .style(move |_, status| {
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if hovered {
                        faded(rgba(0xffffff10), alpha)
                    } else if zebra {
                        faded(rgba(0xffffff05), alpha)
                    } else {
                        Color::TRANSPARENT
                    })),
                    border: Border {
                        radius: 8.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                }
            })
            .into()
    }
}

fn month_card<'a>(cells: &'a [String; 11], alpha: f32) -> Element<'a, Message> {
    let mut pair_rows: Vec<Element<'a, Message>> = Vec::with_capacity(5);
    for r in 0..5 {
        let i0 = 1 + r * 2;
        let i1 = i0 + 1;
        let cell_pair = |idx: usize| -> Element<'a, Message> {
            column![
                container(label(TABLE_HEADERS[idx], 8.0, faded(rgb(0x7d8286), alpha)).font(FONT_LIGHT))
                    .width(Length::Fill)
                    .height(14.0),
                container(label(cells[idx].as_str(), 10.0, faded(rgb(0xe8e4df), alpha)).font(FONT_LIGHT))
                    .width(Length::Fill)
                    .height(16.0),
            ]
            .width(Length::FillPortion(1))
            .height(32.0)
            .into()
        };
        pair_rows.push(
            row![cell_pair(i0), cell_pair(i1)]
                .spacing(10.0)
                .width(Length::Fill)
                .into(),
        );
    }

    button(
        column![
            container(label(cells[0].as_str(), 12.0, faded(rgb(0xf0ece8), alpha)).font(FONT))
                .width(Length::Fill)
                .height(20.0),
            column(pair_rows).spacing(8.0).width(Length::Fill),
        ]
        .spacing(8.0)
        .width(Length::Fill),
    )
    .padding(12.0)
    .width(Length::Fill)
    .on_press(Message::Navigate(crate::views::shell::Page::Deals))
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(faded(
                if hovered { rgba(0xffffff12) } else { rgba(0xffffff08) },
                alpha,
            ))),
            border: Border {
                color: faded(
                    if hovered { rgba(0xffffff24) } else { rgba(0xffffff14) },
                    alpha,
                ),
                width: 1.0,
                radius: 10.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

fn year_picker(r: &Reports, alpha: f32) -> Element<'_, Message> {
    let open = r.year_open;
    let accent = crate::theme::seasonal_accent_color();
    let trigger = button(
        row![
            label(r.year.to_string(), 11.5, faded(rgb(0xf3f0ec), alpha)).font(FONT_SEMIBOLD),
            container(chevron_icon(
                open,
                faded(if open { accent } else { rgb(0xa5a19d) }, alpha),
            ))
            .height(Length::Fill)
            .align_y(Vertical::Center),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(38.0)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 14.0,
        right: 12.0,
    })
    .on_press(Message::ReportsToggleYearPicker)
    .style(crate::components::styles::accent_dropdown_style(open, alpha));

    dropdown_menu(
        trigger,
        open,
        || {
            r.years
                .iter()
                .map(|&yr| {
                    crate::components::controls::dropdown_option(
                        yr.to_string(),
                        yr == r.year,
                        Message::ReportsYearSelected(yr),
                        alpha,
                    )
                })
                .collect()
        },
        140.0,
        alpha,
        Message::ReportsToggleYearPicker,
    )
}

/// Renders the Annual Reports workspace page with year picker, generation
/// button, KPI grids, activity/financial charts, and monthly breakdown.
pub fn view<'a>(
    r: &'a Reports,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let page_padding = (ww * 0.035).clamp(16.0, 34.0);
    let content_w = (ww - page_padding * 2.0).max(0.0);
    let content_h = (ph - page_padding * 2.0).max(0.0);
    let compact = content_w < 700.0;
    let wide = content_w >= 1000.0;
    let title_size = crate::theme::page_title_size(ww);
    let kpi_cols = if content_w >= 820.0 {
        3
    } else if content_w >= 500.0 {
        2
    } else {
        1
    };
    let finance_cols = if content_w >= 1100.0 {
        5
    } else if content_w >= 700.0 {
        3
    } else {
        2
    };

    let content_amount = r.content_anim.interpolate(0.0, 1.0, now);
    let body_alpha = alpha * content_amount;
    let reveal = r.chart_reveal.interpolate(0.0, 1.0, now);

    let gen_label = if r.generating {
        "reports.generating"
    } else {
        "reports.generate_report"
    };

    let header_actions: Element<'a, Message> = row![
        container(year_picker(r, alpha)).width(114.0).height(38.0),
        container(action_button(
            gen_label,
            ButtonKind::Primary,
            38.0,
            r.generating,
            Message::ReportsGenerate,
            alpha,
        ))
        .width(196.0)
        .height(38.0),
    ]
    .spacing(10.0)
    .align_y(Vertical::Center)
    .into();

    let mut scroll_items: Vec<Element<'a, Message>> = Vec::new();
    let has_report = r.data.is_present();

    if r.loading && !has_report {
        scroll_items.push(crate::components::controls::shimmer_kpi_grid(kpi_cols, alpha));
        scroll_items.push(crate::components::controls::shimmer_skeleton_rows(2, 130.0, alpha));
    } else if !has_report && !r.loading {
        scroll_items.push(crate::components::controls::empty_state_card(
            crate::components::controls::EmptyStateKind::Documents,
            "reports.no_report_for_this_year",
            Some("reports.click_generate_report_to_create_one"),
            Some(("reports.generate_report", Message::ReportsGenerate)),
            body_alpha,
        ));
    } else if has_report {
        scroll_items.push(
            column![
                section_title("reports.key_metrics", "", body_alpha),
                card_grid(&r.derived.kpis, kpi_cols, content_w, body_alpha),
            ]
            .spacing(18.0)
            .width(Length::Fill)
            .into(),
        );

        let mut analytics_items: Vec<Element<'a, Message>> =
            vec![section_title("reports.annual_analytics", "", body_alpha)];

        if wide {
            analytics_items.push(
                row![
                    container(line_panel(
                        r,
                        "reports.activity_trends",
                        "reports.monthly_clients_deals",
                        0,
                        &r.derived.activity_series,
                        &r.derived.activity_ticks,
                        r.derived.activity_ready,
                        230.0,
                        Some(410.0),
                        reveal,
                        body_alpha,
                    ))
                    .width(Length::FillPortion(5)),
                    container(status_panel(r, Some(410.0), body_alpha))
                        .width(Length::FillPortion(3)),
                ]
                .spacing(16.0)
                .width(Length::Fill)
                .into(),
            );
        } else {
            analytics_items.push(line_panel(
                r,
                "reports.activity_trends",
                "reports.monthly_clients_deals",
                0,
                &r.derived.activity_series,
                &r.derived.activity_ticks,
                r.derived.activity_ready,
                if compact { 170.0 } else { 210.0 },
                None,
                reveal,
                body_alpha,
            ));
            analytics_items.push(status_panel(r, None, body_alpha));
        }

        analytics_items.push(line_panel(
            r,
            "reports.financial_trends",
            "reports.deal_volume_revenue",
            1,
            &r.derived.finance_series,
            &r.derived.finance_ticks,
            r.derived.finance_ready,
            if compact { 170.0 } else { 210.0 },
            None,
            reveal,
            body_alpha,
        ));

        scroll_items.push(
            column(analytics_items)
                .spacing(18.0)
                .width(Length::Fill)
                .into(),
        );

        scroll_items.push(
            column![
                section_title(
                    "reports.financial_overview",
                    "reports.core_financial_results_for_the_selected_year",
                    body_alpha,
                ),
                card_grid(&r.derived.finance_cards, finance_cols, content_w, body_alpha),
            ]
            .spacing(18.0)
            .width(Length::Fill)
            .into(),
        );

        let table_body: Element<'a, Message> = if r.derived.month_rows.is_empty() {
            container(
                label("reports.no_monthly_data_available", 10.0, faded(rgb(0x7d8286), body_alpha))
                    .font(FONT_LIGHT)
                    .align_x(Horizontal::Center),
            )
            .width(Length::Fill)
            .height(60.0)
            .into()
        } else if wide {
            let mut rows_vec: Vec<Element<'a, Message>> =
                vec![table_row(&TABLE_HEADERS, true, false, body_alpha)];
            for (ri, mrow) in r.derived.month_rows.iter().enumerate() {
                let refs: Vec<&str> = mrow.iter().map(String::as_str).collect();
                rows_vec.push(table_row(&refs, false, ri % 2 == 1, body_alpha));
            }
            column(rows_vec).spacing(2.0).width(Length::Fill).into()
        } else {
            let cards: Vec<Element<'a, Message>> = r
                .derived
                .month_rows
                .iter()
                .map(|mrow| month_card(mrow, body_alpha))
                .collect();
            column(cards).spacing(10.0).width(Length::Fill).into()
        };

        scroll_items.push(
            column![
                section_title(
                    "reports.monthly_breakdown",
                    "reports.detailed_monthly_performance_breakdown",
                    body_alpha,
                ),
                panel("", "", None, body_alpha, Some(table_body)),
            ]
            .spacing(18.0)
            .width(Length::Fill)
            .into(),
        );
    }

    let scroll_extra = 11.0_f32.min(page_padding);
    let scroll_view = page_scroll(Page::Reports, 
        column(crate::components::animation::stagger_items(scroll_items, 1))
            .spacing(18.0)
            .width(Length::Fill),
        4.0,
        scroll_extra,
        8.0,
        alpha,
    );

    let header_block: Element<'a, Message> = if compact {
        column![
            container(crate::components::controls::page_title_with_help(
                "common.reports",
                "help.page.reports",
                title_size,
                alpha,
            ))
            .width(Length::Fill)
            .height(38.0),
            container(
                label(
                    "reports.annual_analytics_for_clients_deals_and_finances",
                    10.0,
                    faded(rgb(0x898d91), alpha),
                )
                .font(FONT_LIGHT),
            )
            .width(Length::Fill)
            .height(22.0),
            space().height(10.0),
            header_actions,
        ]
        .width(Length::Fill)
        .into()
    } else {
        row![
            column![
                container(crate::components::controls::page_title_with_help(
                    "common.reports",
                    "help.page.reports",
                    title_size,
                    alpha,
                ))
                .width(Length::Fill)
                .height(38.0),
                container(
                    label(
                        "reports.annual_analytics_for_clients_deals_and_finances",
                        10.0,
                        faded(rgb(0x898d91), alpha),
                    )
                    .font(FONT_LIGHT),
                )
                .width(Length::Fill)
                .height(22.0),
            ]
            .width(Length::Fill),
            header_actions,
        ]
        .spacing(16.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into()
    };

    let top_rows: Vec<Element<'a, Message>> = vec![header_block, space().height(14.0).into()];

    let base = container(
        column![
            container(column(top_rows).width(Length::Fill)).width(content_w),
            container(scroll_view)
                .width(Length::Fill)
                .height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(content_h),
    )
    .padding(Padding {
        top: 24.0,
        bottom: page_padding,
        left: page_padding,
        right: (page_padding - scroll_extra).max(0.0),
    })
    .width(ww)
    .height(ph);

    at(wx, wy, ww, ph, base)
}

/// Renders the confirmation modal before regenerating an existing annual report.
pub fn modal_view(
    r: &Reports,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'_, Message> {
    let progress = r.confirm_anim.interpolate(0.0, 1.0, now);

    confirm_modal(
        size,
        progress,
        shell_alpha,
        "reports.regenerate_report",
        None,
        r.confirm_message.as_str(),
        "reports.regenerate",
        ButtonKind::Danger,
        r.generating,
        Message::ReportsCancelConfirm,
        Message::ReportsConfirmRegenerate,
        Message::Noop,
    )
}
