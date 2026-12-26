//! Login view, animated fox mascot canvas, and rate-limit lockout timer.
//!
//! Renders the sign-in screen with username/password inputs, a password
//! visibility toggle, "Remember me" credential persistence via
//! `corevia_core::credentials`, per-username rate-limit countdowns, and a
//! responsive side-by-side `FoxMascot` hero whose eyes, blush, and mood
//! react strictly to `Login::password_focused`, `Login::show_password`, and
//! `Login::error`. Also exposes `splash_mascot` for reuse by `views::splash`.

use crate::components::mascot::{FoxMascot, MascotMood};
use crate::theme::{
    at, card_shadow, faded, is_light, label, modal_shadow, rgb, rgba, FONT, FONT_BOLD, FONT_LIGHT,
    FONT_MEDIUM, FONT_SEMIBOLD,
};
use crate::Message;
use iced::alignment::{Horizontal, Vertical};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, Path, Stroke};
use iced::widget::text::LineHeight;
use crate::i18n::text;
use iced::widget::{button, column, container, mouse_area, row, space, stack, text_input};
use iced::{
    Animation, Background, Border, Color, Element, Length, Padding, Point, Rectangle, Renderer,
    Shadow, Size, Theme, Vector,
};
use std::time::{Duration, Instant};

/// Widget ID for the username input field (used for focus management).
pub const USERNAME_ID: &str = "login-username";
/// Widget ID for the password input field (queried for mascot eye-covering focus).
pub const PASSWORD_ID: &str = "login-password";

/// State for the login screen, credentials inputs, lockout tracking, and mascot animations.
pub struct Login {
    /// Current username text.
    pub username: String,
    /// Current password text.
    pub password: String,
    /// Optional 2FA TOTP or recovery code shown when the server requests MFA.
    pub totp_code: String,
    /// `true` after credentials succeed and the server replies with `mfaRequired: true`.
    pub mfa_required: bool,
    /// Whether credentials should be persisted via OS-native secure storage on login.
    pub remember_me: bool,
    pub biometric_available: bool,
    pub biometric_busy: bool,
    pub passkey_available: bool,
    pub passkey_busy: bool,
    /// Whether the password input is currently revealed in plaintext.
    pub show_password: bool,
    /// Whether the password input currently holds keyboard focus (`operation::is_focused`).
    pub password_focused: bool,
    /// Enabled public OIDC/SSO providers offered on the login screen.
    pub oidc_providers: Vec<corevia_core::flexibility::OidcProviderEntry>,
    /// Localized authentication or lockout error message shown in the banner.
    pub error: String,
    /// Whether a login HTTP request is currently in flight.
    pub busy: bool,
    /// Whether the cursor is hovering over the password visibility eye toggle.
    pub eye_hover: bool,
    /// Instant until which sign-in attempts for `Self::locked_username` are blocked.
    pub locked_until: Option<Instant>,
    locked_username: String,
    born_at: Instant,
    boot: Animation<bool>,
    intro: Animation<bool>,
    error_anim: Animation<bool>,
    left_eye_closed: Animation<bool>,
    right_eye_closed: Animation<bool>,
    shy_anim: Animation<bool>,
    alert_anim: Animation<bool>,
}

/// Structured error returned by the authentication request handler.
#[derive(Debug, Clone)]
pub struct LoginFailure {
    /// Human-readable localized error description.
    pub message: String,
    /// Optional server-enforced rate-limit cooldown in seconds.
    pub retry_after_secs: Option<u64>,
    /// `true` when the server requests a 2FA TOTP or recovery code.
    pub mfa_required: bool,
}

use crate::components::animation::{anim_in_out, anim_out};

/// Creates a fade/reveal `Animation<bool>` with a `ms`-millisecond duration.
fn anim(ms: u64) -> Animation<bool> {
    anim_out(false, ms)
}

