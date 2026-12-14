//! Login view, animated fox mascot canvas, and rate-limit lockout timer.
//!
//! Renders the sign-in screen with username/password inputs, a password
//! visibility toggle, "Remember me" credential persistence via
//! `corevia_core::credentials`, per-username rate-limit countdowns, and a
//! responsive side-by-side `FoxMascot` hero whose eyes, blush, and mood
//! react strictly to `Login::password_focused`, `Login::show_password`, and
//! `Login::error`. Also exposes `splash_mascot` for reuse by `views::splash`.

use crate::theme::{
    at, card_shadow, faded, is_light, label, modal_shadow, raw_rgb, raw_rgba, rgb, rgba, spaced,
    FONT, FONT_BOLD, FONT_DISPLAY, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD,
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
use std::f32::consts::PI;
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
            left_eye_closed: anim_in_out(false, 240),
            right_eye_closed: anim_in_out(false, 240),
            shy_anim: anim_in_out(false, 300),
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

/// Expressive state of the `FoxMascot` illustration derived from login input and error state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MascotMood {
    Idle,
    LookingAtUser,
    CoveringEyes,
    Peeking,
    Alert,
}

/// Iced canvas program that renders the animated fox mascot, background aura,
/// and blinking/gaze/blush reactions.
struct FoxMascot {
    mood: MascotMood,
    time_s: f32,
    user_progress: f32,
    left_closed: f32,
    right_closed: f32,
    shy: f32,
    alert: f32,
    fade: f32,
}

/// Draws a four-point sparkle star centered at `(cx, cy)` with outer radius `r`.
fn draw_four_point_star(frame: &mut Frame, cx: f32, cy: f32, r: f32, color: Color) {
    let ir = r * 0.28;
    let star = Path::new(|b| {
        b.move_to(Point::new(cx, cy - r));
        b.quadratic_curve_to(Point::new(cx + ir, cy - ir), Point::new(cx + r, cy));
        b.quadratic_curve_to(Point::new(cx + ir, cy + ir), Point::new(cx, cy + r));
        b.quadratic_curve_to(Point::new(cx - ir, cy + ir), Point::new(cx - r, cy));
        b.quadratic_curve_to(Point::new(cx - ir, cy - ir), Point::new(cx, cy - r));
        b.close();
    });
    frame.fill(&star, color);
}

impl canvas::Program<Message> for FoxMascot {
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
        let a = self.fade.clamp(0.0, 1.0);
        if a <= 0.001 {
            return vec![frame.into_geometry()];
        }

        let s = (bounds.width / 320.0).min(bounds.height / 290.0);
        let ox = (bounds.width - 320.0 * s) * 0.5;
        let oy = (bounds.height - 290.0 * s) * 0.5;
        let p = |x: f32, y: f32| Point::new(ox + x * s, oy + y * s);

        let light = is_light();
        let t = self.time_s;

        let breath = (t * 1.65).sin() * 2.1;
        let head_bob = breath + self.shy * 5.0;
        let head_tilt_x = -self.shy * 3.5 + self.user_progress * 2.5 * (1.0 - self.shy);
        let tail_speed = if self.mood == MascotMood::LookingAtUser {
            3.1
        } else {
            1.45
        };
        let tail_sway = (t * tail_speed).sin() * (5.5 - self.shy * 2.5);
        let ear_twitch = {
            let cyc = t % 5.6;
            if cyc > 5.2 {
                ((cyc - 5.2) / 0.4 * PI).sin() * 4.5
            } else {
                0.0
            }
        };

        let natural_blink = {
            let cyc = t % 4.3;
            if cyc > 4.12 {
                ((cyc - 4.12) / 0.18 * PI).sin()
            } else {
                0.0
            }
        };

        // Multi-layered colorful warm sunset aurora behind the fox mascot
        let glow_terracotta = if light {
            faded(raw_rgba(0xd9775718), a)
        } else {
            faded(raw_rgba(0xd9775722), a)
        };
        let glow_amber = if light {
            faded(raw_rgba(0xd99b3816), a)
        } else {
            faded(raw_rgba(0xeab3541c), a)
        };
        let glow_rose = if light {
            faded(raw_rgba(0xc4566a14), a)
        } else {
            faded(raw_rgba(0xd46a7e1a), a)
        };
        let glow_sage = if light {
            faded(raw_rgba(0x5a8a6c12), a)
        } else {
            faded(raw_rgba(0x7fa88c16), a)
        };

