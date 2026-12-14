//! Experimental GPU-accelerated GPUI shell for Corevia Client (`gpui 0.3`).
//!
//! Launched from `corevia-gui` when `AppSettings::experimental_gpui` is `true`,
//! sharing `corevia-core` (settings, i18n, credentials) and `corevia-api` (`native-tls` client),
//! with a one-click switch back to Classic Iced UI + clean process restart.

use corevia_api::ApiClient;
use corevia_core::i18n::{self, Language};
use corevia_core::settings::AppSettings;
use gpui::{
    div, px, rgb, size, App, AppContext, Bounds, Context, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window, WindowBounds,
    WindowOptions,
};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GpuiPage {
    Dashboard,
    Deals,
    Tasks,
    Clients,
    Documents,
    Assistant,
    Settings,
}

impl GpuiPage {
    const ALL: [Self; 7] = [
        Self::Dashboard,
        Self::Deals,
        Self::Tasks,
        Self::Clients,
        Self::Documents,
        Self::Assistant,
        Self::Settings,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Dashboard => i18n::t("common.dashboard"),
            Self::Deals => i18n::t("common.deals"),
            Self::Tasks => i18n::t("common.tasks"),
            Self::Clients => i18n::t("common.clients"),
            Self::Documents => i18n::t("common.documents"),
            Self::Assistant => i18n::t("notifications.ai_assistant"),
            Self::Settings => i18n::t("common.settings"),
        }
    }
}

struct CoreviaGpuiApp {
    page: GpuiPage,
    settings: AppSettings,
    server_status: Arc<Mutex<String>>,
    on_restart: fn(),
}

impl CoreviaGpuiApp {
    fn new(settings: AppSettings, on_restart: fn()) -> Self {
        let server_status = Arc::new(Mutex::new("Checking...".to_string()));
        let status_clone = server_status.clone();
        let url = settings.resolved_server_url();

        std::thread::Builder::new()
            .name("gpui-health".to_string())
            .spawn(move || {
                let text = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt.block_on(async move {
                        match ApiClient::new(url) {
                            Ok(client) => match client.server_version().await {
                                Ok(ver) => format!("Online (v{ver})"),
                                Err(err) => format!("Offline ({err})"),
                            },
                            Err(err) => format!("Error ({err})"),
                        }
                    }),
                    Err(err) => format!("Runtime error ({err})"),
                };
                if let Ok(mut guard) = status_clone.lock() {
                    *guard = text;
                }
            })
            .ok();

        Self {
            page: GpuiPage::Dashboard,
            settings,
            server_status,
            on_restart,
        }
    }

    fn switch_to_classic_and_restart(&mut self, cx: &mut Context<Self>) {
        self.settings.experimental_gpui = false;
        self.settings.save();
        (self.on_restart)();
        cx.quit();
    }

    fn current_server_status(&self) -> String {
        self.server_status
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "Unknown".to_string())
    }

    fn nav_button(
        &self,
        page: GpuiPage,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let active = self.page == page;
        let label: SharedString = page.title().into();
        let id: SharedString = format!("gpui-nav-{:?}", page).into();

        div()
            .id(id)
            .px_3()
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .bg(if active { rgb(0x2b1d18) } else { rgb(0x181615) })
            .border_1()
            .border_color(if active { rgb(0xd97757) } else { rgb(0x262220) })
            .text_color(if active { rgb(0xf7d8cc) } else { rgb(0xb5a8a0) })
            .hover(|s| s.bg(rgb(0x211d1b)))
            .text_sm()
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.page = page;
                cx.notify();
            }))
    }

    fn kpi_card(title: &str, value: impl Into<SharedString>, accent: u32) -> impl IntoElement {
        let title: SharedString = title.to_string().into();
        let value: SharedString = value.into();
        div()
            .flex_1()
            .p_4()
            .rounded_xl()
            .bg(rgb(0x181615))
            .border_1()
            .border_color(rgb(0x2c2826))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(0x857972))
                    .child(title),
            )
            .child(
                div()
                    .text_base()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(accent))
                    .child(value),
            )
    }
}

