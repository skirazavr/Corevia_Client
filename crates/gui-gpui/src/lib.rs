//! 1-to-1 GPU-accelerated GPUI frontend for Corevia CRM (`gpui 0.3`).
//!
//! Stage 1: `Source Serif 4` typography + `theme_palette` Dark/Light theming,
//! interactive `TextInput`, full `Login` flow with `corevia-api` + OS credentials,
//! role-gated 19-page `Shell` sidebar, live `Dashboard`, live Settings (Theme/Language),
//! and clean switch back to Classic Iced UI.

mod components;
mod theme;
mod views;

use crate::theme::{Palette, FONT_FAMILY};
use crate::views::dashboard::{render_dashboard, DashboardState};
use crate::views::login::{LoginEvent, LoginView};
use corevia_api::ApiClient;
use corevia_core::credentials;
use corevia_core::i18n::{self, Language};
use corevia_core::session::Session;
use corevia_core::settings::AppSettings;
use gpui::{
    div, px, size, App, AppContext, Bounds, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window, WindowBounds,
    WindowOptions,
};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GpuiPage {
    Dashboard,
    Assistant,
    Chats,
    Leads,
    Quotes,
    Clients,
    Companies,
    Products,
    Deals,
    Payments,
    Documents,
    Tasks,
    Reports,
    Users,
    Scheduler,
    Audit,
    Webhooks,
    Customization,
    Profile,
    Settings,
}

impl GpuiPage {
    const WORKSPACE: [Self; 12] = [
        Self::Dashboard,
        Self::Assistant,
        Self::Chats,
        Self::Leads,
        Self::Quotes,
        Self::Clients,
        Self::Companies,
        Self::Products,
        Self::Deals,
        Self::Payments,
        Self::Documents,
        Self::Tasks,
    ];

    const ADMIN: [Self; 6] = [
        Self::Reports,
        Self::Users,
        Self::Scheduler,
        Self::Audit,
        Self::Webhooks,
        Self::Customization,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Dashboard => i18n::t("common.dashboard"),
            Self::Assistant => i18n::t("notifications.ai_assistant"),
            Self::Chats => i18n::t("common.chats"),
            Self::Leads => i18n::t("common.leads"),
            Self::Quotes => i18n::t("common.quotes"),
            Self::Clients => i18n::t("common.clients"),
            Self::Companies => i18n::t("common.companies"),
            Self::Products => i18n::t("common.products"),
            Self::Deals => i18n::t("common.deals"),
            Self::Payments => i18n::t("common.payments"),
            Self::Documents => i18n::t("common.documents"),
            Self::Tasks => i18n::t("common.tasks"),
            Self::Reports => i18n::t("common.reports_2"),
            Self::Users => i18n::t("common.users"),
            Self::Scheduler => i18n::t("common.scheduler"),
            Self::Audit => i18n::t("audit.audit_log"),
            Self::Webhooks => i18n::t("webhooks.title"),
            Self::Customization => i18n::t("common.customization"),
            Self::Profile => i18n::t("common.profile"),
            Self::Settings => i18n::t("common.settings"),
        }
    }

    fn visible_for(self, session: &Session) -> bool {
        match self {
            Self::Payments | Self::Quotes | Self::Reports => session.can_view_finance,
            Self::Users
            | Self::Scheduler
            | Self::Audit
            | Self::Webhooks
            | Self::Customization => session.can_administer,
            _ => true,
        }
    }
}

struct CoreviaGpuiApp {
    rt: Arc<tokio::runtime::Runtime>,
    settings: AppSettings,
    palette: Palette,
    api: ApiClient,
    session: Option<Session>,
    active_page: GpuiPage,
    login: Entity<LoginView>,
    dashboard: DashboardState,
    server_status: String,
    on_restart: fn(),
}