        frame.fill(&Path::circle(p(160.0, 154.0), 118.0 * s), glow_terracotta);
        frame.fill(&Path::circle(p(116.0, 132.0), 78.0 * s), glow_amber);
        frame.fill(&Path::circle(p(208.0, 118.0), 66.0 * s), glow_rose);
        frame.fill(&Path::circle(p(128.0, 198.0), 58.0 * s), glow_sage);

        let arc_palette = if light {
            [
                raw_rgb(0xc25937),
                raw_rgb(0xc88e2e),
                raw_rgb(0xb8536a),
                raw_rgb(0x4c8262),
            ]
        } else {
            [
                raw_rgb(0xe88c6d),
                raw_rgb(0xf2c97d),
                raw_rgb(0xe58fa0),
                raw_rgb(0x94c2a3),
            ]
        };
        for i in 0..17 {
            let frac = i as f32 / 16.0;
            let angle = -PI * 0.92 + frac * PI * 0.84;
            let r = 114.0;
            let dx = 160.0 + angle.cos() * r;
            let dy = 158.0 + angle.sin() * r;
            let edge_fade = (frac * PI).sin();
            let pulse = 0.65 + 0.35 * (t * 1.4 + i as f32 * 0.45).sin();
            let dot_r = (1.3 + 1.2 * edge_fade) * s;
            let dot_col = arc_palette[i % arc_palette.len()];
            frame.fill(
                &Path::circle(p(dx, dy), dot_r),
                faded(dot_col, 0.42 * edge_fade * pulse * a),
            );
        }

        let moon_col = faded(
            if light {
                raw_rgb(0xc78a2c)
            } else {
                raw_rgb(0xf6dda4)
            },
            0.72 * a,
        );
        let moon = Path::new(|b| {
            b.move_to(p(64.0, 56.0));
            b.bezier_curve_to(p(50.0, 62.0), p(50.0, 82.0), p(66.0, 86.0));
            b.bezier_curve_to(p(56.0, 78.0), p(57.0, 64.0), p(64.0, 56.0));
            b.close();
        });
        frame.fill(&moon, moon_col);

        let star_1 = 0.45 + 0.55 * ((t * 1.8).sin() * 0.5 + 0.5);
        let star_2 = 0.45 + 0.55 * ((t * 1.5 + 2.1).sin() * 0.5 + 0.5);
        let star_3 = 0.40 + 0.60 * ((t * 2.1 + 4.0).sin() * 0.5 + 0.5);
        let star_pt1 = p(254.0, 70.0 + (t * 1.1).sin() * 2.0);
        let star_pt2 = p(84.0, 96.0 + (t * 0.9 + 1.2).sin() * 2.0);
        let star_pt3 = p(266.0, 146.0 + (t * 1.2 + 2.5).sin() * 2.0);
        draw_four_point_star(
            &mut frame,
            star_pt1.x,
            star_pt1.y,
            7.5 * s,
            faded(
                if light {
                    raw_rgb(0xc88e2e)
                } else {
                    raw_rgb(0xf6dc94)
                },
                0.80 * star_1 * a,
            ),
        );
        draw_four_point_star(
            &mut frame,
            star_pt2.x,
            star_pt2.y,
            5.2 * s,
            faded(
                if light {
                    raw_rgb(0xb8536a)
                } else {
                    raw_rgb(0xed9aa8)
                },
                0.74 * star_2 * a,
            ),
        );
        draw_four_point_star(
            &mut frame,
            star_pt3.x,
            star_pt3.y,
            4.8 * s,
            faded(
                if light {
                    raw_rgb(0x4c8262)
                } else {
                    raw_rgb(0x94c7a6)
                },
                0.72 * star_3 * a,
            ),
        );

        frame.fill(
            &Path::circle(p(56.0, 168.0 + (t * 1.0).cos() * 3.0), 3.2 * s),
            faded(
                if light {
                    raw_rgb(0xc25937)
                } else {
                    raw_rgb(0xf2ab88)
                },
                0.44 * a,
            ),
        );
        frame.fill(
            &Path::circle(p(236.0, 196.0 + (t * 1.3 + 1.0).sin() * 2.5), 2.8 * s),
            faded(
                if light {
                    raw_rgb(0xc89a48)
                } else {
                    raw_rgb(0xebd292)
                },
                0.44 * a,
            ),
        );
        frame.fill(
            &Path::circle(p(248.0, 110.0 + (t * 0.8 + 2.0).cos() * 2.5), 2.4 * s),
            faded(
                if light {
                    raw_rgb(0x9b648a)
                } else {
                    raw_rgb(0xcfa0c4)
                },
                0.42 * a,
            ),
        );

