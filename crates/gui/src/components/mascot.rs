//! Animated Corevia fox mascot canvas component (`FoxMascot`) and splash-screen wrapper.
//!
//! Renders the friendly fox illustration with a multi-color band-free RGB aurora nebula,
//! cosmic orbital accents, floating bokeh/sparkles, smoothly damped mouse-tracking eyes,
//! hover petting reactions, and continuously morphed arms that transition seamlessly
//! between resting/waving and eye-covering poses.

use crate::theme::{faded, is_light, raw_rgb, raw_rgba};
use crate::Message;
use corevia_core::season::{active_season, Season};
use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};
use std::f32::consts::PI;

/// Expressive state of the `FoxMascot` illustration derived from login input and error state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MascotMood {
    Idle,
    LookingAtUser,
    CoveringEyes,
    Peeking,
    Alert,
}

/// Persistent per-canvas smoothing state for damped eye gaze and hover/petting transitions.
#[derive(Debug, Default)]
pub struct MascotState {
    last_time_s: f32,
    gaze_x: f32,
    gaze_y: f32,
    pet_happy: f32,
}

/// Iced canvas program that renders the animated fox mascot, background aura,
/// and smoothly damped blinking/gaze/blush/arm reactions.
pub struct FoxMascot {
    pub mood: MascotMood,
    pub time_s: f32,
    pub user_progress: f32,
    pub left_closed: f32,
    pub right_closed: f32,
    pub shy: f32,
    pub alert: f32,
    pub fade: f32,
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn quad_bezier(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), t: f32) -> (f32, f32) {
    let inv = 1.0 - t;
    let x = inv * inv * p0.0 + 2.0 * inv * t * p1.0 + t * t * p2.0;
    let y = inv * inv * p0.1 + 2.0 * inv * t * p1.1 + t * t * p2.1;
    (x, y)
}

/// Draws a tiny cute heart centered at `(cx, cy)` with scale `r`.
fn draw_mini_heart(frame: &mut Frame, cx: f32, cy: f32, r: f32, color: Color) {
    let heart = Path::new(|b| {
        b.move_to(Point::new(cx, cy + r * 0.75));
        b.bezier_curve_to(
            Point::new(cx - r * 1.15, cy + r * 0.1),
            Point::new(cx - r * 0.95, cy - r * 0.85),
            Point::new(cx, cy - r * 0.25),
        );
        b.bezier_curve_to(
            Point::new(cx + r * 0.95, cy - r * 0.85),
            Point::new(cx + r * 1.15, cy + r * 0.1),
            Point::new(cx, cy + r * 0.75),
        );
        b.close();
    });
    frame.fill(&heart, color);
}

/// Draws a smooth, band-free Gaussian-like radial glow using 22 ultra-soft translucent layers.
fn draw_soft_glow(frame: &mut Frame, cx: f32, cy: f32, max_r: f32, base: Color, peak_alpha: f32) {
    const STEPS: usize = 22;
    for i in 0..STEPS {
        let frac = i as f32 / (STEPS as f32 - 1.0); // 0.0 (outer) -> 1.0 (inner)
        let r = max_r * (1.0 - frac * 0.84);
        // Smooth quadratic ramp keeps each individual layer alpha tiny (< 0.02), eliminating rings.
        let layer_alpha = peak_alpha * (0.045 + 0.085 * frac * frac);
        let col = Color {
            a: layer_alpha.clamp(0.0, 1.0),
            ..base
        };
        frame.fill(&Path::circle(Point::new(cx, cy), r), col);
    }
}

/// Shared visual parameters for drawing one continuously morphed fox arm.
struct ArmStyle<'a> {
    fur: Color,
    cocoa: Color,
    stroke_main: Stroke<'a>,
    stroke_thin: Stroke<'a>,
}

/// Draws one seamless fox arm that smoothly morphs along a curved arc from its resting/waving
/// pose (`progress = 0.0`) directly to covering the eye (`progress = 1.0`), with zero shoulder
/// seam and zero black divider line across the wrist.
#[allow(clippy::too_many_arguments)]
fn draw_morphed_arm(
    frame: &mut Frame,
    p: &impl Fn(f32, f32) -> Point,
    is_left: bool,
    progress: f32,
    by: f32,
    hx: f32,
    hy: f32,
    wave_angle: f32,
    style: &ArmStyle<'_>,
) {
    let u = progress.clamp(0.0, 1.0);
    let sign = if is_left { -1.0_f32 } else { 1.0_f32 };

    // Shoulder anchors strictly matched to the torso & chin outline (never jump or notch the chin)
    let sh_top = (
        160.0 + sign * lerp(28.0, 26.5, u),
        lerp(169.0 + by, 177.5 + hy, u),
    );
    let sh_bot = (160.0 + sign * 38.0, 198.0 + by);
    let sh_mid_in = (160.0 + sign * 23.0, 189.0 + by);

    // Continuous Bezier arc for the paw center & smooth angular orientation.
    // Topology is always untwisted: sh_top -> elbow_a -> w_a -> tip -> w_b -> elbow_b -> sh_bot.
    let (paw_c, ang, elbow_a, elbow_b) = if is_left {
        let p0 = (104.5, 221.0 + by);
        let p1 = (88.0, 168.0 + by);
        let p2 = (134.0 + hx, 129.0 + hy);
        let pc = quad_bezier(p0, p1, p2, u);
        // Swing outward-up: 1.72 rad (down-left) -> PI (left) -> 4.85 rad (up onto left eye)
        let a = lerp(1.72, 4.85, u);
        // elbow_a connects sh_top -> w_a (outer-top when resting, inner-top when raised)
        let ea = quad_bezier((105.0, 186.0 + by), (102.0, 168.0 + by), (122.0, 168.0 + by), u);
        // elbow_b connects w_b -> sh_bot (inner-bottom when resting, outer-bottom when raised)
        let eb = quad_bezier((118.0, 206.0 + by), (94.0, 198.0 + by), (95.0, 174.0 + by), u);
        (pc, a, ea, eb)
    } else {
        let wy = wave_angle * (1.0 - u);
        let p0 = (249.0, 161.0 + by + wy);
        let p1 = (245.0, 126.0 + by);
        let p2 = (186.0 + hx, 129.0 + hy);
        let pc = quad_bezier(p0, p1, p2, u);
        // Swing inward-up directly from waving (-0.52 rad) onto right eye (-1.71 rad)
        let a = lerp(-0.52 + wy * 0.03, -1.71, u);
        // elbow_a connects sh_top -> w_a (upper/inner forearm edge)
        let ea = (lerp(215.0, 198.0, u), lerp(171.0, 168.0, u) + by + wy * 0.25);
        // elbow_b connects w_b -> sh_bot (lower/outer forearm edge)
        let eb = (lerp(222.0, 225.0, u), lerp(190.0, 174.0, u) + by + wy * 0.35);
        (pc, a, ea, eb)
    };

    let (sa, ca) = ang.sin_cos();
    let dir = (ca, sa);
    // Normal `side_n` stays strictly on the `sh_top` side across the entire 0.0..=1.0 sweep
    let side_n = if is_left { (-sa, ca) } else { (sa, -ca) };

    let wrist_hw = lerp(9.0, 11.8, u);
    let paw_hw = lerp(10.0, 14.2, u);
    let paw_len = lerp(11.0, 15.5, u);

    let wrist_c = (paw_c.0 - dir.0 * 5.0, paw_c.1 - dir.1 * 5.0);
    let w_a = (wrist_c.0 + side_n.0 * wrist_hw, wrist_c.1 + side_n.1 * wrist_hw);
    let w_b = (wrist_c.0 - side_n.0 * wrist_hw, wrist_c.1 - side_n.1 * wrist_hw);
    let tip = (paw_c.0 + dir.0 * paw_len, paw_c.1 + dir.1 * paw_len);

    // Control points for the plump rounded paw dome
    let c1_a = (
        w_a.0 + dir.0 * (paw_len * 0.85) + side_n.0 * (paw_hw - wrist_hw + 1.5),
        w_a.1 + dir.1 * (paw_len * 0.85) + side_n.1 * (paw_hw - wrist_hw + 1.5),
    );
    let c2_a = (
        tip.0 + side_n.0 * (paw_hw * 0.62) + dir.0 * 1.2,
        tip.1 + side_n.1 * (paw_hw * 0.62) + dir.1 * 1.2,
    );
    let c2_b = (
        tip.0 - side_n.0 * (paw_hw * 0.62) + dir.0 * 1.2,
        tip.1 - side_n.1 * (paw_hw * 0.62) + dir.1 * 1.2,
    );
    let c1_b = (
        w_b.0 + dir.0 * (paw_len * 0.85) - side_n.0 * (paw_hw - wrist_hw + 1.5),
        w_b.1 + dir.1 * (paw_len * 0.85) - side_n.1 * (paw_hw - wrist_hw + 1.5),
    );

    // 1. Unified arm + paw closed fill (overlaps inside torso shoulder to erase torso seam)
    let arm_fill = Path::new(|b| {
        b.move_to(p(sh_mid_in.0, sh_mid_in.1));
        b.line_to(p(sh_top.0, sh_top.1));
        b.quadratic_curve_to(p(elbow_a.0, elbow_a.1), p(w_a.0, w_a.1));
        b.bezier_curve_to(p(c1_a.0, c1_a.1), p(c2_a.0, c2_a.1), p(tip.0, tip.1));
        b.bezier_curve_to(p(c2_b.0, c2_b.1), p(c1_b.0, c1_b.1), p(w_b.0, w_b.1));
        b.quadratic_curve_to(p(elbow_b.0, elbow_b.1), p(sh_bot.0, sh_bot.1));
        b.close();
    });
    frame.fill(&arm_fill, style.fur);

    // 2. Cocoa paw fill using the EXACT same paw dome curves (no black wrist divider!)
    let wrist_dip = (wrist_c.0 - dir.0 * 3.0, wrist_c.1 - dir.1 * 3.0);
    let paw_fill = Path::new(|b| {
        b.move_to(p(w_a.0, w_a.1));
        b.bezier_curve_to(p(c1_a.0, c1_a.1), p(c2_a.0, c2_a.1), p(tip.0, tip.1));
        b.bezier_curve_to(p(c2_b.0, c2_b.1), p(c1_b.0, c1_b.1), p(w_b.0, w_b.1));
        b.quadratic_curve_to(p(wrist_dip.0, wrist_dip.1), p(w_a.0, w_a.1));
        b.close();
    });
    frame.fill(&paw_fill, style.cocoa);

    // 3. Single open outer contour stroke (zero seam at shoulder, zero divider at wrist)
    let arm_outline = Path::new(|b| {
        b.move_to(p(sh_top.0, sh_top.1));
        b.quadratic_curve_to(p(elbow_a.0, elbow_a.1), p(w_a.0, w_a.1));
        b.bezier_curve_to(p(c1_a.0, c1_a.1), p(c2_a.0, c2_a.1), p(tip.0, tip.1));
        b.bezier_curve_to(p(c2_b.0, c2_b.1), p(c1_b.0, c1_b.1), p(w_b.0, w_b.1));
        b.quadratic_curve_to(p(elbow_b.0, elbow_b.1), p(sh_bot.0, sh_bot.1));
    });
    frame.stroke(&arm_outline, style.stroke_main);

    // 4. Two subtle finger creases aligned with the paw orientation
    let f_len = lerp(5.0, 8.5, u);
    let f_spread = lerp(3.4, 4.8, u);
    for side in [-1.0_f32, 1.0_f32] {
        let f_tip = (
            tip.0 - dir.0 * 1.4 + side_n.0 * (side * f_spread),
            tip.1 - dir.1 * 1.4 + side_n.1 * (side * f_spread),
        );
        let f_base = (f_tip.0 - dir.0 * f_len, f_tip.1 - dir.1 * f_len);
        frame.stroke(
            &Path::line(p(f_tip.0, f_tip.1), p(f_base.0, f_base.1)),
            style.stroke_thin,
        );
    }
}

