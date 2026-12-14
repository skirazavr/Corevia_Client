//! 1-to-1 GPUI Login view matching `crates/gui/src/views/login.rs`:
//! animated `FoxMascot` hero + `420 px` `login_card`, boot fade-in, smooth eye/blush
//! animations, glow/card shadows, and bottom-left version footer.

use crate::components::mascot::{fox_mascot, FoxMascotProps, MascotMood};
use crate::components::text_input::{TextInput, TextInputEvent};
use crate::theme::{ease_out_cubic, faded, lerp, spaced, Palette, FONT_FAMILY};
use corevia_core::credentials;
use corevia_core::i18n;
use gpui::{
    div, prelude::FluentBuilder, px, AppContext, Context, Entity, EventEmitter, Focusable,
    FontWeight, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window,
};
use std::time::Instant;

#[derive(Debug, Clone)]
pub enum LoginEvent {
    Submit {
        username: String,
        password: String,
        remember_me: bool,
    },
}

pub struct LoginView {
    username_input: Entity<TextInput>,
    password_input: Entity<TextInput>,
    remember_me: bool,
    pub busy: bool,
    pub error: String,
    palette: Palette,
    born_at: Instant,
    last_tick: Instant,
    left_closed: f32,
    right_closed: f32,
    shy: f32,
    alert: f32,
}

impl EventEmitter<LoginEvent> for LoginView {}