impl Render for CoreviaGpuiApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status_text = self.current_server_status();
        let is_online = status_text.starts_with("Online");
        let server_url = self.settings.resolved_server_url();
        let classic_label: SharedString = i18n::t("settings.experimental_ui_classic").into();
        let page_title: SharedString = self.page.title().into();
        let mut nav_items = Vec::with_capacity(GpuiPage::ALL.len());
        for p in GpuiPage::ALL {
            nav_items.push(self.nav_button(p, cx));
        }

        let sidebar = div()
            .w(px(244.0))
            .h_full()
            .p_4()
            .bg(rgb(0x181615))
            .border_r_1()
            .border_color(rgb(0x2c2826))
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .pb_3()
                            .mb_2()
                            .border_b_1()
                            .border_color(rgb(0x2c2826))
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
                                            .w(px(30.0))
                                            .h(px(30.0))
                                            .rounded_lg()
                                            .bg(rgb(0x2b1d18))
                                            .border_1()
                                            .border_color(rgb(0xd97757))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_color(rgb(0xd97757))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .child("C"),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(rgb(0xf5f0ec))
                                            .child("Corevia"),
                                    ),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(rgb(0x2b1d18))
                                    .text_xs()
                                    .text_color(rgb(0xd97757))
                                    .child("GPUI"),
                            ),
                    )
                    .children(nav_items),
            )
            .child(
                div()
                    .id("gpui-switch-classic-sidebar")
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .cursor_pointer()
                    .bg(rgb(0xd97757))
                    .hover(|s| s.bg(rgb(0xe88c6d)))
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(0x111010))
                    .flex()
                    .justify_center()
                    .child(classic_label.clone())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.switch_to_classic_and_restart(cx);
                    })),
            );

        let header = div()
            .pb_4()
            .border_b_1()
            .border_color(rgb(0x2c2826))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgb(0xf5f0ec))
                            .child(page_title),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x857972))
                            .child(SharedString::from(format!("Backend: {server_url}"))),
                    ),
            )
            .child(
                div()
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .bg(if is_online { rgb(0x1b2a22) } else { rgb(0x291318) })
                    .border_1()
                    .border_color(if is_online { rgb(0x8faf9a) } else { rgb(0xc4494f) })
                    .text_xs()
                    .text_color(if is_online { rgb(0x8faf9a) } else { rgb(0xfda4af) })
                    .child(SharedString::from(status_text.clone())),
            );

        let body = match self.page {
            GpuiPage::Dashboard => div()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .child(Self::kpi_card("Render Engine", "GPUI 0.3 (GPU)", 0xd97757))
                        .child(Self::kpi_card(
                            "Server Connection",
                            status_text,
                            if is_online { 0x8faf9a } else { 0xfda4af },
                        ))
                        .child(Self::kpi_card(
                            "Language",
                            self.settings.language.to_uppercase(),
                            0x7fa8d1,
                        )),
                )
                .child(
                    div()
                        .p_5()
                        .rounded_xl()
                        .bg(rgb(0x181615))
                        .border_1()
                        .border_color(rgb(0x2c2826))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_base()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(0xf5f0ec))
                                .child("Experimental GPUI Shell Active"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(0xb5a8a0))
                                .child("Corevia Core, i18n, and native-tls API layers are active under GPUI. Full CRM modules are being ported incrementally; you can switch back to Classic UI (Iced) at any time from the sidebar or Settings."),
                        ),
                ),
            GpuiPage::Settings => div()
                .p_5()
                .rounded_xl()
                .bg(rgb(0x181615))
                .border_1()
                .border_color(rgb(0x2c2826))
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_base()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(0xf5f0ec))
                        .child(SharedString::from(i18n::t("settings.experimental_ui"))),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(0xb5a8a0))
                        .child(SharedString::from(format!(
                            "Server: {server_url}  |  Theme: {}  |  Language: {}",
                            self.settings.theme, self.settings.language
                        ))),
                )
                .child(
                    div()
                        .id("gpui-switch-classic-settings")
                        .w(px(280.0))
                        .px_4()
                        .py_2()
                        .rounded_lg()
                        .cursor_pointer()
                        .bg(rgb(0xd97757))
                        .hover(|s| s.bg(rgb(0xe88c6d)))
                        .text_sm()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(rgb(0x111010))
                        .flex()
                        .justify_center()
                        .child(classic_label)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.switch_to_classic_and_restart(cx);
                        })),
                ),
            other => div()
                .p_5()
                .rounded_xl()
                .bg(rgb(0x181615))
                .border_1()
                .border_color(rgb(0x2c2826))
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_base()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(0xf5f0ec))
                        .child(SharedString::from(format!("{} (GPUI Preview)", other.title()))),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(0xb5a8a0))
                        .child("This module is currently available in full inside Classic UI (Iced). Use the button in the bottom-left sidebar to switch back and restart."),
                ),
        };

        div()
            .size_full()
            .bg(rgb(0x111010))
            .text_color(rgb(0xf5f0ec))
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
                    .child(header)
                    .child(body),
            )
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

/// Launches the experimental GPUI desktop shell, blocking until exit.
pub fn run(on_restart: fn()) {
    let settings = AppSettings::load_or_create();
    i18n::set(Language::from_str(&settings.language).unwrap_or(Language::En));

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
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1280.0), px(820.0)), cx);
        let settings_clone = settings.clone();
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
            move |_, cx| cx.new(|_| CoreviaGpuiApp::new(settings_clone, on_restart)),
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
