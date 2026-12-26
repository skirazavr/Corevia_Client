//! Corevia Stress Lab — Graphical Load, Concurrency & Network-Chaos Studio for Corevia CRM.
//!
//! Shares Corevia Client's signature visual language:
//! - Frameless custom 36 px title bar with the Corevia fox emblem, drag region, Dark/Light
//!   switcher, and crisp vector window controls (minimize, maximize/restore, close).
//! - Ambient obsidian/alabaster gradient backdrop with soft corner glows.
//! - Collapsible left navigation rail with 4 spacious Bento workspaces:
//!   1. Overview & Launchpad (one-click scenarios, KPI Bento cards, live telemetry canvas).
//!   2. Configuration (Target server, workload parameters, traffic shape, chaos options).
//!   3. Operations & Checks (17-point E2E/Security/Network-Drop checks + per-op latency bars).
//!   4. Live Console (searchable real-time log stream + JSON report export).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod generator;
mod metrics;
mod runner;

use iced::alignment::Vertical;
use iced::animation::Easing;
use iced::font::Weight;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{
    button, checkbox, column, container, image as iced_image, mouse_area, progress_bar, row,
    scrollable, space, stack, text, text_input,
};
use iced::{
    mouse, window, Animation, Background, Border, Color, Element, Font, Length, Padding, Point,
    Rectangle, Renderer, Shadow, Size, Subscription, Task, Theme, Vector,
};
use metrics::{MetricsCollector, OperationReport, StressReport};
use runner::{execute_stress_run, LoadProfile, StressConfig, StressEvent};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

const APP_LOGO_PNG: &[u8] = include_bytes!("../assets/stress_icon.png");

static APP_LOGO_RGBA: LazyLock<Option<(u32, u32, Vec<u8>)>> = LazyLock::new(|| {
    let img = image::load_from_memory(APP_LOGO_PNG).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some((w, h, img.into_raw()))
});

static APP_LOGO_HANDLE: LazyLock<iced_image::Handle> = LazyLock::new(|| match &*APP_LOGO_RGBA {
    Some((w, h, rgba)) => iced_image::Handle::from_rgba(*w, *h, rgba.clone()),
    None => iced_image::Handle::from_bytes(APP_LOGO_PNG),
});

// ── Corevia Typography (Unified Merriweather across all UI & telemetry) ─────
const UI_FONT_NAME: &str = "Merriweather";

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
const MONO: Font = SANS;
const MONO_BOLD: Font = SANS_SEMIBOLD;

// ── Dynamic Corevia Dark / Light Palette ────────────────────────────────────
#[derive(Clone, Copy)]
struct Palette {
    light: bool,
    bg_base: Color,
    bg_sidebar: Color,
    bg_card: Color,
    bg_elevated: Color,
    bg_input: Color,
    bg_input_focus: Color,
    border_subtle: Color,
    border_strong: Color,
    border_divider: Color,
    text_primary: Color,
    text_secondary: Color,
    text_muted: Color,
    text_dim: Color,
    accent: Color,
    accent_hover: Color,
    accent_dark: Color,
    accent_text: Color,
    mint: Color,
    amber: Color,
    rose: Color,
    rose_hover: Color,
    sky: Color,
}

