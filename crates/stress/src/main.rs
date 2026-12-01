//! Modern Observability & Load-Testing Studio for Corevia CRM (`corevia-stress`).
//!
//! Combines Corevia's **Nordic Obsidian & Emerald Teal** dark palette with a modern
//! DevOps studio layout: left configuration sidebar with one-click load presets,
//! live KPI cards with accent bars, real-time Canvas telemetry chart with peak labels,
//! and a tabbed workspace for Per-Operation Latency Bars, 10-Module E2E Verification,
//! and Live Monospace Console.

mod generator;
mod metrics;
mod runner;

use iced::alignment::{Horizontal, Vertical};
use iced::font::Weight;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{
    button, checkbox, column, container, progress_bar, row, scrollable, space, text, text_input,
};
use iced::{
    Background, Border, Color, Element, Font, Length, Point, Rectangle, Renderer, Shadow, Size,
    Subscription, Task, Theme, Vector,
};
use metrics::{MetricsCollector, OperationReport, StressReport};
use runner::{execute_stress_run, LoadProfile, StressConfig, StressEvent};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

// ── Typography (Crisp Modern UI Sans + Monospace for Telemetry) ─────────────
#[cfg(target_os = "windows")]
const UI_FONT_NAME: &str = "Segoe UI";
#[cfg(target_os = "macos")]
const UI_FONT_NAME: &str = "SF Pro Text";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const UI_FONT_NAME: &str = "DejaVu Sans";

#[cfg(target_os = "windows")]
const MONO_FONT_NAME: &str = "Consolas";
#[cfg(target_os = "macos")]
const MONO_FONT_NAME: &str = "Menlo";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const MONO_FONT_NAME: &str = "DejaVu Sans Mono";

const SANS: Font = Font::with_name(UI_FONT_NAME);
const SANS_MEDIUM: Font = Font {
    weight: Weight::Medium,
    ..Font::with_name(UI_FONT_NAME)
};
const SANS_SEMIBOLD: Font = Font {
    weight: Weight::Semibold,
    ..Font::with_name(UI_FONT_NAME)
};
const SANS_BOLD: Font = Font {
    weight: Weight::Bold,
    ..Font::with_name(UI_FONT_NAME)
};
const MONO: Font = Font::with_name(MONO_FONT_NAME);
const MONO_BOLD: Font = Font {
    weight: Weight::Bold,
    ..Font::with_name(MONO_FONT_NAME)
};