impl CoreviaGpuiApp {
    fn new(
        rt: Arc<tokio::runtime::Runtime>,
        settings: AppSettings,
        palette: Palette,
        on_restart: fn(),
        cx: &mut Context<Self>,
    ) -> Self {
        let server_url = settings.resolved_server_url();
        let api = ApiClient::new(&server_url).expect("failed to build ApiClient");
        let login = cx.new(|cx| {
            LoginView::new(
                server_url.clone(),
                "Checking...".to_string(),
                palette,
                cx,
            )
        });

        cx.subscribe(&login, Self::on_login_event).detach();

        let mut app = Self {
            rt,
            settings,
            palette,
            api,
            session: None,
            active_page: GpuiPage::Dashboard,
            login,
            dashboard: DashboardState::default(),
            server_status: "Checking...".to_string(),
            on_restart,
        };
        app.check_server_version(cx);
        app
    }

    fn check_server_version(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let (tx, rx) = tokio::sync::oneshot::channel();
            rt.spawn(async move {
                let res = match api.server_version().await {
                    Ok(ver) => format!("Online (v{ver})"),
                    Err(err) => format!("Offline ({err})"),
                };
                let _ = tx.send(res);
            });
            if let Ok(status) = rx.await {
                let _ = this.update(cx, |this, cx| {
                    this.server_status = status.clone();
                    this.login.update(cx, |l, cx| {
                        l.server_status = status;
                        cx.notify();
                    });
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn on_login_event(
        &mut self,
        _login: Entity<LoginView>,
        event: &LoginEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            LoginEvent::Submit {
                username,
                password,
                remember_me,
            } => {
                let api = self.api.clone();
                let rt = self.rt.clone();
                let user = username.clone();
                let pass = password.clone();
                let remember = *remember_me;

                cx.spawn(async move |this, cx| {
                    let (tx, rx) = tokio::sync::oneshot::channel();
                    let u2 = user.clone();
                    let p2 = pass.clone();
                    rt.spawn(async move {
                        let res = api.login(&u2, &p2).await.map_err(|e| e.to_string());
                        let _ = tx.send(res);
                    });
                    if let Ok(res) = rx.await {
                        let _ = this.update(cx, |this, cx| {
                            this.login.update(cx, |l, cx| {
                                l.busy = false;
                                if let Err(err) = &res {
                                    l.error = err.clone();
                                }
                                cx.notify();
                            });
                            if let Ok(session) = res {
                                if remember {
                                    credentials::save(&user, &pass);
                                } else {
                                    credentials::clear();
                                }
                                this.session = Some(session);
                                this.active_page = GpuiPage::Dashboard;
                                this.load_dashboard(cx);
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            LoginEvent::ToggleTheme => {
                self.toggle_theme(cx);
            }
            LoginEvent::SetLanguage(lang) => {
                self.set_language(*lang, cx);
            }
            LoginEvent::SwitchClassic => {
                self.switch_to_classic_and_restart(cx);
            }
        }
    }

    fn load_dashboard(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let can_finance = session.can_view_finance;
        self.dashboard.loading = true;
        self.dashboard.error.clear();
        cx.notify();

        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let (tx, rx) = tokio::sync::oneshot::channel();
            rt.spawn(async move {
                let (orders_res, tasks_res, clients_res, debtors_res) = tokio::join!(
                    api.orders(),
                    api.my_tasks_board(),
                    api.clients(),
                    async {
                        if can_finance {
                            api.debtors(true).await
                        } else {
                            Ok(Vec::new())
                        }
                    }
                );
                let _ = tx.send((orders_res, tasks_res, clients_res, debtors_res));
            });

            if let Ok((orders_res, tasks_res, clients_res, debtors_res)) = rx.await {
                let _ = this.update(cx, |this, cx| {
                    this.dashboard.loading = false;
                    if let Ok(orders) = orders_res {
                        this.dashboard.orders = orders;
                    } else if let Err(err) = orders_res {
                        this.dashboard.error = err.to_string();
                    }
                    if let Ok(tasks) = tasks_res {
                        this.dashboard.tasks = tasks;
                    }
                    if let Ok(clients) = clients_res {
                        this.dashboard.clients_count = clients.len();
                    }
                    if let Ok(debtors) = debtors_res {
                        this.dashboard.debtors = debtors;
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.palette.light = !self.palette.light;
        self.settings.theme = if self.palette.light {
            "light".to_string()
        } else {
            "dark".to_string()
        };
        self.settings.save();
        let p = self.palette;
        self.login.update(cx, |l, cx| l.set_palette(p, cx));
        cx.notify();
    }

    fn set_language(&mut self, lang: Language, cx: &mut Context<Self>) {
        i18n::set(lang);
        self.settings.language = lang.as_str().to_string();
        self.settings.save();
        self.login.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    fn logout(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let rt = self.rt.clone();
        rt.spawn(async move {
            let _ = api.logout().await;
        });
        self.session = None;
        self.dashboard = DashboardState::default();
        cx.notify();
    }

    fn switch_to_classic_and_restart(&mut self, cx: &mut Context<Self>) {
        self.settings.experimental_gpui = false;
        self.settings.save();
        (self.on_restart)();
        cx.quit();
    }

    fn nav_button(
        &self,
        page: GpuiPage,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let active = self.active_page == page;
        let p = self.palette;
        let label: SharedString = page.title().to_string().into();
        let id: SharedString = format!("gpui-nav-{page:?}").into();

        div()
            .id(id)
            .px_3()
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .bg(if active {
                p.accent_soft()
            } else {
                p.bg_sidebar()
            })
            .border_1()
            .border_color(if active { p.accent() } else { p.bg_sidebar() })
            .hover(|s| s.bg(p.bg_surface2()))
            .text_sm()
            .font_weight(if active {
                gpui::FontWeight::SEMIBOLD
            } else {
                gpui::FontWeight::NORMAL
            })
            .text_color(if active {
                p.accent_text()
            } else {
                p.text_secondary()
            })
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active_page = page;
                if page == GpuiPage::Dashboard {
                    this.load_dashboard(cx);
                }
                cx.notify();
            }))
    }
}

impl Render for CoreviaGpuiApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(session) = self.session.clone() else {
            return div()
                .size_full()
                .child(self.login.clone())
                .into_any_element();
        };

        let p = self.palette;
        let mut ws_nav = Vec::new();
        for page in GpuiPage::WORKSPACE {
            if page.visible_for(&session) {
                ws_nav.push(self.nav_button(page, cx));
            }
        }
        let mut admin_nav = Vec::new();
        for page in GpuiPage::ADMIN {
            if page.visible_for(&session) {
                admin_nav.push(self.nav_button(page, cx));
            }
        }

        let initials: String = session
            .display_name
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let initials = if initials.is_empty() {
            "U".to_string()
        } else {
            initials
        };

        let mut sidebar_top = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .pb_3()
                    .mb_2()
                    .border_b_1()
                    .border_color(p.border())
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(32.0))
                                    .h(px(32.0))
                                    .rounded_lg()
                                    .bg(p.accent_soft())
                                    .border_1()
                                    .border_color(p.accent())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(p.accent())
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .child("C"),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(p.text_primary())
                                    .child("Corevia"),
                            ),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(p.accent_soft())
                            .text_xs()
                            .text_color(p.accent())
                            .child("GPUI"),
                    ),
            )
            .children(ws_nav);

        if !admin_nav.is_empty() {
            sidebar_top = sidebar_top
                .child(div().my_2().h(px(1.0)).w_full().bg(p.border()))
                .children(admin_nav);
        }

        let sidebar = div()
            .w(px(244.0))
            .h_full()
            .p_4()
            .bg(p.bg_sidebar())
            .border_r_1()
            .border_color(p.border())
            .flex()
            .flex_col()
            .justify_between()
            .child(sidebar_top)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .pt_3()
                    .border_t_1()
                    .border_color(p.border())
                    .child(
                        div()
                            .id("gpui-profile-row")
                            .p_2()
                            .rounded_lg()
                            .cursor_pointer()
                            .bg(p.bg_surface())
                            .border_1()
                            .border_color(p.border())
                            .hover(|s| s.bg(p.bg_surface2()))
                            .flex()
                            .items_center()
                            .gap_2()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_page = GpuiPage::Profile;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(30.0))
                                    .h(px(30.0))
                                    .rounded_full()
                                    .bg(p.accent_soft())
                                    .border_1()
                                    .border_color(p.accent())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(p.accent())
                                    .child(SharedString::from(initials)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(p.text_primary())
                                            .child(SharedString::from(session.display_name.clone())),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_muted())
                                            .child(SharedString::from(format!(
                                                "@{}",
                                                session.username
                                            ))),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                div()
                                    .id("gpui-open-settings")
                                    .flex_1()
                                    .py_2()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .bg(p.bg_surface())
                                    .border_1()
                                    .border_color(p.border())
                                    .hover(|s| s.bg(p.bg_surface2()))
                                    .flex()
                                    .justify_center()
                                    .text_xs()
                                    .text_color(p.text_secondary())
                                    .child(SharedString::from(
                                        i18n::t("common.settings").to_string(),
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_page = GpuiPage::Settings;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id("gpui-logout-btn")
                                    .flex_1()
                                    .py_2()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .bg(p.danger_soft())
                                    .border_1()
                                    .border_color(p.danger())
                                    .flex()
                                    .justify_center()
                                    .text_xs()
                                    .text_color(p.danger())
                                    .child(SharedString::from(
                                        i18n::t("common.logout").to_string(),
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.logout(cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .id("gpui-switch-classic")
                            .py_2()
                            .px_3()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(p.accent())
                            .hover(|s| s.bg(p.accent_hover()))
                            .flex()
                            .justify_center()
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(p.btn_primary_fg())
                            .child(SharedString::from(
                                i18n::t("settings.experimental_ui_classic").to_string(),
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.switch_to_classic_and_restart(cx);
                            })),
                    ),
            );

        let is_online = self.server_status.starts_with("Online");
        let top_header = div()
            .pb_4()
            .border_b_1()
            .border_color(p.border())
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_sm()
                    .text_color(p.text_muted())
                    .child(SharedString::from(format!(
                        "{} • {}",
                        self.settings.resolved_server_url(),
                        self.active_page.title()
                    ))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("gpui-refresh-btn")
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(p.bg_surface())
                            .border_1()
                            .border_color(p.border())
                            .hover(|s| s.bg(p.bg_surface2()))
                            .text_xs()
                            .text_color(p.text_secondary())
                            .child(SharedString::from(i18n::t("common.refresh").to_string()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.load_dashboard(cx);
                            })),
                    )
                    .child(
                        div()
                            .px_3()
                            .py_1()
                            .rounded_full()
                            .bg(if is_online {
                                p.ok_soft()
                            } else {
                                p.danger_soft()
                            })
                            .border_1()
                            .border_color(if is_online { p.ok() } else { p.danger() })
                            .text_xs()
                            .text_color(if is_online { p.ok() } else { p.danger() })
                            .child(SharedString::from(self.server_status.clone())),
                    ),
            );

        let current_lang = i18n::current();
        let content = match self.active_page {
            GpuiPage::Dashboard => render_dashboard(&self.dashboard, &session, p).into_any_element(),
            GpuiPage::Settings => {
                let lang_btn = |lang: Language, code: &'static str| {
                    let active = current_lang == lang;
                    div()
                        .id(SharedString::from(format!("settings-lang-{code}")))
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .cursor_pointer()
                        .bg(if active { p.accent() } else { p.bg_surface2() })
                        .border_1()
                        .border_color(if active { p.accent() } else { p.border() })
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(if active {
                            p.btn_primary_fg()
                        } else {
                            p.text_secondary()
                        })
                        .child(code)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_language(lang, cx);
                        }))
                };

                div()
                    .p_5()
                    .rounded_xl()
                    .bg(p.bg_surface())
                    .border_1()
                    .border_color(p.border())
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(p.text_primary())
                            .child(SharedString::from(i18n::t("common.settings").to_string())),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .id("settings-theme-btn")
                                    .px_4()
                                    .py_2()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .bg(p.bg_surface2())
                                    .border_1()
                                    .border_color(p.border_strong())
                                    .text_xs()
                                    .text_color(p.text_primary())
                                    .child(if p.light {
                                        "Theme: Light (switch to Dark)"
                                    } else {
                                        "Theme: Dark (switch to Light)"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_theme(cx);
                                    })),
                            )
                            .child(lang_btn(Language::En, "EN"))
                            .child(lang_btn(Language::Ru, "RU"))
                            .child(lang_btn(Language::Be, "BE")),
                    )
                    .child(
                        div()
                            .id("settings-classic-btn")
                            .w(px(280.0))
                            .px_4()
                            .py_2()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(p.accent())
                            .hover(|s| s.bg(p.accent_hover()))
                            .flex()
                            .justify_center()
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(p.btn_primary_fg())
                            .child(SharedString::from(
                                i18n::t("settings.experimental_ui_classic").to_string(),
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.switch_to_classic_and_restart(cx);
                            })),
                    )
                    .into_any_element()
            }
            other => div()
                .p_5()
                .rounded_xl()
                .bg(p.bg_surface())
                .border_1()
                .border_color(p.border())
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_lg()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(p.text_primary())
                        .child(SharedString::from(other.title().to_string())),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(p.text_secondary())
                        .child("Stage 1 covers Login, Shell, Dashboard & Settings. Remaining CRM screens will be ported in Stages 2–4."),
                )
                .into_any_element(),
        };

        div()
            .size_full()
            .font_family(FONT_FAMILY)
            .bg(p.bg_root())
            .text_color(p.text_primary())
            .flex()
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(top_header)
                    .child(content),
            )
            .into_any_element()
    }
}