const fn rgb(hex: u32) -> Color {
    Color {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

const fn rgba(hex: u32) -> Color {
    Color {
        r: ((hex >> 24) & 0xff) as f32 / 255.0,
        g: ((hex >> 16) & 0xff) as f32 / 255.0,
        b: ((hex >> 8) & 0xff) as f32 / 255.0,
        a: (hex & 0xff) as f32 / 255.0,
    }
}

fn palette(light: bool) -> Palette {
    if light {
        Palette {
            light: true,
            bg_base: rgb(0xf6f2ec),
            bg_sidebar: rgb(0xefeae2),
            bg_card: rgb(0xffffff),
            bg_elevated: rgb(0xf3eee6),
            bg_input: rgb(0xf8f5f0),
            bg_input_focus: rgb(0xffffff),
            border_subtle: rgba(0x2c221b1a),
            border_strong: rgba(0x2c221b30),
            border_divider: rgba(0x2c221b12),
            text_primary: rgb(0x221b16),
            text_secondary: rgb(0x4c4038),
            text_muted: rgb(0x786a60),
            text_dim: rgb(0x9a8d83),
            accent: rgb(0xc86443),
            accent_hover: rgb(0xd97757),
            accent_dark: rgb(0xa84828),
            accent_text: rgb(0x181310),
            mint: rgb(0x2f7d57),
            amber: rgb(0xc27803),
            rose: rgb(0xd65a63),
            rose_hover: rgb(0xe17078),
            sky: rgb(0x2563eb),
        }
    } else {
        Palette {
            light: false,
            bg_base: rgb(0x121012),
            bg_sidebar: rgb(0x171417),
            bg_card: rgb(0x241f27),
            bg_elevated: rgb(0x2d2731),
            bg_input: rgb(0x18151a),
            bg_input_focus: rgb(0x28222c),
            border_subtle: rgba(0xfff4f014),
            border_strong: rgba(0xfff4f026),
            border_divider: rgba(0xfff4f00e),
            text_primary: rgb(0xf5f0ec),
            text_secondary: rgb(0xd6ccc4),
            text_muted: rgb(0x968a84),
            text_dim: rgb(0x6d6360),
            accent: rgb(0xd97757),
            accent_hover: rgb(0xe88c6d),
            accent_dark: rgb(0xa84828),
            accent_text: rgb(0x141112),
            mint: rgb(0x8faf9a),
            amber: rgb(0xfbbf24),
            rose: rgb(0xe18b79),
            rose_hover: rgb(0xeb9e8e),
            sky: rgb(0x7eb8da),
        }
    }
}

fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

fn palette_blended(light_blend: f32) -> Palette {
    let d = palette(false);
    let l = palette(true);
    let t = light_blend.clamp(0.0, 1.0);
    Palette {
        light: t > 0.5,
        bg_base: mix_color(d.bg_base, l.bg_base, t),
        bg_sidebar: mix_color(d.bg_sidebar, l.bg_sidebar, t),
        bg_card: mix_color(d.bg_card, l.bg_card, t),
        bg_elevated: mix_color(d.bg_elevated, l.bg_elevated, t),
        bg_input: mix_color(d.bg_input, l.bg_input, t),
        bg_input_focus: mix_color(d.bg_input_focus, l.bg_input_focus, t),
        border_subtle: mix_color(d.border_subtle, l.border_subtle, t),
        border_strong: mix_color(d.border_strong, l.border_strong, t),
        border_divider: mix_color(d.border_divider, l.border_divider, t),
        text_primary: mix_color(d.text_primary, l.text_primary, t),
        text_secondary: mix_color(d.text_secondary, l.text_secondary, t),
        text_muted: mix_color(d.text_muted, l.text_muted, t),
        text_dim: mix_color(d.text_dim, l.text_dim, t),
        accent: mix_color(d.accent, l.accent, t),
        accent_hover: mix_color(d.accent_hover, l.accent_hover, t),
        accent_dark: mix_color(d.accent_dark, l.accent_dark, t),
        accent_text: mix_color(d.accent_text, l.accent_text, t),
        mint: mix_color(d.mint, l.mint, t),
        amber: mix_color(d.amber, l.amber, t),
        rose: mix_color(d.rose, l.rose, t),
        rose_hover: mix_color(d.rose_hover, l.rose_hover, t),
        sky: mix_color(d.sky, l.sky, t),
    }
}

fn app_window_icon() -> Option<window::Icon> {
    let (w, h, rgba) = APP_LOGO_RGBA.as_ref()?;
    window::icon::from_rgba(rgba.clone(), *w, *h).ok()
}

fn main() -> iced::Result {
    corevia_core::i18n::set(corevia_core::i18n::Language::Ru);
    iced::application(StressApp::new, StressApp::update, StressApp::view)
        .title("Corevia Stress Lab")
        .theme(|app: &StressApp| if app.light { Theme::Light } else { Theme::Dark })
        .font(corevia_core::assets::get("font_light_ttf"))
        .font(corevia_core::assets::get("font_regular_ttf"))
        .font(corevia_core::assets::get("font_medium_ttf"))
        .font(corevia_core::assets::get("font_semibold_ttf"))
        .font(corevia_core::assets::get("font_bold_ttf"))
        .default_font(SANS)
        .subscription(StressApp::subscription)
        .window(window::Settings {
            size: Size::new(1380.0, 880.0),
            min_size: Some(Size::new(1020.0, 680.0)),
            decorations: false,
            icon: app_window_icon(),
            ..window::Settings::default()
        })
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

#[derive(Debug, Clone, Copy)]
enum BtnKind {
    Primary,
    Secondary,
    Danger,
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
                    self.status_banner = "Остановка воркеров и очистка тестовых данных...".to_string();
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
                        .and_then(|json| std::fs::write(&filename, json).map_err(|e| e.to_string()))
                    {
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
        let time_s = self.now.saturating_duration_since(self.app_started_at).as_secs_f32();
        let backdrop = Canvas::new(AmbientBackdrop {
            light_blend,
            time_s,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let shell = column![
            self.view_title_bar(p),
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

    fn view_title_bar(&self, p: Palette) -> Element<'_, Message> {
        let logo = iced_image(APP_LOGO_HANDLE.clone())
            .width(22)
            .height(22);

        let sidebar_btn = button(
            Canvas::new(SidebarGlyph {
                color: p.text_secondary,
            })
            .width(15)
            .height(15),
        )
        .padding([6, 8])
        .on_press(Message::ToggleSidebar)
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if matches!(status, button::Status::Hovered) {
                p.bg_elevated
            } else {
                Color::TRANSPARENT
            })),
            border: Border {
                radius: 7.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        });

        let drag_region = mouse_area(
            row![
                space().width(Length::Fixed(10.0)),
                logo,
                space().width(Length::Fixed(8.0)),
                text("Corevia Stress Lab")
                    .font(SANS_MEDIUM)
                    .size(12)
                    .color(p.text_secondary),
                space().width(Length::Fill),
            ]
            .align_y(Vertical::Center)
            .height(Length::Fill),
        )
        .on_press(Message::DragWindow);

        let theme_btn = button(
            text(if p.light { "Тёмная" } else { "Светлая" })
                .font(SANS_MEDIUM)
                .size(11)
                .color(p.text_secondary),
        )
        .padding([4, 10])
        .on_press(Message::ToggleTheme)
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if matches!(status, button::Status::Hovered) {
                p.bg_elevated
            } else {
                Color::TRANSPARENT
            })),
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
            win_ctrl_btn(p, ControlKind::Minimize, false, Message::MinimizeWindow),
            win_ctrl_btn(
                p,
                if self.maximized {
                    ControlKind::Restore
                } else {
                    ControlKind::Maximize
                },
                false,
                Message::ToggleMaximizeWindow,
            ),
            win_ctrl_btn(p, ControlKind::Close, true, Message::CloseWindow),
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
            background: Some(Background::Color(Color { a: 0.72, ..p.bg_sidebar })),
            border: Border {
                color: p.border_divider,
                width: 1.0,
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
    }

    fn view_sidebar(&self, p: Palette) -> Element<'_, Message> {
        let collapse_t = self.sidebar_anim.interpolate(0.0_f32, 1.0_f32, self.now);
        let width = 228.0 + (62.0 - 228.0) * collapse_t;
        let show_compact = collapse_t > 0.55;

        let nav_items = column![
            nav_btn(p, "Обзор и запуск", NavPage::Overview, self.page, show_compact),
            nav_btn(p, "Настройка", NavPage::Config, self.page, show_compact),
            nav_btn(p, "Проверки и метрики", NavPage::Operations, self.page, show_compact),
            nav_btn(p, "Консоль", NavPage::Console, self.page, show_compact),
        ]
        .spacing(4);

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
                            .font(MONO)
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

        container(
            column![
                nav_items,
                space().height(Length::Fill),
                footer,
            ]
            .spacing(12)
            .padding(Padding::from([14, 10])),
        )
        .width(Length::Fixed(width))
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.85, ..p.bg_sidebar })),
            border: Border {
                color: p.border_divider,
                width: 1.0,
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
    }

    fn view_main_content(&self, p: Palette, time_s: f32) -> Element<'_, Message> {
        let body: Element<'_, Message> = match self.page {
            NavPage::Overview => self.view_overview_page(p, time_s),
            NavPage::Config => self.view_config_page(p),
            NavPage::Operations => self.view_operations_page(p),
            NavPage::Console => self.view_console_page(p),
        };

        scrollable(
            container(body)
                .width(Length::Fill)
                .padding(Padding::from([24, 30])),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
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

        // Quick inline password reminder when empty
        let auth_bar: Element<'_, Message> = if self.admin_password.trim().is_empty() && !self.running {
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

        // Scenario selector pills
        let scenario_strip = row![
            text("Сценарии:")
                .font(SANS_MEDIUM)
                .size(12)
                .color(p.text_muted),
            preset_pill(p, "Дымовой (15с)", Preset::Smoke, self.active_preset),
            preset_pill(p, "Рабочий (30с)", Preset::Normal, self.active_preset),
            preset_pill(p, "Тяжёлый (60с)", Preset::Heavy, self.active_preset),
            preset_pill(p, "Отвал сети", Preset::Blackout, self.active_preset),
            preset_pill(p, "Лимиты & 429", Preset::Security, self.active_preset),
            preset_pill(p, "Экстрим", Preset::Extreme, self.active_preset),
        ]
        .spacing(8)
        .align_y(Vertical::Center);

        // Progress + status card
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
                        .font(MONO_BOLD)
                        .size(13)
                        .color(p.accent),
                ]
                .align_y(Vertical::Center),
                progress_bar(0.0..=1.0, self.display_progress)
                    .girth(6.0)
                    .style(move |_| progress_bar::Style {
                        background: Background::Color(p.bg_input),
                        bar: Background::Color(match self.verdict {
                            RunVerdict::Error => p.rose,
                            RunVerdict::Pass => p.mint,
                            RunVerdict::Attention => p.amber,
                            _ => p.accent,
                        }),
                        border: Border {
                            radius: 999.0.into(),
                            ..Border::default()
                        },
                    }),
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
                    rps: &self.rps_history,
                    p95: &self.p95_history,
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
                    .font(MONO)
                    .size(12)
                    .color(p.text_secondary),
                space().width(Length::Fill),
                text(format!("Вебхуки: {}", self.webhook_callbacks))
                    .font(MONO)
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
                    profile_pill(p, LoadProfile::Steady, self.load_profile),
                    profile_pill(p, LoadProfile::RampUp, self.load_profile),
                    profile_pill(p, LoadProfile::Spike, self.load_profile),
                    profile_pill(p, LoadProfile::Chaos, self.load_profile),
                    profile_pill(p, LoadProfile::NetworkDrop, self.load_profile),
                    profile_pill(p, LoadProfile::RateLimit, self.load_profile),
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
                            text(&item.detail).font(MONO).size(11).color(p.text_muted),
                            text(badge_txt).font(MONO_BOLD).size(11).color(badge_col),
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
                                .font(MONO_BOLD)
                                .size(12)
                                .color(p.text_primary)
                                .width(Length::FillPortion(4)),
                            text(format!("{} запр.", op.total))
                                .font(MONO)
                                .size(11.5)
                                .color(p.text_secondary)
                                .width(Length::FillPortion(2)),
                            text(format!("p50 {:.0} мс", op.p50_ms))
                                .font(MONO)
                                .size(11.5)
                                .color(p.text_muted)
                                .width(Length::FillPortion(2)),
                            text(format!("p95 {:.0} мс", op.p95_ms))
                                .font(MONO_BOLD)
                                .size(11.5)
                                .color(if op.p95_ms < 500.0 { p.sky } else { p.amber })
                                .width(Length::FillPortion(2)),
                            text(format!("err {}", op.errors))
                                .font(MONO_BOLD)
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

        let mut lines = column![].spacing(4);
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
            lines = lines.push(text(line).font(MONO).size(12).color(color));
        }

        let console_card = bento_card(
            p,
            container(scrollable(lines).height(Length::Fixed(580.0)))
                .padding(12)
                .width(Length::Fill)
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

// ── Reusable Corevia UI Components ──────────────────────────────────────────
fn bento_card<'a>(p: Palette, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding(18)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.bg_card)),
            border: Border {
                color: p.border_subtle,
                width: 1.0,
                radius: 16.0.into(),
            },
            shadow: Shadow {
                color: Color {
                    a: if p.light { 0.06 } else { 0.25 },
                    ..Color::BLACK
                },
                offset: Vector::new(0.0, 6.0),
                blur_radius: 18.0,
            },
            ..container::Style::default()
        })
        .into()
}

