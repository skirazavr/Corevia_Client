//! Animated startup splash screen and library integrity gate.
//!
//! Displays the Corevia mascot, brand block, version pill, localized loading
//! stage labels, and a custom `CleanProgressBar` canvas while coordinating
//! timed preload (`PRELOAD_MAIN_AT`) and transition (`TOTAL_DURATION`,
//! `FADE_OUT_DURATION`) into the main window.
//!
//! # Security Invariant
//! `Splash::new` and `Splash::start` run `crate::i18n::verify_libraries()`.
//! If verification fails in release builds, progress halts at `0.35`, the
//! stage label displays `"Missing required libraries"` (without exposing
//! internal library filenames), and an `Exit` button terminates startup.

use crate::components::backdrop;
use crate::components::controls::brand_wordmark;
use crate::components::title_bar::current_logo;
use crate::theme::{faded, is_light, rgb, rgba, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD};
use crate::views::login::splash_mascot;
use crate::Message;
use iced::alignment::{Horizontal, Vertical};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, Path, Stroke};
use crate::i18n::text;
use iced::widget::{button, column, container, image, mouse_area, row, space, stack};
use iced::{
    Background, Border, Color, ContentFit, Element, Length, Padding, Point, Rectangle, Renderer,
    Theme,
};
use std::time::{Duration, Instant};

/// Fixed logical width of the borderless splash window in pixels.
pub const WIDTH: f32 = 560.0;
/// Fixed logical height of the borderless splash window in pixels.
pub const HEIGHT: f32 = 264.0;

/// Duration of the splash fade-out transition.
pub const FADE_OUT_DURATION: Duration = Duration::from_millis(340);

/// State container for the startup splash sequence and real async loading pipeline.
pub struct Splash {
    started_at: Option<Instant>,
    last_tick: Option<Instant>,
    fade_out_started: Option<Instant>,
    libraries_checked: bool,
    libraries_ok: bool,
    fonts_loaded: usize,
    fonts_total: usize,
    main_preloaded: bool,
    display_progress: f32,
}

