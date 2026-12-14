//! Animated startup splash screen matching `crates/gui/src/views/splash.rs` 1-to-1:
//! `560×264` borderless draggable window with `FoxMascot`, brand column,
//! `CleanProgressBar` vector canvas, library verification gate, and smooth fade-out.

use crate::components::mascot::{fox_mascot, FoxMascotProps, MascotMood};
use crate::theme::{
    backdrop_image, ease_in_out_cubic, ease_out_cubic, faded, logo_image, spaced, Palette,
    FONT_FAMILY,
};
use corevia_core::i18n;
use gpui::{
    canvas, div, img, point, px, App, Context, FontWeight, InteractiveElement, IntoElement,
    LineCap, LineJoin, ObjectFit, ParentElement, PathBuilder, PathStyle, Render, Rgba,
    SharedString, StatefulInteractiveElement, StrokeOptions, Styled, StyledImage, Window,
    WindowControlArea,
};
use std::f32::consts::PI;
use std::time::{Duration, Instant};

pub const WIDTH: f32 = 560.0;
pub const HEIGHT: f32 = 264.0;

const TOTAL_DURATION: Duration = Duration::from_millis(1850);
const FADE_OUT_DURATION: Duration = Duration::from_millis(340);

fn phase(elapsed_s: f32, start: f32, duration: f32) -> f32 {
    ((elapsed_s - start) / duration).clamp(0.0, 1.0)
}

fn progress_curve(elapsed_s: f32) -> f32 {
    let u = (elapsed_s / 1.78).clamp(0.0, 1.0);
    let base = ease_in_out_cubic(u);
    let subtle = (u * PI * 2.0).sin() * 0.015 * (1.0 - u);
    (base + subtle).clamp(0.0, 1.0)
}

fn stage_label(progress: f32, libraries_ok: bool) -> &'static str {
    if !libraries_ok && progress >= 0.30 {
        return "Missing required libraries";
    }
    if progress < 0.25 {
        i18n::t("splash.starting_corevia")
    } else if progress < 0.52 {
        i18n::t("splash.checking_libraries")
    } else if progress < 0.78 {
        i18n::t("splash.initializing_modules")
    } else if progress < 0.97 {
        i18n::t("splash.preparing_interface")
    } else {
        i18n::t("common.ready")
    }
}

fn clean_progress_bar(progress: f32, alpha: f32, light: bool, failed: bool, p: Palette) -> impl IntoElement {
    let track = if light {
        let mut c = Rgba {
            r: 0.12,
            g: 0.10,
            b: 0.09,
            a: 0.10,
        };
        c.a *= alpha;
        c
    } else {
        let mut c = Rgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.10,
        };
        c.a *= alpha;
        c
    };
    let bar_color = faded(if failed { p.danger() } else { p.accent() }, alpha);

    canvas(
        |bounds, _, _| bounds,
        move |bounds, _, window, _| {
            let x0 = f32::from(bounds.origin.x);
            let w = f32::from(bounds.size.width);
            let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
            let make_style = || {
                PathStyle::Stroke(StrokeOptions {
                    line_width: 3.0,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Default::default()
                })
            };

            let mut track_b = PathBuilder::stroke(px(3.0)).with_style(make_style());
            track_b.move_to(point(px(x0 + 1.5), px(cy)));
            track_b.line_to(point(px(x0 + (w - 1.5).max(1.5)), px(cy)));
            if let Ok(path) = track_b.build() {
                window.paint_path(path, track);
            }

            let fill_w = (w - 3.0).max(0.0) * progress.clamp(0.0, 1.0);
            if fill_w > 0.5 {
                let mut fill_b = PathBuilder::stroke(px(3.0)).with_style(make_style());
                fill_b.move_to(point(px(x0 + 1.5), px(cy)));
                fill_b.line_to(point(px(x0 + 1.5 + fill_w), px(cy)));
                if let Ok(path) = fill_b.build() {
                    window.paint_path(path, bar_color);
                }
            }
        },
    )
    .w_full()
    .h(px(8.0))
}

pub struct SplashView {
    started_at: Instant,
    fade_out_started: Option<Instant>,
    libraries_ok: bool,
    palette: Palette,
    on_complete: Option<Box<dyn FnOnce(&mut Window, &mut App)>>,
}

impl SplashView {
    pub fn new(
        palette: Palette,
        on_complete: impl FnOnce(&mut Window, &mut App) + 'static,
    ) -> Self {
        let libraries_ok = i18n::verify_libraries()
            && corevia_core::assets::verify_libraries()
            && corevia_core::theme_palette::verify_libraries();

        Self {
            started_at: Instant::now(),
            fade_out_started: None,
            libraries_ok,
            palette,
            on_complete: Some(Box::new(on_complete)),
        }
    }
}