        let cushion_col = if light {
            faded(raw_rgba(0xc2593722), a)
        } else {
            faded(raw_rgba(0x7a3f303c), a)
        };
        let cushion = Path::new(|b| {
            b.move_to(p(76.0, 248.0));
            b.bezier_curve_to(p(106.0, 234.0), p(214.0, 234.0), p(244.0, 248.0));
            b.bezier_curve_to(p(214.0, 260.0), p(106.0, 260.0), p(76.0, 248.0));
            b.close();
        });
        frame.fill(&cushion, cushion_col);

        let shadow_col = if light {
            faded(raw_rgba(0x2818121a), a)
        } else {
            faded(raw_rgba(0x00000048), a)
        };
        let ground = Path::new(|b| {
            b.move_to(p(106.0, 247.0));
            b.bezier_curve_to(p(126.0, 240.0), p(194.0, 240.0), p(214.0, 247.0));
            b.bezier_curve_to(p(194.0, 254.0), p(126.0, 254.0), p(106.0, 247.0));
            b.close();
        });
        frame.fill(&ground, shadow_col);

        let fur_main = faded(raw_rgb(0xd97757), a);
        let fur_dark = faded(raw_rgb(0xb85a3d), a);
        let fur_deep = faded(raw_rgb(0x8d412b), a);
        let cream = faded(raw_rgb(0xf6eee6), a);
        let ear_inner = faded(raw_rgb(0xf2d3c4), a);
        let charcoal = faded(raw_rgb(0x26201e), a);
        let white = faded(raw_rgb(0xffffff), a);
        let collar = faded(raw_rgb(0x3a3230), a);
        let collar_tag = faded(raw_rgb(0xeab676), a);

        let tx = 238.0 + tail_sway - self.shy * 5.0;
        let ty = 152.0 - tail_sway * 0.35 + self.shy * 6.0;
        let tail = Path::new(|b| {
            b.move_to(p(192.0, 214.0));
            b.bezier_curve_to(p(244.0 + tail_sway * 0.4, 218.0), p(260.0 + tail_sway * 0.7, 174.0), p(tx, ty));
            b.bezier_curve_to(p(tx - 16.0, ty - 14.0), p(206.0, 158.0), p(206.0, 184.0));
            b.bezier_curve_to(p(202.0, 198.0), p(192.0, 204.0), p(188.0, 214.0));
            b.close();
        });
        frame.fill(&tail, fur_dark);

        let tail_tip = Path::new(|b| {
            b.move_to(p(tx, ty));
            b.bezier_curve_to(p(tx + 11.0, ty + 10.0), p(tx + 9.0, ty + 24.0), p(tx - 2.0, ty + 32.0));
            b.bezier_curve_to(p(tx - 12.0, ty + 24.0), p(tx - 14.0, ty + 10.0), p(tx, ty));
            b.close();
        });
        frame.fill(&tail_tip, cream);

        let body_top = 178.0 + breath * 0.6;
        let body = Path::new(|b| {
            b.move_to(p(122.0, body_top));
            b.bezier_curve_to(p(106.0, 208.0), p(110.0, 244.0), p(160.0, 246.0));
            b.bezier_curve_to(p(210.0, 244.0), p(214.0, 208.0), p(198.0, body_top));
            b.close();
        });
        frame.fill(&body, fur_main);

        let chest = Path::new(|b| {
            b.move_to(p(137.0, body_top + 4.0));
            b.bezier_curve_to(p(132.0, 208.0), p(142.0, 234.0), p(160.0, 236.0));
            b.bezier_curve_to(p(178.0, 234.0), p(188.0, 208.0), p(183.0, body_top + 4.0));
            b.close();
        });
        frame.fill(&chest, cream);

        let left_leg = Path::new(|b| {
            b.move_to(p(132.0, 204.0 + breath * 0.4));
            b.bezier_curve_to(p(130.0, 222.0), p(134.0, 236.0), p(142.0, 244.0));
            b.line_to(p(154.0, 244.0));
            b.bezier_curve_to(p(154.0, 230.0), p(150.0, 214.0), p(144.0, 204.0 + breath * 0.4));
            b.close();
        });
        frame.fill(&left_leg, fur_dark);