// ── Nordic Obsidian & Emerald Teal Modern Palette ───────────────────────────
const fn hex_rgb(hex: u32) -> Color {
    Color {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

const fn hex_rgba(hex: u32) -> Color {
    Color {
        r: ((hex >> 24) & 0xff) as f32 / 255.0,
        g: ((hex >> 16) & 0xff) as f32 / 255.0,
        b: ((hex >> 8) & 0xff) as f32 / 255.0,
        a: (hex & 0xff) as f32 / 255.0,
    }
}

const BG_CANVAS: Color = hex_rgb(0x111010);
const BG_SIDEBAR: Color = hex_rgb(0x161413);
const BG_CARD: Color = hex_rgb(0x1b1817);
const BG_ELEVATED: Color = hex_rgb(0x231f1d);
const BG_INPUT: Color = hex_rgb(0x141211);
const BG_INPUT_FOCUS: Color = hex_rgb(0x28221f);

const BORDER_SUBTLE: Color = hex_rgba(0xfff0e814);
const BORDER_STRONG: Color = hex_rgba(0xfff0e824);
const BORDER_DIVIDER: Color = hex_rgba(0xfff0e80e);

const TEXT_PRIMARY: Color = hex_rgb(0xf5f0ec);
const TEXT_SECONDARY: Color = hex_rgb(0xd6ccc4);
const TEXT_MUTED: Color = hex_rgb(0x8a7d75);
const TEXT_DIM: Color = hex_rgb(0x665c56);

const TEAL: Color = hex_rgb(0xd97757);
const TEAL_BRIGHT: Color = hex_rgb(0xe88c6d);
const TEAL_DARK: Color = hex_rgb(0xa84828);
const SKY: Color = hex_rgb(0xe89b72);
const MINT: Color = hex_rgb(0x8faf9a);
const AMBER: Color = hex_rgb(0xfbbf24);
const ROSE: Color = hex_rgb(0xfb7185);

fn main() -> iced::Result {
    iced::application(StressApp::new, StressApp::update, StressApp::view)
        .title("Corevia Stress Lab")
        .theme(|_: &StressApp| Theme::Dark)
        .default_font(SANS)
        .subscription(StressApp::subscription)
        .window_size(Size::new(1340.0, 860.0))
        .run()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkspaceTab {
    Operations,
    SmokeChecks,
    Console,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Preset {
    Smoke,
    Normal,
    Heavy,
    Extreme,
}

#[derive(Debug, Clone)]
enum Message {
    UrlChanged(String),
    UserChanged(String),
    PasswordChanged(String),
    ClientsChanged(String),
    ProductsChanged(String),
    WorkersChanged(String),
    DurationChanged(String),
    ToggleWs(bool),
    ToggleCleanup(bool),
    ToggleChaos(bool),
    SelectProfile(LoadProfile),
    ApplyPreset(Preset),
    SelectTab(WorkspaceTab),
    StartRun,
    StopRun,
    SaveReport,
    Tick,
}

#[derive(Debug, Clone)]
struct SmokeItem {
    name: String,
    passed: bool,
    detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunVerdict {
    Idle,
    Running,
    Pass,
    Attention,
    Error,
}

#[derive(Debug, Clone, Copy)]
enum BtnKind {
    Primary,
    Secondary,
    Danger,
}

struct StressApp {
    url: String,
    admin_user: String,
    admin_password: String,
    clients_input: String,
    products_input: String,
    workers_input: String,
    duration_input: String,
    enable_ws: bool,
    cleanup: bool,
    load_profile: LoadProfile,
    chaos_mode: bool,
    active_preset: Option<Preset>,
    active_tab: WorkspaceTab,

    running: bool,
    verdict: RunVerdict,
    phase_title: String,
    progress: f32,
    status_banner: String,

    started_at: Option<Instant>,
    elapsed_secs: u64,
    active_metrics: Option<MetricsCollector>,
    stop_flag: Option<Arc<AtomicBool>>,
    event_rx: Option<mpsc::UnboundedReceiver<StressEvent>>,

    total_requests: u64,
    total_errors: u64,
    last_req_count: u64,
    current_rps: f64,
    peak_rps: f64,
    avg_p95_ms: f64,
    ws_events: u64,
    webhook_callbacks: u64,
    chaos_events: u64,
    rmq_online: Option<bool>,
    outbox_pending: i64,
    outbox_failed: i64,
    dlq_messages: i64,

    rps_history: Vec<f64>,
    p95_history: Vec<f64>,
    smoke_checks: Vec<SmokeItem>,
    operations: Vec<OperationReport>,
    logs: Vec<String>,
    last_report: Option<StressReport>,
}

impl StressApp {
    fn new() -> (Self, Task<Message>) {
        let default_pass = std::env::var("COREVIA_STRESS_PASSWORD").unwrap_or_default();
        (
            Self {
                url: "http://localhost:8080".to_string(),
                admin_user: "admin".to_string(),
                admin_password: default_pass,
                clients_input: "25".to_string(),
                products_input: "15".to_string(),
                workers_input: "12".to_string(),
                duration_input: "30".to_string(),
                enable_ws: true,
                cleanup: true,
                load_profile: LoadProfile::Steady,
                chaos_mode: false,
                active_preset: Some(Preset::Normal),
                active_tab: WorkspaceTab::Operations,

                running: false,
                verdict: RunVerdict::Idle,
                phase_title: "Ready - choose a preset and launch stress test".to_string(),
                progress: 0.0,
                status_banner: String::new(),

                started_at: None,
                elapsed_secs: 0,
                active_metrics: None,
                stop_flag: None,
                event_rx: None,

                total_requests: 0,
                total_errors: 0,
                last_req_count: 0,
                current_rps: 0.0,
                peak_rps: 0.0,
                avg_p95_ms: 0.0,
                ws_events: 0,
                webhook_callbacks: 0,
                chaos_events: 0,
                rmq_online: None,
                outbox_pending: 0,
                outbox_failed: 0,
                dlq_messages: 0,

                rps_history: Vec::new(),
                p95_history: Vec::new(),
                smoke_checks: Vec::new(),
                operations: Vec::new(),
                logs: vec!["Configure server credentials in the sidebar and click Launch Stress Test.".to_string()],
                last_report: None,
            },
            Task::none(),
        )
    }

    fn subscription(&self) -> Subscription<Message> {
        if self.running {
            iced::time::every(Duration::from_millis(500)).map(|_| Message::Tick)
        } else {
            Subscription::none()
        }
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::UrlChanged(v) => self.url = v,
            Message::UserChanged(v) => self.admin_user = v,
            Message::PasswordChanged(v) => self.admin_password = v,
            Message::ClientsChanged(v) => {
                self.clients_input = v;
                self.active_preset = None;
            }
            Message::ProductsChanged(v) => {
                self.products_input = v;
                self.active_preset = None;
            }
            Message::WorkersChanged(v) => {
                self.workers_input = v;
                self.active_preset = None;
            }
            Message::DurationChanged(v) => {
                self.duration_input = v;
                self.active_preset = None;
            }
            Message::ToggleWs(v) => self.enable_ws = v,
            Message::ToggleCleanup(v) => self.cleanup = v,
            Message::ToggleChaos(v) => self.chaos_mode = v,
            Message::SelectProfile(p) => {
                self.load_profile = p;
                if p == LoadProfile::Chaos {
                    self.chaos_mode = true;
                }
            }
            Message::SelectTab(tab) => self.active_tab = tab,
            Message::ApplyPreset(preset) => {
                self.active_preset = Some(preset);
                let (c, p, w, d) = match preset {
                    Preset::Smoke => ("10", "10", "4", "15"),
                    Preset::Normal => ("25", "15", "12", "30"),
                    Preset::Heavy => ("60", "25", "25", "60"),
                    Preset::Extreme => ("120", "40", "50", "120"),
                };
                self.clients_input = c.to_string();
                self.products_input = p.to_string();
                self.workers_input = w.to_string();
                self.duration_input = d.to_string();
            }
            Message::StartRun => {
                if self.running {
                    return Task::none();
                }
                let clients = self.clients_input.trim().parse::<usize>().unwrap_or(20).max(1);
                let products = self.products_input.trim().parse::<usize>().unwrap_or(15).max(1);
                let workers = self.workers_input.trim().parse::<usize>().unwrap_or(8).max(1);
                let duration_secs = self.duration_input.trim().parse::<u64>().unwrap_or(30).max(5);

                let cfg = StressConfig {
                    url: self.url.trim().trim_end_matches('/').to_string(),
                    admin_user: self.admin_user.trim().to_string(),
                    admin_password: self.admin_password.clone(),
                    clients,
                    products,
                    workers,
                    duration_secs,
                    load_profile: self.load_profile,
                    chaos_mode: self.chaos_mode,
                    enable_ws: self.enable_ws,
                    cleanup: self.cleanup,
                };

                let metrics = MetricsCollector::new();
                let stop_flag = Arc::new(AtomicBool::new(false));
                let (tx, rx) = mpsc::unbounded_channel();

                self.running = true;
                self.verdict = RunVerdict::Running;
                self.phase_title = "Initializing stress studio...".to_string();
                self.progress = 0.02;
                self.status_banner.clear();
                self.started_at = Some(Instant::now());
                self.elapsed_secs = 0;
                self.active_metrics = Some(metrics.clone());
                self.stop_flag = Some(stop_flag.clone());
                self.event_rx = Some(rx);

                self.total_requests = 0;
                self.total_errors = 0;
                self.last_req_count = 0;
                self.current_rps = 0.0;
                self.peak_rps = 0.0;
                self.avg_p95_ms = 0.0;
                self.ws_events = 0;
                self.webhook_callbacks = 0;
                self.chaos_events = 0;
                self.rmq_online = None;
                self.outbox_pending = 0;
                self.outbox_failed = 0;
                self.dlq_messages = 0;
                self.rps_history.clear();
                self.p95_history.clear();
                self.smoke_checks.clear();
                self.operations.clear();
                self.logs.clear();
                self.last_report = None;

                tokio::spawn(async move {
                    execute_stress_run(cfg, metrics, stop_flag, tx).await;
                });
            }
            Message::StopRun => {
                if let Some(flag) = &self.stop_flag {
                    flag.store(true, Ordering::Relaxed);
                    self.logs
                        .push("[UI] Stop requested - draining in-flight requests...".to_string());
                }
            }
            Message::SaveReport => {
                if let Some(report) = &self.last_report {
                    let filename = format!("stress-report-{}.json", report.run_tag);
                    match serde_json::to_string_pretty(report) {
                        Ok(json) => match std::fs::write(&filename, json) {
                            Ok(()) => {
                                self.status_banner = format!("Exported JSON report -> {filename}");
                                self.logs
                                    .push(format!("[UI] Exported JSON report -> {filename}"));
                            }
                            Err(e) => {
                                self.status_banner = format!("Failed to save report: {e}");
                            }
                        },
                        Err(e) => {
                            self.status_banner = format!("Failed to serialize report: {e}");
                        }
                    }
                }
            }
            Message::Tick => {
                if let Some(start) = self.started_at {
                    self.elapsed_secs = start.elapsed().as_secs();
                }

                let mut drained = Vec::new();
                if let Some(rx) = &mut self.event_rx {
                    while let Ok(evt) = rx.try_recv() {
                        drained.push(evt);
                    }
                }
                for evt in drained {
                    match evt {
                        StressEvent::Log(line) => {
                            self.logs.push(line);
                            if self.logs.len() > 250 {
                                self.logs.remove(0);
                            }
                        }
                        StressEvent::Phase { title, progress } => {
                            self.phase_title = title;
                            self.progress = progress;
                        }
                        StressEvent::SmokeCheck {
                            name,
                            passed,
                            detail,
                        } => {
                            self.smoke_checks.push(SmokeItem {
                                name,
                                passed,
                                detail,
                            });
                        }
                        StressEvent::RabbitMqSnapshot {
                            online,
                            outbox_pending,
                            outbox_failed,
                            dlq_messages,
                        } => {
                            self.rmq_online = Some(online);
                            self.outbox_pending = outbox_pending;
                            self.outbox_failed = outbox_failed;
                            self.dlq_messages = dlq_messages;
                        }
                        StressEvent::Finished { report, passed } => {
                            self.running = false;
                            self.verdict = if passed {
                                RunVerdict::Pass
                            } else {
                                RunVerdict::Attention
                            };
                            self.total_requests = report.total_requests;
                            self.total_errors = report.total_errors;
                            self.current_rps = report.requests_per_sec;
                            self.ws_events = report.ws_events_received;
                            self.webhook_callbacks = report.webhook_callbacks_received;
                            self.chaos_events = report.chaos_aborted_clients
                                + report.chaos_session_churns
                                + report.chaos_ws_reconnects
                                + report.chaos_webhook_503s;
                            self.operations = report.operations.clone();
                            self.last_report = Some(report);
                            self.event_rx = None;
                            self.stop_flag = None;
                        }
                        StressEvent::Fatal(err) => {
                            self.running = false;
                            self.verdict = RunVerdict::Error;
                            self.status_banner = err;
                            self.event_rx = None;
                            self.stop_flag = None;
                        }
                    }
                }

                if self.running
                    && let Some(m) = &self.active_metrics
                {
                    let (total, errs, ops) = m.summarize();
                    let delta = total.saturating_sub(self.last_req_count);
                    self.last_req_count = total;
                    let instant_rps = delta as f64 * 2.0;
                    self.current_rps = instant_rps;
                    if instant_rps > self.peak_rps {
                        self.peak_rps = instant_rps;
                    }
                    self.total_requests = total;
                    self.total_errors = errs;
                    self.ws_events = m.ws_events();
                    self.webhook_callbacks = m.webhook_callbacks();
                    self.chaos_events = m.chaos_total();

                    let avg_p95 = if ops.is_empty() {
                        0.0
                    } else {
                        ops.iter().map(|o| o.p95_ms).sum::<f64>() / ops.len() as f64
                    };
                    self.avg_p95_ms = avg_p95;
                    self.rps_history.push(instant_rps);
                    self.p95_history.push(avg_p95);
                    if self.rps_history.len() > 90 {
                        self.rps_history.remove(0);
                        self.p95_history.remove(0);
                    }
                    self.operations = ops;
                }
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let sidebar = self.view_sidebar();
        let workspace = self.view_workspace();

        row![sidebar, workspace]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_sidebar(&self) -> Element<'_, Message> {
        let brand = row![
            Canvas::new(BrandMark).width(34).height(34),
            column![
                text("COREVIA").font(SANS_BOLD).size(15).color(TEXT_PRIMARY),
                text("STRESS LAB").font(MONO_BOLD).size(10).color(TEAL),
            ]
            .spacing(1),
        ]
        .spacing(10)
        .align_y(Vertical::Center);

        let presets = column![
            section_label("LOAD PRESETS"),
            row![
                preset_btn("Smoke", Preset::Smoke, self.active_preset),
                preset_btn("Normal", Preset::Normal, self.active_preset),
            ]
            .spacing(6),
            row![
                preset_btn("Heavy", Preset::Heavy, self.active_preset),
                preset_btn("Extreme", Preset::Extreme, self.active_preset),
            ]
            .spacing(6),
        ]
        .spacing(6);

        let target_form = column![
            section_label("TARGET SERVER"),
            labeled_input("Base URL", "http://localhost:8080", &self.url, false, Message::UrlChanged),
            labeled_input("Admin Username", "admin", &self.admin_user, false, Message::UserChanged),
            labeled_input("Password", "Password", &self.admin_password, true, Message::PasswordChanged),
        ]
        .spacing(10);

        let workload_form = column![
            section_label("WORKLOAD PROFILE"),
            row![
                labeled_input("Clients", "25", &self.clients_input, false, Message::ClientsChanged),
                labeled_input("Products", "15", &self.products_input, false, Message::ProductsChanged),
            ]
            .spacing(8),
            row![
                labeled_input("Workers", "12", &self.workers_input, false, Message::WorkersChanged),
                labeled_input("Duration (s)", "30", &self.duration_input, false, Message::DurationChanged),
            ]
            .spacing(8),
            styled_checkbox("Live STOMP WebSockets", self.enable_ws, Message::ToggleWs),
            styled_checkbox(
                "Chaos Mode (drops, churn, 503s)",
                self.chaos_mode,
                Message::ToggleChaos,
            ),
            styled_checkbox("Auto-Cleanup after run", self.cleanup, Message::ToggleCleanup),
            section_label("TRAFFIC SHAPE"),
            row![
                profile_btn(LoadProfile::Steady, self.load_profile),
                profile_btn(LoadProfile::RampUp, self.load_profile),
            ]
            .spacing(6),
            row![
                profile_btn(LoadProfile::Spike, self.load_profile),
                profile_btn(LoadProfile::Chaos, self.load_profile),
            ]
            .spacing(6),
        ]
        .spacing(8);

        let actions = column![
            if self.running {
                action_btn("Stop Stress Test", BtnKind::Danger, Some(Message::StopRun))
            } else {
                action_btn("Launch Stress Test", BtnKind::Primary, Some(Message::StartRun))
            },
            action_btn(
                "Export JSON Report",
                BtnKind::Secondary,
                if self.last_report.is_some() && !self.running {
                    Some(Message::SaveReport)
                } else {
                    None
                },
            ),
        ]
        .spacing(8)
        .width(Length::Fill);

        let inner = column![
            brand,
            hairline(),
            presets,
            hairline(),
            target_form,
            hairline(),
            workload_form,
            space().height(Length::Fill),
            actions,
        ]
        .spacing(14)
        .width(Length::Fill)
        .height(Length::Fill);

        container(scrollable(inner).height(Length::Fill))
            .width(284)
            .height(Length::Fill)
            .padding(18)
            .style(|_| container::Style {
                background: Some(Background::Color(BG_SIDEBAR)),
                border: Border {
                    color: BORDER_SUBTLE,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    fn view_workspace(&self) -> Element<'_, Message> {
        let (verdict_label, verdict_color) = match self.verdict {
            RunVerdict::Idle => ("READY", TEXT_MUTED),
            RunVerdict::Running => ("LIVE", TEAL_BRIGHT),
            RunVerdict::Pass => ("PASS", MINT),
            RunVerdict::Attention => ("ATTENTION", AMBER),
            RunVerdict::Error => ("ERROR", ROSE),
        };

        let mins = self.elapsed_secs / 60;
        let secs = self.elapsed_secs % 60;
        let timer_txt = format!("{mins:02}:{secs:02}");

        // ── Top Live Status Bar ──
        let top_bar = card(
            column![
                row![
                    column![
                        text(&self.phase_title)
                            .font(SANS_SEMIBOLD)
                            .size(14)
                            .color(TEXT_PRIMARY),
                        text(format!(
                            "{}  |  Profile: {}  |  Chaos faults: {}  |  Elapsed {}",
                            self.url,
                            self.load_profile.label(),
                            self.chaos_events,
                            timer_txt
                        ))
                            .font(MONO)
                            .size(11)
                            .color(TEXT_MUTED),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    pill(verdict_label, verdict_color),
                    text(format!("{:.0}%", self.progress * 100.0))
                        .font(MONO_BOLD)
                        .size(13)
                        .color(TEAL_BRIGHT),
                ]
                .spacing(12)
                .align_y(Vertical::Center),
                progress_bar(0.0..=1.0, self.progress)
                    .girth(5)
                    .style(|_| progress_bar::Style {
                        background: Background::Color(BG_INPUT),
                        bar: Background::Color(TEAL),
                        border: Border {
                            radius: 999.0.into(),
                            ..Border::default()
                        },
                    }),
            ]
            .spacing(10),
        );

        // ── KPI Strip (5 sleek metric cards with colored top accent) ──
        let err_pct = if self.total_requests == 0 {
            0.0
        } else {
            (self.total_errors as f64 / self.total_requests as f64) * 100.0
        };
        let rmq_val = match self.rmq_online {
            Some(true) => format!("{} / {}", self.outbox_pending, self.dlq_messages),
            Some(false) => "OFFLINE".to_string(),
            None => "-".to_string(),
        };

        let kpis = row![
            metric_card(
                "TOTAL REQUESTS",
                format!("{}", self.total_requests),
                format!("Peak {:.1} req/s", self.peak_rps),
                TEAL,
            ),
            metric_card(
                "THROUGHPUT",
                format!("{:.1}/s", self.current_rps),
                format!("Avg p95 {:.0} ms", self.avg_p95_ms),
                SKY,
            ),
            metric_card(
                "ERROR RATE",
                format!("{:.2}%", err_pct),
                format!("{} failed reqs", self.total_errors),
                if self.total_errors == 0 { MINT } else { ROSE },
            ),
            metric_card(
                "REALTIME & HOOKS",
                format!("{} WS", self.ws_events),
                format!("{} signed callbacks", self.webhook_callbacks),
                AMBER,
            ),
            metric_card(
                "RABBITMQ OUTBOX / DLQ",
                rmq_val,
                format!("Failed outbox: {}", self.outbox_failed),
                if self.dlq_messages > 0 { ROSE } else { MINT },
            ),
        ]
        .spacing(10)
        .width(Length::Fill);

        // ── Live Telemetry Canvas Card ──
        let max_rps = self.rps_history.iter().copied().fold(0.0_f64, f64::max);
        let max_p95 = self.p95_history.iter().copied().fold(0.0_f64, f64::max);

        let chart_card = card(
            column![
                row![
                    text("REAL-TIME TELEMETRY")
                        .font(SANS_BOLD)
                        .size(11.5)
                        .color(TEXT_MUTED)
                        .width(Length::Fill),
                    pill(format!("RPS peak {:.1}", max_rps), TEAL_BRIGHT),
                    pill(format!("p95 peak {:.0} ms", max_p95), AMBER),
                ]
                .spacing(8)
                .align_y(Vertical::Center),
                Canvas::new(TelemetryChart {
                    rps: &self.rps_history,
                    p95: &self.p95_history,
                })
                .width(Length::Fill)
                .height(175),
            ]
            .spacing(10),
        );

        // ── Segmented Workspace Tabs ──
        let smoke_passed = self.smoke_checks.iter().filter(|s| s.passed).count();
        let smoke_tab_label = if self.smoke_checks.is_empty() {
            "E2E & Security (15)".to_string()
        } else {
            format!("E2E & Security ({}/{})", smoke_passed, self.smoke_checks.len())
        };
        let ops_tab_label = format!("Operations ({})", self.operations.len());
        let log_tab_label = format!("Console ({})", self.logs.len());

        let tab_bar = row![
            tab_btn(ops_tab_label, WorkspaceTab::Operations, self.active_tab),
            tab_btn(smoke_tab_label, WorkspaceTab::SmokeChecks, self.active_tab),
            tab_btn(log_tab_label, WorkspaceTab::Console, self.active_tab),
            space().width(Length::Fill),
        ]
        .spacing(6)
        .align_y(Vertical::Center);

        let tab_body: Element<'_, Message> = match self.active_tab {
            WorkspaceTab::Operations => self.view_operations_table(),
            WorkspaceTab::SmokeChecks => self.view_smoke_grid(),
            WorkspaceTab::Console => self.view_console(),
        };

        let detail_card = card(column![tab_bar, hairline(), tab_body].spacing(12));

        let mut content = column![top_bar, kpis].spacing(12).width(Length::Fill);

        if !self.status_banner.is_empty() {
            content = content.push(
                container(
                    text(&self.status_banner)
                        .font(SANS_MEDIUM)
                        .size(12)
                        .color(TEXT_PRIMARY),
                )
                .padding([10, 14])
                .width(Length::Fill)
                .style(|_| container::Style {
                    background: Some(Background::Color(Color { a: 0.12, ..TEAL })),
                    border: Border {
                        color: Color { a: 0.45, ..TEAL },
                        width: 1.0,
                        radius: 10.0.into(),
                    },
                    ..container::Style::default()
                }),
            );
        }

        content = content.push(chart_card).push(detail_card);

        let scroll = scrollable(container(content).padding(20).width(Length::Fill)).style(|_, _| {
            scrollable::Style {
                container: container::Style::default(),
                vertical_rail: scrollable::Rail {
                    background: None,
                    border: Border::default(),
                    scroller: scrollable::Scroller {
                        background: Background::Color(hex_rgba(0xd9775745)),
                        border: Border {
                            radius: 999.0.into(),
                            ..Border::default()
                        },
                    },
                },
                horizontal_rail: scrollable::Rail {
                    background: None,
                    border: Border::default(),
                    scroller: scrollable::Scroller {
                        background: Background::Color(hex_rgba(0xd9775745)),
                        border: Border {
                            radius: 999.0.into(),
                            ..Border::default()
                        },
                    },
                },
                gap: None,
                auto_scroll: scrollable::AutoScroll {
                    background: Background::Color(BG_CARD),
                    border: Border::default(),
                    shadow: Shadow::default(),
                    icon: TEXT_PRIMARY,
                },
            }
        });

        container(scroll)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(BG_CANVAS)),
                ..container::Style::default()
            })
            .into()
    }

    fn view_operations_table(&self) -> Element<'_, Message> {
        let mut col = column![
            row![
                text("ENDPOINT / OPERATION").font(SANS_BOLD).size(10.5).color(TEXT_MUTED).width(Length::FillPortion(4)),
                text("COUNT").font(SANS_BOLD).size(10.5).color(TEXT_MUTED).width(Length::FillPortion(1)),
                text("ERRORS").font(SANS_BOLD).size(10.5).color(TEXT_MUTED).width(Length::FillPortion(1)),
                text("p50").font(SANS_BOLD).size(10.5).color(TEXT_MUTED).width(Length::FillPortion(1)),
                text("p95").font(SANS_BOLD).size(10.5).color(TEXT_MUTED).width(Length::FillPortion(1)),
                text("p99").font(SANS_BOLD).size(10.5).color(TEXT_MUTED).width(Length::FillPortion(1)),
                text("MAX").font(SANS_BOLD).size(10.5).color(TEXT_MUTED).width(Length::FillPortion(1)),
            ]
            .padding([0, 10])
            .spacing(6),
        ]
        .spacing(6);

        if self.operations.is_empty() {
            return col
                .push(
                    text("No operations recorded yet - launch a test to stream live latency percentiles.")
                        .size(12)
                        .color(TEXT_MUTED),
                )
                .into();
        }

        let slowest_p95 = self
            .operations
            .iter()
            .map(|o| o.p95_ms)
            .fold(1.0_f64, f64::max);

        for op in &self.operations {
            let err_col = if op.errors > 0 { ROSE } else { TEXT_DIM };
            let lat_col = if op.p95_ms > 2000.0 {
                ROSE
            } else if op.p95_ms > 500.0 {
                AMBER
            } else {
                MINT
            };
            let bar_frac = (op.p95_ms / slowest_p95).clamp(0.02, 1.0) as f32;

            let mut row_content = column![
                row![
                    text(&op.operation).font(MONO).size(12).color(TEXT_PRIMARY).width(Length::FillPortion(4)),
                    text(format!("{}", op.total)).font(MONO).size(12).color(TEXT_SECONDARY).width(Length::FillPortion(1)),
                    text(format!("{}", op.errors)).font(MONO_BOLD).size(12).color(err_col).width(Length::FillPortion(1)),
                    text(format!("{:.0}ms", op.p50_ms)).font(MONO).size(12).color(TEXT_SECONDARY).width(Length::FillPortion(1)),
                    text(format!("{:.0}ms", op.p95_ms)).font(MONO_BOLD).size(12).color(lat_col).width(Length::FillPortion(1)),
                    text(format!("{:.0}ms", op.p99_ms)).font(MONO).size(12).color(TEXT_SECONDARY).width(Length::FillPortion(1)),
                    text(format!("{:.0}ms", op.max_ms)).font(MONO).size(12).color(TEXT_MUTED).width(Length::FillPortion(1)),
                ]
                .spacing(6)
                .align_y(Vertical::Center),
                progress_bar(0.0..=1.0, bar_frac)
                    .girth(3)
                    .style(move |_| progress_bar::Style {
                        background: Background::Color(BG_INPUT),
                        bar: Background::Color(Color { a: 0.75, ..lat_col }),
                        border: Border {
                            radius: 999.0.into(),
                            ..Border::default()
                        },
                    }),
            ]
            .spacing(5);

            if let Some(err) = &op.sample_error {
                row_content = row_content.push(
                    text(format!("error: {err}")).font(MONO).size(10.5).color(ROSE),
                );
            }

            col = col.push(
                container(row_content)
                    .padding([8, 10])
                    .width(Length::Fill)
                    .style(|_| container::Style {
                        background: Some(Background::Color(BG_ELEVATED)),
                        border: Border {
                            color: BORDER_DIVIDER,
                            width: 1.0,
                            radius: 8.0.into(),
                        },
                        ..container::Style::default()
                    }),
            );
        }

        col.into()
    }

    fn view_smoke_grid(&self) -> Element<'_, Message> {
        if self.smoke_checks.is_empty() {
            return text("10 end-to-end CRM module checks will populate here during Phase 2.")
                .size(12)
                .color(TEXT_MUTED)
                .into();
        }

        let mut grid = column![].spacing(8);
        for chunk in self.smoke_checks.chunks(2) {
            let mut r = row![].spacing(8).width(Length::Fill);
            for item in chunk {
                let col = if item.passed { MINT } else { ROSE };
                let badge = if item.passed { "PASS" } else { "FAIL" };
                let subtitle = if item.detail.is_empty() {
                    if item.passed {
                        "Verified end-to-end"
                    } else {
                        "Check failed - inspect Operations / Console"
                    }
                } else {
                    item.detail.as_str()
                };
                r = r.push(
                    container(
                        row![
                            pill(badge, col),
                            column![
                                text(&item.name).font(SANS_SEMIBOLD).size(12).color(TEXT_PRIMARY),
                                text(subtitle).font(MONO).size(10.5).color(TEXT_MUTED),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                        ]
                        .spacing(10)
                        .align_y(Vertical::Center),
                    )
                    .padding(10)
                    .width(Length::FillPortion(1))
                    .style(|_| container::Style {
                        background: Some(Background::Color(BG_ELEVATED)),
                        border: Border {
                            color: BORDER_DIVIDER,
                            width: 1.0,
                            radius: 9.0.into(),
                        },
                        ..container::Style::default()
                    }),
                );
            }
            if chunk.len() == 1 {
                r = r.push(space().width(Length::FillPortion(1)));
            }
            grid = grid.push(r);
        }
        grid.into()
    }

    fn view_console(&self) -> Element<'_, Message> {
        let mut lines = column![].spacing(4);
        for line in self.logs.iter().rev().take(60).rev() {
            let color = if line.contains("FATAL") || line.contains("FAIL") {
                ROSE
            } else if line.contains("Completed:") {
                MINT
            } else {
                TEXT_SECONDARY
            };
            lines = lines.push(text(line).font(MONO).size(11).color(color));
        }
        container(lines)
            .padding(12)
            .width(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(BG_INPUT)),
                border: Border {
                    color: BORDER_DIVIDER,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }
}

fn section_label<'a>(label: &'a str) -> Element<'a, Message> {
    text(label).font(SANS_BOLD).size(10).color(TEXT_MUTED).into()
}

fn card<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding(16)
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(BG_CARD)),
            border: Border {
                color: BORDER_SUBTLE,
                width: 1.0,
                radius: 12.0.into(),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.22),
                offset: Vector::new(0.0, 4.0),
                blur_radius: 14.0,
            },
            ..container::Style::default()
        })
        .into()
}

