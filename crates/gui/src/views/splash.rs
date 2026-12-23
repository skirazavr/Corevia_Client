//! Animated Orbital Ring startup splash screen and staged `.cdf` integrity gate.
//!
//! Displays a compact macOS medallion (`360 × 380`) with the Corevia icon inside a
//! theme-reactive orbital progress ring, localized real-time startup stages, and a
//! version pill while coordinating sequential verification and main-window preloading:
//! 1. Verify `.cdf` package SHA-256 + `CDF1` provenance tags (`Checking libraries...`)
//! 2. Preload icons, audio chimes, and seasonal textures (`Initializing modules...`)
//! 3. Pre-render the hidden main window & GPU glyph atlas (`Preparing interface...`)
//! 4. Sweep to 100% and cross-fade seamlessly into the main window (`Ready`)
//!
//! # Security Invariant
//! If `.cdf` verification fails in release builds, progress halts at `0.35`, the
//! orbital ring turns crimson, the stage label displays `"Missing required libraries"`
//! (never exposing internal library filenames), and an `Exit` button terminates startup.

use crate::components::backdrop;
use crate::components::controls::brand_wordmark;
use crate::components::title_bar::current_logo;
use crate::i18n::text;
use crate::theme::{
    faded, is_light, rgb, rgba, seasonal_accent_color, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM,
    FONT_SEMIBOLD,
};
use crate::Message;
use iced::alignment::{Horizontal, Vertical};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::widget::{button, column, container, image, mouse_area, space, stack};
use iced::{
    Background, Border, Color, ContentFit, Element, Length, Padding, Point, Rectangle, Renderer,
    Theme,
};
use std::time::{Duration, Instant};

/// Fixed logical width of the borderless Orbital Ring splash medallion in pixels.
pub const WIDTH: f32 = 360.0;
/// Fixed logical height of the borderless Orbital Ring splash medallion in pixels.
pub const HEIGHT: f32 = 380.0;

/// Duration of the splash fade-out transition.
pub const FADE_OUT_DURATION: Duration = Duration::from_millis(340);

/// State container for the staged Orbital Ring splash sequence.
pub struct Splash {
    started_at: Option<Instant>,
    last_tick: Option<Instant>,
    fade_out_started: Option<Instant>,
    libraries_checked: bool,
    libraries_ok: bool,
    resources_loaded: bool,
    main_preloaded: bool,
    display_progress: f32,
}

impl Splash {
    /// Creates a new `Splash` state without blocking on `.cdf` verification.
    pub fn new() -> Self {
        Self {
            started_at: None,
            last_tick: None,
            fade_out_started: None,
            libraries_checked: false,
            libraries_ok: true,
            resources_loaded: false,
            main_preloaded: false,
            display_progress: 0.04,
        }
    }

    /// Starts the splash animation clock on the first revealed frame.
    pub fn start(&mut self, now: Instant) {
        if self.started_at.is_none() {
            self.started_at = Some(now);
            self.last_tick = Some(now);
        }
    }

    /// Records the result of background `.cdf` SHA-256 verification (Stage 1).
    pub fn on_libraries_verified(&mut self, ok: bool) {
        self.libraries_checked = true;
        self.libraries_ok = ok;
        if ok {
            crate::logging::debug("splash", "Stage 1 complete: runtime .cdf verification passed");
        } else {
            crate::logging::error("splash", "Runtime .cdf verification failed — launch blocked");
        }
    }

    /// Records completion of background icon, audio, and seasonal texture preloading (Stage 2).
    pub fn on_resources_loaded(&mut self) {
        self.resources_loaded = true;
        crate::logging::debug("splash", "Stage 2 complete: runtime resources preloaded");
    }

    /// Marks the preloaded main window as painted and ready to reveal (Stage 3).
    pub fn on_main_preloaded(&mut self) {
        self.main_preloaded = true;
    }

    /// Returns `true` once runtime packages passed verification.
    pub fn libraries_ready(&self) -> bool {
        self.libraries_checked && self.libraries_ok
    }

    fn target_progress(&self) -> f32 {
        if !self.libraries_checked {
            0.28
        } else if !self.libraries_ok {
            0.35
        } else if !self.resources_loaded {
            0.60
        } else if !self.main_preloaded {
            0.88
        } else {
            1.0
        }
    }