        let right_leg = Path::new(|b| {
            b.move_to(p(188.0, 204.0 + breath * 0.4));
            b.bezier_curve_to(p(190.0, 222.0), p(186.0, 236.0), p(178.0, 244.0));
            b.line_to(p(166.0, 244.0));
            b.bezier_curve_to(p(166.0, 230.0), p(170.0, 214.0), p(176.0, 204.0 + breath * 0.4));
            b.close();
        });
        frame.fill(&right_leg, fur_dark);

        for px in [145.0_f32, 175.0_f32] {
            let paw = Path::rounded_rectangle(
                p(px - 10.5, 236.0),
                Size::new(21.0 * s, 12.0 * s),
                (6.0 * s).into(),
            );
            frame.fill(&paw, fur_deep);
            frame.fill(&Path::circle(p(px - 3.0, 243.0), 1.4 * s), cream);
            frame.fill(&Path::circle(p(px + 3.0, 243.0), 1.4 * s), cream);
        }

        let collar_y = 179.0 + breath * 0.7;
        let collar_path = Path::new(|b| {
            b.move_to(p(128.0, collar_y));
            b.bezier_curve_to(p(144.0, collar_y + 10.0), p(176.0, collar_y + 10.0), p(192.0, collar_y));
        });
        frame.stroke(
            &collar_path,
            Stroke::default()
                .with_width(5.5 * s)
                .with_color(collar)
                .with_line_cap(LineCap::Round),
        );
        frame.fill(&Path::circle(p(160.0, collar_y + 11.0), 4.2 * s), collar_tag);

        let hx = head_tilt_x;
        let hy = head_bob;

        let left_ear_drop = self.alert * 7.5 + self.shy * 6.0;
        let right_ear_drop = self.alert * 7.5 + self.shy * 6.0 - ear_twitch;

        let left_ear = Path::new(|b| {
            b.move_to(p(116.0 + hx, 122.0 + hy));
            b.line_to(p(101.0 + hx - left_ear_drop * 0.6, 68.0 + hy + left_ear_drop));
            b.bezier_curve_to(
                p(103.0 + hx - left_ear_drop * 0.3, 62.0 + hy + left_ear_drop),
                p(112.0 + hx, 62.0 + hy + left_ear_drop),
                p(142.0 + hx, 96.0 + hy),
            );
            b.close();
        });
        frame.fill(&left_ear, fur_dark);

        let left_ear_in = Path::new(|b| {
            b.move_to(p(118.0 + hx, 114.0 + hy));
            b.line_to(p(109.0 + hx - left_ear_drop * 0.4, 79.0 + hy + left_ear_drop));
            b.line_to(p(134.0 + hx, 98.0 + hy));
            b.close();
        });
        frame.fill(&left_ear_in, ear_inner);

        let right_ear = Path::new(|b| {
            b.move_to(p(204.0 + hx, 122.0 + hy));
            b.line_to(p(219.0 + hx + right_ear_drop * 0.6, 68.0 + hy + right_ear_drop));
            b.bezier_curve_to(
                p(217.0 + hx + right_ear_drop * 0.3, 62.0 + hy + right_ear_drop),
                p(208.0 + hx, 62.0 + hy + right_ear_drop),
                p(178.0 + hx, 96.0 + hy),
            );
            b.close();
        });
        frame.fill(&right_ear, fur_dark);

        let right_ear_in = Path::new(|b| {
            b.move_to(p(202.0 + hx, 114.0 + hy));
            b.line_to(p(211.0 + hx + right_ear_drop * 0.4, 79.0 + hy + right_ear_drop));
            b.line_to(p(186.0 + hx, 98.0 + hy));
            b.close();
        });
        frame.fill(&right_ear_in, ear_inner);

        let head = Path::new(|b| {
            b.move_to(p(160.0 + hx, 88.0 + hy));
            b.bezier_curve_to(p(198.0 + hx, 88.0 + hy), p(222.0 + hx, 114.0 + hy), p(216.0 + hx, 146.0 + hy));
            b.bezier_curve_to(p(210.0 + hx, 168.0 + hy), p(182.0 + hx, 184.0 + hy), p(160.0 + hx, 184.0 + hy));
            b.bezier_curve_to(p(138.0 + hx, 184.0 + hy), p(110.0 + hx, 168.0 + hy), p(104.0 + hx, 146.0 + hy));
            b.bezier_curve_to(p(98.0 + hx, 114.0 + hy), p(122.0 + hx, 88.0 + hy), p(160.0 + hx, 88.0 + hy));
            b.close();
        });
        frame.fill(&head, fur_main);