fn kpi_card<'a>(
    p: Palette,
    title: &'a str,
    value: String,
    subtitle: String,
    accent: Color,
) -> Element<'a, Message> {
    bento_card(
        p,
        column![
            row![
                text(title).font(SANS_MEDIUM).size(12).color(p.text_muted),
                space().width(Length::Fill),
                status_dot(accent),
            ]
            .align_y(Vertical::Center),
            text(value).font(SANS_BOLD).size(26).color(p.text_primary),
            text(subtitle).font(SANS).size(11.5).color(p.text_muted),
        ]
        .spacing(6),
    )
}

fn nav_btn<'a>(
    p: Palette,
    label: &'a str,
    target: NavPage,
    active: NavPage,
    collapsed: bool,
) -> Element<'a, Message> {
    let is_active = target == active;
    let icon_color = if is_active { p.accent } else { p.text_muted };
    let glyph = Canvas::new(NavIcon {
        page: target,
        color: icon_color,
    })
    .width(16)
    .height(16);

    let content: Element<'a, Message> = if collapsed {
        container(glyph)
            .width(Length::Fill)
            .center_x(Length::Fill)
            .into()
    } else {
        row![
            glyph,
            text(label)
                .font(if is_active { SANS_SEMIBOLD } else { SANS })
                .size(13)
                .color(if is_active {
                    p.text_primary
                } else {
                    p.text_secondary
                }),
        ]
        .spacing(10)
        .align_y(Vertical::Center)
        .into()
    };

    button(content)
        .padding([10, 12])
        .width(Length::Fill)
        .on_press(Message::SelectPage(target))
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered);
            button::Style {
                background: Some(Background::Color(if is_active {
                    Color { a: 0.16, ..p.accent }
                } else if hovered {
                    p.bg_elevated
                } else {
                    Color::TRANSPARENT
                })),
                text_color: if is_active {
                    p.text_primary
                } else {
                    p.text_secondary
                },
                border: Border {
                    color: if is_active {
                        Color { a: 0.35, ..p.accent }
                    } else {
                        Color::TRANSPARENT
                    },
                    width: 1.0,
                    radius: 11.0.into(),
                },
                ..button::Style::default()
            }
        })
        .into()
}

