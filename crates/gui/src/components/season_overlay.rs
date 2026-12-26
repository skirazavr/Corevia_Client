//! Non-blocking GPU-accelerated seasonal ambient overlay (particles + festive garland).
//!
//! Renders deterministic, zero-allocation seasonal effects across the Corevia desktop window:
//! - `Christmas`: gentle snowfall, warm gold sparks, and a glowing red/gold/emerald garland beneath the title bar.
//! - `NewYear`: drifting champagne/cyan/gold confetti and a festive gold/cyan/violet garland.
//! - `Winter`: crisp Arctic snowfall.
//! - `Valentine`: gently rising translucent pink mini hearts.
//! - `Spring`: drifting pastel sakura petals.
//! - `Summer`: softly pulsing golden fireflies.
//! - `Autumn`: swaying falling amber/terracotta leaves.
//! - `Halloween`: floating mystic violet/orange wisps and tiny fluttering bats.

use crate::theme::{faded, is_light, raw_rgb};
use crate::Message;
use corevia_core::season::Season;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path};
use iced::widget::stack;
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme};
use std::f32::consts::PI;

struct SeasonOverlayCanvas {
    season: Season,
    time_s: f32,
    opacity: f32,
}

/// Renders the non-blocking seasonal overlay (ambient particles + GPU WGSL bloom garland)
/// scaled by `opacity` (`0.0..=1.0`) for smooth seasonal transitions.
pub fn view(season: Season, time_s: f32, opacity: f32) -> Element<'static, Message> {
    let opacity = opacity.clamp(0.0, 1.0);
    let particles: Element<'static, Message> = Canvas::new(SeasonOverlayCanvas {
        season,
        time_s,
        opacity,
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into();

    if matches!(season, Season::Christmas | Season::NewYear) {
        stack![
            particles,
            crate::components::garland_bloom::view(season, time_s, opacity)
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    } else {
        particles
    }
}

/// Deterministic pseudo-random helper in `[0.0, 1.0]` for particle index `i` and channel `salt`.
fn hash01(i: usize, salt: u32) -> f32 {
    let mut x = (i as u32).wrapping_mul(0x9e37_79b9) ^ salt.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    (x as f32) / (u32::MAX as f32)
}

impl canvas::Program<Message> for SeasonOverlayCanvas {
    type State = ();

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        mouse::Interaction::None
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        if self.season == Season::None || bounds.width < 10.0 || bounds.height < 10.0 {
            return vec![frame.into_geometry()];
        }

        let w = bounds.width;
        let h = bounds.height;
        let t = self.time_s;
        let light = is_light();

        // Lightweight deterministic ambient particles
        let count: usize = match self.season {
            Season::Christmas | Season::Winter => 42,
            Season::Spring | Season::Autumn | Season::NewYear | Season::Easter | Season::WomensDay | Season::KnowledgeDay => 28,
            Season::Valentine | Season::Summer | Season::Halloween => 24,
            Season::None => 0,
        };

        let is_rising = matches!(
            self.season,
            Season::Valentine | Season::Summer | Season::Halloween
        );