fn metric_card<'a>(
    label: &'a str,
    value: String,
    sub: String,
    accent: Color,
) -> Element<'a, Message> {
    let accent_strip = container(space().height(2))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(accent)),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });

    container(
        column![
            accent_strip,
            space().height(6),
            text(label).font(SANS_BOLD).size(9.5).color(TEXT_MUTED),
            text(value).font(MONO_BOLD).size(20).color(TEXT_PRIMARY),
            text(sub).font(MONO).size(10.5).color(accent),
        ]
        .spacing(3),
    )
    .padding(13)
    .width(Length::Fill)
    .style(|_| container::Style {
        background: Some(Background::Color(BG_CARD)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

fn hairline<'a>() -> Element<'a, Message> {
    container(space().height(1))
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(BORDER_DIVIDER)),
            ..container::Style::default()
        })
        .into()
}

fn pill<'a>(label: impl Into<String>, color: Color) -> Element<'a, Message> {
    container(text(label.into()).font(SANS_BOLD).size(10).color(color))
        .padding([4, 9])
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.13, ..color })),
            border: Border {
                color: Color { a: 0.38, ..color },
                width: 1.0,
                radius: 999.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn profile_btn<'a>(profile: LoadProfile, active: LoadProfile) -> Element<'a, Message> {
    let selected = active == profile;
    let accent = if profile == LoadProfile::Chaos { AMBER } else { TEAL };
    let text_active = if profile == LoadProfile::Chaos { AMBER } else { TEAL_BRIGHT };
    button(
        text(profile.label())
            .font(SANS_SEMIBOLD)
            .size(11.0)
            .align_x(Horizontal::Center)
            .width(Length::Fill),
    )
    .padding([6, 8])
    .width(Length::Fill)
    .on_press(Message::SelectProfile(profile))
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if selected {
                Color { a: 0.18, ..accent }
            } else if hovered {
                BG_ELEVATED
            } else {
                BG_INPUT
            })),
            text_color: if selected { text_active } else { TEXT_SECONDARY },
            border: Border {
                color: if selected { accent } else { BORDER_SUBTLE },
                width: 1.0,
                radius: 8.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

fn preset_btn<'a>(label: &'a str, preset: Preset, active: Option<Preset>) -> Element<'a, Message> {
    let selected = active == Some(preset);
    button(
        text(label)
            .font(SANS_SEMIBOLD)
            .size(11.5)
            .align_x(Horizontal::Center)
            .width(Length::Fill),
    )
    .padding([7, 8])
    .width(Length::Fill)
    .on_press(Message::ApplyPreset(preset))
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if selected {
                Color { a: 0.18, ..TEAL }
            } else if hovered {
                BG_ELEVATED
            } else {
                BG_INPUT
            })),
            text_color: if selected { TEAL_BRIGHT } else { TEXT_SECONDARY },
            border: Border {
                color: if selected { TEAL } else { BORDER_SUBTLE },
                width: 1.0,
                radius: 8.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

fn tab_btn<'a>(
    label: impl Into<String>,
    tab: WorkspaceTab,
    active: WorkspaceTab,
) -> Element<'a, Message> {
    let selected = tab == active;
    button(text(label.into()).font(SANS_SEMIBOLD).size(12))
        .padding([7, 14])
        .on_press(Message::SelectTab(tab))
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered);
            button::Style {
                background: Some(Background::Color(if selected {
                    Color { a: 0.16, ..TEAL }
                } else if hovered {
                    BG_ELEVATED
                } else {
                    Color::TRANSPARENT
                })),
                text_color: if selected { TEAL_BRIGHT } else { TEXT_MUTED },
                border: Border {
                    color: if selected {
                        Color { a: 0.5, ..TEAL }
                    } else {
                        Color::TRANSPARENT
                    },
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..button::Style::default()
            }
        })
        .into()
}