    /// Smoothly advances the orbital progress ring through each real stage at a
    /// controlled, readable cadence so transitions never snap instantaneously.
    pub fn tick(&mut self, now: Instant) {
        let dt = self
            .last_tick
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
            .unwrap_or(0.016)
            .clamp(0.001, 0.05);
        self.last_tick = Some(now);
        let target = self.target_progress();
        let diff = target - self.display_progress;
        if diff.abs() < 0.002 {
            self.display_progress = target;
            return;
        }
        let damped = diff * (1.0 - (-dt * 7.5).exp());
        let max_step = dt * 0.68;
        let step = if diff > 0.0 {
            damped.min(max_step)
        } else {
            damped.max(-max_step)
        };
        self.display_progress = (self.display_progress + step).clamp(0.0, 1.0);
    }

    /// Begins the splash fade-out transition at `now` if not already fading out.
    pub fn begin_fade_out(&mut self, now: Instant) {
        if self.fade_out_started.is_none() {
            self.fade_out_started = Some(now);
        }
    }

    /// Returns `true` once fade-out has been initiated.
    pub fn is_fading_out(&self) -> bool {
        self.fade_out_started.is_some()
    }

    /// Computes the current splash opacity in `0.0..=1.0` during fade-out,
    /// returning `1.0` before fade-out begins.
    pub fn fade_out_opacity(&self, now: Instant) -> f32 {
        let Some(started) = self.fade_out_started else {
            return 1.0;
        };
        let t = (now.saturating_duration_since(started).as_secs_f32()
            / FADE_OUT_DURATION.as_secs_f32())
        .clamp(0.0, 1.0);
        1.0 - ease_out_cubic(t)
    }

    /// Returns `true` once `FADE_OUT_DURATION` has elapsed since `begin_fade_out`.
    pub fn is_fade_out_done(&self, now: Instant) -> bool {
        self.fade_out_started
            .is_some_and(|s| now.saturating_duration_since(s) >= FADE_OUT_DURATION)
    }

    /// Returns elapsed time since `Splash::start`, or `Duration::ZERO` if not started.
    pub fn elapsed(&self, now: Instant) -> Duration {
        self.started_at
            .map(|start| now.saturating_duration_since(start))
            .unwrap_or(Duration::ZERO)
    }

    /// Returns `true` when Stage 1 & Stage 2 finished and the ring has swept past the
    /// midpoint so Stage 3 (main window preloading) can start visibly.
    pub fn should_preload_main(&self) -> bool {
        self.libraries_ready() && self.resources_loaded && self.display_progress >= 0.56
    }

    /// Returns `true` when all loading stages finished and the orbital ring reached 100%.
    pub fn is_complete(&self) -> bool {
        self.libraries_ready()
            && self.resources_loaded
            && self.main_preloaded
            && self.display_progress >= 0.995
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let x = 1.0 - t.clamp(0.0, 1.0);
    1.0 - x * x * x
}

fn phase(elapsed_s: f32, start: f32, duration: f32) -> f32 {
    ((elapsed_s - start) / duration).clamp(0.0, 1.0)
}

/// Selects the localized startup stage label matching the visible orbital progress stage.
fn stage_label(splash: &Splash) -> &'static str {
    if splash.libraries_checked && !splash.libraries_ok {
        return "Missing required libraries";
    }
    let p = splash.display_progress;
    if !splash.libraries_checked || p < 0.27 {
        crate::i18n::t("splash.checking_libraries")
    } else if !splash.resources_loaded || p < 0.58 {
        crate::i18n::t("splash.initializing_modules")
    } else if !splash.main_preloaded || p < 0.94 {
        crate::i18n::t("splash.preparing_interface")
    } else {
        crate::i18n::t("common.ready")
    }
}

/// Canvas program drawing the theme-reactive Orbital Ring around the centered Corevia emblem:
/// 14-layer quadratic ambient glow, subtle circular track, smooth clockwise progress arc,
/// and glowing leading orb.
struct OrbitalRingCanvas {
    progress: f32,
    alpha: f32,
    light: bool,
    failed: bool,
    accent: Color,
}

