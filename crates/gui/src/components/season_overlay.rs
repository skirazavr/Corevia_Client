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
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, Path, Stroke};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme};
use std::f32::consts::PI;

struct SeasonOverlayCanvas {
    season: Season,
    time_s: f32,
}

/// Renders the non-blocking seasonal overlay canvas filling the window below the title bar.
pub fn view(season: Season, time_s: f32) -> Element<'static, Message> {
    Canvas::new(SeasonOverlayCanvas { season, time_s })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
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

        // 0. Subtle 1.5 px seasonal accent hairline right beneath the title bar
        let accent_col = faded(raw_rgb(self.season.accent_hex()), if light { 0.42 } else { 0.34 });
        frame.fill(&Path::rectangle(Point::new(0.0, 0.0), Size::new(w, 1.5)), accent_col);

        // 1. Festive top string-light garland for Christmas and New Year
        if matches!(self.season, Season::Christmas | Season::NewYear) {
            draw_garland(&mut frame, w, t, self.season, light);
        }

        // 2. Lightweight deterministic ambient particles
        let count: usize = match self.season {
            Season::Christmas | Season::Winter => 42,
            Season::Spring | Season::Autumn | Season::NewYear => 28,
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
            let alpha = (0.20 + depth * 0.32) * if light { 0.85 } else { 1.0 };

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
                Season::None => {}
            }
        }

        vec![frame.into_geometry()]
    }
}

fn draw_garland(frame: &mut Frame, w: f32, t: f32, season: Season, light: bool) {
    let span = 128.0_f32;
    let swags = (w / span).ceil() as usize + 1;
    let wire = Path::new(|b| {
        b.move_to(Point::new(0.0, 2.0));
        for i in 0..swags {
            let x0 = i as f32 * span;
            let xm = x0 + span * 0.5;
            let x1 = x0 + span;
            b.quadratic_curve_to(Point::new(xm, 26.0), Point::new(x1, 2.0));
        }
    });
    let wire_col = if light {
        faded(raw_rgb(0x334155), 0.48)
    } else {
        faded(raw_rgb(0x94a3b8), 0.44)
    };
    frame.stroke(
        &wire,
        Stroke::default()
            .with_width(1.6)
            .with_color(wire_col)
            .with_line_cap(LineCap::Round),
    );

    let palette: [u32; 4] = if season == Season::NewYear {
        [0xfbbf24, 0x38bdf8, 0xc084fc, 0xe0f2fe]
    } else {
        [0xef4444, 0xfbbf24, 0x22c55e, 0xfef3c7]
    };

    let spacing = 48.0_f32;
    let count = ((w - 20.0).max(0.0) / spacing) as usize;
    let start_x = (w - (count.saturating_sub(1) as f32) * spacing) * 0.5;

    for i in 0..count {
        let bx = start_x + i as f32 * spacing;
        let local_t = (bx % span) / span;
        let inv = 1.0 - local_t;
        let by = inv * inv * 2.0 + 2.0 * inv * local_t * 26.0 + local_t * local_t * 2.0;
        let slope = (local_t - 0.5) * 0.28;
        let (ss, cs) = slope.sin_cos();
        let rot = |lx: f32, ly: f32| Point::new(bx + lx * cs - ly * ss, by + lx * ss + ly * cs);
        let hex = palette[i % palette.len()];
        let twinkle = 0.62 + 0.38 * (t * (1.8 + (i % 4) as f32 * 0.35) + i as f32 * 0.7).sin();

        // Angled socket following wire slope
        let cap = Path::new(|b| {
            b.move_to(rot(-2.4, -0.5));
            b.line_to(rot(2.4, -0.5));
            b.line_to(rot(2.4, 3.8));
            b.line_to(rot(-2.4, 3.8));
            b.close();
        });
        frame.fill(&cap, faded(raw_rgb(0x475569), 0.92));

        // Soft 3-layer concentric glow halo (zero blur filter overhead)
        let bulb_center = rot(0.0, 9.2);
        frame.fill(
            &Path::circle(bulb_center, 14.0),
            faded(raw_rgb(hex), 0.16 * twinkle),
        );
        frame.fill(
            &Path::circle(bulb_center, 8.5),
            faded(raw_rgb(hex), 0.32 * twinkle),
        );

        // Angled teardrop LED bulb
        let bulb = Path::new(|b| {
            b.move_to(rot(0.0, 3.6));
            b.bezier_curve_to(rot(4.8, 5.8), rot(4.5, 14.0), rot(0.0, 15.0));
            b.bezier_curve_to(rot(-4.5, 14.0), rot(-4.8, 5.8), rot(0.0, 3.6));
            b.close();
        });
        frame.fill(&bulb, faded(raw_rgb(hex), 0.96 * twinkle));
        frame.fill(
            &Path::circle(rot(-1.2, 7.6), 1.2),
            faded(raw_rgb(0xffffff), 0.78 * twinkle),
        );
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