fn action_btn<'a>(
    label: &'a str,
    kind: BtnKind,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let text_col = match kind {
        BtnKind::Primary => BG_CANVAS,
        BtnKind::Secondary => TEXT_PRIMARY,
        BtnKind::Danger => BG_CANVAS,
    };
    let mut b = button(
        text(label)
            .font(SANS_BOLD)
            .size(12.5)
            .align_x(Horizontal::Center)
            .width(Length::Fill),
    )
    .padding([10, 14])
    .width(Length::Fill)
    .style(move |_, status| {
        let (bg, border) = match (kind, status) {
            (BtnKind::Primary, button::Status::Hovered) => (TEAL_BRIGHT, TEAL_BRIGHT),
            (BtnKind::Primary, button::Status::Pressed) => (TEAL_DARK, TEAL_DARK),
            (BtnKind::Primary, button::Status::Disabled) => (BG_ELEVATED, BORDER_SUBTLE),
            (BtnKind::Primary, _) => (TEAL, TEAL),

            (BtnKind::Danger, button::Status::Hovered) => (hex_rgb(0xf43f5e), hex_rgb(0xf43f5e)),
            (BtnKind::Danger, button::Status::Pressed) => (hex_rgb(0xbe123c), hex_rgb(0xbe123c)),
            (BtnKind::Danger, button::Status::Disabled) => (BG_ELEVATED, BORDER_SUBTLE),
            (BtnKind::Danger, _) => (hex_rgb(0xe11d48), hex_rgb(0xe11d48)),

            (BtnKind::Secondary, button::Status::Hovered) => (BG_ELEVATED, BORDER_STRONG),
            (BtnKind::Secondary, button::Status::Disabled) => (BG_INPUT, BORDER_DIVIDER),
            (BtnKind::Secondary, _) => (BG_CARD, BORDER_SUBTLE),
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if matches!(status, button::Status::Disabled) {
                TEXT_DIM
            } else {
                text_col
            },
            border: Border {
                color: border,
                width: 1.0,
                radius: 9.0.into(),
            },
            ..button::Style::default()
        }
    });
    if let Some(m) = on_press {
        b = b.on_press(m);
    }
    b.into()
}