/// Formats remaining lockout seconds as `H:MM:SS` or `MM:SS`.
fn format_wait(total_secs: u64) -> String {
    if total_secs >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            total_secs / 3600,
            (total_secs % 3600) / 60,
            total_secs % 60
        )
    } else {
        format!("{:02}:{:02}", total_secs / 60, total_secs % 60)
    }
}

/// Builds the localized rate-limit lockout error banner string for `secs` remaining.
fn lock_text(secs: u64) -> String {
    format!(
        "{} {}", crate::i18n::t("login.too_many_failed_login_attempts_please_try_again"),
        format_wait(secs)
    )
}

/// Rounds a remaining `Duration` up to the nearest whole second.
fn ceil_secs(left: Duration) -> u64 {
    left.as_secs() + u64::from(left.subsec_nanos() > 0)
}

impl Login {
    /// Initializes `Login` by pre-filling any credentials saved in OS secure storage.
    pub fn new() -> Self {
        let saved = corevia_core::credentials::load();
        let (username, password, remember_me) = match saved {
            Some(c) => (c.username, c.password, true),
            None => (String::new(), String::new(), false),
        };
        Self {
            username,
            password,
            totp_code: String::new(),
            mfa_required: false,
            remember_me,
            biometric_available: false,
            biometric_busy: false,
            passkey_available: corevia_core::webauthn::is_available(),
            passkey_busy: false,
            show_password: false,
            password_focused: false,
            oidc_providers: Vec::new(),
            error: String::new(),
            busy: false,
            eye_hover: false,
            locked_until: None,
            locked_username: String::new(),
            born_at: Instant::now(),
            boot: anim(600),
            intro: anim(750),
            error_anim: anim(220),
            left_eye_closed: anim_in_out(false, 360),
            right_eye_closed: anim_in_out(false, 360),
            shy_anim: anim_in_out(false, 400),
            alert_anim: anim(220),
        }
    }

    /// Starts the login screen entrance animations and records the mascot clock origin.
    pub fn start(&mut self, now: Instant) {
        self.born_at = now;
        self.boot.go_mut(true, now);
        self.intro.go_mut(true, now);
    }

    /// Synchronizes mascot eye-closure, shy blush, and alert states with current
    /// password focus, password visibility, and error state.
    pub fn sync_mascot(&mut self, now: Instant) {
        let has_error = !self.error.is_empty();
        let pwd_active = self.password_focused;
        let close_left = !has_error && pwd_active;
        let close_right = !has_error && pwd_active && !self.show_password;
        let shy = !has_error && pwd_active && !self.show_password;

        self.left_eye_closed.go_mut(close_left, now);
        self.right_eye_closed.go_mut(close_right, now);
        self.shy_anim.go_mut(shy, now);
        self.alert_anim.go_mut(has_error, now);
    }

    /// Sets the login error banner text, triggers its reveal animation, and updates the mascot.
    pub fn set_error(&mut self, text: impl Into<String>, now: Instant) {
        self.error = text.into();
        self.error_anim.go_mut(!self.error.is_empty(), now);
        self.sync_mascot(now);
    }

    /// Returns `true` if the trimmed, lowercased username matches the locked account.
    fn locked_user_is_current(&self) -> bool {
        self.username.trim().to_lowercase() == self.locked_username
    }

    /// Activates a rate-limit lockout for `secs` seconds bound to the current username.
    pub fn lock(&mut self, secs: u64, now: Instant) {
        self.locked_until = Some(now + Duration::from_secs(secs));
        self.locked_username = self.username.trim().to_lowercase();
        self.set_error(lock_text(secs), now);
    }

    /// Clears any active rate-limit lockout deadline and username.
    pub fn clear_lock(&mut self) {
        self.locked_until = None;
        self.locked_username.clear();
    }

    /// Returns the remaining lockout seconds if the current username is still locked.
    pub fn lock_remaining(&self, now: Instant) -> Option<u64> {
        let until = self.locked_until?;

        if !self.locked_user_is_current() {
            return None;
        }

        let secs = ceil_secs(until.checked_duration_since(now)?);

        (secs > 0).then_some(secs)
    }