fn preset_pill<'a>(
    p: Palette,
    label: &'a str,
    preset: Preset,
    active: Option<Preset>,
) -> Element<'a, Message> {
    let selected = active == Some(preset);
    button(
        text(label)
            .font(if selected { SANS_SEMIBOLD } else { SANS })
            .size(12),
    )
    .padding([6, 13])
    .on_press(Message::ApplyPreset(preset))
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if selected {
                Color { a: 0.22, ..p.accent }
            } else if hovered {
                p.bg_elevated
            } else {
                p.bg_card
            })),
            text_color: if selected {
                p.text_primary
            } else {
                p.text_secondary
            },
            border: Border {
                color: if selected {
                    p.accent
                } else {
                    p.border_subtle
                },
                width: 1.0,
                radius: 999.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

fn profile_pill<'a>(
    p: Palette,
    profile: LoadProfile,
    active: LoadProfile,
) -> Element<'a, Message> {
    let selected = profile == active;
    button(
        text(profile_ru(profile))
            .font(if selected { SANS_SEMIBOLD } else { SANS })
            .size(12),
    )
    .padding([7, 14])
    .on_press(Message::SelectProfile(profile))
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if selected {
                Color { a: 0.22, ..p.accent }
            } else if hovered {
                p.bg_elevated
            } else {
                p.bg_input
            })),
            text_color: if selected {
                p.text_primary
            } else {
                p.text_secondary
            },
            border: Border {
                color: if selected {
                    p.accent
                } else {
                    p.border_subtle
                },
                width: 1.0,
                radius: 999.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

fn action_btn<'a>(
    p: Palette,
    label: &'a str,
    kind: BtnKind,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let mut b = button(text(label).font(SANS_BOLD).size(12.5))
        .padding([10, 18])
        .style(move |_, status| {
            let (bg, border, fg) = match (kind, status) {
                (BtnKind::Primary, button::Status::Hovered) => {
                    (p.accent_hover, p.accent_hover, p.accent_text)
                }
                (BtnKind::Primary, button::Status::Pressed) => {
                    (p.accent_dark, p.accent_dark, p.accent_text)
                }
                (BtnKind::Primary, button::Status::Disabled) => {
                    (p.bg_elevated, p.border_subtle, p.text_dim)
                }
                (BtnKind::Primary, _) => (p.accent, p.accent, p.accent_text),

                (BtnKind::Danger, button::Status::Hovered) => {
                    (p.rose_hover, p.rose_hover, p.accent_text)
                }
                (BtnKind::Danger, button::Status::Disabled) => {
                    (p.bg_elevated, p.border_subtle, p.text_dim)
                }
                (BtnKind::Danger, _) => (p.rose, p.rose, p.accent_text),

                (BtnKind::Secondary, button::Status::Hovered) => {
                    (p.bg_elevated, p.border_strong, p.text_primary)
                }
                (BtnKind::Secondary, button::Status::Disabled) => {
                    (p.bg_input, p.border_divider, p.text_dim)
                }
                (BtnKind::Secondary, _) => (p.bg_card, p.border_subtle, p.text_primary),
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: fg,
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 11.0.into(),
                },
                ..button::Style::default()
            }
        });
    if let Some(m) = on_press {
        b = b.on_press(m);
    }
    b.into()
}