fn labeled_input<'a>(
    label_txt: &'a str,
    placeholder: &'a str,
    value: &'a str,
    secure: bool,
    on_input: fn(String) -> Message,
) -> Element<'a, Message> {
    column![
        text(label_txt).font(SANS_MEDIUM).size(11).color(TEXT_MUTED),
        text_input(placeholder, value)
            .font(MONO)
            .secure(secure)
            .on_input(on_input)
            .padding([8, 10])
            .size(12)
            .style(|_, status| {
                let focused = matches!(status, text_input::Status::Focused { .. });
                let hovered = matches!(status, text_input::Status::Hovered);
                text_input::Style {
                    background: Background::Color(if focused {
                        BG_INPUT_FOCUS
                    } else {
                        BG_INPUT
                    }),
                    border: Border {
                        color: if focused {
                            TEAL
                        } else if hovered {
                            BORDER_STRONG
                        } else {
                            BORDER_SUBTLE
                        },
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    icon: Color::TRANSPARENT,
                    placeholder: TEXT_DIM,
                    value: TEXT_PRIMARY,
                    selection: hex_rgba(0xd9775755),
                }
            }),
    ]
    .spacing(4)
    .width(Length::Fill)
    .into()
}

fn styled_checkbox<'a>(
    label_txt: &'a str,
    checked: bool,
    on_toggle: fn(bool) -> Message,
) -> Element<'a, Message> {
    checkbox(checked)
        .label(label_txt)
        .font(SANS)
        .text_size(12)
        .on_toggle(on_toggle)
        .style(|_, status| {
            let is_checked = matches!(
                status,
                checkbox::Status::Active { is_checked: true }
                    | checkbox::Status::Hovered { is_checked: true }
                    | checkbox::Status::Disabled { is_checked: true }
            );
            checkbox::Style {
                background: Background::Color(if is_checked { TEAL } else { BG_INPUT }),
                icon_color: BG_CANVAS,
                border: Border {
                    color: if is_checked { TEAL } else { BORDER_STRONG },
                    width: 1.0,
                    radius: 5.0.into(),
                },
                text_color: Some(TEXT_SECONDARY),
            }
        })
        .into()
}

