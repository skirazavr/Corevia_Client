//! 1-to-1 GPUI Login view wired to `corevia_api::ApiClient::login`, saved OS
//! credentials, theme/language switchers, and Classic Iced fallback.

use crate::components::text_input::{TextInput, TextInputEvent};
use crate::theme::{Palette, FONT_FAMILY};
use corevia_core::credentials;
use corevia_core::i18n::{self, Language};
use gpui::{
    div, px, AppContext, Context, Entity, EventEmitter, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window,
};

#[derive(Debug, Clone)]
pub enum LoginEvent {
    Submit {
        username: String,
        password: String,
        remember_me: bool,
    },
    ToggleTheme,
    SetLanguage(Language),
    SwitchClassic,
}

pub struct LoginView {
    username_input: Entity<TextInput>,
    password_input: Entity<TextInput>,
    remember_me: bool,
    pub busy: bool,
    pub error: String,
    pub server_url: String,
    pub server_status: String,
    palette: Palette,
}

impl EventEmitter<LoginEvent> for LoginView {}

impl LoginView {
    pub fn new(
        server_url: String,
        server_status: String,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Self {
        let saved = credentials::load();
        let (init_user, init_pass, remember_me) = match saved {
            Some(c) => (c.username, c.password, true),
            None => (String::new(), String::new(), false),
        };

        let username_input = cx.new(|cx| {
            TextInput::new("login.username", init_user, false, palette, cx)
        });
        let password_input = cx.new(|cx| {
            TextInput::new("login.password", init_pass, true, palette, cx)
        });

        let pass_for_tab = password_input.clone();
        cx.subscribe(&username_input, move |this, _, event, cx| match event {
            TextInputEvent::Changed(_) => {
                if !this.error.is_empty() {
                    this.error.clear();
                    cx.notify();
                }
            }
            TextInputEvent::Tab => {
                let fh = pass_for_tab.read(cx).focus_handle(cx);
                cx.defer(move |cx| {
                    let _ = cx;
                });
                let _ = fh;
            }
            TextInputEvent::Submit => {
                this.submit(cx);
            }
        })
        .detach();

        cx.subscribe(&password_input, |this, _, event, cx| match event {
            TextInputEvent::Changed(_) => {
                if !this.error.is_empty() {
                    this.error.clear();
                    cx.notify();
                }
            }
            TextInputEvent::Submit => {
                this.submit(cx);
            }
            TextInputEvent::Tab => {}
        })
        .detach();

        Self {
            username_input,
            password_input,
            remember_me,
            busy: false,
            error: String::new(),
            server_url,
            server_status,
            palette,
        }
    }

    pub fn set_palette(&mut self, palette: Palette, cx: &mut Context<Self>) {
        self.palette = palette;
        self.username_input
            .update(cx, |inp, cx| {
                inp.set_palette(palette);
                cx.notify();
            });
        self.password_input
            .update(cx, |inp, cx| {
                inp.set_palette(palette);
                cx.notify();
            });
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let username = self.username_input.read(cx).value().trim().to_string();
        let password = self.password_input.read(cx).value().to_string();
        if username.is_empty() || password.is_empty() {
            self.error = i18n::t("client.enter_both_username_and_password").to_string();
            cx.notify();
            return;
        }
        self.busy = true;
        self.error.clear();
        cx.emit(LoginEvent::Submit {
            username,
            password,
            remember_me: self.remember_me,
        });
        cx.notify();
    }
}

impl Render for LoginView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let current_lang = i18n::current();
        let is_online = self.server_status.starts_with("Online");

