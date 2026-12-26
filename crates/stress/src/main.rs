//! Corevia Stress Lab — Graphical Load, Concurrency & Network-Chaos Studio for Corevia CRM.
//!
//! Built directly on top of the reusable `corevia-ui` desktop engine (frameless chrome,
//! cached raster `AppIcon`, drifting obsidian/alabaster backdrop, smooth animations at native
//! monitor refresh rate, Merriweather typography, Bento cards, and sleek 4 px scrollbars).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod generator;
mod metrics;
mod runner;

use corevia_ui::chrome::{title_bar, window_settings, AmbientBackdrop, TitleBarActions};
use corevia_ui::icon::AppIcon;
use corevia_ui::theme::{
    corevia_fonts, palette_blended, Palette, SANS, SANS_BOLD, SANS_MEDIUM, SANS_SEMIBOLD,
};
use corevia_ui::widgets::{
    action_btn, app_scroll, bento_card, brand_header, input_style, kpi_card, labeled_input,
    legend_pill, nav_item, pill_btn, sidebar_shell, status_dot, styled_checkbox,
    styled_progress_bar, BtnKind, TelemetryChart,
};
use iced::alignment::Vertical;
use iced::animation::Easing;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{column, container, row, space, stack, text, text_input};
use iced::{
    mouse, window, Animation, Background, Border, Color, Element, Length, Padding, Point, Rectangle,
    Renderer, Size, Subscription, Task, Theme,
};
use metrics::{MetricsCollector, OperationReport, StressReport};
use runner::{execute_stress_run, LoadProfile, StressConfig, StressEvent};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

const APP_LOGO_PNG: &[u8] = include_bytes!("../assets/stress_icon.png");

static APP_ICON: LazyLock<AppIcon> = LazyLock::new(|| AppIcon::from_png_bytes(APP_LOGO_PNG));

