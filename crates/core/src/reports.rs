use chrono::{Datelike, Local};
use serde_json::Value;

use crate::tasks::MONTH_NAMES;

const MONTH_SHORT: [&str; 12] = [
    "reports.jan", "reports.feb", "reports.mar", "reports.apr", "common.may", "reports.jun",
    "reports.jul", "reports.aug", "reports.sep", "reports.oct", "reports.nov", "reports.dec",
];

pub const TABLE_HEADERS: [&str; 11] = [
    "reports.month",
    "common.clients",
    "reports.new_clients",
    "common.deals",
    "reports.new_deals",
    "common.completed",
    "reports.cancelled",
    "reports.open",
    "common.amount",
    "reports.completed_amount",
    "reports.average_deal",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeriesColor {
    Red,
    Grey,
    Green,
    Muted,
}

#[derive(Debug, Clone)]
pub struct KpiItem {
    pub label: String,
    pub value: String,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct ChartPoint {
    pub x: f32,
    pub y: f32,
    pub value_text: String,
}

#[derive(Debug, Clone)]
pub struct ChartSeries {
    pub name: String,
    pub color: SeriesColor,
    pub points: Vec<ChartPoint>,
    pub visible: bool,
}

#[derive(Debug, Clone)]
pub struct AxisTick {
    pub text: String,
    pub pos: f32,
}

#[derive(Debug, Clone)]
pub struct DonutSegment {
    pub begin: f32,
    pub finish: f32,
    pub color: SeriesColor,
}

#[derive(Debug, Clone)]
pub struct DonutLegendItem {
    pub label: String,
    pub value_text: String,
    pub color: SeriesColor,
    pub enabled: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AnnualReportData {
    annual: Option<Value>,
    monthly: Vec<Value>,
}

impl AnnualReportData {
    pub fn new(annual: Option<Value>, monthly: Vec<Value>) -> Self {
        Self { annual, monthly }
    }

    pub fn is_present(&self) -> bool {
        self.annual.is_some()
    }

    pub fn compute(
        &self,
        activity_flags: [bool; 2],
        finance_flags: [bool; 2],
        status_flags: [bool; 3],
    ) -> ReportViewData {
        let null = Value::Null;
        let annual = self.annual.as_ref().unwrap_or(&null);

        let kpis = build_kpis(annual);
        let finance_cards = build_finance_cards(annual);

        let mut months: Vec<&Value> = self.monthly.iter().collect();
        months.sort_by_key(|r| num(r, "month") as i64);

        let month_rows = months.iter().map(|r| build_month_row(r)).collect();
        let month_names = months.iter().map(|r| month_name(num(r, "month"))).collect();
        let month_labels = months.iter().map(|r| month_short(num(r, "month"))).collect();

        let col = |key: &str| months.iter().map(|r| num(r, key)).collect::<Vec<_>>();

        let (activity_series, activity_ticks, activity_ready) = build_line(
            &[
                (crate::i18n::t("common.deals"), SeriesColor::Red, col("totalOrders")),
                (crate::i18n::t("common.clients"), SeriesColor::Grey, col("newClients")),
            ],
            &activity_flags,
            false,
        );

        let (finance_series, finance_ticks, finance_ready) = build_line(
            &[
                (crate::i18n::t("reports.total_amount"), SeriesColor::Red, col("totalOrderAmount")),
                (crate::i18n::t("common.completed"), SeriesColor::Grey, col("completedOrderAmount")),
            ],
            &finance_flags,
            true,
        );

        let (donut_segments, donut_legend, donut_total) = build_donut(annual, status_flags);

        ReportViewData {
            kpis,
            finance_cards,
            month_rows,
            month_labels,
            month_names,
            activity_series,
            activity_ticks,
            activity_ready,
            finance_series,
            finance_ticks,
            finance_ready,
            donut_segments,
            donut_legend,
            donut_total,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ReportViewData {
    pub kpis: Vec<KpiItem>,
    pub finance_cards: Vec<KpiItem>,
    pub month_rows: Vec<[String; 11]>,
    pub month_labels: Vec<String>,
    pub month_names: Vec<String>,
    pub activity_series: Vec<ChartSeries>,
    pub activity_ticks: Vec<AxisTick>,
    pub activity_ready: bool,
    pub finance_series: Vec<ChartSeries>,
    pub finance_ticks: Vec<AxisTick>,
    pub finance_ready: bool,
    pub donut_segments: Vec<DonutSegment>,
    pub donut_legend: Vec<DonutLegendItem>,
    pub donut_total: String,
}

#[derive(Debug, Clone)]
pub enum GenerateOutcome {
    Done(AnnualReportData),
    Exists(String),
    Failed(String),
}

pub fn current_year() -> i32 {
    Local::now().year()
}

pub fn available_years(year: i32) -> Vec<i32> {
    (year - 10..=year + 2).rev().collect()
}

pub fn server_message(body: &Value) -> Option<String> {
    ["message", "error"]
        .iter()
        .find_map(|key| body.get(*key).and_then(Value::as_str))
        .filter(|m| !m.trim().is_empty())
        .map(str::to_string)
}

fn num(value: &Value, key: &str) -> f64 {
    let number = match value.get(key) {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.parse().ok(),
        _ => None,
    };

    number.filter(|n| n.is_finite()).unwrap_or(0.0)
}

fn has_number(value: &Value, key: &str) -> bool {
    matches!(value.get(key), Some(Value::Number(_)))
}

fn jtext(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn group_digits(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::new();

    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push('\u{a0}');
        }
        out.push(digit);
    }

    out
}

fn format_integer(value: f64) -> String {
    let rounded = value.round();
    let sign = if rounded < 0.0 { "-" } else { "" };
    format!("{sign}{}", group_digits(rounded.abs() as u64))
}

fn format_money(value: f64) -> String {
    let cents = (value.abs() * 100.0).round() as u64;
    let sign = if value < 0.0 { "-" } else { "" };
    format!("{sign}{},{:02}", group_digits(cents / 100), cents % 100)
}

fn format_decimal(value: f64) -> String {
    let tenths = (value.abs() * 10.0).round() as u64;
    let sign = if value < 0.0 { "-" } else { "" };
    if tenths.is_multiple_of(10) {
        format!("{sign}{}", group_digits(tenths / 10))
    } else {
        format!("{sign}{},{}", group_digits(tenths / 10), tenths % 10)
    }
}

fn format_compact(value: f64) -> String {
    let abs = value.abs();
    if abs >= 1_000_000_000.0 {
        crate::i18n::tf("reports.b", &[&format_decimal(value / 1_000_000_000.0)])
    } else if abs >= 1_000_000.0 {
        crate::i18n::tf("reports.m", &[&format_decimal(value / 1_000_000.0)])
    } else if abs >= 1_000.0 {
        crate::i18n::tf("reports.k", &[&format_decimal(value / 1_000.0)])
    } else {
        format_integer(value)
    }
}

fn kpi(label: &str, value: String, note: &str) -> KpiItem {
    KpiItem {
        label: label.to_string(),
        value,
        note: note.to_string(),
    }
}

fn build_kpis(annual: &Value) -> Vec<KpiItem> {
    vec![
        kpi(crate::i18n::t("common.clients"), format_integer(num(annual, "totalClients")), crate::i18n::t("reports.total_clients")),
        kpi(crate::i18n::t("reports.new_clients"), format_integer(num(annual, "newClients")), crate::i18n::t("reports.for_selected_year")),
        kpi(crate::i18n::t("common.deals"), format_integer(num(annual, "totalOrders")), crate::i18n::t("reports.year_total")),
        kpi(crate::i18n::t("common.completed"), format_integer(num(annual, "completedOrders")), crate::i18n::t("reports.completed_deals_2")),
        kpi(crate::i18n::t("reports.cancelled"), format_integer(num(annual, "cancelledOrders")), crate::i18n::t("common.cancelled_deals")),
        kpi(crate::i18n::t("reports.open"), format_integer(num(annual, "openOrders")), crate::i18n::t("reports.open_deals")),
    ]
}

fn extreme_kpi(annual: &Value, title: &str, amount_key: &str, number_key: &str) -> KpiItem {
    if has_number(annual, amount_key) {
        let number = jtext(annual, number_key);
        let note = if number.is_empty() {
            String::new()
        } else {
            crate::i18n::tf("reports.deal", &[&number])
        };
        kpi(title, format_money(num(annual, amount_key)), &note)
    } else {
        kpi(title, "—".to_string(), "")
    }
}

fn build_finance_cards(annual: &Value) -> Vec<KpiItem> {
    vec![
        kpi(crate::i18n::t("reports.total_deals_amount"), format_money(num(annual, "totalOrderAmount")), ""),
        kpi(crate::i18n::t("reports.completed_deals"), format_money(num(annual, "completedOrderAmount")), ""),
        kpi(crate::i18n::t("reports.average_deal"), format_money(num(annual, "averageOrderAmount")), ""),
        extreme_kpi(
            annual,
            crate::i18n::t("reports.highest_deal"),
            "mostExpensiveOrderAmount",
            "mostExpensiveOrderNumber",
        ),
        extreme_kpi(
            annual,
            crate::i18n::t("reports.lowest_deal"),
            "cheapestOrderAmount",
            "cheapestOrderNumber",
        ),
    ]
}

fn month_name(month: f64) -> String {
    let idx = month as usize;
    if (1..=12).contains(&idx) {
        crate::i18n::t(MONTH_NAMES[idx - 1]).to_string()
    } else {
        crate::i18n::tf("reports.month_2", &[&format_integer(month)])
    }
}

fn month_short(month: f64) -> String {
    let idx = month as usize;
    if (1..=12).contains(&idx) {
        crate::i18n::t(MONTH_SHORT[idx - 1]).to_string()
    } else {
        format_integer(month)
    }
}

fn build_month_row(report: &Value) -> [String; 11] {
    [
        month_short(num(report, "month")),
        format_integer(num(report, "totalClients")),
        format_integer(num(report, "newClients")),
        format_integer(num(report, "totalOrders")),
        format_integer(num(report, "newOrders")),
        format_integer(num(report, "completedOrders")),
        format_integer(num(report, "cancelledOrders")),
        format_integer(num(report, "openOrders")),
        format_money(num(report, "totalOrderAmount")),
        format_money(num(report, "completedOrderAmount")),
        format_money(num(report, "averageOrderAmount")),
    ]
}

struct Scale {
    max: f64,
    ticks: usize,
    step: f64,
}

fn nice_scale(max_value: f64, money: bool) -> Scale {
    let raw = if money {
        if max_value > 0.0 {
            max_value / 4.0
        } else {
            1.0
        }
    } else {
        (max_value / 4.0).ceil().max(1.0)
    };

    let magnitude = 10f64.powf(raw.log10().floor());
    let normalized = raw / magnitude;
    let step = (if normalized <= 1.0 {
        1.0
    } else if normalized <= 2.0 {
        2.0
    } else if normalized <= 5.0 {
        5.0
    } else {
        10.0
    }) * magnitude;

    let max = if money {
        step * 4.0
    } else {
        ((max_value / step).ceil() * step).max(step)
    };

    Scale {
        max,
        ticks: ((max / step).round() as usize).max(1),
        step,
    }
}

fn build_line(
    specs: &[(&'static str, SeriesColor, Vec<f64>)],
    visible: &[bool],
    money: bool,
) -> (Vec<ChartSeries>, Vec<AxisTick>, bool) {
    let count = specs.first().map(|s| s.2.len()).unwrap_or(0);
    let any_visible = visible.iter().any(|v| *v);

    if count == 0 || !any_visible {
        return (Vec::new(), Vec::new(), false);
    }

    let max_value = specs
        .iter()
        .zip(visible)
        .filter(|(_, shown)| **shown)
        .flat_map(|(spec, _)| spec.2.iter().copied())
        .fold(0.0_f64, f64::max);

    let scale = nice_scale(max_value, money);

    let ticks = (0..=scale.ticks)
        .map(|i| AxisTick {
            text: format_compact(scale.max - scale.step * i as f64),
            pos: i as f32 / scale.ticks as f32,
        })
        .collect();

    let series = specs
        .iter()
        .zip(visible)
        .map(|((name, color, values), shown)| {
            let points = values
                .iter()
                .enumerate()
                .map(|(i, val)| {
                    let x = if count == 1 {
                        0.5
                    } else {
                        i as f32 / (count - 1) as f32
                    };
                    let y = 1.0 - (val.max(0.0) / scale.max).min(1.0) as f32;
                    ChartPoint {
                        x,
                        y,
                        value_text: if money {
                            format_money(*val)
                        } else {
                            format_integer(*val)
                        },
                    }
                })
                .collect();

            ChartSeries {
                name: (*name).to_string(),
                color: *color,
                points,
                visible: *shown,
            }
        })
        .collect();

    (series, ticks, true)
}

fn build_donut(
    annual: &Value,
    enabled: [bool; 3],
) -> (Vec<DonutSegment>, Vec<DonutLegendItem>, String) {
    let items = [
        (crate::i18n::t("common.completed"), num(annual, "completedOrders").max(0.0), SeriesColor::Green, enabled[0]),
        (crate::i18n::t("reports.open"), num(annual, "openOrders").max(0.0), SeriesColor::Red, enabled[1]),
        (crate::i18n::t("reports.cancelled"), num(annual, "cancelledOrders").max(0.0), SeriesColor::Muted, enabled[2]),
    ];

    let total: f64 = items.iter().filter(|i| i.3).map(|i| i.1).sum();

    let legend = items
        .iter()
        .map(|(title, val, tint, on)| {
            let pct = if total > 0.0 && *on {
                val / total * 100.0
            } else {
                0.0
            };
            DonutLegendItem {
                label: (*title).to_string(),
                value_text: format!("{} · {}%", format_integer(*val), format_decimal(pct)),
                color: *tint,
                enabled: *on,
            }
        })
        .collect();

    let mut segments = Vec::new();
    if total > 0.0 {
        let mut start = 0.0_f64;
        for (_, val, tint, _) in items.iter().filter(|i| i.3 && i.1 > 0.0) {
            let end = start + val / total;
            segments.push(DonutSegment {
                begin: start as f32,
                finish: end as f32,
                color: *tint,
            });
            start = end;
        }
    }

    (segments, legend, format_integer(total))
}