fn input_style(p: Palette, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    let hovered = matches!(status, text_input::Status::Hovered);
    text_input::Style {
        background: Background::Color(if focused {
            p.bg_input_focus
        } else {
            p.bg_input
        }),
        border: Border {
            color: if focused {
                p.accent
            } else if hovered {
                p.border_strong
            } else {
                p.border_subtle
            },
            width: 1.0,
            radius: 10.0.into(),
        },
        icon: Color::TRANSPARENT,
        placeholder: p.text_dim,
        value: p.text_primary,
        selection: Color { a: 0.35, ..p.accent },
    }
}

fn labeled_input<'a>(
    p: Palette,
    label_txt: &'a str,
    placeholder: &'a str,
    value: &'a str,
    secure: bool,
    on_input: fn(String) -> Message,
) -> Element<'a, Message> {
    column![
        text(label_txt).font(SANS_MEDIUM).size(11.5).color(p.text_muted),
        text_input(placeholder, value)
            .font(MONO)
            .secure(secure)
            .on_input(on_input)
            .padding([9, 12])
            .size(12.5)
            .style(move |_, status| input_style(p, status)),
    ]
    .spacing(5)
    .width(Length::Fill)
    .into()
}

fn styled_checkbox<'a>(
    p: Palette,
    label_txt: &'a str,
    checked: bool,
    on_toggle: fn(bool) -> Message,
) -> Element<'a, Message> {
    checkbox(checked)
        .label(label_txt)
        .font(SANS)
        .text_size(12.5)
        .on_toggle(on_toggle)
        .style(move |_, status| {
            let is_checked = matches!(
                status,
                checkbox::Status::Active { is_checked: true }
                    | checkbox::Status::Hovered { is_checked: true }
                    | checkbox::Status::Disabled { is_checked: true }
            );
            checkbox::Style {
                background: Background::Color(if is_checked { p.accent } else { p.bg_input }),
                icon_color: p.accent_text,
                border: Border {
                    color: if is_checked { p.accent } else { p.border_strong },
                    width: 1.0,
                    radius: 6.0.into(),
                },
                text_color: Some(p.text_secondary),
            }
        })
        .into()
}