fn main() -> iced::Result {
    corevia_core::i18n::set(corevia_core::i18n::Language::Ru);
    let [f_light, f_reg, f_med, f_semi, f_bold] = corevia_fonts();
    iced::application(StressApp::new, StressApp::update, StressApp::view)
        .title("Corevia Stress Lab")
        .theme(|app: &StressApp| if app.light { Theme::Light } else { Theme::Dark })
        .font(f_light)
        .font(f_reg)
        .font(f_med)
        .font(f_semi)
        .font(f_bold)
        .default_font(SANS)
        .subscription(StressApp::subscription)
        .window(window_settings(
            Size::new(1380.0, 880.0),
            Size::new(1020.0, 680.0),
            &APP_ICON,
        ))
        .run()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavPage {
    Overview,
    Config,
    Operations,
    Console,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Preset {
    Smoke,
    Normal,
    Heavy,
    Extreme,
    Blackout,
    Security,
}

#[derive(Debug, Clone)]
enum Message {
    DragWindow,
    MinimizeWindow,
    ToggleMaximizeWindow,
    CloseWindow,
    ToggleTheme,
    ToggleSidebar,
    SelectPage(NavPage),

    UrlChanged(String),
    UserChanged(String),
    PasswordChanged(String),
    ClientsChanged(String),
    ProductsChanged(String),
    WorkersChanged(String),
    DurationChanged(String),
    SearchChanged(String),
    ToggleWs(bool),
    ToggleCleanup(bool),
    ToggleChaos(bool),
    SelectProfile(LoadProfile),
    ApplyPreset(Preset),
    StartRun,
    StopRun,
    SaveReport,
    FrameTick(Instant),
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

struct StressApp {
    light: bool,
    maximized: bool,
    sidebar_collapsed: bool,
    page: NavPage,
    search_query: String,

    now: Instant,
    app_started_at: Instant,
    theme_anim: Animation<bool>,
    sidebar_anim: Animation<bool>,
    display_progress: f32,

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
        let now = Instant::now();
        (
            Self {
                light: false,
                maximized: false,
                sidebar_collapsed: false,
                page: NavPage::Overview,
                search_query: String::new(),

                now,
                app_started_at: now,
                theme_anim: Animation::new(false)
                    .easing(Easing::EaseInOutCubic)
                    .duration(Duration::from_millis(280)),
                sidebar_anim: Animation::new(false)
                    .easing(Easing::EaseInOutCubic)
                    .duration(Duration::from_millis(240)),
                display_progress: 0.0,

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

                running: false,
                verdict: RunVerdict::Idle,
                phase_title: "Готов к запуску — выберите сценарий и нажмите «Запустить тест»"
                    .to_string(),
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
                logs: vec![
                    "Укажите пароль администратора на вкладке «Настройка» или выберите сценарий и запустите прогон."
                        .to_string(),
                ],
                last_report: None,
            },
            Task::none(),
        )
    }

    fn is_animating(&self) -> bool {
        self.running
            || self.theme_anim.is_animating(self.now)
            || self.sidebar_anim.is_animating(self.now)
            || (self.progress - self.display_progress).abs() > 0.002
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = Vec::new();
        if self.running {
            subs.push(iced::time::every(Duration::from_millis(500)).map(|_| Message::Tick));
        }
        if self.is_animating() {
            subs.push(window::frames().map(Message::FrameTick));
        }
        Subscription::batch(subs)
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::DragWindow => return window::oldest().and_then(window::drag),
            Message::MinimizeWindow => {
                return window::oldest().and_then(|id| window::minimize(id, true));
            }
            Message::ToggleMaximizeWindow => {
                self.maximized = !self.maximized;
                return window::oldest().and_then(window::toggle_maximize);
            }
            Message::CloseWindow => return iced::exit(),
            Message::ToggleTheme => {
                self.now = Instant::now();
                self.light = !self.light;
                self.theme_anim.go_mut(self.light, self.now);
            }
            Message::ToggleSidebar => {
                self.now = Instant::now();
                self.sidebar_collapsed = !self.sidebar_collapsed;
                self.sidebar_anim.go_mut(self.sidebar_collapsed, self.now);
            }
            Message::FrameTick(frame_now) => {
                let dt = frame_now
                    .saturating_duration_since(self.now)
                    .as_secs_f32()
                    .clamp(0.001, 0.1);
                self.now = frame_now;
                let alpha = (1.0 - (-dt * 10.0).exp()).clamp(0.05, 1.0);
                self.display_progress += (self.progress - self.display_progress) * alpha;
                if (self.progress - self.display_progress).abs() < 0.001 {
                    self.display_progress = self.progress;
                }
            }
            Message::SelectPage(p) => self.page = p,
            Message::SearchChanged(v) => self.search_query = v,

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
                if matches!(
                    p,
                    LoadProfile::Chaos | LoadProfile::NetworkDrop | LoadProfile::RateLimit
                ) {
                    self.chaos_mode = true;
                }
            }
            Message::ApplyPreset(preset) => {
                self.active_preset = Some(preset);
                let (c, p, w, d) = match preset {
                    Preset::Smoke => {
                        self.load_profile = LoadProfile::Steady;
                        self.chaos_mode = false;
                        ("10", "10", "4", "15")
                    }
                    Preset::Normal => {
                        self.load_profile = LoadProfile::Steady;
                        self.chaos_mode = false;
                        ("25", "15", "12", "30")
                    }
                    Preset::Heavy => {
                        self.load_profile = LoadProfile::RampUp;
                        self.chaos_mode = false;
                        ("60", "25", "25", "60")
                    }
                    Preset::Extreme => {
                        self.load_profile = LoadProfile::Spike;
                        self.chaos_mode = true;
                        ("120", "40", "50", "120")
                    }
                    Preset::Blackout => {
                        self.load_profile = LoadProfile::NetworkDrop;
                        self.chaos_mode = true;
                        self.enable_ws = true;
                        ("25", "15", "16", "40")
                    }
                    Preset::Security => {
                        self.load_profile = LoadProfile::RateLimit;
                        self.chaos_mode = true;
                        self.enable_ws = true;
                        ("15", "10", "20", "35")
                    }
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
                let products = self
                    .products_input
                    .trim()
                    .parse::<usize>()
                    .unwrap_or(15)
                    .max(1);
                let workers = self.workers_input.trim().parse::<usize>().unwrap_or(8).max(1);
                let duration_secs = self
                    .duration_input
                    .trim()
                    .parse::<u64>()
                    .unwrap_or(30)
                    .max(5);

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
                self.phase_title = "Инициализация стресс-теста...".to_string();
                self.progress = 0.02;
                self.display_progress = 0.0;
                self.status_banner.clear();
                self.started_at = Some(Instant::now());
                self.elapsed_secs = 0;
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
                self.active_metrics = Some(metrics.clone());
                self.stop_flag = Some(stop_flag.clone());
                self.event_rx = Some(rx);

                std::thread::spawn(move || {
                    let rt = tokio::runtime::Builder::new_multi_thread()
                        .enable_all()
                        .build()
                        .expect("failed to start Tokio runtime");
                    rt.block_on(async move {
                        execute_stress_run(cfg, metrics, stop_flag, tx).await;
                    });
                });
            }
            Message::StopRun => {
                if let Some(flag) = &self.stop_flag {
                    flag.store(true, Ordering::Relaxed);
                    self.status_banner =
                        "Остановка воркеров и очистка тестовых данных...".to_string();
                }
            }
            Message::SaveReport => {
                if let Some(report) = &self.last_report {
                    let filename = format!(
                        "corevia-stress-report-{}.json",
                        chrono::Utc::now().format("%Y%m%d-%H%M%S")
                    );
                    match serde_json::to_string_pretty(report)
                        .map_err(|e| e.to_string())
                        .and_then(|json| {
                            std::fs::write(&filename, json).map_err(|e| e.to_string())
                        }) {
                        Ok(()) => {
                            self.status_banner = format!("Отчёт сохранён: {filename}");
                            self.logs.push(format!("[EXPORT] Saved {filename}"));
                        }
                        Err(e) => {
                            self.status_banner = format!("Ошибка сохранения отчёта: {e}");
                        }
                    }
                }
            }
            Message::Tick => {
                if let Some(started) = self.started_at
                    && self.running
                {
                    self.elapsed_secs = started.elapsed().as_secs();
                }

                let mut pending_events = Vec::new();
                if let Some(rx) = &mut self.event_rx {
                    while let Ok(evt) = rx.try_recv() {
                        pending_events.push(evt);
                    }
                }

                for evt in pending_events {
                    match evt {
                        StressEvent::Log(line) => {
                            self.logs.push(line);
                            if self.logs.len() > 800 {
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
        let light_blend = self.theme_anim.interpolate(0.0_f32, 1.0_f32, self.now);
        let p = palette_blended(light_blend);
        let time_s = self
            .now
            .saturating_duration_since(self.app_started_at)
            .as_secs_f32();
        let backdrop = Canvas::new(AmbientBackdrop {
            light_blend,
            time_s,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let top_bar = title_bar(
            p,
            "Corevia Stress Lab",
            &APP_ICON,
            self.maximized,
            if p.light { "Тёмная" } else { "Светлая" },
            TitleBarActions {
                toggle_sidebar: Message::ToggleSidebar,
                drag_window: Message::DragWindow,
                toggle_theme: Message::ToggleTheme,
                minimize: Message::MinimizeWindow,
                toggle_maximize: Message::ToggleMaximizeWindow,
                close: Message::CloseWindow,
            },
        );

        let shell = column![
            top_bar,
            row![self.view_sidebar(p), self.view_main_content(p, time_s)]
                .width(Length::Fill)
                .height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        stack![backdrop, shell]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_sidebar(&self, p: Palette) -> Element<'_, Message> {
        let collapse_t = self.sidebar_anim.interpolate(0.0_f32, 1.0_f32, self.now);
        let width = 228.0 + (62.0 - 228.0) * collapse_t;
        let show_compact = collapse_t > 0.55;

        let header = brand_header(p, &APP_ICON, "Corevia", "Stress Lab", show_compact);

        let nav_items = column![
            self.nav_entry(p, "Обзор и запуск", NavPage::Overview, show_compact),
            self.nav_entry(p, "Настройка", NavPage::Config, show_compact),
            self.nav_entry(p, "Проверки и метрики", NavPage::Operations, show_compact),
            self.nav_entry(p, "Консоль", NavPage::Console, show_compact),
        ]
        .spacing(4)
        .into();

        let (dot_color, status_label) = match self.verdict {
            RunVerdict::Idle => (p.text_muted, "Ожидание"),
            RunVerdict::Running => (p.accent, "Выполняется"),
            RunVerdict::Pass => (p.mint, "Успешно"),
            RunVerdict::Attention => (p.amber, "Есть ошибки"),
            RunVerdict::Error => (p.rose, "Сбой"),
        };

        let footer: Element<'_, Message> = if show_compact {
            container(status_dot(dot_color))
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding([8, 0])
                .into()
        } else {
            container(
                column![
                    row![
                        status_dot(dot_color),
                        text(status_label)
                            .font(SANS_SEMIBOLD)
                            .size(12)
                            .color(p.text_primary),
                        space().width(Length::Fill),
                        text(format_elapsed(self.elapsed_secs))
                            .font(SANS_MEDIUM)
                            .size(11)
                            .color(p.text_muted),
                    ]
                    .spacing(8)
                    .align_y(Vertical::Center),
                    text(format!(
                        "{} · {} воркеров",
                        profile_ru(self.load_profile),
                        self.workers_input
                    ))
                    .font(SANS)
                    .size(11)
                    .color(p.text_muted),
                ]
                .spacing(4),
            )
            .padding(12)
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(p.bg_card)),
                border: Border {
                    color: p.border_subtle,
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..container::Style::default()
            })
            .into()
        };

        sidebar_shell(p, width, header, nav_items, footer)
    }

    fn nav_entry<'a>(
        &self,
        p: Palette,
        label: &'a str,
        target: NavPage,
        compact: bool,
    ) -> Element<'a, Message> {
        let is_active = self.page == target;
        let icon = Canvas::new(NavIcon {
            page: target,
            color: if is_active { p.accent } else { p.text_muted },
        })
        .width(16)
        .height(16)
        .into();
        nav_item(p, label, icon, is_active, compact, Message::SelectPage(target))
    }

    fn view_main_content(&self, p: Palette, time_s: f32) -> Element<'_, Message> {
        let body: Element<'_, Message> = match self.page {
            NavPage::Overview => self.view_overview_page(p, time_s),
            NavPage::Config => self.view_config_page(p),
            NavPage::Operations => self.view_operations_page(p),
            NavPage::Console => self.view_console_page(p),
        };

        app_scroll(
            p,
            container(body)
                .width(Length::Fill)
                .padding(Padding::from([24, 30])),
        )
    }

    fn view_overview_page(&self, p: Palette, time_s: f32) -> Element<'_, Message> {
        let primary_cta = if self.running {
            action_btn(p, "Остановить тест", BtnKind::Danger, Some(Message::StopRun))
        } else {
            action_btn(p, "Запустить тест", BtnKind::Primary, Some(Message::StartRun))
        };

        let export_btn = action_btn(
            p,
            "Экспорт JSON",
            BtnKind::Secondary,
            if self.last_report.is_some() && !self.running {
                Some(Message::SaveReport)
            } else {
                None
            },
        );

        let header = row![
            column![
                text("Стресс-тестирование")
                    .font(SANS_BOLD)
                    .size(28)
                    .color(p.text_primary),
                text("Нагрузочное тестирование, отвал сети, реконнект и проверка лимитов Corevia")
                    .font(SANS)
                    .size(13)
                    .color(p.text_muted),
            ]
            .spacing(4),
            space().width(Length::Fill),
            row![export_btn, primary_cta].spacing(10),
        ]
        .align_y(Vertical::Center);

        let auth_bar: Element<'_, Message> =
            if self.admin_password.trim().is_empty() && !self.running {
                bento_card(
                    p,
                    row![
                        labeled_input(
                            p,
                            "Адрес сервера",
                            "http://localhost:8080",
                            &self.url,
                            false,
                            Message::UrlChanged,
                        ),
                        labeled_input(
                            p,
                            "Логин админа",
                            "admin",
                            &self.admin_user,
                            false,
                            Message::UserChanged,
                        ),
                        labeled_input(
                            p,
                            "Пароль",
                            "Введите пароль...",
                            &self.admin_password,
                            true,
                            Message::PasswordChanged,
                        ),
                    ]
                    .spacing(14),
                )
            } else {
                space().height(0).into()
            };

        let scenario_strip = row![
            text("Сценарии:")
                .font(SANS_MEDIUM)
                .size(12)
                .color(p.text_muted),
            pill_btn(
                p,
                "Дымовой (15с)",
                self.active_preset == Some(Preset::Smoke),
                Message::ApplyPreset(Preset::Smoke),
            ),
            pill_btn(
                p,
                "Рабочий (30с)",
                self.active_preset == Some(Preset::Normal),
                Message::ApplyPreset(Preset::Normal),
            ),
            pill_btn(
                p,
                "Тяжёлый (60с)",
                self.active_preset == Some(Preset::Heavy),
                Message::ApplyPreset(Preset::Heavy),
            ),
            pill_btn(
                p,
                "Отвал сети",
                self.active_preset == Some(Preset::Blackout),
                Message::ApplyPreset(Preset::Blackout),
            ),
            pill_btn(
                p,
                "Лимиты & 429",
                self.active_preset == Some(Preset::Security),
                Message::ApplyPreset(Preset::Security),
            ),
            pill_btn(
                p,
                "Экстрим",
                self.active_preset == Some(Preset::Extreme),
                Message::ApplyPreset(Preset::Extreme),
            ),
        ]
        .spacing(8)
        .align_y(Vertical::Center);

        let bar_color = match self.verdict {
            RunVerdict::Error => p.rose,
            RunVerdict::Pass => p.mint,
            RunVerdict::Attention => p.amber,
            _ => p.accent,
        };

        let status_card = bento_card(
            p,
            column![
                row![
                    text(&self.phase_title)
                        .font(SANS_SEMIBOLD)
                        .size(14)
                        .color(p.text_primary),
                    space().width(Length::Fill),
                    text(format!("{:.0}%", self.display_progress * 100.0))
                        .font(SANS_SEMIBOLD)
                        .size(13)
                        .color(p.accent),
                ]
                .align_y(Vertical::Center),
                styled_progress_bar(p, self.display_progress, bar_color),
                if !self.status_banner.is_empty() {
                    Element::from(
                        text(&self.status_banner)
                            .font(SANS)
                            .size(12)
                            .color(if self.verdict == RunVerdict::Error {
                                p.rose
                            } else {
                                p.text_secondary
                            }),
                    )
                } else {
                    space().height(0).into()
                },
            ]
            .spacing(10),
        );

        let err_rate = if self.total_requests == 0 {
            0.0
        } else {
            (self.total_errors as f64 / self.total_requests as f64) * 100.0
        };
        let passed_checks = self.smoke_checks.iter().filter(|s| s.passed).count();

        let kpis = row![
            kpi_card(
                p,
                "Запросов / сек",
                format!("{:.1}", self.current_rps),
                format!("Пик {:.1} RPS", self.peak_rps),
                p.accent,
            ),
            kpi_card(
                p,
                "Всего запросов",
                format_num(self.total_requests),
                format!("Ошибок: {} ({:.2}%)", self.total_errors, err_rate),
                if self.total_errors == 0 { p.mint } else { p.amber },
            ),
            kpi_card(
                p,
                "Задержка p95",
                format!("{:.0} мс", self.avg_p95_ms),
                format!("Профиль: {}", profile_ru(self.load_profile)),
                if self.avg_p95_ms < 500.0 { p.sky } else { p.amber },
            ),
            kpi_card(
                p,
                "События / Проверки",
                format!("{}/{}", passed_checks, self.smoke_checks.len()),
                format!("WS: {} · Хаос: {}", self.ws_events, self.chaos_events),
                p.mint,
            ),
        ]
        .spacing(14);

        let chart_card = bento_card(
            p,
            column![
                row![
                    column![
                        text("Телеметрия в реальном времени")
                            .font(SANS_SEMIBOLD)
                            .size(15)
                            .color(p.text_primary),
                        text("Скорость обработки (RPS) и задержка p95")
                            .font(SANS)
                            .size(12)
                            .color(p.text_muted),
                    ]
                    .spacing(2),
                    space().width(Length::Fill),
                    row![
                        legend_pill(p, "RPS", p.accent),
                        legend_pill(p, "p95 (мс)", p.amber),
                    ]
                    .spacing(8),
                ]
                .align_y(Vertical::Center),
                Canvas::new(TelemetryChart {
                    primary: &self.rps_history,
                    secondary: &self.p95_history,
                    p,
                    pulse: if self.running {
                        0.5 + 0.5 * (time_s * 4.5).sin()
                    } else {
                        0.0
                    },
                })
                .width(Length::Fill)
                .height(Length::Fixed(220.0)),
            ]
            .spacing(12),
        );

        let rmq_line = match self.rmq_online {
            Some(true) => format!(
                "RabbitMQ: Онлайн · Outbox: {} · Ошибки: {} · DLQ: {}",
                self.outbox_pending, self.outbox_failed, self.dlq_messages
            ),
            Some(false) => "RabbitMQ: Офлайн".to_string(),
            None => "RabbitMQ: снимок обновится после запуска теста".to_string(),
        };

        let footer_card = bento_card(
            p,
            row![
                text(rmq_line)
                    .font(SANS_MEDIUM)
                    .size(12)
                    .color(p.text_secondary),
                space().width(Length::Fill),
                text(format!("Вебхуки: {}", self.webhook_callbacks))
                    .font(SANS_MEDIUM)
                    .size(12)
                    .color(p.text_muted),
            ]
            .align_y(Vertical::Center),
        );

        column![
            header,
            auth_bar,
            scenario_strip,
            status_card,
            kpis,
            chart_card,
            footer_card,
        ]
        .spacing(16)
        .into()
    }

    fn view_config_page(&self, p: Palette) -> Element<'_, Message> {
        let header = column![
            text("Настройка прогона")
                .font(SANS_BOLD)
                .size(28)
                .color(p.text_primary),
            text("Подключение к серверу, объём данных, профиль трафика и хаос-инъекции")
                .font(SANS)
                .size(13)
                .color(p.text_muted),
        ]
        .spacing(4);

        let server_card = bento_card(
            p,
            column![
                text("Целевой сервер")
                    .font(SANS_SEMIBOLD)
                    .size(15)
                    .color(p.text_primary),
                labeled_input(
                    p,
                    "Base URL",
                    "http://localhost:8080",
                    &self.url,
                    false,
                    Message::UrlChanged,
                ),
                row![
                    labeled_input(
                        p,
                        "Администратор",
                        "admin",
                        &self.admin_user,
                        false,
                        Message::UserChanged,
                    ),
                    labeled_input(
                        p,
                        "Пароль",
                        "Пароль",
                        &self.admin_password,
                        true,
                        Message::PasswordChanged,
                    ),
                ]
                .spacing(12),
            ]
            .spacing(12),
        );

        let load_card = bento_card(
            p,
            column![
                text("Параметры нагрузки")
                    .font(SANS_SEMIBOLD)
                    .size(15)
                    .color(p.text_primary),
                row![
                    labeled_input(
                        p,
                        "Клиенты (seed)",
                        "25",
                        &self.clients_input,
                        false,
                        Message::ClientsChanged,
                    ),
                    labeled_input(
                        p,
                        "Товары (seed)",
                        "15",
                        &self.products_input,
                        false,
                        Message::ProductsChanged,
                    ),
                ]
                .spacing(12),
                row![
                    labeled_input(
                        p,
                        "Параллельные воркеры",
                        "12",
                        &self.workers_input,
                        false,
                        Message::WorkersChanged,
                    ),
                    labeled_input(
                        p,
                        "Длительность (сек)",
                        "30",
                        &self.duration_input,
                        false,
                        Message::DurationChanged,
                    ),
                ]
                .spacing(12),
            ]
            .spacing(12),
        );

        let profile_card = bento_card(
            p,
            column![
                text("Профиль трафика и сценарий сбоев")
                    .font(SANS_SEMIBOLD)
                    .size(15)
                    .color(p.text_primary),
                row![
                    pill_btn(
                        p,
                        profile_ru(LoadProfile::Steady),
                        self.load_profile == LoadProfile::Steady,
                        Message::SelectProfile(LoadProfile::Steady),
                    ),
                    pill_btn(
                        p,
                        profile_ru(LoadProfile::RampUp),
                        self.load_profile == LoadProfile::RampUp,
                        Message::SelectProfile(LoadProfile::RampUp),
                    ),
                    pill_btn(
                        p,
                        profile_ru(LoadProfile::Spike),
                        self.load_profile == LoadProfile::Spike,
                        Message::SelectProfile(LoadProfile::Spike),
                    ),
                    pill_btn(
                        p,
                        profile_ru(LoadProfile::Chaos),
                        self.load_profile == LoadProfile::Chaos,
                        Message::SelectProfile(LoadProfile::Chaos),
                    ),
                    pill_btn(
                        p,
                        profile_ru(LoadProfile::NetworkDrop),
                        self.load_profile == LoadProfile::NetworkDrop,
                        Message::SelectProfile(LoadProfile::NetworkDrop),
                    ),
                    pill_btn(
                        p,
                        profile_ru(LoadProfile::RateLimit),
                        self.load_profile == LoadProfile::RateLimit,
                        Message::SelectProfile(LoadProfile::RateLimit),
                    ),
                ]
                .spacing(8),
                row![
                    styled_checkbox(p, "Живые STOMP WebSockets", self.enable_ws, Message::ToggleWs),
                    styled_checkbox(
                        p,
                        "Режим хаоса (обрывы, 503, перелогины)",
                        self.chaos_mode,
                        Message::ToggleChaos,
                    ),
                    styled_checkbox(
                        p,
                        "Авто-очистка данных после теста",
                        self.cleanup,
                        Message::ToggleCleanup,
                    ),
                ]
                .spacing(20),
            ]
            .spacing(14),
        );

        column![
            header,
            row![server_card, load_card].spacing(16),
            profile_card,
        ]
        .spacing(16)
        .into()
    }

    fn view_operations_page(&self, p: Palette) -> Element<'_, Message> {
        let header = row![
            column![
                text("Проверки и операции")
                    .font(SANS_BOLD)
                    .size(28)
                    .color(p.text_primary),
                text("17 E2E / Security / Network-Drop проверок и задержки по каждой операции")
                    .font(SANS)
                    .size(13)
                    .color(p.text_muted),
            ]
            .spacing(4),
            space().width(Length::Fill),
            container(
                text_input("Поиск по операциям и проверкам...", &self.search_query)
                    .font(SANS)
                    .on_input(Message::SearchChanged)
                    .padding([9, 14])
                    .size(13)
                    .width(Length::Fixed(300.0))
                    .style(move |_, status| input_style(p, status)),
            ),
        ]
        .align_y(Vertical::Center);

        let q = self.search_query.trim().to_lowercase();

        let mut checks_col = column![text("E2E, безопасность и отвал сети")
            .font(SANS_SEMIBOLD)
            .size(15)
            .color(p.text_primary)]
        .spacing(8);

        let matching_checks: Vec<&SmokeItem> = self
            .smoke_checks
            .iter()
            .filter(|s| q.is_empty() || s.name.to_lowercase().contains(&q))
            .collect();

        if matching_checks.is_empty() {
            checks_col = checks_col.push(
                text("Запустите тест на вкладке «Обзор», чтобы увидеть результаты проверок.")
                    .font(SANS)
                    .size(12.5)
                    .color(p.text_muted),
            );
        } else {
            for item in matching_checks {
                let badge_col = if item.passed { p.mint } else { p.rose };
                let badge_txt = if item.passed { "OK" } else { "FAIL" };
                checks_col = checks_col.push(
                    container(
                        row![
                            status_dot(badge_col),
                            text(&item.name)
                                .font(SANS_MEDIUM)
                                .size(12.5)
                                .color(p.text_primary),
                            space().width(Length::Fill),
                            text(&item.detail).font(SANS).size(11).color(p.text_muted),
                            text(badge_txt)
                                .font(SANS_SEMIBOLD)
                                .size(11)
                                .color(badge_col),
                        ]
                        .spacing(10)
                        .align_y(Vertical::Center),
                    )
                    .padding([9, 12])
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(p.bg_elevated)),
                        border: Border {
                            color: p.border_subtle,
                            width: 1.0,
                            radius: 10.0.into(),
                        },
                        ..container::Style::default()
                    }),
                );
            }
        }

        let mut ops_col = column![text("Задержки по операциям (p50 / p95 / p99)")
            .font(SANS_SEMIBOLD)
            .size(15)
            .color(p.text_primary)]
        .spacing(8);

        let matching_ops: Vec<&OperationReport> = self
            .operations
            .iter()
            .filter(|o| q.is_empty() || o.operation.to_lowercase().contains(&q))
            .collect();

        if matching_ops.is_empty() {
            ops_col = ops_col.push(
                text("Метрики операций появятся во время выполнения теста.")
                    .font(SANS)
                    .size(12.5)
                    .color(p.text_muted),
            );
        } else {
            for op in matching_ops {
                let err_col = if op.errors == 0 { p.mint } else { p.rose };
                ops_col = ops_col.push(
                    container(
                        row![
                            text(&op.operation)
                                .font(SANS_SEMIBOLD)
                                .size(12)
                                .color(p.text_primary)
                                .width(Length::FillPortion(4)),
                            text(format!("{} запр.", op.total))
                                .font(SANS)
                                .size(11.5)
                                .color(p.text_secondary)
                                .width(Length::FillPortion(2)),
                            text(format!("p50 {:.0} мс", op.p50_ms))
                                .font(SANS)
                                .size(11.5)
                                .color(p.text_muted)
                                .width(Length::FillPortion(2)),
                            text(format!("p95 {:.0} мс", op.p95_ms))
                                .font(SANS_SEMIBOLD)
                                .size(11.5)
                                .color(if op.p95_ms < 500.0 { p.sky } else { p.amber })
                                .width(Length::FillPortion(2)),
                            text(format!("err {}", op.errors))
                                .font(SANS_SEMIBOLD)
                                .size(11.5)
                                .color(err_col)
                                .width(Length::FillPortion(1)),
                        ]
                        .spacing(8)
                        .align_y(Vertical::Center),
                    )
                    .padding([9, 12])
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(p.bg_elevated)),
                        border: Border {
                            color: p.border_subtle,
                            width: 1.0,
                            radius: 10.0.into(),
                        },
                        ..container::Style::default()
                    }),
                );
            }
        }

        column![header, bento_card(p, checks_col), bento_card(p, ops_col)]
            .spacing(16)
            .into()
    }

    fn view_console_page(&self, p: Palette) -> Element<'_, Message> {
        let header = row![
            column![
                text("Консоль выполнения")
                    .font(SANS_BOLD)
                    .size(28)
                    .color(p.text_primary),
                text("Поток событий стресс-теста, реконнектов и ошибок в реальном времени")
                    .font(SANS)
                    .size(13)
                    .color(p.text_muted),
            ]
            .spacing(4),
            space().width(Length::Fill),
            action_btn(
                p,
                "Экспорт JSON",
                BtnKind::Secondary,
                if self.last_report.is_some() && !self.running {
                    Some(Message::SaveReport)
                } else {
                    None
                },
            ),
        ]
        .align_y(Vertical::Center);

        let mut lines = column![].spacing(5);
        for line in self.logs.iter().rev().take(200).rev() {
            let color = if line.contains("FAIL") || line.contains("ERROR") {
                p.rose
            } else if line.contains("OK") || line.contains("PASS") {
                p.mint
            } else if line.contains("Phase") || line.contains("BLACKOUT") {
                p.accent
            } else {
                p.text_secondary
            };
            lines = lines.push(text(line).font(SANS).size(12).color(color));
        }

        let console_card = bento_card(
            p,
            container(app_scroll(p, lines))
                .padding(12)
                .width(Length::Fill)
                .height(Length::Fixed(580.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(p.bg_input)),
                    border: Border {
                        color: p.border_subtle,
                        width: 1.0,
                        radius: 10.0.into(),
                    },
                    ..container::Style::default()
                }),
        );

        column![header, console_card].spacing(16).into()
    }
}