    /// Advances the lockout countdown on animation ticks and clears the banner once expired.
    pub fn tick_lock(&mut self, now: Instant) {
        let Some(until) = self.locked_until else {
            return;
        };

        let shown = self.locked_user_is_current();

        match until.checked_duration_since(now).map(ceil_secs) {
            Some(secs) if secs > 0 => {
                if shown {
                    self.error = lock_text(secs);
                }
            }
            _ => {
                self.clear_lock();

                if shown {
                    self.set_error("", now);
                }
            }
        }
    }

    /// Returns `true` while any login screen or mascot transition animation is running.
    pub fn animating(&self, now: Instant) -> bool {
        self.boot.is_animating(now)
            || self.intro.is_animating(now)
            || self.error_anim.is_animating(now)
            || self.left_eye_closed.is_animating(now)
            || self.right_eye_closed.is_animating(now)
            || self.shy_anim.is_animating(now)
            || self.alert_anim.is_animating(now)
    }
}

/// Canvas program drawing the password visibility eye icon (with diagonal slash when hidden).
struct Eye {
    hidden: bool,
    hover: bool,
    fade: f32,
}

impl canvas::Program<Message> for Eye {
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

        let tint = faded(
            if self.hover { rgb(0xd97757) } else { rgb(0x898d91) },
            self.fade,
        );

        let origin = Point::new((bounds.width - 19.0) / 2.0, (bounds.height - 13.0) / 2.0);
        let p = |x: f32, y: f32| Point::new(origin.x + x, origin.y + y);

        let outline = Path::new(|b| {
            b.move_to(p(1.0, 6.5));
            b.bezier_curve_to(p(4.0, 1.5), p(15.0, 1.5), p(18.0, 6.5));
            b.bezier_curve_to(p(15.0, 11.5), p(4.0, 11.5), p(1.0, 6.5));
            b.close();
        });

        frame.stroke(&outline, Stroke::default().with_width(1.5).with_color(tint));
        frame.fill(&Path::circle(p(9.5, 6.5), 2.4), tint);

        if self.hidden {
            frame.stroke(
                &Path::line(p(3.0, 1.0), p(16.0, 12.0)),
                Stroke::default()
                    .with_width(1.5)
                    .with_color(tint)
                    .with_line_cap(LineCap::Round),
            );
        }

        vec![frame.into_geometry()]
    }
}

/// Canvas program drawing a crisp minimalist fingerprint glyph for the Passkey sign-in button.
struct PasskeyGlyph {
    color: Color,
}

impl canvas::Program<Message> for PasskeyGlyph {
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
        let s = (bounds.width / 24.0).min(bounds.height / 24.0);
        let ox = (bounds.width - 24.0 * s) * 0.5;
        let oy = (bounds.height - 24.0 * s) * 0.5;
        let p = |x: f32, y: f32| Point::new(ox + x * s, oy + y * s);
        let stroke = Stroke::default()
            .with_width((2.0 * s).max(1.25))
            .with_color(self.color)
            .with_line_cap(LineCap::Round);

        // Outer top arch (Lucide fingerprint silhouette)
        let outer = Path::new(|b| {
            b.move_to(p(3.5, 13.5));
            b.bezier_curve_to(p(3.5, 7.8), p(7.2, 4.0), p(12.2, 4.0));
            b.bezier_curve_to(p(16.2, 4.0), p(19.2, 6.2), p(20.2, 9.6));
        });
        frame.stroke(&outer, stroke);

        // Outer lower-left dot
        frame.fill(&Path::circle(p(3.5, 16.5), (1.05 * s).max(0.8)), self.color);

        // Second arch (mid-outer)
        let mid_outer = Path::new(|b| {
            b.move_to(p(7.2, 11.8));
            b.bezier_curve_to(p(7.2, 15.6), p(6.9, 17.8), p(6.1, 19.6));
        });
        frame.stroke(&mid_outer, stroke);