fn legend_pill<'a>(p: Palette, label: &'a str, color: Color) -> Element<'a, Message> {
    container(
        row![
            status_dot(color),
            text(label).font(SANS_MEDIUM).size(11).color(p.text_secondary),
        ]
        .spacing(6)
        .align_y(Vertical::Center),
    )
    .padding([4, 10])
    .style(move |_| container::Style {
        background: Some(Background::Color(p.bg_elevated)),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: 999.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

fn status_dot<'a>(color: Color) -> Element<'a, Message> {
    container(space().width(Length::Fixed(8.0)).height(Length::Fixed(8.0)))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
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

// ── Window Control Glyphs & Ambient Backdrop ────────────────────────────────
#[derive(Clone, Copy)]
enum ControlKind {
    Minimize,
    Maximize,
    Restore,
    Close,
}

fn win_ctrl_btn(
    p: Palette,
    kind: ControlKind,
    is_close: bool,
    msg: Message,
) -> Element<'static, Message> {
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

impl canvas::Program<Message> for WindowControlGlyph {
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
                    &Path::line(Point::new(cx - 3.0, cy - 5.0), Point::new(cx + 4.5, cy - 5.0)),
                    stroke,
                );
                frame.stroke(
                    &Path::line(Point::new(cx + 4.5, cy - 5.0), Point::new(cx + 4.5, cy + 2.5)),
                    stroke,
                );
            }
            ControlKind::Close => {
                frame.stroke(
                    &Path::line(Point::new(cx - 4.5, cy - 4.5), Point::new(cx + 4.5, cy + 4.5)),
                    stroke,
                );
                frame.stroke(
                    &Path::line(Point::new(cx + 4.5, cy - 4.5), Point::new(cx - 4.5, cy + 4.5)),
                    stroke,
                );
            }
        }
        vec![frame.into_geometry()]
    }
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
                // 4-tile Corevia dashboard bento grid
                let gap = 2.0;
                let cell = (w.min(h) - 4.0 - gap) * 0.5;
                let x0 = 2.0;
                let y0 = 2.0;
                for (dx, dy) in [
                    (0.0, 0.0),
                    (cell + gap, 0.0),
                    (0.0, cell + gap),
                    (cell + gap, cell + gap),
                ] {
                    frame.stroke(
                        &Path::rounded_rectangle(
                            Point::new(x0 + dx, y0 + dy),
                            Size::new(cell, cell),
                            2.0.into(),
                        ),
                        stroke,
                    );
                }
            }
            NavPage::Config => {
                // 3 horizontal sliders with circular knobs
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
                // Telemetry pulse / heartbeat wave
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
                // Rounded terminal window with >_ prompt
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

struct SidebarGlyph {
    color: Color,
}

impl canvas::Program<Message> for SidebarGlyph {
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

struct AmbientBackdrop {
    light_blend: f32,
    time_s: f32,
}

impl canvas::Program<Message> for AmbientBackdrop {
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

        // Soft drifting multi-layer ambient corner glows matching Corevia's aurora backdrop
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
            frame.fill(&Path::circle(left_center, r), Color { a: alpha, ..glow_left });
            frame.fill(&Path::circle(right_center, r), Color { a: alpha, ..glow_right });
        }

        vec![frame.into_geometry()]
    }
}