        for i in 0..count {
            let depth = 0.35 + hash01(i, 1) * 0.85;
            let base_x = hash01(i, 2) * w;
            let base_y = hash01(i, 3) * h;
            let phase = hash01(i, 4) * PI * 2.0;
            let speed = match self.season {
                Season::Summer | Season::Halloween => 12.0 + depth * 18.0,
                Season::Valentine => 18.0 + depth * 24.0,
                _ => 22.0 + depth * 36.0,
            };
            let sway = (t * (0.7 + depth * 0.5) + phase).sin() * (14.0 + depth * 18.0);
            let x = (base_x + sway).rem_euclid(w + 24.0) - 12.0;
            let y = if is_rising {
                (base_y - t * speed).rem_euclid(h + 24.0) - 12.0
            } else {
                (base_y + t * speed).rem_euclid(h + 24.0) - 12.0
            };
            let alpha = (0.20 + depth * 0.32) * (if light { 0.85 } else { 1.0 }) * self.opacity;

            match self.season {
                Season::Winter | Season::Christmas => {
                    let is_gold = self.season == Season::Christmas && i % 6 == 0;
                    let col = if is_gold {
                        faded(raw_rgb(if light { 0xd97706 } else { 0xfbbf24 }), alpha * 0.85)
                    } else {
                        faded(raw_rgb(if light { 0x6495bd } else { 0xe6f4ff }), alpha)
                    };
                    let r = 1.2 + depth * 1.8;
                    frame.fill(&Path::circle(Point::new(x, y), r), col);
                }
                Season::Valentine => {
                    let palette = [0xfb7185_u32, 0xf472b6, 0xfda4af, 0xe11d48];
                    let col = faded(raw_rgb(palette[i % palette.len()]), alpha * 0.85);
                    let r = 3.8 + depth * 3.5;
                    draw_heart(&mut frame, x, y, r, col);
                }
                Season::Spring => {
                    let palette = [0xf9a8d4_u32, 0xfbcfe8, 0xf472b6, 0xfce7f3];
                    let col = faded(raw_rgb(palette[i % palette.len()]), alpha * 0.9);
                    let r = 3.6 + depth * 2.8;
                    let ang = t * (0.8 + hash01(i, 5)) + phase;
                    draw_petal(&mut frame, x, y, r, ang, col);
                }
                Season::Summer => {
                    let pulse = 0.45 + 0.55 * (t * 2.6 + phase).sin();
                    let col = faded(
                        raw_rgb(if light { 0xd97706 } else { 0xfde047 }),
                        alpha * pulse * 0.95,
                    );
                    let r = (1.6 + depth * 1.9) * (0.8 + pulse * 0.35);
                    frame.fill(&Path::circle(Point::new(x, y), r), col);
                }
                Season::Autumn => {
                    let palette = [0xd97757_u32, 0xf59e0b, 0xb45309, 0xdc2626, 0xfbbf24];
                    let col = faded(raw_rgb(palette[i % palette.len()]), alpha * 0.88);
                    let r = 4.2 + depth * 3.4;
                    let ang = t * (0.9 + hash01(i, 5)) + phase;
                    draw_petal(&mut frame, x, y, r, ang, col);
                }
                Season::Halloween => {
                    let pulse = 0.55 + 0.45 * (t * 2.2 + phase).sin();
                    if i % 5 == 0 {
                        let col = faded(
                            raw_rgb(if light { 0x4c1d95 } else { 0xc084fc }),
                            alpha * pulse * 0.9,
                        );
                        draw_bat(&mut frame, x, y, 4.2 + depth * 2.8, t * 8.0 + phase, col);
                    } else {
                        let hex = if i % 2 == 0 { 0xa855f7 } else { 0xf97316 };
                        frame.fill(
                            &Path::circle(Point::new(x, y), 1.8 + depth * 1.6),
                            faded(raw_rgb(hex), alpha * pulse * 0.85),
                        );
                    }
                }
                Season::NewYear => {
                    let palette = [0xfbbf24_u32, 0xfde68a, 0x38bdf8, 0xf472b6, 0xe2e8f0];
                    let col = faded(raw_rgb(palette[i % palette.len()]), alpha * 0.9);
                    let rw = 3.2 + depth * 2.4;
                    let rh = 1.6 + depth * 1.2;
                    frame.fill(&Path::rectangle(Point::new(x, y), Size::new(rw, rh)), col);
                }
                Season::Easter => {
                    let palette = [0xc4b5fd_u32, 0x6ee7b7, 0xfde68a, 0xf9a8d4];
                    let col = faded(raw_rgb(palette[i % palette.len()]), alpha * 0.9);
                    let r = 3.2 + depth * 2.4;
                    let ang = t * (0.7 + hash01(i, 5)) + phase;
                    draw_petal(&mut frame, x, y, r, ang, col);
                }
                Season::WomensDay => {
                    let palette = [0xf472b6_u32, 0xfacc15, 0xf9a8d4, 0xfde047];
                    let col = faded(raw_rgb(palette[i % palette.len()]), alpha * 0.9);
                    let r = 3.5 + depth * 2.6;
                    let ang = t * (0.8 + hash01(i, 5)) + phase;
                    draw_petal(&mut frame, x, y, r, ang, col);
                }
                Season::KnowledgeDay => {
                    let palette = [0xf59e0b_u32, 0xd97706, 0x60a5fa, 0xfbbf24];
                    let col = faded(raw_rgb(palette[i % palette.len()]), alpha * 0.88);
                    let r = 3.8 + depth * 3.0;
                    let ang = t * (0.85 + hash01(i, 5)) + phase;
                    draw_petal(&mut frame, x, y, r, ang, col);
                }
                Season::None => {}
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Renders a short, celebratory burst of gravity-arcing confetti ribbons (`progress` in `0.0..=1.0`).
pub fn celebration_view<'a>(progress: f32) -> Element<'a, Message> {
    Canvas::new(CelebrationCanvas {
        progress: progress.clamp(0.0, 1.0),
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

struct CelebrationCanvas {
    progress: f32,
}

impl canvas::Program<Message> for CelebrationCanvas {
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
        if self.progress <= 0.001 || self.progress >= 0.999 {
            return vec![frame.into_geometry()];
        }
        let t = self.progress;
        let fade = if t > 0.65 {
            1.0 - (t - 0.65) / 0.35
        } else {
            1.0
        };
        let palette = [0xd97757_u32, 0x8faf9a, 0x7fa8d1, 0xfbbf24, 0xf472b6, 0xe8e4df];
        let origin_x = bounds.width * 0.5;
        let origin_y = 64.0;
        for i in 0..36 {
            let spread = (hash01(i, 11) - 0.5) * 2.0;
            let vx = spread * (160.0 + hash01(i, 12) * 280.0);
            let vy = -(90.0 + hash01(i, 13) * 180.0);
            let gravity = 520.0;
            let x = origin_x + vx * t;
            let y = origin_y + vy * t + 0.5 * gravity * t * t;
            let w = 4.0 + hash01(i, 14) * 4.5;
            let h = 2.4 + hash01(i, 15) * 2.5;
            let col = faded(raw_rgb(palette[i % palette.len()]), 0.88 * fade);
            frame.fill(&Path::rectangle(Point::new(x, y), Size::new(w, h)), col);
        }
        vec![frame.into_geometry()]
    }
}

fn draw_heart(frame: &mut Frame, cx: f32, cy: f32, r: f32, color: iced::Color) {
    let heart = Path::new(|b| {
        b.move_to(Point::new(cx, cy + r * 0.72));
        b.bezier_curve_to(
            Point::new(cx - r * 1.1, cy + r * 0.1),
            Point::new(cx - r * 0.9, cy - r * 0.85),
            Point::new(cx, cy - r * 0.22),
        );
        b.bezier_curve_to(
            Point::new(cx + r * 0.9, cy - r * 0.85),
            Point::new(cx + r * 1.1, cy + r * 0.1),
            Point::new(cx, cy + r * 0.72),
        );
        b.close();
    });
    frame.fill(&heart, color);
}

fn draw_petal(frame: &mut Frame, cx: f32, cy: f32, r: f32, ang: f32, color: iced::Color) {
    let (sa, ca) = ang.sin_cos();
    let rot = |lx: f32, ly: f32| Point::new(cx + lx * ca - ly * sa, cy + lx * sa + ly * ca);
    let p = Path::new(|b| {
        b.move_to(rot(0.0, -r));
        b.quadratic_curve_to(rot(r * 0.85, 0.0), rot(0.0, r));
        b.quadratic_curve_to(rot(-r * 0.85, 0.0), rot(0.0, -r));
        b.close();
    });
    frame.fill(&p, color);
}

fn draw_bat(frame: &mut Frame, cx: f32, cy: f32, r: f32, flap_phase: f32, color: iced::Color) {
    let flap = flap_phase.sin() * r * 0.45;
    let bat = Path::new(|b| {
        b.move_to(Point::new(cx, cy));
        b.quadratic_curve_to(
            Point::new(cx - r * 0.8, cy - r * 0.55 + flap),
            Point::new(cx - r * 1.4, cy + flap),
        );
        b.quadratic_curve_to(Point::new(cx - r * 0.6, cy + r * 0.35), Point::new(cx, cy + r * 0.24));
        b.quadratic_curve_to(
            Point::new(cx + r * 0.6, cy + r * 0.35),
            Point::new(cx + r * 1.4, cy + flap),
        );
        b.quadratic_curve_to(
            Point::new(cx + r * 0.8, cy - r * 0.55 + flap),
            Point::new(cx, cy),
        );
        b.close();
    });
    frame.fill(&bat, color);
}