        let mid_top = Path::new(|b| {
            b.move_to(p(9.6, 8.2));
            b.bezier_curve_to(p(13.6, 6.8), p(17.2, 9.2), p(17.4, 13.6));
            b.bezier_curve_to(p(17.5, 15.8), p(17.2, 17.4), p(16.6, 19.2));
        });
        frame.stroke(&mid_top, stroke);

        // Rightmost outer ridge
        let right_ridge = Path::new(|b| {
            b.move_to(p(20.6, 13.2));
            b.bezier_curve_to(p(20.7, 15.2), p(20.4, 16.8), p(19.8, 18.2));
        });
        frame.stroke(&right_ridge, stroke);

        // Inner center arch + stem
        let inner_left = Path::new(|b| {
            b.move_to(p(12.2, 11.0));
            b.bezier_curve_to(p(10.5, 11.2), p(10.2, 12.6), p(10.2, 14.4));
            b.bezier_curve_to(p(10.2, 15.4), p(10.0, 16.2), p(9.7, 17.0));
        });
        frame.stroke(&inner_left, stroke);

        let inner_right = Path::new(|b| {
            b.move_to(p(14.0, 12.6));
            b.bezier_curve_to(p(14.2, 15.4), p(13.9, 18.2), p(13.0, 20.4));
        });
        frame.stroke(&inner_right, stroke);

        // Lower accent dashes
        let bot_left = Path::new(|b| {
            b.move_to(p(9.2, 19.4));
            b.line_to(p(8.7, 20.6));
        });
        frame.stroke(&bot_left, stroke);

        let bot_right = Path::new(|b| {
            b.move_to(p(16.8, 17.8));
            b.line_to(p(16.3, 19.8));
        });
        frame.stroke(&bot_right, stroke);

        vec![frame.into_geometry()]
    }
}

/// Renders a styled login text input with optional secure masking and `Submit` on Enter.
fn plain_input<'a>(
    id: &'static str,
    value: &'a str,
    placeholder: &'a str,
    secure: bool,
    right_padding: f32,
    on_input: fn(String) -> Message,
    k: f32,
) -> Element<'a, Message> {
    text_input(placeholder, value)
        .id(id)
        .secure(secure)
        .on_input(on_input)
        .on_submit(Message::Submit)
        .font(FONT)
        .size(12.5)
        .line_height(LineHeight::Absolute(18.0.into()))
        .padding(Padding {
            top: 14.0,
            bottom: 14.0,
            left: 14.0,
            right: right_padding,
        })
        .width(Length::Fill)
        .style(move |_, status| {
            let focused = matches!(status, text_input::Status::Focused { .. });
            let hovered = matches!(status, text_input::Status::Hovered);

            text_input::Style {
                background: Background::Color(faded(
                    if focused {
                        rgb(0x242629)
                    } else if hovered {
                        rgb(0x1f2226)
                    } else {
                        rgb(0x1a1d20)
                    },
                    k,
                )),
                border: crate::components::styles::field_border(
                    focused,
                    hovered,
                    rgba(0xffffff2c),
                    rgba(0xffffff1a),
                    if focused { 1.5 } else { 1.0 },
                    12.0,
                    k,
                ),
                icon: Color::TRANSPARENT,
                placeholder: faded(rgb(0x777c81), k),
                value: faded(rgb(0xf3f0ec), k),
                selection: rgba(0xd9775750),
            }
        })
        .into()
}