        let lang_pill = |lang: Language, code: &'static str| {
            let active = current_lang == lang;
            div()
                .id(SharedString::from(format!("login-lang-{code}")))
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .bg(if active { p.accent() } else { p.bg_surface() })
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
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(LoginEvent::SetLanguage(lang));
                }))
        };

        let top_bar = div()
            .w_full()
            .px_6()
            .py_4()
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
                            .child(SharedString::from(format!(
                                "{} • {}",
                                self.server_url, self.server_status
                            ))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(lang_pill(Language::En, "EN"))
                    .child(lang_pill(Language::Ru, "RU"))
                    .child(lang_pill(Language::Be, "BE"))
                    .child(
                        div()
                            .id("login-theme-toggle")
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
                            .child(if p.light { "Dark" } else { "Light" })
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.emit(LoginEvent::ToggleTheme);
                            })),
                    )
                    .child(
                        div()
                            .id("login-classic-ui")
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
                            .child(SharedString::from(
                                i18n::t("settings.experimental_ui_classic").to_string(),
                            ))
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.emit(LoginEvent::SwitchClassic);
                            })),
                    ),
            );

        let focus_pass = self.password_input.read(cx).focus_handle(cx);
        let focus_user = self.username_input.read(cx).focus_handle(cx);
        let _ = (window, focus_pass, focus_user);

        let mut card = div()
            .w(px(440.0))
            .p_7()
            .rounded_2xl()
            .bg(p.bg_surface())
            .border_1()
            .border_color(p.border_strong())
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .w(px(42.0))
                                    .h(px(42.0))
                                    .rounded_xl()
                                    .bg(p.accent_soft())
                                    .border_1()
                                    .border_color(p.accent())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xl()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(p.accent())
                                    .child("C"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_2xl()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(p.text_primary())
                                            .child("Corevia"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_muted())
                                            .child(SharedString::from(
                                                i18n::t("login.sign_in").to_string(),
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(p.accent_soft())
                            .border_1()
                            .border_color(p.accent())
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(p.accent())
                            .child("GPUI"),
                    ),
            )
            .child(div().h(px(1.0)).w_full().bg(p.border()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(p.text_secondary())
                            .child(SharedString::from(i18n::t("login.username").to_string())),
                    )
                    .child(self.username_input.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(p.text_secondary())
                            .child(SharedString::from(i18n::t("login.password").to_string())),
                    )
                    .child(self.password_input.clone()),
            )
            .child(
                div()
                    .id("login-remember-row")
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .child(
                        div()
                            .w(px(18.0))
                            .h(px(18.0))
                            .rounded_sm()
                            .bg(if self.remember_me {
                                p.accent()
                            } else {
                                p.bg_input()
                            })
                            .border_1()
                            .border_color(if self.remember_me {
                                p.accent()
                            } else {
                                p.border_strong()
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(p.btn_primary_fg())
                            .child(if self.remember_me { "✓" } else { "" }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary())
                            .child(SharedString::from(
                                i18n::t("login.remember_me").to_string(),
                            )),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.remember_me = !this.remember_me;
                        cx.notify();
                    })),
            );

        if !self.error.is_empty() {
            card = card.child(
                div()
                    .p_3()
                    .rounded_lg()
                    .bg(p.danger_soft())
                    .border_1()
                    .border_color(p.danger())
                    .text_xs()
                    .text_color(p.danger())
                    .child(SharedString::from(self.error.clone())),
            );
        }

        let submit_label: SharedString = if self.busy {
            i18n::t("login.signing_in")
        } else {
            i18n::t("login.sign_in")
        }
        .to_string()
        .into();

        card = card.child(
            div()
                .id("login-submit-btn")
                .h(px(46.0))
                .rounded_lg()
                .cursor_pointer()
                .bg(if self.busy {
                    p.bg_surface2()
                } else {
                    p.accent()
                })
                .hover(|s| {
                    if self.busy {
                        s
                    } else {
                        s.bg(p.accent_hover())
                    }
                })
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(if self.busy {
                    p.text_muted()
                } else {
                    p.btn_primary_fg()
                })
                .child(submit_label)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.submit(cx);
                })),
        );

        div()
            .size_full()
            .font_family(FONT_FAMILY)
            .bg(p.bg_root())
            .text_color(p.text_primary())
            .flex()
            .flex_col()
            .child(top_bar)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p_6()
                    .child(card),
            )
    }
}