        let left_cheek = Path::new(|b| {
            b.move_to(p(104.0 + hx, 146.0 + hy));
            b.bezier_curve_to(p(116.0 + hx, 136.0 + hy), p(142.0 + hx, 142.0 + hy), p(160.0 + hx, 158.0 + hy));
            b.line_to(p(160.0 + hx, 184.0 + hy));
            b.bezier_curve_to(p(136.0 + hx, 184.0 + hy), p(110.0 + hx, 168.0 + hy), p(104.0 + hx, 146.0 + hy));
            b.close();
        });
        frame.fill(&left_cheek, cream);

        let right_cheek = Path::new(|b| {
            b.move_to(p(216.0 + hx, 146.0 + hy));
            b.bezier_curve_to(p(204.0 + hx, 136.0 + hy), p(178.0 + hx, 142.0 + hy), p(160.0 + hx, 158.0 + hy));
            b.line_to(p(160.0 + hx, 184.0 + hy));
            b.bezier_curve_to(p(184.0 + hx, 184.0 + hy), p(210.0 + hx, 168.0 + hy), p(216.0 + hx, 146.0 + hy));
            b.close();
        });
        frame.fill(&right_cheek, cream);

        let blush_alpha = 0.42 * self.shy * a;
        if blush_alpha > 0.005 {
            let blush = faded(raw_rgb(0xf46b78), blush_alpha);
            frame.fill(&Path::circle(p(123.0 + hx, 151.0 + hy), 6.8 * s), blush);
            frame.fill(&Path::circle(p(197.0 + hx, 151.0 + hy), 6.8 * s), blush);
        }

        let tuft = Path::new(|b| {
            b.move_to(p(154.0 + hx, 90.0 + hy));
            b.line_to(p(160.0 + hx, 79.0 + hy));
            b.line_to(p(166.0 + hx, 90.0 + hy));
            b.close();
        });
        frame.fill(&tuft, fur_main);

        let gaze_x = match self.mood {
            MascotMood::LookingAtUser => 2.2 + self.user_progress * 1.4,
            MascotMood::Idle | MascotMood::Peeking => 1.6,
            _ => 0.0,
        };
        let gaze_y = match self.mood {
            MascotMood::LookingAtUser => 0.8,
            _ => 0.0,
        };

        let left_close = self.left_closed.max(natural_blink * (1.0 - self.alert));
        let right_close = self.right_closed.max(natural_blink * (1.0 - self.alert));

        let draw_eye = |frame: &mut Frame, cx: f32, cy: f32, closed: f32, is_left: bool| {
            let openness = (1.0 - closed).clamp(0.0, 1.0);
            if openness > 0.16 {
                let ry = 6.3 * openness;
                let rx = 6.2;
                let eye = Path::new(|b| {
                    b.move_to(p(cx - rx, cy));
                    b.bezier_curve_to(
                        p(cx - rx, cy - ry * 1.32),
                        p(cx + rx, cy - ry * 1.32),
                        p(cx + rx, cy),
                    );
                    b.bezier_curve_to(
                        p(cx + rx, cy + ry * 1.32),
                        p(cx - rx, cy + ry * 1.32),
                        p(cx - rx, cy),
                    );
                    b.close();
                });
                frame.fill(&eye, charcoal);
                if openness > 0.42 {
                    let hl = ((openness - 0.42) / 0.58).clamp(0.0, 1.0);
                    frame.fill(
                        &Path::circle(
                            p(cx + 1.8 + gaze_x * 0.45, cy - 2.0 * openness + gaze_y * 0.4),
                            2.1 * hl * s,
                        ),
                        white,
                    );
                    frame.fill(
                        &Path::circle(
                            p(cx - 1.8 + gaze_x * 0.2, cy + 1.8 * openness),
                            1.0 * hl * s,
                        ),
                        white,
                    );
                }
            } else {
                let lid_stroke = Stroke::default()
                    .with_width(2.0 * s)
                    .with_color(charcoal)
                    .with_line_cap(LineCap::Round);
                let lid = Path::new(|b| {
                    b.move_to(p(cx - 6.0, cy));
                    b.bezier_curve_to(
                        p(cx - 2.4, cy + 3.8),
                        p(cx + 2.4, cy + 3.8),
                        p(cx + 6.0, cy),
                    );
                });
                frame.stroke(&lid, lid_stroke);
                let lash_dir = if is_left { -1.0 } else { 1.0 };
                frame.stroke(
                    &Path::line(
                        p(cx + lash_dir * 5.6, cy + 0.4),
                        p(cx + lash_dir * 7.6, cy - 1.2),
                    ),
                    Stroke::default()
                        .with_width(1.5 * s)
                        .with_color(charcoal)
                        .with_line_cap(LineCap::Round),
                );
            }
        };