/// Builds the left-hand mascot column with live mood selection and localized status hint.
fn mascot_hero(s: &Login, now: Instant, k: f32) -> Element<'_, Message> {
    let mood = if !s.error.is_empty() {
        MascotMood::Alert
    } else if s.password_focused {
        if s.show_password {
            MascotMood::Peeking
        } else {
            MascotMood::CoveringEyes
        }
    } else if !s.username.is_empty() {
        MascotMood::LookingAtUser
    } else {
        MascotMood::Idle
    };

    let left_closed = s.left_eye_closed.interpolate(0.0, 1.0, now);
    let right_closed = s.right_eye_closed.interpolate(0.0, 1.0, now);
    let shy = s.shy_anim.interpolate(0.0, 1.0, now);
    let alert = s.alert_anim.interpolate(0.0, 1.0, now);
    let time_s = now.saturating_duration_since(s.born_at).as_secs_f32();
    let user_progress = (s.username.chars().count().min(20) as f32) / 20.0;

    let status_hint = match mood {
        MascotMood::CoveringEyes => crate::i18n::t("login.not_peeking_your_password_is_safe"),
        MascotMood::Peeking => crate::i18n::t("login.checking_password_before_signing_in"),
        MascotMood::Alert => crate::i18n::t("login.check_your_username_or_password_and_try_again"),
        MascotMood::LookingAtUser => {
            if !s.password.is_empty() {
                crate::i18n::t("login.ready_to_sign_in")
            } else {
                crate::i18n::t("login.great_now_enter_your_password")
            }
        }
        MascotMood::Idle => crate::i18n::t("login.one_workspace_for_clients_deals_and_tasks"),
    };

    column![
        Canvas::new(FoxMascot {
            mood,
            time_s,
            user_progress,
            left_closed,
            right_closed,
            shy,
            alert,
            fade: k,
        })
        .width(380.0)
        .height(340.0),
        column![
            crate::components::controls::brand_wordmark(28.0, k),
            text(status_hint)
                .font(FONT_LIGHT)
                .size(11.0)
                .color(faded(rgb(0x898d91), k))
                .align_x(Horizontal::Center),
        ]
        .spacing(8.0)
        .align_x(Horizontal::Center),
    ]
    .spacing(2.0)
    .align_x(Horizontal::Center)
    .width(390.0)
    .into()
}

