//! 1-to-1 GPU-accelerated GPUI frontend for Corevia CRM (`gpui 0.3`).
//!
//! Stage 1: Frameless `32 px` custom title bar, Bayer-dithered radial backdrop,
//! `Source Serif 4` typography + `theme_palette` Dark/Light theming, interactive
//! `TextInput`, full `Login` flow with `corevia-api` + OS credentials, floating
//! rounded `Sidebar`, live `Dashboard`, Settings/Account popover, and clean switch
//! back to Classic Iced UI.

mod components;
mod theme;
mod views;

use crate::components::title_bar::{render_title_bar, TitleBarProps};
use crate::theme::{backdrop_image, ease_out_cubic, faded, spaced, Palette, FONT_FAMILY};
use crate::views::dashboard::{render_dashboard, DashboardState};
use crate::views::login::{LoginEvent, LoginView};
use crate::views::splash::{SplashView, HEIGHT as SPLASH_H, WIDTH as SPLASH_W};
use corevia_api::ApiClient;
use corevia_core::credentials;
use corevia_core::i18n::{self, Language};
use corevia_core::session::Session;
use corevia_core::settings::AppSettings;
use gpui::{
    div, img, prelude::FluentBuilder, px, size, App, AppContext, Bounds, Context, Entity,
    FontWeight, InteractiveElement, IntoElement, ObjectFit, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, TitlebarOptions, Window, WindowBounds,
    WindowDecorations, WindowOptions,
};
use std::sync::Arc;
use std::time::Instant;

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
    server_url: String,
    server_status: String,
    settings_open: bool,
    notifications_open: bool,
    shell_intro_at: Option<Instant>,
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
        let login = cx.new(|cx| LoginView::new(palette, cx));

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
            server_url,
            server_status: "Checking...".to_string(),
            settings_open: false,
            notifications_open: false,
            shell_intro_at: None,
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
                    this.server_status = status;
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
                                this.settings_open = false;
                                this.notifications_open = false;
                                this.shell_intro_at = Some(Instant::now());
                                this.active_page = GpuiPage::Dashboard;
                                this.load_dashboard(cx);
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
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
                let (orders_res, tasks_res, clients_res, debtors_res, notifs_res) = tokio::join!(
                    api.orders(),
                    api.my_tasks_board(),
                    api.clients(),
                    async {
                        if can_finance {
                            api.debtors(true).await
                        } else {
                            Ok(Vec::new())
                        }
                    },
                    api.active_notifications(),
                );
                let _ = tx.send((orders_res, tasks_res, clients_res, debtors_res, notifs_res));
            });

            if let Ok((orders_res, tasks_res, clients_res, debtors_res, notifs_res)) = rx.await {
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
                    if let Ok(notifs) = notifs_res {
                        this.dashboard.unread_notifications =
                            notifs.iter().filter(|n| !n.read).count();
                        this.dashboard.notifications = notifs;
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn set_theme(&mut self, light: bool, cx: &mut Context<Self>) {
        if self.palette.light == light {
            return;
        }
        self.palette.light = light;
        self.settings.theme = if light {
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
        self.settings_open = false;
        self.notifications_open = false;
        self.shell_intro_at = None;
        self.dashboard = DashboardState::default();
        cx.notify();
    }

    fn switch_to_classic_and_restart(&mut self, cx: &mut Context<Self>) {
        self.settings.experimental_gpui = false;
        self.settings.save();
        (self.on_restart)();
        cx.quit();
    }

    fn section_header(&self, title: &str) -> impl IntoElement + use<> {
        let p = self.palette;
        div()
            .w_full()
            .pt(px(8.0))
            .pb(px(3.0))
            .pl(px(12.0))
            .pr(px(8.0))
            .text_size(px(8.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.text_section())
            .child(SharedString::from(spaced(title, 0.9, 8.5)))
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
        let hover_bg = p.bg_nav_hover();
        let hover_fg = p.c(0xe8e4df);

        div()
            .id(id)
            .w_full()
            .h(px(36.0))
            .pl(px(8.0))
            .pr(px(10.0))
            .rounded(px(10.0))
            .cursor_pointer()
            .bg(if active {
                p.bg_nav_active()
            } else {
                p.rgba(0x00000000)
            })
            .border_1()
            .border_color(if active {
                p.border_nav_active()
            } else {
                p.rgba(0x00000000)
            })
            .when(!active, |el| {
                el.hover(move |s| s.bg(hover_bg).text_color(hover_fg))
            })
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .w(px(3.0))
                    .h(px(if active { 16.0 } else { 6.0 }))
                    .rounded(px(2.0))
                    .bg(if active {
                        p.accent()
                    } else {
                        p.rgba(0x00000000)
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(px(11.5))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if active {
                        p.text_nav_active()
                    } else {
                        p.text_nav_idle()
                    })
                    .child(label),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active_page = page;
                this.settings_open = false;
                if page == GpuiPage::Dashboard {
                    this.load_dashboard(cx);
                }
                cx.notify();
            }))
    }

    fn settings_popover(&self, initials: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette;
        let current_lang = i18n::current();
        let is_online = self.server_status.starts_with("Online");

        let seg_btn = |id: &'static str, active: bool| {
            let bg = if active {
                p.bg_nav_active()
            } else {
                p.bg_input()
            };
            let border = if active {
                p.border_nav_active()
            } else {
                p.border_card()
            };
            let fg = if active {
                p.text_nav_active()
            } else {
                p.text_secondary()
            };
            div()
                .id(id)
                .flex_1()
                .h(px(32.0))
                .rounded(px(8.0))
                .bg(bg)
                .border_1()
                .border_color(border)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(11.0))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(fg)
                .cursor_pointer()
        };

        let mut pop = div()
            .id("settings-popover")
            .absolute()
            .top(px(40.0))
            .right(px(16.0))
            .w(px(340.0))
            .p(px(18.0))
            .rounded(px(14.0))
            .bg(p.bg_card())
            .border_1()
            .border_color(p.rgba(0xffffff22))
            .shadow(p.modal_shadow(1.0))
            .flex()
            .flex_col()
            .gap(px(14.0));

        if let Some(session) = &self.session {
            pop = pop
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(34.0))
                                        .h(px(34.0))
                                        .rounded(px(17.0))
                                        .bg(p.bg_nav_active())
                                        .border_1()
                                        .border_color(p.border_nav_active())
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(p.text_nav_active())
                                        .child(SharedString::from(initials.to_string())),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(p.text_bright())
                                                .child(SharedString::from(
                                                    session.display_name.clone(),
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.0))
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
                                .id("pop-signout")
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(px(8.0))
                                .bg(p.c(0x241c1b))
                                .border_1()
                                .border_color(p.c(0x654039))
                                .text_size(px(10.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.danger())
                                .cursor_pointer()
                                .child(SharedString::from(
                                    i18n::t("common.sign_out").to_string(),
                                ))
                                .on_click(cx.listener(|this, _, _, cx| this.logout(cx))),
                        ),
                )
                .child(div().w_full().h(px(1.0)).bg(p.border_subtle()));
        }

        pop = pop
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_muted())
                            .child(SharedString::from(i18n::t("settings.theme").to_string())),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                seg_btn("pop-theme-dark", !p.light)
                                    .child(SharedString::from(
                                        i18n::t("settings.dark").to_string(),
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_theme(false, cx);
                                    })),
                            )
                            .child(
                                seg_btn("pop-theme-light", p.light)
                                    .child(SharedString::from(
                                        i18n::t("settings.light").to_string(),
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_theme(true, cx);
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_muted())
                            .child(SharedString::from(i18n::t("settings.language").to_string())),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                seg_btn("pop-lang-en", current_lang == Language::En)
                                    .child("EN")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_language(Language::En, cx);
                                    })),
                            )
                            .child(
                                seg_btn("pop-lang-ru", current_lang == Language::Ru)
                                    .child("RU")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_language(Language::Ru, cx);
                                    })),
                            )
                            .child(
                                seg_btn("pop-lang-be", current_lang == Language::Be)
                                    .child("BE")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_language(Language::Be, cx);
                                    })),
                            ),
                    ),
            )
            .child(div().w_full().h(px(1.0)).bg(p.border_subtle()))
            .child(
                div()
                    .id("pop-classic-ui")
                    .w_full()
                    .h(px(36.0))
                    .rounded(px(9.0))
                    .bg(p.accent())
                    .hover(|s| s.bg(p.accent_hover()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.accent_fg())
                    .cursor_pointer()
                    .child(SharedString::from(
                        i18n::t("settings.experimental_ui_classic").to_string(),
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.switch_to_classic_and_restart(cx);
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .text_size(px(9.5))
                    .text_color(p.text_muted())
                    .child(SharedString::from(self.server_url.clone()))
                    .child(
                        div()
                            .text_color(if is_online { p.ok() } else { p.danger() })
                            .child(SharedString::from(self.server_status.clone())),
                    ),
            );

        pop
    }
}

impl Render for CoreviaGpuiApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let maximized = window.is_maximized();
        let shell_intro = if let Some(started) = self.shell_intro_at {
            let t = (started.elapsed().as_secs_f32() / 0.34).clamp(0.0, 1.0);
            if t < 1.0 {
                window.request_animation_frame();
                ease_out_cubic(t)
            } else {
                self.shell_intro_at = None;
                1.0
            }
        } else {
            1.0
        };

        let initials = self
            .session
            .as_ref()
            .map(|s| {
                let chars: String = s
                    .display_name
                    .split_whitespace()
                    .filter_map(|w| w.chars().next())
                    .take(2)
                    .collect::<String>()
                    .to_uppercase();
                if chars.is_empty() {
                    "U".to_string()
                } else {
                    chars
                }
            })
            .unwrap_or_else(|| "U".to_string());

        let app_handle_settings = cx.entity().clone();
        let app_handle_notif = cx.entity().clone();
        let title_bar = render_title_bar(
            TitleBarProps {
                palette: p,
                maximized,
                authenticated: self.session.is_some(),
                unread_count: self.dashboard.unread_notifications,
                notifications_open: self.notifications_open,
                settings_open: self.settings_open,
                initials: &initials,
            },
            move |_, cx| {
                app_handle_settings.update(cx, |this, cx| {
                    this.settings_open = !this.settings_open;
                    this.notifications_open = false;
                    cx.notify();
                });
            },
            move |_, cx| {
                app_handle_notif.update(cx, |this, cx| {
                    this.notifications_open = !this.notifications_open;
                    this.settings_open = false;
                    cx.notify();
                });
            },
        );

        let body = if let Some(session) = self.session.clone() {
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

            let sidebar = div()
                .w(px(240.0))
                .h_full()
                .ml(px(-(1.0 - shell_intro) * 32.0))
                .rounded(px(16.0))
                .bg(faded(p.bg_sidebar(), shell_intro))
                .border_1()
                .border_color(faded(p.border_sidebar(), shell_intro))
                .shadow(p.card_shadow(shell_intro))
                .flex()
                .flex_col()
                .child(
                    div()
                        .pt(px(16.0))
                        .pb(px(14.0))
                        .pl(px(16.0))
                        .pr(px(14.0))
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(px(14.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.text_bright())
                                .child(SharedString::from(spaced("COREVIA", 1.8, 14.5))),
                        )
                        .child(
                            div()
                                .text_size(px(9.5))
                                .font_weight(FontWeight::LIGHT)
                                .text_color(p.text_muted())
                                .child(SharedString::from(i18n::t("shell.workspace_2").to_string())),
                        ),
                )
                .child(
                    div()
                        .px(px(10.0))
                        .pb(px(10.0))
                        .child(
                            div()
                                .id("sidebar-quick-search")
                                .py(px(7.0))
                                .px(px(10.0))
                                .rounded(px(8.0))
                                .bg(p.rgba(0xffffff08))
                                .border_1()
                                .border_color(p.rgba(0xffffff18))
                                .hover(|s| s.bg(p.rgba(0xffffff12)))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.0))
                                .cursor_pointer()
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_weight(FontWeight::LIGHT)
                                        .text_color(p.text_nav_idle())
                                        .child(SharedString::from(
                                            i18n::t("shell.search_crm").to_string(),
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(9.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.accent())
                                        .child("Ctrl+K"),
                                ),
                        ),
                )
                .child(
                    div()
                        .px(px(12.0))
                        .child(div().w_full().h(px(1.0)).bg(p.border_subtle())),
                )
                .child(
                    div()
                        .id("sidebar-nav-scroll")
                        .flex_1()
                        .min_h(px(0.0))
                        .overflow_y_scroll()
                        .px(px(8.0))
                        .py(px(6.0))
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(self.section_header(i18n::t("shell.workspace")))
                        .children(ws_nav)
                        .when(!admin_nav.is_empty(), |el| {
                            el.child(
                                div()
                                    .py(px(4.0))
                                    .px(px(8.0))
                                    .child(div().w_full().h(px(1.0)).bg(p.border_subtle())),
                            )
                            .child(self.section_header(i18n::t("shell.administration")))
                            .children(admin_nav)
                        }),
                )
                .child(
                    div()
                        .px(px(12.0))
                        .child(div().w_full().h(px(1.0)).bg(p.border_subtle())),
                )
                .child(
                    div()
                        .px(px(14.0))
                        .py(px(10.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().w(px(7.0)).h(px(7.0)).rounded(px(4.0)).bg(p.ok()))
                        .child(
                            div()
                                .text_size(px(10.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_secondary())
                                .child(SharedString::from(format!(
                                    "{}: 1",
                                    i18n::t("shell.online")
                                ))),
                        ),
                );

            let app_refresh = cx.entity().clone();
            let app_nav = cx.entity().clone();
            let page_content = match self.active_page {
                GpuiPage::Dashboard => render_dashboard(
                    &self.dashboard,
                    &session,
                    p,
                    move |_, cx| {
                        app_refresh.update(cx, |this, cx| this.load_dashboard(cx));
                    },
                    move |section, _, cx| {
                        app_nav.update(cx, |this, cx| {
                            this.active_page = match section {
                                "tasks" => GpuiPage::Tasks,
                                "deals" => GpuiPage::Deals,
                                "payments" => GpuiPage::Payments,
                                "clients" => GpuiPage::Clients,
                                _ => GpuiPage::Dashboard,
                            };
                            cx.notify();
                        });
                    },
                )
                .into_any_element(),
                other => div()
                    .w_full()
                    .p(px(20.0))
                    .rounded(px(14.0))
                    .bg(p.bg_card())
                    .border_1()
                    .border_color(p.border_card())
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_bright())
                            .child(SharedString::from(other.title().to_string())),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(p.text_muted())
                            .child("Stage 1 covers TitleBar, Backdrop, Login, Sidebar, Dashboard & Settings. Remaining CRM modules follow in Stages 2–4."),
                    )
                    .into_any_element(),
            };

            div()
                .size_full()
                .p(px(18.0))
                .flex()
                .gap(px(18.0))
                .child(sidebar)
                .child(
                    div()
                        .id("shell-content-scroll")
                        .flex_1()
                        .min_w(px(0.0))
                        .h_full()
                        .overflow_y_scroll()
                        .px(px(6.0))
                        .child(page_content),
                )
                .into_any_element()
        } else {
            div()
                .size_full()
                .child(self.login.clone())
                .into_any_element()
        };

        div()
            .relative()
            .size_full()
            .font_family(FONT_FAMILY)
            .bg(p.bg_root())
            .text_color(p.text_primary())
            .child(
                img(backdrop_image(p.light))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Fill),
            )
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(title_bar)
                    .child(div().flex_1().min_h(px(0.0)).relative().child(body)),
            )
            .when(self.settings_open, |el| {
                el.child(self.settings_popover(&initials, cx))
            })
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

        let splash_bounds = Bounds::centered(None, size(px(SPLASH_W), px(SPLASH_H)), cx);
        let settings_clone = settings.clone();
        let rt_clone = rt.clone();
        let splash_task = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(splash_bounds)),
                window_decorations: Some(WindowDecorations::Client),
                titlebar: Some(TitlebarOptions {
                    title: Some("Corevia".into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                is_resizable: false,
                focus: true,
                show: true,
                ..Default::default()
            },
            move |_, cx| {
                cx.new(|_| {
                    SplashView::new(palette, move |splash_window, cx| {
                        let splash_handle = splash_window.window_handle();
                        let main_bounds =
                            Bounds::centered(None, size(px(1280.0), px(820.0)), cx);
                        let settings_main = settings_clone.clone();
                        let rt_main = rt_clone.clone();
                        let open_main = cx.open_window(
                            WindowOptions {
                                window_bounds: Some(WindowBounds::Windowed(main_bounds)),
                                window_decorations: Some(WindowDecorations::Client),
                                titlebar: Some(TitlebarOptions {
                                    title: Some("Corevia".into()),
                                    appears_transparent: true,
                                    traffic_light_position: None,
                                }),
                                focus: true,
                                show: true,
                                ..Default::default()
                            },
                            move |_, cx| {
                                cx.new(|cx| {
                                    CoreviaGpuiApp::new(
                                        rt_main,
                                        settings_main,
                                        palette,
                                        on_restart,
                                        cx,
                                    )
                                })
                            },
                        );
                        cx.spawn(async move |cx| match open_main.await {
                            Ok(main_handle) => {
                                let _ = main_handle.update(cx, |_, window, _| {
                                    window.activate_window();
                                });
                                let _ = splash_handle.update(cx, |_, window, _| {
                                    window.remove_window();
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
                    })
                })
            },
        );
        cx.spawn(async move |cx| match splash_task.await {
            Ok(handle) => {
                let _ = handle.update(cx, |_, window, _| {
                    window.activate_window();
                });
                let _ = cx.update(|cx| cx.activate(true));
            }
            Err(err) => {
                write_gpui_error_and_fallback(
                    &format!("GPUI splash open_window failed: {err:#}\n"),
                    on_restart,
                );
                let _ = cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}