impl canvas::Program<Message> for FoxMascot {
    type State = MascotState;

    fn update(
        &self,
        state: &mut Self::State,
        _event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let dt = if state.last_time_s > 0.0 && self.time_s >= state.last_time_s {
            (self.time_s - state.last_time_s).clamp(0.0, 0.05)
        } else {
            0.016
        };
        state.last_time_s = self.time_s;

        let s = (bounds.width / 380.0).min(bounds.height / 340.0);
        let ox = (bounds.width - 380.0 * s) * 0.5 + 30.0 * s;
        let oy = (bounds.height - 340.0 * s) * 0.5 + 25.0 * s;
        let eye_center_x = bounds.x + ox + 160.0 * s;
        let eye_center_y = bounds.y + oy + 128.0 * s;

        let (mouse_nx, mouse_ny, mouse_hover) = if let Some(pos) = cursor.position() {
            let dx = pos.x - eye_center_x;
            let dy = pos.y - eye_center_y;
            let dist = (dx * dx + dy * dy).sqrt();
            let nx = (dx / (190.0 * s).max(1.0)).clamp(-1.0, 1.0);
            let ny = (dy / (160.0 * s).max(1.0)).clamp(-1.0, 1.0);
            let hovered = if dist < 92.0 * s {
                (1.0 - dist / (92.0 * s)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (nx, ny, hovered)
        } else {
            (0.0, 0.0, 0.0)
        };

        let target_gx =
            ((self.user_progress * 2.2 + mouse_nx * 3.8).clamp(-3.8, 3.8)) * (1.0 - self.shy);
        let target_gy = (((if self.mood == MascotMood::LookingAtUser {
            1.4
        } else {
            0.0
        }) + mouse_ny * 3.0)
            .clamp(-3.0, 3.2))
            * (1.0 - self.shy);
        let target_pet = mouse_hover * (1.0 - self.shy) * (1.0 - self.alert);

        let k_gaze = 1.0 - (-dt * 14.0).exp();
        let k_pet = 1.0 - (-dt * 7.5).exp();
        state.gaze_x += (target_gx - state.gaze_x) * k_gaze;
        state.gaze_y += (target_gy - state.gaze_y) * k_gaze;
        state.pet_happy += (target_pet - state.pet_happy) * k_pet;
        None
    }

    fn draw(
        &self,
        state: &Self::State,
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

        // Use a generous 380x340 virtual canvas so the soft RGB aurora never clips at edges,
        // while keeping the 320x290 fox coordinate system centered with (+30, +25) margin.
        let s = (bounds.width / 380.0).min(bounds.height / 340.0);
        let ox = (bounds.width - 380.0 * s) * 0.5 + 30.0 * s;
        let oy = (bounds.height - 340.0 * s) * 0.5 + 25.0 * s;
        let p = |x: f32, y: f32| Point::new(ox + x * s, oy + y * s);

        let light = is_light();
        let season = active_season();
        let t = self.time_s;
        let pet_happy = state.pet_happy;
        let gaze_x = state.gaze_x;
        let gaze_y = state.gaze_y;

        // Motion curves — head stays steady (no mouse-driven head tilt!), only gentle breathing & alert shake
        let breath = (t * 1.8).sin() * 1.5;
        let head_bob = breath + self.shy * 3.2;
        let alert_shake = if self.alert > 0.05 {
            (t * 28.0).sin() * 3.5 * self.alert
        } else {
            0.0
        };
        let hx = -self.shy * 1.8 + alert_shake;
        let hy = head_bob;

        let tail_speed = lerp(
            if self.mood == MascotMood::LookingAtUser {
                3.2
            } else {
                1.6
            },
            6.2,
            pet_happy,
        );
        let tail_amp = 5.5 + pet_happy * 6.0 - self.shy * 2.5;
        let tail_sway = (t * tail_speed).sin() * tail_amp;
        let wave_speed = 3.4 + pet_happy * 3.2;
        let wave_angle = (t * wave_speed).sin()
            * (5.2 + pet_happy * 4.0)
            * (1.0 - self.right_closed)
            * (1.0 - self.shy);

        let ear_twitch = {
            let cyc = t % 5.4;
            let base = if cyc > 5.05 {
                ((cyc - 5.05) / 0.35 * PI).sin() * 3.8
            } else {
                0.0
            };
            base + pet_happy * (t * 7.5).sin() * 3.0
        };

        let natural_blink = {
            let cyc = t % 4.2;
            if cyc > 4.02 {
                ((cyc - 4.02) / 0.18 * PI).sin()
            } else {
                0.0
            }
        };

        // Reference palette (matching mascot_concept_friendly.jpg & app_dark.png)
        let fur = faded(raw_rgb(0xe07852), a);
        let cream = faded(raw_rgb(0xf8f0e6), a);
        let cream_shadow = faded(raw_rgb(0xe6d6c4), a);
        let cocoa = faded(raw_rgb(0x6e4335), a);
        let outline_col = faded(raw_rgb(0x281c18), a);
        let ink = faded(raw_rgb(0x211714), a);
        let white = faded(Color::WHITE, a);
        let extra_blush = match season {
            Season::Valentine => 0.28,
            Season::Christmas | Season::Winter => 0.14,
            _ => 0.0,
        };
        let blush_col = faded(
            raw_rgb(0xf29f91),
            a * (0.30 + 0.55 * self.shy + 0.42 * pet_happy + extra_blush).clamp(0.0, 0.92),
        );

        let stroke_main = Stroke::default()
            .with_width((2.4 * s).max(1.2))
            .with_color(outline_col)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);
        let stroke_thin = Stroke::default()
            .with_width((1.7 * s).max(1.0))
            .with_color(outline_col)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        let arm_style = ArmStyle {
            fur,
            cocoa,
            stroke_main,
            stroke_thin,
        };

        // 0. Smooth, zero-banding 7-color seasonal Aurora Nebula (strictly bounded inside 380x340)
        let aurora_gain = if light { 0.18 } else { 0.28 } * (1.0 + pet_happy * 0.25) * a;
        let palette = seasonal_aurora_hexes(season);
        let glows: [(f32, f32, f32, u32, f32); 7] = [
            (
                114.0 + (t * 0.52).sin() * 14.0,
                104.0 + (t * 0.41).cos() * 12.0,
                96.0,
                palette[0],
                1.00,
            ),
            (
                160.0 + (t * 0.45 + 0.8).cos() * 14.0,
                84.0 + (t * 0.56 + 0.4).sin() * 10.0,
                92.0,
                palette[1],
                0.92,
            ),
            (
                208.0 + (t * 0.48 + 1.5).cos() * 14.0,
                116.0 + (t * 0.61 + 0.7).sin() * 12.0,
                94.0,
                palette[2],
                0.96,
            ),
            (
                114.0 + (t * 0.58 + 3.2).cos() * 14.0,
                186.0 + (t * 0.49 + 2.1).sin() * 12.0,
                92.0,
                palette[3],
                0.90,
            ),
            (
                204.0 + (t * 0.51 + 2.5).sin() * 14.0,
                190.0 + (t * 0.44 + 1.8).cos() * 12.0,
                92.0,
                palette[4],
                0.96,
            ),
            (
                162.0 + (t * 0.39 + 4.0).sin() * 12.0,
                202.0 + (t * 0.47 + 1.2).cos() * 10.0,
                88.0,
                palette[5],
                0.88,
            ),
            (
                160.0 + (t * 0.34).cos() * 10.0,
                148.0 + (t * 0.42).sin() * 10.0,
                86.0,
                palette[6],
                0.78,
            ),
        ];
        for (gx, gy, gr, hex, weight) in glows {
            draw_soft_glow(
                &mut frame,
                ox + gx * s,
                oy + gy * s,
                gr * s,
                raw_rgb(hex),
                aurora_gain * weight,
            );
        }

        // Cute floating mini-hearts when hovering / petting the fox OR during Valentine season
        let heart_strength = pet_happy.max(if season == Season::Valentine { 0.65 } else { 0.0 });
        if heart_strength > 0.04 {
            let h1 = (t * 1.4) % 1.0;
            let h2 = (t * 1.4 + 0.5) % 1.0;
            draw_mini_heart(
                &mut frame,
                ox + (94.0 - h1 * 10.0) * s,
                oy + (104.0 - h1 * 42.0) * s,
                (5.2 * (1.0 - h1 * 0.25)) * s,
                faded(raw_rgb(0xfb7185), a * heart_strength * (1.0 - h1) * 0.9),
            );
            draw_mini_heart(
                &mut frame,
                ox + (228.0 + h2 * 10.0) * s,
                oy + (98.0 - h2 * 42.0) * s,
                (4.8 * (1.0 - h2 * 0.25)) * s,
                faded(raw_rgb(0xf472b6), a * heart_strength * (1.0 - h2) * 0.9),
            );
        }

        // Ground shadow
        let shadow_col = if light {
            faded(raw_rgba(0x281c1820), a)
        } else {
            faded(raw_rgba(0x00000044), a)
        };
        let ground_shadow = Path::new(|b| {
            b.move_to(p(108.0, 266.0));
            b.bezier_curve_to(p(108.0, 258.0), p(214.0, 258.0), p(214.0, 266.0));
            b.bezier_curve_to(p(214.0, 274.0), p(108.0, 274.0), p(108.0, 266.0));
            b.close();
        });
        frame.fill(&ground_shadow, shadow_col);

        // 1. Fluffy Tail (right side, tucked slightly lower so waving paw is completely clear)
        let tx = tail_sway;
        let tail_body = Path::new(|b| {
            b.move_to(p(186.0, 232.0));
            b.bezier_curve_to(
                p(228.0 + tx * 0.4, 236.0),
                p(256.0 + tx, 214.0),
                p(252.0 + tx, 184.0),
            );
            b.bezier_curve_to(
                p(249.0 + tx, 170.0),
                p(236.0 + tx * 0.8, 169.0),
                p(224.0 + tx * 0.6, 182.0),
            );
            b.bezier_curve_to(
                p(212.0 + tx * 0.3, 195.0),
                p(205.0, 210.0),
                p(185.0, 212.0),
            );
            b.close();
        });
        frame.fill(&tail_body, fur);

        // Cream tail tip uses the EXACT same upper bezier contour as `tail_body` so it never bleeds outside
        let tail_tip = Path::new(|b| {
            b.move_to(p(217.5 + tx * 0.48, 190.0));
            b.line_to(p(226.5 + tx * 0.65, 197.0));
            b.line_to(p(235.0 + tx * 0.78, 191.5));
            b.line_to(p(246.5 + tx * 0.94, 197.5));
            b.quadratic_curve_to(p(252.8 + tx, 191.5), p(252.0 + tx, 184.0));
            b.bezier_curve_to(
                p(249.0 + tx, 170.0),
                p(236.0 + tx * 0.8, 169.0),
                p(224.0 + tx * 0.6, 182.0),
            );
            b.quadratic_curve_to(p(220.5 + tx * 0.52, 186.0), p(217.5 + tx * 0.48, 190.0));
            b.close();
        });
        frame.fill(&tail_tip, cream);
        frame.stroke(&tail_body, stroke_main);

        // 2. Body, Belly & Legs
        let by = breath * 0.45;
        let torso = Path::new(|b| {
            b.move_to(p(132.0, 166.0 + by));
            b.bezier_curve_to(p(116.0, 192.0 + by), p(118.0, 232.0 + by), p(129.0, 246.0));
            b.line_to(p(129.0, 258.0));
            b.bezier_curve_to(p(129.0, 265.0), p(151.0, 265.0), p(151.0, 258.0));
            b.line_to(p(151.0, 242.0 + by));
            b.quadratic_curve_to(p(160.0, 236.0 + by), p(169.0, 242.0 + by));
            b.line_to(p(169.0, 258.0));
            b.bezier_curve_to(p(169.0, 265.0), p(191.0, 265.0), p(191.0, 258.0));
            b.line_to(p(191.0, 246.0));
            b.bezier_curve_to(p(202.0, 232.0 + by), p(204.0, 192.0 + by), p(188.0, 166.0 + by));
            b.close();
        });
        frame.fill(&torso, fur);

        let left_foot = Path::new(|b| {
            b.move_to(p(128.0, 250.0));
            b.quadratic_curve_to(p(140.0, 247.0), p(151.0, 250.0));
            b.line_to(p(151.0, 258.0));
            b.bezier_curve_to(p(151.0, 265.0), p(128.0, 265.0), p(128.0, 258.0));
            b.close();
        });
        let right_foot = Path::new(|b| {
            b.move_to(p(169.0, 250.0));
            b.quadratic_curve_to(p(180.0, 247.0), p(192.0, 250.0));
            b.line_to(p(192.0, 258.0));
            b.bezier_curve_to(p(192.0, 265.0), p(169.0, 265.0), p(169.0, 258.0));
            b.close();
        });
        frame.fill(&left_foot, cocoa);
        frame.fill(&right_foot, cocoa);

        let belly = Path::new(|b| {
            b.move_to(p(160.0, 174.0 + by));
            b.bezier_curve_to(p(180.0, 176.0 + by), p(187.0, 212.0 + by), p(176.0, 234.0 + by));
            b.quadratic_curve_to(p(160.0, 241.0 + by), p(144.0, 234.0 + by));
            b.bezier_curve_to(p(133.0, 212.0 + by), p(140.0, 176.0 + by), p(160.0, 174.0 + by));
            b.close();
        });
        frame.fill(&belly, cream);

        let chin_shadow = Path::new(|b| {
            b.move_to(p(136.0, 174.0 + by));
            b.quadratic_curve_to(p(160.0, 186.0 + by), p(184.0, 174.0 + by));
            b.quadratic_curve_to(p(160.0, 178.0 + by), p(136.0, 174.0 + by));
            b.close();
        });
        frame.fill(&chin_shadow, cream_shadow);
        frame.stroke(&torso, stroke_main);

        for tx_off in [136.0, 143.0, 177.0, 184.0] {
            frame.stroke(&Path::line(p(tx_off, 257.0), p(tx_off, 262.5)), stroke_thin);
        }

        // 3. Arms behind head when resting/waving (`progress < 0.25` — completely clear of head)
        if self.left_closed < 0.25 {
            draw_morphed_arm(
                &mut frame,
                &p,
                true,
                self.left_closed,
                by,
                hx,
                hy,
                wave_angle,
                &arm_style,
            );
        }
        if self.right_closed < 0.25 {
            draw_morphed_arm(
                &mut frame,
                &p,
                false,
                self.right_closed,
                by,
                hx,
                hy,
                wave_angle,
                &arm_style,
            );
        }

        // 4. Big Pointed-Rounded Fox Ears
        let left_ear = Path::new(|b| {
            b.move_to(p(106.0 + hx, 108.0 + hy));
            b.bezier_curve_to(
                p(95.0 + hx, 82.0 + hy),
                p(94.0 + hx, 52.0 + hy - ear_twitch),
                p(103.0 + hx, 46.0 + hy - ear_twitch),
            );
            b.bezier_curve_to(
                p(114.0 + hx, 42.0 + hy - ear_twitch * 0.6),
                p(132.0 + hx, 62.0 + hy),
                p(142.0 + hx, 82.0 + hy),
            );
            b.close();
        });
        let right_ear = Path::new(|b| {
            b.move_to(p(214.0 + hx, 108.0 + hy));
            b.bezier_curve_to(
                p(225.0 + hx, 82.0 + hy),
                p(226.0 + hx, 52.0 + hy),
                p(217.0 + hx, 46.0 + hy),
            );
            b.bezier_curve_to(
                p(206.0 + hx, 42.0 + hy),
                p(188.0 + hx, 62.0 + hy),
                p(178.0 + hx, 82.0 + hy),
            );
            b.close();
        });
        frame.fill(&left_ear, fur);
        frame.fill(&right_ear, fur);

        let left_ear_in = Path::new(|b| {
            b.move_to(p(111.0 + hx, 99.0 + hy));
            b.bezier_curve_to(
                p(104.0 + hx, 80.0 + hy),
                p(103.0 + hx, 61.0 + hy - ear_twitch * 0.8),
                p(107.0 + hx, 58.0 + hy - ear_twitch * 0.8),
            );
            b.bezier_curve_to(
                p(114.0 + hx, 58.0 + hy - ear_twitch * 0.4),
                p(125.0 + hx, 72.0 + hy),
                p(132.0 + hx, 85.0 + hy),
            );
            b.close();
        });
        let right_ear_in = Path::new(|b| {
            b.move_to(p(209.0 + hx, 99.0 + hy));
            b.bezier_curve_to(
                p(216.0 + hx, 80.0 + hy),
                p(217.0 + hx, 61.0 + hy),
                p(213.0 + hx, 58.0 + hy),
            );
            b.bezier_curve_to(
                p(206.0 + hx, 58.0 + hy),
                p(195.0 + hx, 72.0 + hy),
                p(188.0 + hx, 85.0 + hy),
            );
            b.close();
        });
        frame.fill(&left_ear_in, cream);
        frame.fill(&right_ear_in, cream);
        frame.stroke(&left_ear, stroke_main);
        frame.stroke(&right_ear, stroke_main);
        frame.stroke(&left_ear_in, stroke_thin);
        frame.stroke(&right_ear_in, stroke_thin);

        // 5. Head Silhouette with Fluffy Cheek Tufts
        let head = Path::new(|b| {
            b.move_to(p(160.0 + hx, 74.0 + hy));
            b.bezier_curve_to(
                p(198.0 + hx, 74.0 + hy),
                p(218.0 + hx, 98.0 + hy),
                p(222.0 + hx, 126.0 + hy),
            );
            b.line_to(p(232.0 + hx, 134.0 + hy));
            b.line_to(p(223.0 + hx, 141.0 + hy));
            b.line_to(p(229.0 + hx, 149.0 + hy));
            b.bezier_curve_to(
                p(214.0 + hx, 168.0 + hy),
                p(188.0 + hx, 178.0 + hy),
                p(160.0 + hx, 178.0 + hy),
            );
            b.bezier_curve_to(
                p(132.0 + hx, 178.0 + hy),
                p(106.0 + hx, 168.0 + hy),
                p(91.0 + hx, 149.0 + hy),
            );
            b.line_to(p(97.0 + hx, 141.0 + hy));
            b.line_to(p(88.0 + hx, 134.0 + hy));
            b.line_to(p(98.0 + hx, 126.0 + hy));
            b.bezier_curve_to(
                p(102.0 + hx, 98.0 + hy),
                p(122.0 + hx, 74.0 + hy),
                p(160.0 + hx, 74.0 + hy),
            );
            b.close();
        });
        frame.fill(&head, fur);

        let muzzle = Path::new(|b| {
            b.move_to(p(91.0 + hx, 149.0 + hy));
            b.line_to(p(97.0 + hx, 141.0 + hy));
            b.line_to(p(88.0 + hx, 134.0 + hy));
            b.bezier_curve_to(
                p(116.0 + hx, 132.0 + hy),
                p(136.0 + hx, 136.0 + hy),
                p(160.0 + hx, 144.0 + hy),
            );
            b.bezier_curve_to(
                p(184.0 + hx, 136.0 + hy),
                p(204.0 + hx, 132.0 + hy),
                p(232.0 + hx, 134.0 + hy),
            );
            b.line_to(p(223.0 + hx, 141.0 + hy));
            b.line_to(p(229.0 + hx, 149.0 + hy));
            b.bezier_curve_to(
                p(214.0 + hx, 168.0 + hy),
                p(188.0 + hx, 178.0 + hy),
                p(160.0 + hx, 178.0 + hy),
            );
            b.bezier_curve_to(
                p(132.0 + hx, 178.0 + hy),
                p(106.0 + hx, 168.0 + hy),
                p(91.0 + hx, 149.0 + hy),
            );
            b.close();
        });
        frame.fill(&muzzle, cream);
        frame.stroke(&head, stroke_main);

        // Rosy blush ovals
        let left_blush = Path::new(|b| {
            b.move_to(p(111.0 + hx, 149.0 + hy));
            b.bezier_curve_to(
                p(111.0 + hx, 143.0 + hy),
                p(127.0 + hx, 143.0 + hy),
                p(127.0 + hx, 149.0 + hy),
            );
            b.bezier_curve_to(
                p(127.0 + hx, 155.0 + hy),
                p(111.0 + hx, 155.0 + hy),
                p(111.0 + hx, 149.0 + hy),
            );
            b.close();
        });
        let right_blush = Path::new(|b| {
            b.move_to(p(193.0 + hx, 149.0 + hy));
            b.bezier_curve_to(
                p(193.0 + hx, 143.0 + hy),
                p(209.0 + hx, 143.0 + hy),
                p(209.0 + hx, 149.0 + hy),
            );
            b.bezier_curve_to(
                p(209.0 + hx, 155.0 + hy),
                p(193.0 + hx, 155.0 + hy),
                p(193.0 + hx, 149.0 + hy),
            );
            b.close();
        });
        frame.fill(&left_blush, blush_col);
        frame.fill(&right_blush, blush_col);

        // 6. Smoothly Damped Mouse-Tracking Eyes with Seamless Blink / Happy-Arc Morph
        let close_t = natural_blink.max(pet_happy * 1.15).clamp(0.0, 1.0);
        let draw_eye = |frame: &mut Frame, cx: f32, cy: f32| {
            let open_alpha = (1.0 - ((close_t - 0.65) / 0.28).clamp(0.0, 1.0)) * a;
            if open_alpha > 0.01 {
                let ry = (10.6 * (1.0 - close_t * 0.88)).max(1.2);
                let rx = 10.2;
                let sclera = Path::new(|b| {
                    b.move_to(p(cx, cy - ry));
                    b.bezier_curve_to(p(cx + rx, cy - ry), p(cx + rx, cy + ry), p(cx, cy + ry));
                    b.bezier_curve_to(p(cx - rx, cy + ry), p(cx - rx, cy - ry), p(cx, cy - ry));
                    b.close();
                });
                frame.fill(&sclera, faded(Color::WHITE, open_alpha));
                frame.stroke(
                    &sclera,
                    Stroke::default()
                        .with_width((1.7 * s).max(1.0))
                        .with_color(faded(raw_rgb(0x281c18), open_alpha))
                        .with_line_cap(LineCap::Round),
                );

                let px = cx + gaze_x * 0.85;
                let py = cy + gaze_y * 0.80 * (1.0 - close_t * 0.7);
                let iris_rx = 7.0;
                let iris_ry = (7.6 * (1.0 - close_t * 0.88)).max(1.0);
                let iris = Path::new(|b| {
                    b.move_to(p(px, py - iris_ry));
                    b.bezier_curve_to(
                        p(px + iris_rx, py - iris_ry),
                        p(px + iris_rx, py + iris_ry),
                        p(px, py + iris_ry),
                    );
                    b.bezier_curve_to(
                        p(px - iris_rx, py + iris_ry),
                        p(px - iris_rx, py - iris_ry),
                        p(px, py - iris_ry),
                    );
                    b.close();
                });
                frame.fill(&iris, faded(raw_rgb(0x211714), open_alpha));

                let glint_scale = (1.0 - close_t * 0.8).max(0.0);
                if glint_scale > 0.1 {
                    frame.fill(
                        &Path::circle(
                            p(px - 2.2 + gaze_x * 0.15, py - 2.4 * glint_scale + gaze_y * 0.12),
                            2.5 * glint_scale * s,
                        ),
                        faded(Color::WHITE, open_alpha),
                    );
                    frame.fill(
                        &Path::circle(
                            p(px + 2.2 + gaze_x * 0.10, py + 2.2 * glint_scale + gaze_y * 0.10),
                            1.15 * glint_scale * s,
                        ),
                        faded(Color::WHITE, open_alpha),
                    );
                }
            }

            let arc_alpha = ((close_t - 0.55) / 0.35).clamp(0.0, 1.0) * a;
            if arc_alpha > 0.01 {
                let arch = lerp(1.0, 6.8, ((close_t - 0.55) / 0.45).clamp(0.0, 1.0));
                let closed = Path::new(|b| {
                    b.move_to(p(cx - 9.5, cy + 2.0));
                    b.quadratic_curve_to(p(cx, cy - arch), p(cx + 9.5, cy + 2.0));
                });
                frame.stroke(
                    &closed,
                    Stroke::default()
                        .with_width((2.4 * s).max(1.2))
                        .with_color(faded(raw_rgb(0x281c18), arc_alpha))
                        .with_line_cap(LineCap::Round),
                );
            }
        };

        draw_eye(&mut frame, 134.0 + hx, 128.0 + hy);
        draw_eye(&mut frame, 186.0 + hx, 128.0 + hy);

        let brow_stroke = Stroke::default()
            .with_width((2.6 * s).max(1.4))
            .with_color(cream)
            .with_line_cap(LineCap::Round);
        let shy_tilt = self.shy * 3.0 + self.alert * 2.5;
        let left_brow = Path::new(|b| {
            b.move_to(p(124.0 + hx, 111.0 + hy + shy_tilt));
            b.quadratic_curve_to(
                p(133.0 + hx, 106.0 + hy),
                p(141.0 + hx, 109.0 + hy - shy_tilt * 0.4),
            );
        });
        let right_brow = Path::new(|b| {
            b.move_to(p(196.0 + hx, 111.0 + hy + shy_tilt));
            b.quadratic_curve_to(
                p(187.0 + hx, 106.0 + hy),
                p(179.0 + hx, 109.0 + hy - shy_tilt * 0.4),
            );
        });
        frame.stroke(&left_brow, brow_stroke);
        frame.stroke(&right_brow, brow_stroke);

        // 7. Nose & Cute Fox Smile
        let nose = Path::new(|b| {
            b.move_to(p(152.0 + hx, 145.5 + hy));
            b.bezier_curve_to(
                p(154.0 + hx, 141.5 + hy),
                p(166.0 + hx, 141.5 + hy),
                p(168.0 + hx, 145.5 + hy),
            );
            b.bezier_curve_to(
                p(168.0 + hx, 151.0 + hy),
                p(162.5 + hx, 154.0 + hy),
                p(160.0 + hx, 154.0 + hy),
            );
            b.bezier_curve_to(
                p(157.5 + hx, 154.0 + hy),
                p(152.0 + hx, 151.0 + hy),
                p(152.0 + hx, 145.5 + hy),
            );
            b.close();
        });
        frame.fill(&nose, ink);
        frame.fill(&Path::circle(p(157.5 + hx, 145.5 + hy), 1.5 * s), faded(white, 0.7));

        let mouth_stroke = Stroke::default()
            .with_width((2.2 * s).max(1.2))
            .with_color(ink)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);
        if self.alert > 0.5 {
            frame.stroke(&Path::circle(p(160.0 + hx, 163.0 + hy), 3.6 * s), mouth_stroke);
        } else {
            let smile = Path::new(|b| {
                b.move_to(p(148.5 + hx, 158.0 + hy));
                b.quadratic_curve_to(p(154.0 + hx, 165.0 + hy), p(160.0 + hx, 159.5 + hy));
                b.quadratic_curve_to(p(166.0 + hx, 165.0 + hy), p(171.5 + hx, 158.0 + hy));
            });
            frame.stroke(&smile, mouth_stroke);
            frame.stroke(
                &Path::line(p(160.0 + hx, 154.0 + hy), p(160.0 + hx, 159.5 + hy)),
                mouth_stroke,
            );
        }

        // 7.5 Seasonal Outfits & Accessories (drawn before raised password-covering paws)
        draw_seasonal_outfit(
            &mut frame,
            &p,
            season,
            s,
            t,
            a,
            by,
            hx,
            hy,
            stroke_main,
            stroke_thin,
        );

        // 8. Continuously Morphed Arms in front of head once swinging over the cheek (`progress >= 0.25`)
        if self.left_closed >= 0.25 {
            draw_morphed_arm(
                &mut frame,
                &p,
                true,
                self.left_closed,
                by,
                hx,
                hy,
                wave_angle,
                &arm_style,
            );
        }
        if self.right_closed >= 0.25 {
            draw_morphed_arm(
                &mut frame,
                &p,
                false,
                self.right_closed,
                by,
                hx,
                hy,
                wave_angle,
                &arm_style,
            );
        }

        vec![frame.into_geometry()]
    }
}