impl LoginView {
    pub fn new(palette: Palette, cx: &mut Context<Self>) -> Self {
        let saved = credentials::load();
        let (init_user, init_pass, remember_me) = match saved {
            Some(c) => (c.username, c.password, true),
            None => (String::new(), String::new(), false),
        };

        let username_input =
            cx.new(|cx| TextInput::new("login.enter_your_username", init_user, false, palette, cx));
        let password_input = cx.new(|cx| {
            TextInput::new("common.enter_your_password", init_pass, true, palette, cx)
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
                let _ = pass_for_tab.read(cx).focus_handle(cx);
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

        let now = Instant::now();
        Self {
            username_input,
            password_input,
            remember_me,
            busy: false,
            error: String::new(),
            palette,
            born_at: now,
            last_tick: now,
            left_closed: 0.0,
            right_closed: 0.0,
            shy: 0.0,
            alert: 0.0,
        }
    }

    pub fn set_palette(&mut self, palette: Palette, cx: &mut Context<Self>) {
        self.palette = palette;
        self.username_input.update(cx, |inp, cx| {
            inp.set_palette(palette);
            cx.notify();
        });
        self.password_input.update(cx, |inp, cx| {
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
        let now = Instant::now();
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .min(0.05);
        self.last_tick = now;
        let time_s = now.saturating_duration_since(self.born_at).as_secs_f32();
        let k = ease_out_cubic((time_s / 0.38).clamp(0.0, 1.0));

        let p = self.palette;
        let viewport_w = f32::from(window.viewport_size().width);
        let wide = viewport_w >= 940.0;

        let username_val = self.username_input.read(cx).value().to_string();
        let pass_inp = self.password_input.read(cx);
        let pass_focused = pass_inp.is_focused(window);
        let pass_revealed = pass_inp.is_revealed();
        let user_progress = (username_val.chars().count().min(20) as f32) / 20.0;

        let mood = if !self.error.is_empty() {
            MascotMood::Alert
        } else if pass_focused {
            if pass_revealed {
                MascotMood::Peeking
            } else {
                MascotMood::CoveringEyes
            }
        } else if !username_val.is_empty() {
            MascotMood::LookingAtUser
        } else {
            MascotMood::Idle
        };

        let target_left = match mood {
            MascotMood::CoveringEyes => 1.0,
            _ => 0.0,
        };
        let target_right = match mood {
            MascotMood::CoveringEyes | MascotMood::Peeking => 1.0,
            _ => 0.0,
        };
        let target_shy = match mood {
            MascotMood::CoveringEyes | MascotMood::Peeking => 1.0,
            _ => 0.0,
        };
        let target_alert = if matches!(mood, MascotMood::Alert) {
            1.0
        } else {
            0.0
        };

        let smooth = 1.0 - (-dt * 14.0).exp();
        self.left_closed = lerp(self.left_closed, target_left, smooth);
        self.right_closed = lerp(self.right_closed, target_right, smooth);
        self.shy = lerp(self.shy, target_shy, smooth);
        self.alert = lerp(self.alert, target_alert, smooth);

        window.request_animation_frame();

        let status_hint = match mood {
            MascotMood::CoveringEyes => i18n::t("login.not_peeking_your_password_is_safe"),
            MascotMood::Peeking => i18n::t("login.checking_password_before_signing_in"),
            MascotMood::Alert => i18n::t("login.check_your_username_or_password_and_try_again"),
            MascotMood::LookingAtUser => i18n::t("login.great_now_enter_your_password"),
            MascotMood::Idle => i18n::t("login.one_workspace_for_clients_deals_and_tasks"),
        };

        let mascot_hero = div()
            .w(px(360.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .child(fox_mascot(
                FoxMascotProps {
                    mood,
                    time_s,
                    user_progress,
                    left_closed: self.left_closed,
                    right_closed: self.right_closed,
                    shy: self.shy,
                    alert: self.alert,
                    fade: k,
                    light: p.light,
                },
                320.0,
                290.0,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(22.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(faded(p.text_bright(), k))
                            .child(SharedString::from(spaced("COREVIA", 2.8, 22.0))),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::LIGHT)
                            .text_color(faded(p.text_muted(), k))
                            .text_center()
                            .child(SharedString::from(status_hint.to_string())),
                    ),
            );

        let submit_label = if self.busy {
            i18n::t("login.signing_in")
        } else {
            i18n::t("login.sign_in")
        };

        let card_w = (viewport_w - 40.0).clamp(300.0, 420.0);
        let card_shadow = if p.light {
            p.modal_shadow(k)
        } else {
            p.card_shadow(k)
        };
        let mut card = div()
            .w(px(card_w))
            .p(px(30.0))
            .rounded(px(18.0))
            .bg(faded(p.bg_card(), k))
            .border_1()
            .border_color(faded(p.border_login_card(), k))
            .shadow(card_shadow)
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(21.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(faded(p.text_primary(), k))
                            .child(SharedString::from(i18n::t("login.sign_in").to_string())),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::LIGHT)
                            .text_color(faded(p.text_muted(), k))
                            .child(SharedString::from(
                                i18n::t("login.enter_your_account_credentials").to_string(),
                            )),
                    ),
            )
            .child(div().w_full().h(px(1.0)).bg(faded(p.border_subtle(), k)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(16.0))
                            .flex()
                            .items_center()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(faded(p.text_label(), k))
                            .child(SharedString::from(i18n::t("login.username").to_string())),
                    )
                    .child(div().h(px(7.0)))
                    .child(self.username_input.clone())
                    .child(div().h(px(16.0)))
                    .child(
                        div()
                            .h(px(16.0))
                            .flex()
                            .items_center()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(faded(p.text_label(), k))
                            .child(SharedString::from(i18n::t("login.password").to_string())),
                    )
                    .child(div().h(px(7.0)))
                    .child(self.password_input.clone()),
            )
            .child(
                div()
                    .id("remember-me-row")
                    .py(px(2.0))
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.remember_me = !this.remember_me;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(18.0))
                            .h(px(18.0))
                            .rounded(px(5.0))
                            .bg(faded(
                                if self.remember_me {
                                    p.accent()
                                } else {
                                    p.rgba(0xffffff0c)
                                },
                                k,
                            ))
                            .border_1()
                            .border_color(faded(
                                if self.remember_me {
                                    p.accent()
                                } else {
                                    p.rgba(0xffffff2e)
                                },
                                k,
                            ))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(faded(p.c(0x1a1d21), k))
                            .child(if self.remember_me { "✓" } else { "" }),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(faded(p.text_secondary(), k))
                            .child(SharedString::from(
                                i18n::t("login.remember_me").to_string(),
                            )),
                    ),
            );

        if !self.error.is_empty() {
            card = card.child(
                div()
                    .w_full()
                    .py(px(11.0))
                    .px(px(12.0))
                    .rounded(px(11.0))
                    .bg(faded(p.c(0x241c1b), k))
                    .border_1()
                    .border_color(faded(p.c(0x654039), k))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(24.0))
                            .h(px(24.0))
                            .rounded(px(12.0))
                            .bg(faded(p.c(0x51312b), k))
                            .border_1()
                            .border_color(faded(p.c(0xa35b50), k))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(faded(p.c(0xedaa92), k))
                            .child("!"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(faded(p.c(0xe9b09d), k))
                            .child(SharedString::from(self.error.clone())),
                    ),
            );
        }

        let submit_bg = faded(if self.busy { p.c(0x6b5d56) } else { p.accent() }, k);
        let submit_hover = faded(p.accent_hover(), k);
        let submit_shadows = if self.busy {
            Vec::new()
        } else {
            p.submit_glow_shadow(k)
        };
        card = card.child(
            div()
                .id("login-submit-btn")
                .w_full()
                .h(px(48.0))
                .rounded(px(12.0))
                .bg(submit_bg)
                .shadow(submit_shadows)
                .when(!self.busy, |el| el.hover(move |s| s.bg(submit_hover)))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(faded(p.accent_fg(), k))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.submit(cx);
                }))
                .child(SharedString::from(submit_label.to_string())),
        );

        let gap = ((viewport_w - 820.0) * 0.14).clamp(32.0, 84.0);
        let center_row = if wide {
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(gap))
                .child(mascot_hero)
                .child(card)
        } else {
            div().flex().items_center().justify_center().child(card)
        };

        div()
            .relative()
            .size_full()
            .font_family(FONT_FAMILY)
            .flex()
            .items_center()
            .justify_center()
            .child(center_row)
            .child(
                div()
                    .absolute()
                    .left(px(18.0))
                    .bottom(px(12.0))
                    .text_size(px(10.0))
                    .text_color(faded(p.c(0x6e7276), k))
                    .child(SharedString::from(format!("v{}", env!("CARGO_PKG_VERSION")))),
            )
    }
}