impl Render for SplashView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let elapsed = now.saturating_duration_since(self.started_at);
        let elapsed_s = elapsed.as_secs_f32();

        if self.libraries_ok && elapsed >= TOTAL_DURATION && self.fade_out_started.is_none() {
            self.fade_out_started = Some(now);
        }

        if let Some(fade_start) = self.fade_out_started
            && now.saturating_duration_since(fade_start) >= FADE_OUT_DURATION
        {
            if let Some(cb) = self.on_complete.take() {
                cb(window, cx);
            }
            return div().size_full().into_any_element();
        }

        window.request_animation_frame();

        let outro = self
            .fade_out_started
            .map(|s| {
                let t = (now.saturating_duration_since(s).as_secs_f32()
                    / FADE_OUT_DURATION.as_secs_f32())
                .clamp(0.0, 1.0);
                1.0 - ease_out_cubic(t)
            })
            .unwrap_or(1.0);

        let raw_progress = progress_curve(elapsed_s);
        let lib_failed = !self.libraries_ok && raw_progress >= 0.35;
        let progress = if lib_failed { 0.35 } else { raw_progress };
        let pct = (progress * 100.0).round() as u8;

        let intro = ease_out_cubic(phase(elapsed_s, 0.0, 0.38)) * outro;
        let text_k = ease_out_cubic(phase(elapsed_s, 0.08, 0.38)) * outro;
        let bar_k = ease_out_cubic(phase(elapsed_s, 0.16, 0.36)) * outro;

        let p = self.palette;

        let mascot_panel = div()
            .w(px(214.0))
            .h_full()
            .pt(px(16.0))
            .pb(px(12.0))
            .pl(px(14.0))
            .pr(px(8.0))
            .flex()
            .items_center()
            .justify_center()
            .child(fox_mascot(
                FoxMascotProps {
                    mood: MascotMood::LookingAtUser,
                    time_s: elapsed_s,
                    user_progress: progress,
                    left_closed: 0.0,
                    right_closed: 0.0,
                    shy: 0.0,
                    alert: 0.0,
                    fade: intro,
                    light: p.light,
                },
                196.0,
                178.0,
            ));

        let version_pill = div()
            .py(px(3.0))
            .px(px(9.0))
            .rounded(px(999.0))
            .bg(faded(p.rgba(0xd977571a), text_k))
            .border_1()
            .border_color(faded(p.rgba(0xd9775748), text_k))
            .text_size(px(9.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(faded(p.accent(), text_k))
            .child(SharedString::from(format!("v{}", env!("CARGO_PKG_VERSION"))));

        let top_row = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div().opacity(intro).child(
                    img(logo_image(p.light))
                        .w(px(22.0))
                        .h(px(22.0))
                        .object_fit(ObjectFit::Contain),
                ),
            )
            .child(version_pill);

        let brand_block = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(faded(p.c(0xf2eee9), text_k))
                    .child(SharedString::from(spaced("COREVIA", 3.0, 22.0))),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(faded(p.c(0xc8c4bf), text_k))
                    .child(SharedString::from(
                        i18n::t("splash.unified_crm_workspace").to_string(),
                    )),
            )
            .child(
                div()
                    .text_size(px(9.5))
                    .font_weight(FontWeight::LIGHT)
                    .text_color(faded(p.text_muted(), text_k))
                    .child(SharedString::from(
                        i18n::t("splash.clients_deals_finance_team").to_string(),
                    )),
            );

        let status_right: gpui::AnyElement = if lib_failed {
            div()
                .id("splash-exit-btn")
                .py(px(2.0))
                .px(px(8.0))
                .rounded(px(6.0))
                .bg(faded(p.rgba(0xe18b791c), bar_k))
                .border_1()
                .border_color(faded(p.rgba(0xe18b7955), bar_k))
                .cursor_pointer()
                .hover(|s| s.bg(faded(p.rgba(0xe18b7934), bar_k)))
                .on_click(|_, _, cx| cx.quit())
                .text_size(px(9.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(faded(p.danger(), bar_k))
                .child("Exit")
                .into_any_element()
        } else {
            div()
                .text_size(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(faded(p.text_muted(), bar_k))
                .child(SharedString::from(format!("{pct}%")))
                .into_any_element()
        };

        let status_row = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::LIGHT)
                    .text_color(faded(
                        if lib_failed { p.danger() } else { p.c(0xa8a39e) },
                        bar_k,
                    ))
                    .child(SharedString::from(
                        stage_label(progress, self.libraries_ok).to_string(),
                    )),
            )
            .child(status_right);

        let right_col = div()
            .flex_1()
            .h_full()
            .pt(px(24.0))
            .pb(px(24.0))
            .pl(px(24.0))
            .pr(px(26.0))
            .flex()
            .flex_col()
            .justify_between()
            .child(top_row)
            .child(brand_block)
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(status_row)
                    .child(clean_progress_bar(progress, bar_k, p.light, lib_failed, p)),
            );

        div()
            .relative()
            .size_full()
            .font_family(FONT_FAMILY)
            .bg(p.bg_root())
            .window_control_area(WindowControlArea::Drag)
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
                    .child(mascot_panel)
                    .child(right_col),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(faded(p.rgba(0xffffff1e), outro)),
            )
            .into_any_element()
    }
}