fn seasonal_aurora_hexes(season: Season) -> [u32; 7] {
    match season {
        Season::None => [0x8b5cf6, 0x3b82f6, 0x06b6d4, 0x10b981, 0xec4899, 0xf59e0b, 0xfb7185],
        Season::Christmas => [0xef4444, 0x16a34a, 0xfbbf24, 0x38bdf8, 0xdc2626, 0xf59e0b, 0xfef3c7],
        Season::NewYear => [0xfbbf24, 0x6366f1, 0x38bdf8, 0xa855f7, 0xf472b6, 0xfde047, 0xe0f2fe],
        Season::Winter => [0x38bdf8, 0x60a5fa, 0x67e8f9, 0x2dd4bf, 0xa78bfa, 0x93c5fd, 0xe0f2fe],
        Season::Valentine => [0xfb7185, 0xf43f5e, 0xf472b6, 0xfda4af, 0xe879f9, 0xfbbf24, 0xffd1dc],
        Season::Spring => [0xf9a8d4, 0x34d399, 0xf472b6, 0x6ee7b7, 0xfbcfe8, 0xfde68a, 0x86efac],
        Season::Summer => [0xf59e0b, 0x38bdf8, 0xfbbf24, 0x14b8a6, 0xfb923c, 0xfde047, 0x22d3ee],
        Season::Autumn => [0xd97706, 0xea580c, 0xf59e0b, 0xb91c1c, 0xfb923c, 0xfbbf24, 0xc2410c],
        Season::Halloween => [0x7c3aed, 0xf97316, 0xa855f7, 0x6d28d9, 0xea580c, 0xc084fc, 0xfb923c],
        Season::Easter => [0xa78bfa, 0x6ee7b7, 0xfde68a, 0xf9a8d4, 0xc4b5fd, 0x34d399, 0xfbbf24],
        Season::WomensDay => [0xf472b6, 0xfacc15, 0xf9a8d4, 0x34d399, 0xfde047, 0xec4899, 0xfbcfe8],
        Season::KnowledgeDay => [0x2563eb, 0xd97706, 0xf59e0b, 0x60a5fa, 0xfbbf24, 0x38bdf8, 0xea580c],
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_seasonal_outfit(
    frame: &mut Frame,
    p: &impl Fn(f32, f32) -> Point,
    season: Season,
    s: f32,
    t: f32,
    a: f32,
    by: f32,
    hx: f32,
    hy: f32,
    stroke_main: Stroke<'_>,
    stroke_thin: Stroke<'_>,
) {
    match season {
        Season::None => {}
        Season::Christmas => {
            draw_scarf(frame, p, s, t, a, by, 0xd64c55, 0xc9424b, 0xf8f0e6, stroke_main, stroke_thin);
            draw_santa_hat(frame, p, s, t, a, hx, hy, stroke_main, stroke_thin);
        }
        Season::Winter => {
            draw_scarf(frame, p, s, t, a, by, 0x2e7d9b, 0x246680, 0xe0f2fe, stroke_main, stroke_thin);
            draw_knit_beanie(frame, p, s, a, hx, hy, stroke_main, stroke_thin);
        }
        Season::Autumn => {
            draw_scarf(frame, p, s, t, a, by, 0xd97706, 0xb45309, 0xfef3c7, stroke_main, stroke_thin);
        }
        Season::Valentine => {
            draw_bow_tie(frame, p, s, a, by, stroke_main);
        }
        Season::Spring => {
            draw_sakura_blossom(frame, p, s, t, a, hx, hy, stroke_thin);
        }
        Season::Summer => {
            draw_sunglasses(frame, p, s, a, hx, hy, stroke_main);
        }
        Season::Halloween => {
            draw_witch_hat(frame, p, s, a, hx, hy, stroke_main);
        }
        Season::NewYear => {
            draw_party_hat(frame, p, s, t, a, hx, hy, stroke_main);
        }
        Season::WomensDay => {
            draw_tulip_bouquet(frame, p, s, t, a, by, stroke_main, stroke_thin);
        }
        Season::Easter => {
            draw_easter_basket(frame, p, s, a, by, stroke_main, stroke_thin);
        }
        Season::KnowledgeDay => {
            draw_student_outfit(frame, p, s, t, a, by, hx, hy, stroke_main, stroke_thin);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_scarf(
    frame: &mut Frame,
    p: &impl Fn(f32, f32) -> Point,
    s: f32,
    t: f32,
    a: f32,
    by: f32,
    main_hex: u32,
    tail_hex: u32,
    stripe_hex: u32,
    stroke_main: Stroke<'_>,
    stroke_thin: Stroke<'_>,
) {
    let flutter = (t * 2.4).sin() * 2.2;
    let tail = Path::new(|b| {
        b.move_to(p(165.0, 179.0 + by));
        b.quadratic_curve_to(p(176.0 + flutter * 0.4, 194.0 + by), p(180.0 + flutter, 214.0 + by));
        b.line_to(p(164.0 + flutter * 0.8, 217.0 + by));
        b.quadratic_curve_to(p(160.0 + flutter * 0.3, 198.0 + by), p(154.0, 181.0 + by));
        b.close();
    });
    frame.fill(&tail, faded(raw_rgb(tail_hex), a));
    frame.stroke(&tail, stroke_main);

    let stripe_stroke = Stroke::default()
        .with_width((2.4 * s).max(1.3))
        .with_color(faded(raw_rgb(stripe_hex), a))
        .with_line_cap(LineCap::Round);
    frame.stroke(
        &Path::line(
            p(162.0 + flutter * 0.65, 205.0 + by),
            p(178.0 + flutter * 0.85, 203.0 + by),
        ),
        stripe_stroke,
    );
    for f_off in [0.0_f32, 5.2, 10.4] {
        frame.stroke(
            &Path::line(
                p(166.0 + f_off + flutter * 0.85, 216.0 + by),
                p(166.5 + f_off + flutter * 1.15, 222.0 + by),
            ),
            stroke_thin,
        );
    }

    let band = Path::new(|b| {
        b.move_to(p(127.0, 172.0 + by));
        b.quadratic_curve_to(p(160.0, 184.0 + by), p(193.0, 172.0 + by));
        b.bezier_curve_to(p(197.0, 179.0 + by), p(194.0, 186.0 + by), p(187.0, 189.0 + by));
        b.quadratic_curve_to(p(160.0, 199.0 + by), p(133.0, 189.0 + by));
        b.bezier_curve_to(p(126.0, 186.0 + by), p(123.0, 179.0 + by), p(127.0, 172.0 + by));
        b.close();
    });
    frame.fill(&band, faded(raw_rgb(main_hex), a));
    for sx in [140.0_f32, 156.0, 172.0] {
        frame.stroke(
            &Path::line(p(sx - 2.0, 178.0 + by), p(sx + 3.0, 191.0 + by)),
            stripe_stroke,
        );
    }
    frame.stroke(&band, stroke_main);
}

#[allow(clippy::too_many_arguments)]
fn draw_santa_hat(
    frame: &mut Frame,
    p: &impl Fn(f32, f32) -> Point,
    s: f32,
    t: f32,
    a: f32,
    hx: f32,
    hy: f32,
    stroke_main: Stroke<'_>,
    stroke_thin: Stroke<'_>,
) {
    let pom_sway = (t * 2.6).sin() * 2.4;
    let crown = Path::new(|b| {
        b.move_to(p(133.0 + hx, 78.0 + hy));
        b.bezier_curve_to(
            p(138.0 + hx, 46.0 + hy),
            p(168.0 + hx, 34.0 + hy),
            p(196.0 + hx + pom_sway * 0.5, 47.0 + hy),
        );
        b.bezier_curve_to(
            p(208.0 + hx + pom_sway * 0.8, 53.0 + hy),
            p(210.0 + hx + pom_sway, 62.0 + hy),
            p(202.0 + hx + pom_sway * 0.7, 66.0 + hy),
        );
        b.bezier_curve_to(
            p(194.0 + hx, 62.0 + hy),
            p(188.0 + hx, 67.0 + hy),
            p(186.0 + hx, 78.0 + hy),
        );
        b.close();
    });
    frame.fill(&crown, faded(raw_rgb(0xd64c55), a));
    frame.stroke(&crown, stroke_main);

    let rib = Path::new(|b| {
        b.move_to(p(148.0 + hx, 71.0 + hy));
        b.quadratic_curve_to(p(158.0 + hx, 52.0 + hy), p(176.0 + hx, 50.0 + hy));
    });
    frame.stroke(
        &rib,
        Stroke::default()
            .with_width(stroke_thin.width)
            .with_color(faded(raw_rgb(0xffe4e4), a * 0.45))
            .with_line_cap(LineCap::Round),
    );

    let cuff = Path::new(|b| {
        b.move_to(p(129.0 + hx, 78.0 + hy));
        b.quadratic_curve_to(p(160.0 + hx, 69.0 + hy), p(190.0 + hx, 78.0 + hy));
        b.bezier_curve_to(p(194.0 + hx, 84.0 + hy), p(190.0 + hx, 90.0 + hy), p(184.0 + hx, 89.0 + hy));
        b.quadratic_curve_to(p(160.0 + hx, 82.0 + hy), p(135.0 + hx, 89.0 + hy));
        b.bezier_curve_to(p(128.0 + hx, 90.0 + hy), p(125.0 + hx, 84.0 + hy), p(129.0 + hx, 78.0 + hy));
        b.close();
    });
    frame.fill(&cuff, faded(raw_rgb(0xf8f0e6), a));
    frame.stroke(&cuff, stroke_main);

    let pom = Path::circle(p(206.0 + hx + pom_sway, 66.0 + hy), 8.2 * s);
    frame.fill(&pom, faded(raw_rgb(0xf8f0e6), a));
    frame.stroke(&pom, stroke_main);
}

#[allow(clippy::too_many_arguments)]
fn draw_knit_beanie(
    frame: &mut Frame,
    p: &impl Fn(f32, f32) -> Point,
    s: f32,
    a: f32,
    hx: f32,
    hy: f32,
    stroke_main: Stroke<'_>,
    stroke_thin: Stroke<'_>,
) {
    let dome = Path::new(|b| {
        b.move_to(p(132.0 + hx, 79.0 + hy));
        b.bezier_curve_to(p(136.0 + hx, 45.0 + hy), p(184.0 + hx, 45.0 + hy), p(188.0 + hx, 79.0 + hy));
        b.close();
    });
    frame.fill(&dome, faded(raw_rgb(0x3b82b6), a));
    frame.stroke(&dome, stroke_main);

    let rib_stroke = Stroke::default()
        .with_width(stroke_thin.width)
        .with_color(faded(raw_rgb(0xe0f2fe), a * 0.35))
        .with_line_cap(LineCap::Round);
    for rx in [148.0_f32, 160.0, 172.0] {
        let rib = Path::new(|b| {
            b.move_to(p(rx + hx, 75.0 + hy));
            b.quadratic_curve_to(
                p(160.0 + (rx - 160.0) * 0.55 + hx, 58.0 + hy),
                p(160.0 + hx, 50.0 + hy),
            );
        });
        frame.stroke(&rib, rib_stroke);
    }

    let cuff = Path::new(|b| {
        b.move_to(p(129.0 + hx, 77.0 + hy));
        b.quadratic_curve_to(p(160.0 + hx, 69.0 + hy), p(191.0 + hx, 77.0 + hy));
        b.quadratic_curve_to(p(193.0 + hx, 86.0 + hy), p(186.0 + hx, 87.0 + hy));
        b.quadratic_curve_to(p(160.0 + hx, 81.0 + hy), p(134.0 + hx, 87.0 + hy));
        b.quadratic_curve_to(p(127.0 + hx, 86.0 + hy), p(129.0 + hx, 77.0 + hy));
        b.close();
    });
    frame.fill(&cuff, faded(raw_rgb(0xe0f2fe), a));
    frame.stroke(&cuff, stroke_main);

    let pom = Path::circle(p(160.0 + hx, 47.0 + hy), 7.5 * s);
    frame.fill(&pom, faded(raw_rgb(0xe0f2fe), a));
    frame.stroke(&pom, stroke_main);
}

fn draw_bow_tie(
    frame: &mut Frame,
    p: &impl Fn(f32, f32) -> Point,
    s: f32,
    a: f32,
    by: f32,
    stroke_main: Stroke<'_>,
) {
    let cy = 183.0 + by;
    let left_wing = Path::new(|b| {
        b.move_to(p(158.0, cy));
        b.bezier_curve_to(p(143.0, cy - 10.0), p(138.0, cy + 10.0), p(158.0, cy + 2.0));
        b.close();
    });
    let right_wing = Path::new(|b| {
        b.move_to(p(162.0, cy));
        b.bezier_curve_to(p(177.0, cy - 10.0), p(182.0, cy + 10.0), p(162.0, cy + 2.0));
        b.close();
    });
    frame.fill(&left_wing, faded(raw_rgb(0xe11d48), a));
    frame.fill(&right_wing, faded(raw_rgb(0xe11d48), a));
    frame.stroke(&left_wing, stroke_main);
    frame.stroke(&right_wing, stroke_main);

    let knot = Path::circle(p(160.0, cy + 1.0), 4.6 * s);
    frame.fill(&knot, faded(raw_rgb(0xfb7185), a));
    frame.stroke(&knot, stroke_main);
}

#[allow(clippy::too_many_arguments)]
fn draw_sakura_blossom(
    frame: &mut Frame,
    p: &impl Fn(f32, f32) -> Point,
    s: f32,
    t: f32,
    a: f32,
    hx: f32,
    hy: f32,
    stroke_thin: Stroke<'_>,
) {
    let center = p(127.0 + hx, 82.0 + hy);
    let rot_off = (t * 1.6).sin() * 0.08;
    for i in 0..5 {
        let ang = rot_off + (i as f32) * (2.0 * PI / 5.0);
        let px = center.x + ang.sin() * 7.8 * s;
        let py = center.y - ang.cos() * 7.8 * s;
        let petal = Path::circle(Point::new(px, py), 5.6 * s);
        frame.fill(&petal, faded(raw_rgb(0xfbcfe8), a));
        frame.stroke(&petal, stroke_thin);
    }
    let core = Path::circle(center, 4.2 * s);
    frame.fill(&core, faded(raw_rgb(0xfde047), a));
    frame.stroke(&core, stroke_thin);
}

fn draw_sunglasses(
    frame: &mut Frame,
    p: &impl Fn(f32, f32) -> Point,
    s: f32,
    a: f32,
    hx: f32,
    hy: f32,
    stroke_main: Stroke<'_>,
) {
    let y = 128.0 + hy;
    let bridge = Path::new(|b| {
        b.move_to(p(149.0 + hx, y - 3.0));
        b.quadratic_curve_to(p(160.0 + hx, y - 7.0), p(171.0 + hx, y - 3.0));
    });
    frame.stroke(&bridge, stroke_main);

    for cx in [134.0 + hx, 186.0 + hx] {
        let lens = Path::new(|b| {
            b.move_to(p(cx - 16.0, y - 11.0));
            b.line_to(p(cx + 16.0, y - 11.0));
            b.bezier_curve_to(p(cx + 18.0, y + 8.0), p(cx + 10.0, y + 12.0), p(cx, y + 12.0));
            b.bezier_curve_to(p(cx - 10.0, y + 12.0), p(cx - 18.0, y + 8.0), p(cx - 16.0, y - 11.0));
            b.close();
        });
        frame.fill(&lens, faded(raw_rgb(0x121822), a * 0.90));
        frame.stroke(&lens, stroke_main);

        let glint = Path::new(|b| {
            b.move_to(p(cx - 9.0, y - 8.0));
            b.line_to(p(cx - 2.0, y - 8.0));
            b.line_to(p(cx - 10.0, y + 5.0));
            b.line_to(p(cx - 14.0, y + 5.0));
            b.close();
        });
        frame.fill(&glint, faded(Color::WHITE, a * 0.28));
    }
    let _ = s;
}

fn draw_witch_hat(
    frame: &mut Frame,
    p: &impl Fn(f32, f32) -> Point,
    s: f32,
    a: f32,
    hx: f32,
    hy: f32,
    stroke_main: Stroke<'_>,
) {
    let brim = Path::new(|b| {
        b.move_to(p(120.0 + hx, 81.0 + hy));
        b.bezier_curve_to(p(120.0 + hx, 70.0 + hy), p(200.0 + hx, 70.0 + hy), p(200.0 + hx, 81.0 + hy));
        b.bezier_curve_to(p(200.0 + hx, 92.0 + hy), p(120.0 + hx, 92.0 + hy), p(120.0 + hx, 81.0 + hy));
        b.close();
    });
    frame.fill(&brim, faded(raw_rgb(0x3b1d5e), a));
    frame.stroke(&brim, stroke_main);

    let cone = Path::new(|b| {
        b.move_to(p(136.0 + hx, 79.0 + hy));
        b.quadratic_curve_to(p(148.0 + hx, 42.0 + hy), p(176.0 + hx, 29.0 + hy));
        b.quadratic_curve_to(p(174.0 + hx, 52.0 + hy), p(184.0 + hx, 79.0 + hy));
        b.close();
    });
    frame.fill(&cone, faded(raw_rgb(0x4c1d95), a));
    frame.stroke(&cone, stroke_main);

    let band = Path::new(|b| {
        b.move_to(p(138.0 + hx, 72.0 + hy));
        b.quadratic_curve_to(p(160.0 + hx, 68.0 + hy), p(182.0 + hx, 72.0 + hy));
        b.line_to(p(184.0 + hx, 79.0 + hy));
        b.quadratic_curve_to(p(160.0 + hx, 75.0 + hy), p(136.0 + hx, 79.0 + hy));
        b.close();
    });
    frame.fill(&band, faded(raw_rgb(0xf97316), a));
    frame.stroke(&band, stroke_main);

    let buckle = Path::rectangle(p(155.0 + hx, 69.5 + hy), Size::new(10.0 * s, 7.5 * s));
    frame.stroke(
        &buckle,
        Stroke::default()
            .with_width((2.0 * s).max(1.1))
            .with_color(faded(raw_rgb(0xfbbf24), a)),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_party_hat(
    frame: &mut Frame,
    p: &impl Fn(f32, f32) -> Point,
    s: f32,
    t: f32,
    a: f32,
    hx: f32,
    hy: f32,
    stroke_main: Stroke<'_>,
) {
    let cone = Path::new(|b| {
        b.move_to(p(136.0 + hx, 80.0 + hy));
        b.line_to(p(162.0 + hx, 32.0 + hy));
        b.line_to(p(186.0 + hx, 80.0 + hy));
        b.quadratic_curve_to(p(161.0 + hx, 73.0 + hy), p(136.0 + hx, 80.0 + hy));
        b.close();
    });
    frame.fill(&cone, faded(raw_rgb(0x312e81), a));
    frame.stroke(&cone, stroke_main);

    for (dx, dy, hex) in [
        (154.0_f32, 66.0_f32, 0xfbbf24_u32),
        (168.0, 63.0, 0x38bdf8),
        (160.0, 50.0, 0xf472b6),
        (148.0, 72.0, 0xfde047),
        (174.0, 72.0, 0xfbbf24),
    ] {
        frame.fill(&Path::circle(p(dx + hx, dy + hy), 2.6 * s), faded(raw_rgb(hex), a));
    }

    let pulse = 1.0 + (t * 4.0).sin() * 0.12;
    let pom = Path::circle(p(162.0 + hx, 30.0 + hy), 6.2 * pulse * s);
    frame.fill(&pom, faded(raw_rgb(0xfbbf24), a));
    frame.stroke(&pom, stroke_main);
}

#[allow(clippy::too_many_arguments)]
fn draw_tulip_bouquet(
    frame: &mut Frame,
    p: &impl Fn(f32, f32) -> Point,
    s: f32,
    t: f32,
    a: f32,
    by: f32,
    stroke_main: Stroke<'_>,
    stroke_thin: Stroke<'_>,
) {
    let sway = (t * 2.1).sin() * 1.8;
    let bx = 224.0;
    let base_y = 240.0 + by;

    // Green stems & leaves emerging from the paper wrap
    let leaf_stroke = Stroke::default()
        .with_width((2.6 * s).max(1.4))
        .with_color(faded(raw_rgb(0x2f9e66), a))
        .with_line_cap(LineCap::Round);
    for (tx, ty) in [(-14.0_f32, -46.0_f32), (0.0, -52.0), (14.0, -45.0)] {
        let stem = Path::new(|b| {
            b.move_to(p(bx, base_y - 10.0));
            b.quadratic_curve_to(
                p(bx + tx * 0.45 + sway * 0.4, base_y - 28.0),
                p(bx + tx + sway, base_y + ty),
            );
        });
        frame.stroke(&stem, leaf_stroke);
    }

    // Lush side leaves
    let leaf_l = Path::new(|b| {
        b.move_to(p(bx - 6.0, base_y - 22.0));
        b.quadratic_curve_to(p(bx - 24.0 + sway * 0.6, base_y - 34.0), p(bx - 20.0 + sway, base_y - 46.0));
        b.quadratic_curve_to(p(bx - 10.0 + sway * 0.4, base_y - 36.0), p(bx - 4.0, base_y - 22.0));
        b.close();
    });
    let leaf_r = Path::new(|b| {
        b.move_to(p(bx + 6.0, base_y - 22.0));
        b.quadratic_curve_to(p(bx + 24.0 + sway * 0.6, base_y - 34.0), p(bx + 21.0 + sway, base_y - 44.0));
        b.quadratic_curve_to(p(bx + 11.0 + sway * 0.4, base_y - 35.0), p(bx + 4.0, base_y - 22.0));
        b.close();
    });
    frame.fill(&leaf_l, faded(raw_rgb(0x34b375), a));
    frame.stroke(&leaf_l, stroke_thin);
    frame.fill(&leaf_r, faded(raw_rgb(0x2f9e66), a));
    frame.stroke(&leaf_r, stroke_thin);

    // Three tulip heads (rose, coral pink, soft blush)
    let tulips = [
        (bx - 14.0 + sway, base_y - 46.0, 0xf472b6_u32),
        (bx + 14.0 + sway, base_y - 45.0, 0xfb7185_u32),
        (bx + sway, base_y - 53.0, 0xec4899_u32),
    ];
    for (fx, fy, hex) in tulips {
        let head = Path::new(|b| {
            b.move_to(p(fx, fy + 7.0));
            b.bezier_curve_to(p(fx - 9.0, fy + 4.0), p(fx - 8.5, fy - 7.0), p(fx - 3.5, fy - 6.0));
            b.line_to(p(fx, fy - 10.0));
            b.line_to(p(fx + 3.5, fy - 6.0));
            b.bezier_curve_to(p(fx + 8.5, fy - 7.0), p(fx + 9.0, fy + 4.0), p(fx, fy + 7.0));
            b.close();
        });
        frame.fill(&head, faded(raw_rgb(hex), a));
        frame.stroke(&head, stroke_thin);
    }

    // Golden mimosa dots peeking between tulips
    for (mx, my, rad) in [
        (bx - 7.0 + sway, base_y - 41.0, 2.5_f32),
        (bx + 8.0 + sway, base_y - 39.0, 2.5),
        (bx - 2.0 + sway, base_y - 42.0, 2.1),
        (bx + 18.0 + sway, base_y - 36.0, 2.2),
    ] {
        frame.fill(&Path::circle(p(mx, my), rad * s), faded(raw_rgb(0xfde047), a));
    }

    // Kraft-cream paper bouquet cone
    let cone = Path::new(|b| {
        b.move_to(p(bx - 18.0, base_y - 26.0));
        b.quadratic_curve_to(p(bx, base_y - 21.0), p(bx + 18.0, base_y - 26.0));
        b.line_to(p(bx + 5.0, base_y + 2.0));
        b.quadratic_curve_to(p(bx, base_y + 4.0), p(bx - 5.0, base_y + 2.0));
        b.close();
    });
    frame.fill(&cone, faded(raw_rgb(0xf5e6d3), a));
    frame.stroke(&cone, stroke_main);

    // Pink satin ribbon tie + bow loops
    let ribbon = Path::new(|b| {
        b.move_to(p(bx - 9.0, base_y - 10.0));
        b.quadratic_curve_to(p(bx, base_y - 7.0), p(bx + 9.0, base_y - 10.0));
        b.line_to(p(bx + 8.0, base_y - 5.0));
        b.quadratic_curve_to(p(bx, base_y - 2.0), p(bx - 8.0, base_y - 5.0));
        b.close();
    });
    frame.fill(&ribbon, faded(raw_rgb(0xf472b6), a));
    frame.stroke(&ribbon, stroke_thin);
}

#[allow(clippy::too_many_arguments)]
fn draw_easter_basket(
    frame: &mut Frame,
    p: &impl Fn(f32, f32) -> Point,
    s: f32,
    a: f32,
    by: f32,
    stroke_main: Stroke<'_>,
    stroke_thin: Stroke<'_>,
) {
    let bx = 228.0;
    let base_y = 244.0 + by;

    // Arched wicker basket handle
    let handle = Path::new(|b| {
        b.move_to(p(bx - 21.0, base_y - 24.0));
        b.bezier_curve_to(
            p(bx - 22.0, base_y - 54.0),
            p(bx + 22.0, base_y - 54.0),
            p(bx + 21.0, base_y - 24.0),
        );
    });
    frame.stroke(
        &handle,
        Stroke::default()
            .with_width((4.2 * s).max(2.2))
            .with_color(faded(raw_rgb(0xb07d48), a))
            .with_line_cap(LineCap::Round),
    );
    frame.stroke(&handle, stroke_thin);

    // Three painted Easter eggs nestled inside the basket
    let eggs = [
        (bx - 12.0, base_y - 28.0, 0xc4b5fd_u32, 0xfde68a_u32),
        (bx + 12.0, base_y - 28.0, 0x6ee7b7_u32, 0xf472b6_u32),
        (bx, base_y - 31.0, 0xf9a8d4_u32, 0xfef08a_u32),
    ];
    for (ex, ey, fill_hex, stripe_hex) in eggs {
        let egg = Path::new(|b| {
            b.move_to(p(ex, ey - 11.0));
            b.bezier_curve_to(p(ex + 8.5, ey - 9.0), p(ex + 9.5, ey + 9.0), p(ex, ey + 10.5));
            b.bezier_curve_to(p(ex - 9.5, ey + 9.0), p(ex - 8.5, ey - 9.0), p(ex, ey - 11.0));
            b.close();
        });
        frame.fill(&egg, faded(raw_rgb(fill_hex), a));
        frame.stroke(
            &Path::line(p(ex - 6.5, ey - 1.0), p(ex + 6.5, ey - 1.0)),
            Stroke::default()
                .with_width((2.0 * s).max(1.1))
                .with_color(faded(raw_rgb(stripe_hex), a))
                .with_line_cap(LineCap::Round),
        );
        frame.fill(&Path::circle(p(ex, ey - 5.5), 1.6 * s), faded(raw_rgb(stripe_hex), a));
        frame.stroke(&egg, stroke_thin);
    }

    // Woven wicker basket body
    let body = Path::new(|b| {
        b.move_to(p(bx - 24.0, base_y - 24.0));
        b.line_to(p(bx + 24.0, base_y - 24.0));
        b.bezier_curve_to(p(bx + 22.0, base_y - 4.0), p(bx + 16.0, base_y + 2.0), p(bx, base_y + 2.0));
        b.bezier_curve_to(p(bx - 16.0, base_y + 2.0), p(bx - 22.0, base_y - 4.0), p(bx - 24.0, base_y - 24.0));
        b.close();
    });
    frame.fill(&body, faded(raw_rgb(0xc89558), a));

    let weave = Stroke::default()
        .with_width((1.4 * s).max(0.8))
        .with_color(faded(raw_rgb(0x8c5e2f), a * 0.7))
        .with_line_cap(LineCap::Round);
    frame.stroke(&Path::line(p(bx - 22.0, base_y - 16.0), p(bx + 22.0, base_y - 16.0)), weave);
    frame.stroke(&Path::line(p(bx - 19.0, base_y - 8.0), p(bx + 19.0, base_y - 8.0)), weave);
    for wx in [-12.0_f32, 0.0, 12.0] {
        frame.stroke(&Path::line(p(bx + wx, base_y - 23.0), p(bx + wx * 0.75, base_y + 1.0)), weave);
    }
    frame.stroke(&body, stroke_main);

    // Braided rim along the top of the basket
    let rim = Path::rounded_rectangle(
        p(bx - 26.0, base_y - 27.0),
        Size::new(52.0 * s, 6.0 * s),
        (3.0 * s).into(),
    );
    frame.fill(&rim, faded(raw_rgb(0xdba769), a));
    frame.stroke(&rim, stroke_thin);
}

#[allow(clippy::too_many_arguments)]
fn draw_student_outfit(
    frame: &mut Frame,
    p: &impl Fn(f32, f32) -> Point,
    s: f32,
    t: f32,
    a: f32,
    by: f32,
    hx: f32,
    hy: f32,
    stroke_main: Stroke<'_>,
    stroke_thin: Stroke<'_>,
) {
    // 1. Crisp white school collar + crimson tie at the neck
    let collar_l = Path::new(|b| {
        b.move_to(p(132.0, 174.0 + by));
        b.line_to(p(158.0, 182.0 + by));
        b.line_to(p(144.0, 193.0 + by));
        b.close();
    });
    let collar_r = Path::new(|b| {
        b.move_to(p(188.0, 174.0 + by));
        b.line_to(p(162.0, 182.0 + by));
        b.line_to(p(176.0, 193.0 + by));
        b.close();
    });
    frame.fill(&collar_l, faded(raw_rgb(0xf8fafc), a));
    frame.stroke(&collar_l, stroke_thin);
    frame.fill(&collar_r, faded(raw_rgb(0xf8fafc), a));
    frame.stroke(&collar_r, stroke_thin);

    let tie = Path::new(|b| {
        b.move_to(p(156.0, 182.0 + by));
        b.line_to(p(164.0, 182.0 + by));
        b.line_to(p(166.5, 208.0 + by));
        b.line_to(p(160.0, 215.0 + by));
        b.line_to(p(153.5, 208.0 + by));
        b.close();
    });
    frame.fill(&tie, faded(raw_rgb(0xb91c1c), a));
    frame.stroke(&tie, stroke_thin);
    frame.stroke(
        &Path::line(p(155.5, 198.0 + by), p(165.0, 195.0 + by)),
        Stroke::default()
            .with_width((1.8 * s).max(1.0))
            .with_color(faded(raw_rgb(0xfde68a), a)),
    );

    // 2. Round scholar glasses in warm gold frame
    let frame_stroke = Stroke::default()
        .with_width((2.2 * s).max(1.2))
        .with_color(faded(raw_rgb(0xd4a24c), a))
        .with_line_cap(LineCap::Round);
    let lens_fill = Color::from_rgba8(0x93, 0xc5, 0xfd, 0.16 * a);
    let l_center = p(138.0 + hx, 122.0 + hy);
    let r_center = p(182.0 + hx, 122.0 + hy);
    let lens_r = 13.5 * s;
    frame.fill(&Path::circle(l_center, lens_r), lens_fill);
    frame.fill(&Path::circle(r_center, lens_r), lens_fill);
    frame.stroke(&Path::circle(l_center, lens_r), frame_stroke);
    frame.stroke(&Path::circle(r_center, lens_r), frame_stroke);
    frame.stroke(
        &Path::line(p(151.5 + hx, 121.0 + hy), p(168.5 + hx, 121.0 + hy)),
        frame_stroke,
    );

    // 3. Navy academic scholar cap + swaying golden tassel
    let cap_base = Path::new(|b| {
        b.move_to(p(137.0 + hx, 78.0 + hy));
        b.line_to(p(141.0 + hx, 64.0 + hy));
        b.line_to(p(179.0 + hx, 64.0 + hy));
        b.line_to(p(183.0 + hx, 78.0 + hy));
        b.quadratic_curve_to(p(160.0 + hx, 73.0 + hy), p(137.0 + hx, 78.0 + hy));
        b.close();
    });
    frame.fill(&cap_base, faded(raw_rgb(0x1e293b), a));
    frame.stroke(&cap_base, stroke_main);

    let board = Path::new(|b| {
        b.move_to(p(160.0 + hx, 50.0 + hy));
        b.line_to(p(198.0 + hx, 62.0 + hy));
        b.line_to(p(160.0 + hx, 72.0 + hy));
        b.line_to(p(122.0 + hx, 62.0 + hy));
        b.close();
    });
    frame.fill(&board, faded(raw_rgb(0x1e3a5f), a));
    frame.stroke(&board, stroke_main);

    let sway = (t * 2.5).sin() * 2.2;
    let tassel_stroke = Stroke::default()
        .with_width((2.0 * s).max(1.1))
        .with_color(faded(raw_rgb(0xfbbf24), a))
        .with_line_cap(LineCap::Round);
    let cord = Path::new(|b| {
        b.move_to(p(160.0 + hx, 61.0 + hy));
        b.quadratic_curve_to(
            p(186.0 + hx, 61.0 + hy),
            p(195.0 + hx + sway * 0.7, 79.0 + hy),
        );
    });
    frame.stroke(&cord, tassel_stroke);
    frame.fill(&Path::circle(p(160.0 + hx, 61.0 + hy), 2.5 * s), faded(raw_rgb(0xfbbf24), a));
    frame.fill(
        &Path::circle(p(195.0 + hx + sway * 0.8, 82.0 + hy), 3.4 * s),
        faded(raw_rgb(0xfbbf24), a),
    );
}