/// Renders the sign-in form card with username/password inputs, eye toggle,
/// remember-me checkbox, animated error banner, and lockout-aware submit button.
fn login_card<'a>(
    s: &'a Login,
    card_w: f32,
    err: f32,
    k: f32,
    lock: Option<u64>,
) -> Element<'a, Message> {
    let f = move |c: Color| faded(c, k);

    let header = column![
        text(crate::i18n::t("login.sign_in"))
            .font(FONT_BOLD)
            .size(21.0)
            .color(f(rgb(0xf5f2ee))),
        text(crate::i18n::t("login.enter_your_account_credentials"))
            .font(FONT_LIGHT)
            .size(10.5)
            .color(f(rgb(0x898d91))),
    ]
    .spacing(4.0)
    .width(Length::Fill);

    let fields_col = column![
        container(
            text(crate::i18n::t("login.username"))
                .font(FONT_MEDIUM)
                .size(10.5)
                .color(f(rgb(0xb8b3ae))),
        )
        .height(16.0)
        .align_y(Vertical::Center),
        space().height(7.0),
        container(plain_input(
            USERNAME_ID,
            &s.username,
            crate::i18n::t("login.enter_your_username"),
            false,
            14.0,
            Message::UsernameChanged,
            k,
        ))
        .width(Length::Fill)
        .height(48.0),
        space().height(16.0),
        container(
            text(crate::i18n::t("login.password"))
                .font(FONT_MEDIUM)
                .size(10.5)
                .color(f(rgb(0xb8b3ae))),
        )
        .height(16.0)
        .align_y(Vertical::Center),
        space().height(7.0),
        container(plain_input(
            PASSWORD_ID,
            &s.password,
            crate::i18n::t("common.enter_your_password"),
            !s.show_password,
            44.0,
            Message::PasswordChanged,
            k,
        ))
        .width(Length::Fill)
        .height(48.0),
        if s.mfa_required {
            column![
                space().height(12.0),
                container(
                    text(crate::i18n::t("login.mfa_code"))
                        .font(FONT_MEDIUM)
                        .size(10.5)
                        .color(f(rgb(0xd97757))),
                )
                .height(16.0)
                .align_y(Vertical::Center),
                space().height(7.0),
                container(plain_input(
                    "login-totp",
                    &s.totp_code,
                    crate::i18n::t("login.mfa_placeholder"),
                    false,
                    12.0,
                    Message::LoginTotpChanged,
                    k,
                ))
                .width(Length::Fill)
                .height(48.0),
            ]
            .width(Length::Fill)
            .into()
        } else {
            Element::from(space().height(0.0))
        },
    ]
    .width(Length::Fill);

    let eye_btn = mouse_area(
        Canvas::new(Eye {
            hidden: !s.show_password,
            hover: s.eye_hover,
            fade: k,
        })
        .width(38.0)
        .height(40.0),
    )
    .on_press(Message::TogglePassword)
    .on_enter(Message::EyeHover(true))
    .on_exit(Message::EyeHover(false))
    .interaction(mouse::Interaction::Pointer);

    let eye_overlay = container(eye_btn)
        .width(Length::Fill)
        .padding(Padding {
            top: 114.0,
            right: 5.0,
            bottom: 0.0,
            left: 0.0,
        })
        .align_x(Horizontal::Right);

    let fields = stack![fields_col, eye_overlay].width(Length::Fill);

    let busy = s.busy;
    let locked = lock.is_some();
    let disabled = busy || locked;

    let caption = if busy {
        crate::i18n::t("login.signing_in")
        .to_string()
    } else if let Some(secs) = lock {
        format!(
            "{} {}",
            crate::i18n::t("login.please_wait"),
            format_wait(secs)
        )
    } else {
        crate::i18n::t("login.sign_in").to_string()
    };

    let submit = button(
        container(
            text(caption)
                .font(FONT_SEMIBOLD)
                .size(12.0)
                .color(f(rgb(0x211815)))
                .align_x(Horizontal::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(48.0)
    .padding(0)
    .on_press_maybe((!disabled).then_some(Message::Submit))
    .style(move |_, status| {
        let bg = if disabled {
            f(rgb(0x6b5d56))
        } else {
            f(match status {
                button::Status::Pressed => rgb(0xb85f46),
                button::Status::Hovered => rgb(0xe48768),
                _ => rgb(0xd97757),
            })
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: f(rgb(0x211815)),
            border: Border {
                radius: 12.0.into(),
                ..Border::default()
            },
            shadow: if disabled {
                Shadow::default()
            } else {
                Shadow {
                    color: faded(rgba(0xd9775738), k),
                    offset: Vector::new(0.0, 6.0),
                    blur_radius: 16.0,
                }
            },
            ..button::Style::default()
        }
    });

    let remember_checked = s.remember_me;
    let remember_box = container(
        text(if remember_checked { "✓" } else { "" })
            .font(FONT_BOLD)
            .size(10.5)
            .color(f(rgb(0x1a1d21))),
    )
    .width(18.0)
    .height(18.0)
    .align_x(Horizontal::Center)
    .align_y(Vertical::Center)
    .style(move |_| container::Style {
        background: Some(Background::Color(f(if remember_checked {
            rgb(0xd97757)
        } else {
            rgba(0xffffff0c)
        }))),
        border: Border {
            color: f(if remember_checked {
                rgb(0xd97757)
            } else {
                rgba(0xffffff2e)
            }),
            width: 1.0,
            radius: 5.0.into(),
        },
        ..container::Style::default()
    });

    let remember_row = button(
        row![
            remember_box,
            text("login.remember_me")
                .font(FONT_MEDIUM)
                .size(11.0)
                .color(f(rgb(0xc8c4bf))),
        ]
        .spacing(9.0)
        .align_y(Vertical::Center),
    )
    .padding(Padding {
        top: 2.0,
        bottom: 2.0,
        left: 0.0,
        right: 4.0,
    })
    .on_press(Message::ToggleRememberMe)
    .style(|_, _| button::Style {
        background: None,
        border: Border::default(),
        ..button::Style::default()
    });

    let mut card_rows: Vec<Element<'a, Message>> = vec![
        header.into(),
        crate::components::controls::divider(rgba(0xffffff14), k),
        fields.into(),
        remember_row.into(),
    ];

    if err > 0.01 && !s.error.is_empty() {
        let e = k * err;
        let error_banner = container(
            row![
                container(
                    text("!")
                        .font(FONT_BOLD)
                        .size(12.0)
                        .color(faded(rgb(0xedaa92), e))
                        .align_x(Horizontal::Center)
                        .align_y(Vertical::Center),
                )
                .width(24.0)
                .height(24.0)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(faded(rgb(0x51312b), e))),
                    border: Border {
                        color: faded(rgb(0xa35b50), e),
                        width: 1.0,
                        radius: 12.0.into(),
                    },
                    ..container::Style::default()
                }),
                text(s.error.as_str())
                    .font(FONT_MEDIUM)
                    .size(10.0)
                    .color(faded(rgb(0xe9b09d), e))
                    .width(Length::Fill),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
        )
        .padding(Padding {
            top: 11.0,
            bottom: 11.0,
            left: 12.0,
            right: 12.0,
        })
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(rgb(0x241c1b), e))),
            border: Border {
                color: faded(rgb(0x654039), e),
                width: 1.0,
                radius: 11.0.into(),
            },
            ..container::Style::default()
        });

        card_rows.push(error_banner.into());
    }

    card_rows.push(submit.into());

    let show_biometric = s.biometric_available
        && s.remember_me
        && !s.username.trim().is_empty()
        && !s.password.is_empty()
        && !s.mfa_required;

    if show_biometric || s.passkey_available || !s.oidc_providers.is_empty() {
        let or_divider = row![
            crate::components::controls::divider(rgba(0xffffff18), k),
            text("login.or")
                .font(FONT_LIGHT)
                .size(10.5)
                .color(f(rgb(0x898d91))),
            crate::components::controls::divider(rgba(0xffffff18), k),
        ]
        .spacing(12.0)
        .align_y(Vertical::Center)
        .width(Length::Fill);
        card_rows.push(or_divider.into());
    }

    if show_biometric {
        let bio_disabled = disabled || s.biometric_busy;
        let bio_btn = button(
            container(
                text(if s.biometric_busy {
                    "login.biometric_verifying"
                } else {
                    "login.biometric_sign_in"
                })
                .font(FONT_MEDIUM)
                .size(11.5)
                .color(f(rgb(0xf0ece8)))
                .align_x(Horizontal::Center),
            )
            .width(Length::Fill)
            .center_y(Length::Fill),
        )
        .width(Length::Fill)
        .height(40.0)
        .on_press_maybe((!bio_disabled).then_some(Message::BiometricLogin))
        .style(move |_theme, status| {
            let bg = match status {
                button::Status::Hovered if !bio_disabled => rgb(0x2d2420),
                _ => rgb(0x211d1b),
            };
            button::Style {
                background: Some(Background::Color(f(bg))),
                text_color: f(rgb(0xf0ece8)),
                border: Border {
                    color: f(rgb(0x49403c)),
                    width: 1.0,
                    radius: 11.0.into(),
                },
                ..button::Style::default()
            }
        });
        card_rows.push(bio_btn.into());
    }

    if s.passkey_available {
        let pk_disabled = disabled || s.passkey_busy;
        let key_icon = Canvas::new(PasskeyGlyph {
            color: f(rgb(0xd97757)),
        })
        .width(18.0)
        .height(18.0);

        let pk_btn = button(
            container(
                row![
                    key_icon,
                    text(if s.passkey_busy {
                        "login.biometric_verifying"
                    } else {
                        "login.passkey_sign_in"
                    })
                    .font(FONT_MEDIUM)
                    .size(11.5)
                    .color(f(rgb(0xf0ece8))),
                ]
                .spacing(8.0)
                .align_y(Vertical::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
        )
        .width(Length::Fill)
        .height(42.0)
        .padding(0)
        .on_press_maybe((!pk_disabled).then_some(Message::LoginPasskeyStart))
        .style(move |_theme, status| {
            let hovered = !pk_disabled && matches!(status, button::Status::Hovered);
            let pressed = !pk_disabled && matches!(status, button::Status::Pressed);
            let bg = if pressed {
                rgb(0x28211f)
            } else if hovered {
                rgb(0x30231f)
            } else {
                rgb(0x212428)
            };
            let border_col = if hovered || pressed {
                rgba(0xd9775788)
            } else {
                rgba(0xd9775740)
            };
            button::Style {
                background: Some(Background::Color(f(bg))),
                text_color: f(rgb(0xf0ece8)),
                border: Border {
                    color: f(border_col),
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..button::Style::default()
            }
        });
        card_rows.push(pk_btn.into());
    }

    if !s.oidc_providers.is_empty() {
        for provider in &s.oidc_providers {
            let code = provider.code.clone();
            let label_text = format!(
                "{} {}",
                crate::i18n::t("login.sso_with"),
                provider.display_name
            );
            let sso_btn = button(
                container(
                    text(label_text)
                        .font(FONT_MEDIUM)
                        .size(11.5)
                        .color(f(rgb(0xf0ece8)))
                        .align_x(Horizontal::Center),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center),
            )
            .width(Length::Fill)
            .height(40.0)
            .padding(0)
            .on_press_maybe((!disabled).then_some(Message::LoginOidcStart(code)))
            .style(move |_, status| {
                let bg = match status {
                    button::Status::Hovered => f(rgb(0x2d3138)),
                    button::Status::Pressed => f(rgb(0x24282e)),
                    _ => f(rgb(0x22252a)),
                };
                button::Style {
                    background: Some(Background::Color(bg)),
                    text_color: f(rgb(0xf0ece8)),
                    border: Border {
                        color: f(rgba(0xffffff1f)),
                        width: 1.0,
                        radius: 10.0.into(),
                    },
                    ..button::Style::default()
                }
            });
            card_rows.push(sso_btn.into());
        }
    }

    container(column(card_rows).spacing(20.0).width(Length::Fill))
        .padding(Padding {
            top: 30.0,
            bottom: 30.0,
            left: 30.0,
            right: 30.0,
        })
        .width(card_w)
        .style(move |_| container::Style {
            background: Some(Background::Color(f(rgb(0x1b1d20)))),
            border: Border {
                color: f(rgba(0xffffff1e)),
                width: 1.0,
                radius: 18.0.into(),
            },
            shadow: if is_light() {
                modal_shadow(k)
            } else {
                card_shadow(k)
            },
            ..container::Style::default()
        })
        .into()
}

/// Renders the responsive login view (`FoxMascot` + `login_card` when width >= 940,
/// or card-only on narrow windows) with entrance animations and version footer.
pub fn view<'a>(
    s: &'a Login,
    size: Size,
    now: Instant,
    x_offset: f32,
    alpha: f32,
) -> Element<'a, Message> {
    let (w, h) = (size.width, size.height);

    let k = s.boot.interpolate(0.0, 1.0, now) * alpha.clamp(0.0, 1.0);
    let err = s.error_anim.interpolate(0.0, 1.0, now);
    let slide = s.intro.interpolate(0.0, 1.0, now);

    let wide = w >= 940.0;
    let card_w = if w < 460.0 {
        (w - 32.0).max(260.0)
    } else {
        420.0
    };

    let card = login_card(s, card_w, err, k, s.lock_remaining(now));

    let main_body: Element<'a, Message> = if wide {
        let gap = ((w - 820.0) * 0.14).clamp(32.0, 84.0);
        row![mascot_hero(s, now, k), card]
            .spacing(gap)
            .align_y(Vertical::Center)
            .into()
    } else {
        card
    };

    let centered = container(main_body)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: (1.0 - slide) * 14.0,
            left: 24.0,
            right: 24.0,
            bottom: 24.0,
        })
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center);

    let version_footer = at(
        (if wide { 36.0 } else { 20.0 }) + x_offset,
        (h - 36.0).max(8.0),
        180.0,
        18.0,
        label(crate::version_text(), 9.5, faded(rgb(0x777b80), k)).font(FONT_LIGHT),
    );

    stack![at(x_offset, 0.0, w, h, centered), version_footer]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