fn write_gpui_error_and_fallback(msg: &str, on_restart: fn()) {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let _ = std::fs::write(dir.join("gpui_error.log"), msg);
    }
    let mut s = AppSettings::load_or_create();
    s.experimental_gpui = false;
    s.save();
    on_restart();
}

/// Launches the 1-to-1 experimental GPUI frontend, blocking until exit.
pub fn run(on_restart: fn()) {
    let settings = AppSettings::load_or_create();
    i18n::set(Language::from_str(&settings.language).unwrap_or(Language::En));
    let light = settings.theme.eq_ignore_ascii_case("light");
    let palette = Palette { light };

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => Arc::new(rt),
        Err(err) => {
            write_gpui_error_and_fallback(
                &format!("GPUI tokio runtime failed: {err:#}\n"),
                on_restart,
            );
            return;
        }
    };

    #[cfg(windows)]
    let app = match gpui_platform_windows::WindowsPlatform::new(false) {
        Ok(platform) => gpui::Application::with_platform(std::rc::Rc::new(platform)),
        Err(err) => {
            write_gpui_error_and_fallback(
                &format!("GPUI WindowsPlatform::new failed: {err:#}\n"),
                on_restart,
            );
            return;
        }
    };
    #[cfg(target_os = "macos")]
    let app = {
        let platform = std::rc::Rc::new(gpui_platform_macos::MacPlatform::new(false));
        gpui::Application::with_platform(platform)
    };

    app.run(move |cx: &mut App| {
        theme::register_fonts(cx);

        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1280.0), px(820.0)), cx);
        let settings_clone = settings.clone();
        let rt_clone = rt.clone();
        let open_task = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Corevia — Experimental GPUI".into()),
                    ..Default::default()
                }),
                focus: true,
                show: true,
                ..Default::default()
            },
            move |_, cx| {
                cx.new(|cx| CoreviaGpuiApp::new(rt_clone, settings_clone, palette, on_restart, cx))
            },
        );
        cx.spawn(async move |cx| match open_task.await {
            Ok(handle) => {
                let _ = handle.update(cx, |_, window, _| {
                    window.activate_window();
                });
                let _ = cx.update(|cx| cx.activate(true));
            }
            Err(err) => {
                write_gpui_error_and_fallback(
                    &format!("GPUI open_window failed: {err:#}\n"),
                    on_restart,
                );
                let _ = cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}