struct TelemetryChart<'a> {
    rps: &'a [f64],
    p95: &'a [f64],
    p: Palette,
    pulse: f32,
}

impl canvas::Program<Message> for TelemetryChart<'_> {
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

        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 12.0.into()),
            self.p.bg_input,
        );
        for i in 1..4 {
            let y = h * (i as f32 / 4.0);
            frame.stroke(
                &Path::line(Point::new(0.0, y), Point::new(w, y)),
                Stroke::default()
                    .with_width(1.0)
                    .with_color(self.p.border_divider),
            );
        }

        draw_series(&mut frame, w, h, self.rps, self.p.accent_hover, self.pulse);
        draw_series(&mut frame, w, h, self.p95, self.p.amber, self.pulse);

        vec![frame.into_geometry()]
    }
}

fn draw_series(frame: &mut Frame, w: f32, h: f32, data: &[f64], color: Color, pulse: f32) {
    if data.len() < 2 {
        return;
    }
    let max_val = data.iter().copied().fold(1.0_f64, f64::max);
    let step_x = w / (data.len() - 1) as f32;
    let pad_y = 16.0;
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
    frame.fill(&area, Color { a: 0.13, ..color });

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

    let halo_r = 6.0 + pulse * 4.5;
    let halo_a = 0.24 - pulse * 0.10;
    frame.fill(&Path::circle(last_pt, halo_r), Color { a: halo_a, ..color });
    frame.fill(&Path::circle(last_pt, 3.0), color);
}