        draw_eye(&mut frame, 136.0 + hx + gaze_x * 0.35, 135.0 + hy, left_close, true);
        draw_eye(&mut frame, 184.0 + hx + gaze_x * 0.35, 135.0 + hy, right_close, false);

        if self.alert > 0.02 {
            let brow_stroke = Stroke::default()
                .with_width(2.2 * s)
                .with_color(faded(raw_rgb(0x8d412b), a * self.alert))
                .with_line_cap(LineCap::Round);
            frame.stroke(
                &Path::line(p(127.0 + hx, 123.0 + hy), p(142.0 + hx, 119.0 + hy)),
                brow_stroke,
            );
            frame.stroke(
                &Path::line(p(193.0 + hx, 123.0 + hy), p(178.0 + hx, 119.0 + hy)),
                brow_stroke,
            );
        }

        let nose = Path::new(|b| {
            b.move_to(p(153.5 + hx, 155.0 + hy));
            b.bezier_curve_to(p(156.0 + hx, 151.5 + hy), p(164.0 + hx, 151.5 + hy), p(166.5 + hx, 155.0 + hy));
            b.bezier_curve_to(p(164.0 + hx, 161.0 + hy), p(156.0 + hx, 161.0 + hy), p(153.5 + hx, 155.0 + hy));
            b.close();
        });
        frame.fill(&nose, charcoal);
        frame.fill(&Path::circle(p(158.0 + hx, 154.0 + hy), 1.2 * s), white);

        let mouth_stroke = Stroke::default()
            .with_width(1.7 * s)
            .with_color(charcoal)
            .with_line_cap(LineCap::Round);
        if self.alert > 0.5 {
            frame.stroke(&Path::circle(p(160.0 + hx, 168.0 + hy), 3.2 * s), mouth_stroke);
        } else {
            let smile = Path::new(|b| {
                b.move_to(p(151.0 + hx, 165.0 + hy));
                b.bezier_curve_to(
                    p(155.0 + hx, 170.5 + hy),
                    p(165.0 + hx, 170.5 + hy),
                    p(169.0 + hx, 165.0 + hy),
                );
            });
            frame.stroke(&smile, mouth_stroke);
        }

        vec![frame.into_geometry()]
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

/// Renders the animated `FoxMascot` canvas at splash-screen scale (`196x178`),
/// tracking boot `progress` in `[0.0, 1.0]` with opacity `fade`.
pub fn splash_mascot(time_s: f32, progress: f32, fade: f32) -> Element<'static, Message> {
    Canvas::new(FoxMascot {
        mood: MascotMood::LookingAtUser,
        time_s,
        user_progress: progress.clamp(0.0, 1.0),
        left_closed: 0.0,
        right_closed: 0.0,
        shy: 0.0,
        alert: 0.0,
        fade,
    })
    .width(196.0)
    .height(178.0)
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
        MascotMood::LookingAtUser => crate::i18n::t("login.great_now_enter_your_password"),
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
        .width(320.0)
        .height(290.0),
        column![
            text(spaced("COREVIA", 2.8, 22.0))
                .font(FONT_DISPLAY)
                .size(22.0)
                .color(faded(rgb(0xf0ece8), k))
                .align_x(Horizontal::Center),
            text(status_hint)
                .font(FONT_LIGHT)
                .size(11.0)
                .color(faded(rgb(0x898d91), k))
                .align_x(Horizontal::Center),
        ]
        .spacing(8.0)
        .align_x(Horizontal::Center),
    ]
    .spacing(6.0)
    .align_x(Horizontal::Center)
    .width(360.0)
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

    if s.biometric_available
        && s.remember_me
        && !s.username.trim().is_empty()
        && !s.password.is_empty()
        && !s.mfa_required
    {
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