/// Minimal geometric emerald-teal brand mark for the sidebar header.
struct BrandMark;

impl canvas::Program<Message> for BrandMark {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 9.0.into()),
            Color { a: 0.16, ..TEAL },
        );
        frame.stroke(
            &Path::rounded_rectangle(Point::new(0.5, 0.5), Size::new(bounds.width - 1.0, bounds.height - 1.0), 9.0.into()),
            Stroke::default().with_width(1.0).with_color(Color { a: 0.5, ..TEAL }),
        );
        // Lightning / pulse wave glyph
        let pulse = Path::new(|b| {
            let w = bounds.width;
            let h = bounds.height;
            b.move_to(Point::new(w * 0.18, h * 0.54));
            b.line_to(Point::new(w * 0.36, h * 0.54));
            b.line_to(Point::new(w * 0.46, h * 0.25));
            b.line_to(Point::new(w * 0.57, h * 0.75));
            b.line_to(Point::new(w * 0.67, h * 0.46));
            b.line_to(Point::new(w * 0.82, h * 0.46));
        });
        frame.stroke(&pulse, Stroke::default().with_width(2.2).with_color(TEAL_BRIGHT));
        vec![frame.into_geometry()]
    }
}

struct TelemetryChart<'a> {
    rps: &'a [f64],
    p95: &'a [f64],
}

impl canvas::Program<Message> for TelemetryChart<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;

        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 9.0.into()),
            BG_INPUT,
        );
        for i in 1..4 {
            let y = h * (i as f32 / 4.0);
            let grid = Path::line(Point::new(0.0, y), Point::new(w, y));
            frame.stroke(&grid, Stroke::default().with_width(1.0).with_color(BORDER_DIVIDER));
        }

        draw_series(&mut frame, w, h, self.rps, TEAL_BRIGHT);
        draw_series(&mut frame, w, h, self.p95, AMBER);

        vec![frame.into_geometry()]
    }
}

fn draw_series(frame: &mut Frame, w: f32, h: f32, data: &[f64], color: Color) {
    if data.len() < 2 {
        return;
    }
    let max_val = data.iter().copied().fold(1.0_f64, f64::max);
    let step_x = w / (data.len() - 1) as f32;
    let pad_y = 14.0;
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
    frame.fill(&area, Color { a: 0.11, ..color });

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

    // Glowing live endpoint dot
    frame.fill(&Path::circle(last_pt, 6.0), Color { a: 0.22, ..color });
    frame.fill(&Path::circle(last_pt, 3.0), color);
}