impl canvas::Program<Message> for OrbitalRingCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let center = Point::new(cx, cy);
        let ring_r = (bounds.width.min(bounds.height) * 0.5 - 16.0).max(46.0);

        let arc_color = if self.failed {
            rgb(0xe18b79)
        } else {
            self.accent
        };

        // Soft 14-layer quadratic ambient glow strictly inside canvas bounds (no banding/clipping)
        let max_glow_r = (bounds.width.min(bounds.height) * 0.5 - 2.0).max(ring_r);
        let glow_peak = if self.light { 0.055 } else { 0.085 };
        for i in (1..=14).rev() {
            let f = i as f32 / 14.0;
            let r = ring_r * 0.52 + (max_glow_r - ring_r * 0.52) * f;
            let falloff = (1.0 - f) * (1.0 - f);
            frame.fill(
                &Path::circle(center, r),
                Color {
                    a: glow_peak * falloff * self.alpha,
                    ..arc_color
                },
            );
        }

        // Subtle circular track
        let track_color = if self.light {
            Color {
                r: 0.12,
                g: 0.12,
                b: 0.13,
                a: 0.12 * self.alpha,
            }
        } else {
            Color {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.11 * self.alpha,
            }
        };
        frame.stroke(
            &Path::circle(center, ring_r),
            Stroke::default().with_color(track_color).with_width(3.6),
        );

        // Smooth clockwise progress arc starting at 12 o'clock
        let frac = self.progress.clamp(0.0, 1.0);
        if frac > 0.005 {
            let start = -std::f32::consts::FRAC_PI_2;
            let sweep = std::f32::consts::TAU * frac;
            let segs = ((frac * 72.0).ceil() as usize).max(12);
            let arc = Path::new(|b| {
                for i in 0..=segs {
                    let a = start + sweep * (i as f32 / segs as f32);
                    let pt = Point::new(cx + a.cos() * ring_r, cy + a.sin() * ring_r);
                    if i == 0 {
                        b.move_to(pt);
                    } else {
                        b.line_to(pt);
                    }
                }
            });
            frame.stroke(
                &arc,
                Stroke::default()
                    .with_color(faded(arc_color, self.alpha))
                    .with_width(3.8)
                    .with_line_cap(LineCap::Round)
                    .with_line_join(LineJoin::Round),
            );

            // Soft glowing orb at the leading edge of the orbital arc
            let end_a = start + sweep;
            let tip = Point::new(cx + end_a.cos() * ring_r, cy + end_a.sin() * ring_r);
            for i in (1..=6).rev() {
                let f = i as f32 / 6.0;
                let r = 2.5 + 7.5 * f;
                let falloff = (1.0 - f) * (1.0 - f);
                frame.fill(
                    &Path::circle(tip, r),
                    Color {
                        a: 0.32 * falloff * self.alpha,
                        ..arc_color
                    },
                );
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Renders the draggable Orbital Ring splash medallion (`360 × 380`), reactive to Dark, Light,
/// and all 8 seasonal themes, with staged `.cdf` verification and an `Exit` button on failure.
pub fn view<'a>(splash: &Splash, now: Instant) -> Element<'a, Message> {
    let elapsed_s = splash.elapsed(now).as_secs_f32();
    let lib_failed = splash.libraries_checked && !splash.libraries_ok;
    let progress = splash.display_progress.clamp(0.0, 1.0);
    let pct = (progress * 100.0).round() as u8;
    let light = is_light();
    let accent = seasonal_accent_color();

    let outro = splash.fade_out_opacity(now);
    let intro = ease_out_cubic(phase(elapsed_s, 0.0, 0.30)) * outro;
    let text_k = ease_out_cubic(phase(elapsed_s, 0.06, 0.30)) * outro;
    let footer_k = ease_out_cubic(phase(elapsed_s, 0.12, 0.30)) * outro;

    let ring_size = 156.0_f32;
    let ring_canvas = Canvas::new(OrbitalRingCanvas {
        progress,
        alpha: intro,
        light,
        failed: lib_failed,
        accent,
    })
    .width(ring_size)
    .height(ring_size);

    let center_logo: Element<'a, Message> = if splash.libraries_ready() {
        container(
            image(current_logo().clone())
                .width(80)
                .height(80)
                .content_fit(ContentFit::Contain)
                .opacity(intro),
        )
        .width(ring_size)
        .height(ring_size)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center)
        .into()
    } else {
        space().width(ring_size).height(ring_size).into()
    };

    let orbital_medallion = stack![ring_canvas, center_logo]
        .width(ring_size)
        .height(ring_size);

    let status_text = if lib_failed {
        stage_label(splash).to_string()
    } else {
        format!("{}  ·  {pct}%", stage_label(splash))
    };

    let bottom_control: Element<'a, Message> = if lib_failed {
        button(
            text("Exit")
                .font(FONT_SEMIBOLD)
                .size(10.5)
                .color(faded(rgb(0xe18b79), footer_k)),
        )
        .padding(Padding {
            top: 5.0,
            bottom: 5.0,
            left: 18.0,
            right: 18.0,
        })
        .on_press(Message::Close)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(faded(
                    if hovered {
                        rgba(0xe18b7934)
                    } else {
                        rgba(0xe18b791c)
                    },
                    footer_k,
                ))),
                border: Border {
                    color: faded(rgba(0xe18b7958), footer_k),
                    width: 1.0,
                    radius: 999.0.into(),
                },
                ..button::Style::default()
            }
        })
        .into()
    } else {
        container(
            text(crate::version_text())
                .font(FONT_SEMIBOLD)
                .size(9.5)
                .color(faded(accent, footer_k)),
        )
        .padding(Padding {
            top: 4.0,
            bottom: 4.0,
            left: 12.0,
            right: 12.0,
        })
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(accent, 0.12 * footer_k))),
            border: Border {
                color: faded(accent, 0.30 * footer_k),
                width: 1.0,
                radius: 999.0.into(),
            },
            ..container::Style::default()
        })
        .into()
    };

    let layout = container(
        column![
            space().height(Length::FillPortion(2)),
            orbital_medallion,
            space().height(16.0),
            brand_wordmark(24.0, text_k),
            space().height(8.0),
            text(status_text)
                .font(FONT_LIGHT)
                .size(10.5)
                .color(faded(
                    if lib_failed {
                        rgb(0xe18b79)
                    } else {
                        rgb(0xa8a39e)
                    },
                    text_k,
                )),
            space().height(20.0),
            bottom_control,
            space().height(Length::FillPortion(2)),
        ]
        .align_x(Horizontal::Center)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(Padding::from(24.0));

    let bg_layer: Element<'a, Message> = backdrop::view();

    let outer_frame = container(space())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: None,
            border: Border {
                color: faded(
                    if light {
                        rgba(0x0000001c)
                    } else {
                        rgba(0xffffff22)
                    },
                    outro,
                ),
                width: 1.0,
                radius: 14.0.into(),
            },
            ..container::Style::default()
        });

    // Pre-warm GPU glyph atlas for all 5 system font weights (Latin, Cyrillic, digits)
    // during splash so the first main-window animations never stutter on cold glyph rasterization.
    static WARMUP_CHARS: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let mut s = String::from(
            "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789.,:-+%$()/\u{20AC}\u{0401}\u{0451}",
        );
        for cp in 0x0410u32..=0x044Fu32 {
            if let Some(ch) = char::from_u32(cp) {
                s.push(ch);
            }
        }
        s
    });
    let ghost = Color {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 0.004,
    };
    let glyph_warmup = container(column![
        text(WARMUP_CHARS.as_str()).font(FONT_LIGHT).size(10.0).color(ghost),
        text(WARMUP_CHARS.as_str()).font(FONT).size(11.0).color(ghost),
        text(WARMUP_CHARS.as_str()).font(FONT_MEDIUM).size(12.0).color(ghost),
        text(WARMUP_CHARS.as_str()).font(FONT_SEMIBOLD).size(13.0).color(ghost),
        text(WARMUP_CHARS.as_str()).font(FONT_BOLD).size(16.0).color(ghost),
    ])
    .width(1.0)
    .height(1.0)
    .clip(true);

    let mut splash_layers: Vec<Element<'a, Message>> = vec![bg_layer, glyph_warmup.into()];
    let season = corevia_core::season::active_season();
    if season != corevia_core::season::Season::None {
        splash_layers.push(crate::components::season_overlay::view(season, elapsed_s, 1.0));
    }
    splash_layers.push(layout.into());
    splash_layers.push(outer_frame.into());

    mouse_area(
        stack(splash_layers)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(Message::DragSplash)
    .into()
}