impl Splash {
    /// Creates a new `Splash` state without blocking on DLL verification or font parsing.
    pub fn new(fonts_total: usize) -> Self {
        Self {
            started_at: None,
            last_tick: None,
            fade_out_started: None,
            libraries_checked: false,
            libraries_ok: true,
            fonts_loaded: 0,
            fonts_total: fonts_total.max(1),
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

    /// Records the result of background DLL SHA-256 verification.
    pub fn on_libraries_verified(&mut self, ok: bool) {
        self.libraries_checked = true;
        self.libraries_ok = ok;
        if ok {
            crate::logging::debug("splash", "Runtime library verification passed");
        } else {
            crate::logging::error("splash", "Runtime library verification failed — launch blocked");
        }
    }

    /// Records completion of an asynchronous font load step.
    pub fn on_font_loaded(&mut self, loaded: usize, total: usize) {
        self.fonts_loaded = loaded;
        self.fonts_total = total.max(1);
    }

    /// Marks the preloaded main window as painted and ready to reveal.
    pub fn on_main_preloaded(&mut self) {
        self.main_preloaded = true;
    }

    /// Returns `true` once runtime libraries passed verification.
    pub fn libraries_ready(&self) -> bool {
        self.libraries_checked && self.libraries_ok
    }

    fn target_progress(&self) -> f32 {
        if !self.libraries_checked {
            0.18
        } else if !self.libraries_ok {
            0.35
        } else if self.fonts_loaded < self.fonts_total {
            0.25 + 0.57 * (self.fonts_loaded as f32 / self.fonts_total as f32)
        } else if !self.main_preloaded {
            0.90
        } else {
            1.0
        }
    }

    /// Smoothly advances the displayed progress bar toward the real loading stage target.
    pub fn tick(&mut self, now: Instant) {
        let dt = self
            .last_tick
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
            .unwrap_or(0.016)
            .clamp(0.001, 0.05);
        self.last_tick = Some(now);
        let target = self.target_progress();
        let k = 1.0 - (-dt * 9.0).exp();
        self.display_progress += (target - self.display_progress) * k;
        if (target - self.display_progress).abs() < 0.002 {
            self.display_progress = target;
        }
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

    /// Returns `true` when libraries and fonts are loaded and main window preloading can start.
    pub fn should_preload_main(&self) -> bool {
        self.libraries_ready() && self.fonts_loaded >= self.fonts_total
    }

    /// Returns `true` when all loading stages finished and the progress bar reached 100%.
    pub fn is_complete(&self) -> bool {
        self.libraries_ready()
            && self.fonts_loaded >= self.fonts_total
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

/// Selects the localized startup stage label for the current real loading phase.
fn stage_label(splash: &Splash) -> &'static str {
    if splash.libraries_checked && !splash.libraries_ok {
        return "Missing required libraries";
    }
    if !splash.libraries_checked {
        crate::i18n::t("splash.checking_libraries")
    } else if splash.fonts_loaded < splash.fonts_total {
        crate::i18n::t("splash.initializing_modules")
    } else if !splash.main_preloaded {
        crate::i18n::t("splash.preparing_interface")
    } else {
        crate::i18n::t("common.ready")
    }
}

/// Canvas program drawing the rounded horizontal splash progress bar.
struct CleanProgressBar {
    progress: f32,
    alpha: f32,
    light: bool,
    failed: bool,
}

impl canvas::Program<Message> for CleanProgressBar {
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
        let w = bounds.width;
        let cy = bounds.height * 0.5;

        let track = if self.light {
            Color {
                r: 0.12,
                g: 0.10,
                b: 0.09,
                a: 0.10 * self.alpha,
            }
        } else {
            Color {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.10 * self.alpha,
            }
        };

        frame.stroke(
            &Path::line(Point::new(1.5, cy), Point::new((w - 1.5).max(1.5), cy)),
            Stroke::default()
                .with_color(track)
                .with_width(3.0)
                .with_line_cap(LineCap::Round),
        );

        let fill_w = (w - 3.0).max(0.0) * self.progress.clamp(0.0, 1.0);
        if fill_w > 0.5 {
            let bar_color = if self.failed {
                rgb(0xe18b79)
            } else {
                rgb(0xd97757)
            };
            frame.stroke(
                &Path::line(Point::new(1.5, cy), Point::new(1.5 + fill_w, cy)),
                Stroke::default()
                    .with_color(faded(bar_color, self.alpha))
                    .with_width(3.0)
                    .with_line_cap(LineCap::Round),
            );
        }

        vec![frame.into_geometry()]
    }
}

/// Renders the draggable splash window with animated mascot, brand column,
/// progress bar, and an `Exit` button if runtime library verification failed.
pub fn view<'a>(splash: &Splash, now: Instant) -> Element<'a, Message> {
    let elapsed_s = splash.elapsed(now).as_secs_f32();
    let lib_failed = splash.libraries_checked && !splash.libraries_ok;
    let progress = splash.display_progress.clamp(0.0, 1.0);
    let pct = (progress * 100.0).round() as u8;
    let light = is_light();

    let outro = splash.fade_out_opacity(now);
    let intro = ease_out_cubic(phase(elapsed_s, 0.0, 0.28)) * outro;
    let text_k = ease_out_cubic(phase(elapsed_s, 0.04, 0.28)) * outro;
    let bar_k = ease_out_cubic(phase(elapsed_s, 0.08, 0.28)) * outro;

    let mascot_panel = container(splash_mascot(elapsed_s, progress, intro))
        .width(214.0)
        .height(Length::Fill)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center)
        .padding(Padding {
            top: 16.0,
            bottom: 12.0,
            left: 14.0,
            right: 8.0,
        });

    let version_pill = container(
        text(crate::version_text())
            .font(FONT_SEMIBOLD)
            .size(9.5)
            .color(faded(rgb(0xd97757), text_k)),
    )
    .padding(Padding {
        top: 3.0,
        bottom: 3.0,
        left: 9.0,
        right: 9.0,
    })
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgba(0xd977571a), text_k))),
        border: Border {
            color: faded(rgba(0xd9775748), text_k),
            width: 1.0,
            radius: 999.0.into(),
        },
        ..container::Style::default()
    });

    let top_logo: Element<'a, Message> = if splash.libraries_ready() {
        image(current_logo().clone())
            .width(22)
            .height(22)
            .content_fit(ContentFit::Contain)
            .opacity(intro)
            .into()
    } else {
        space().width(22).height(22).into()
    };

    let top_row = row![
        top_logo,
        space().width(Length::Fill),
        version_pill,
    ]
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let brand_block = column![
        brand_wordmark(26.0, text_k),
        text(crate::i18n::t("splash.unified_crm_workspace"))
            .font(FONT_MEDIUM)
            .size(11.5)
            .color(faded(rgb(0xc8c4bf), text_k)),
        text(crate::i18n::t("splash.clients_deals_finance_team"))
            .font(FONT_LIGHT)
            .size(9.5)
            .color(faded(rgb(0x898d91), text_k)),
    ]
    .spacing(5.0)
    .width(Length::Fill);

    let progress_bar = Canvas::new(CleanProgressBar {
        progress,
        alpha: bar_k,
        light,
        failed: lib_failed,
    })
    .width(Length::Fill)
    .height(8.0);

    let status_right: Element<'a, Message> = if lib_failed {
        button(
            text("Exit")
                .font(FONT_SEMIBOLD)
                .size(9.5)
                .color(faded(rgb(0xe18b79), bar_k)),
        )
        .padding(Padding {
            top: 2.0,
            bottom: 2.0,
            left: 8.0,
            right: 8.0,
        })
        .on_press(Message::Close)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(faded(
                    if hovered { rgba(0xe18b7934) } else { rgba(0xe18b791c) },
                    bar_k,
                ))),
                border: Border {
                    color: faded(rgba(0xe18b7955), bar_k),
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..button::Style::default()
            }
        })
        .into()
    } else {
        text(format!("{pct}%"))
            .font(FONT_MEDIUM)
            .size(10.0)
            .color(faded(rgb(0x898d91), bar_k))
            .into()
    };

    let status_row = row![
        text(stage_label(splash))
            .font(FONT_LIGHT)
            .size(10.0)
            .color(faded(
                if lib_failed { rgb(0xe18b79) } else { rgb(0xa8a39e) },
                bar_k,
            ))
            .width(Length::Fill),
        status_right,
    ]
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let right_col = container(
        column![
            top_row,
            space().height(Length::Fill),
            brand_block,
            space().height(Length::Fill),
            column![status_row, progress_bar]
                .spacing(8.0)
                .width(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(Padding {
        top: 24.0,
        bottom: 24.0,
        left: 24.0,
        right: 26.0,
    });

    let layout = row![mascot_panel, right_col]
        .width(Length::Fill)
        .height(Length::Fill);

    let bg_layer: Element<'a, Message> = backdrop::view();

    let outer_frame = container(space())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: None,
            border: Border {
                color: faded(rgba(0xffffff1e), outro),
                width: 1.0,
                radius: 10.0.into(),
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

    mouse_area(
        stack![bg_layer, glyph_warmup, layout, outer_frame]
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(Message::DragSplash)
    .into()
}