fn profile_ru(p: LoadProfile) -> &'static str {
    match p {
        LoadProfile::Steady => "Ровная",
        LoadProfile::RampUp => "Разгон",
        LoadProfile::Spike => "Пики",
        LoadProfile::Chaos => "Хаос",
        LoadProfile::NetworkDrop => "Отвал сети",
        LoadProfile::RateLimit => "Лимиты 429",
    }
}

fn format_num(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

fn format_elapsed(secs: u64) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

struct NavIcon {
    page: NavPage,
    color: Color,
}

impl canvas::Program<Message> for NavIcon {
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
        let stroke = Stroke::default().with_color(self.color).with_width(1.4);

        match self.page {
            NavPage::Overview => {
                let gap = 2.0;
                let cell = (w.min(h) - 4.0 - gap) * 0.5;
                for (dx, dy) in [
                    (0.0, 0.0),
                    (cell + gap, 0.0),
                    (0.0, cell + gap),
                    (cell + gap, cell + gap),
                ] {
                    frame.stroke(
                        &Path::rounded_rectangle(
                            Point::new(2.0 + dx, 2.0 + dy),
                            Size::new(cell, cell),
                            2.0.into(),
                        ),
                        stroke,
                    );
                }
            }
            NavPage::Config => {
                for (y_frac, knob_x) in [(0.24, 0.36), (0.50, 0.68), (0.76, 0.44)] {
                    let y = h * y_frac;
                    frame.stroke(
                        &Path::line(Point::new(1.5, y), Point::new(w - 1.5, y)),
                        stroke,
                    );
                    frame.fill(&Path::circle(Point::new(w * knob_x, y), 2.1), self.color);
                }
            }
            NavPage::Operations => {
                let pulse = Path::new(|b| {
                    b.move_to(Point::new(1.5, h * 0.55));
                    b.line_to(Point::new(w * 0.30, h * 0.55));
                    b.line_to(Point::new(w * 0.43, h * 0.22));
                    b.line_to(Point::new(w * 0.58, h * 0.80));
                    b.line_to(Point::new(w * 0.72, h * 0.45));
                    b.line_to(Point::new(w - 1.5, h * 0.45));
                });
                frame.stroke(&pulse, stroke);
            }
            NavPage::Console => {
                frame.stroke(
                    &Path::rounded_rectangle(
                        Point::new(1.5, 2.0),
                        Size::new(w - 3.0, h - 4.0),
                        2.5.into(),
                    ),
                    stroke,
                );
                let chevron = Path::new(|b| {
                    b.move_to(Point::new(w * 0.30, h * 0.38));
                    b.line_to(Point::new(w * 0.46, h * 0.52));
                    b.line_to(Point::new(w * 0.30, h * 0.66));
                });
                frame.stroke(&chevron, stroke);
                frame.stroke(
                    &Path::line(
                        Point::new(w * 0.54, h * 0.66),
                        Point::new(w * 0.74, h * 0.66),
                    ),
                    stroke,
                );
            }
        }

        vec![frame.into_geometry()]
    }
}
