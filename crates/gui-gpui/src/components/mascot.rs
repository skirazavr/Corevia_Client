//! Animated `FoxMascot` vector canvas ported 1-to-1 from `crates/gui/src/views/login.rs`.

use crate::theme::faded;
use gpui::{
    canvas, point, px, rgb, IntoElement, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Point,
    Rgba, StrokeOptions, Styled,
};
use std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MascotMood {
    Idle,
    LookingAtUser,
    CoveringEyes,
    Peeking,
    Alert,
}

#[derive(Debug, Clone, Copy)]
pub struct FoxMascotProps {
    pub mood: MascotMood,
    pub time_s: f32,
    pub user_progress: f32,
    pub left_closed: f32,
    pub right_closed: f32,
    pub shy: f32,
    pub alert: f32,
    pub fade: f32,
    pub light: bool,
}

fn raw_rgb(hex: u32) -> Rgba {
    rgb(hex)
}

fn raw_rgba(hex: u32) -> Rgba {
    let mut c = rgb((hex >> 8) & 0x00ff_ffff);
    c.a = (hex & 0xff) as f32 / 255.0;
    c
}

fn cubic(b: &mut PathBuilder, c1: Point<Pixels>, c2: Point<Pixels>, to: Point<Pixels>) {
    b.cubic_bezier_to(to, c1, c2);
}

fn stroke_opts(width: f32) -> PathStyle {
    PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    })
}

fn build_circle(center: Point<Pixels>, r: f32, stroke_width: Option<f32>) -> Option<gpui::Path> {
    const K: f32 = 0.552_284_75;
    let cx = f32::from(center.x);
    let cy = f32::from(center.y);
    let kr = r * K;
    let mut b = match stroke_width {
        Some(w) => PathBuilder::stroke(px(w)).with_style(stroke_opts(w)),
        None => PathBuilder::fill(),
    };
    b.move_to(point(px(cx), px(cy - r)));
    b.cubic_bezier_to(
        point(px(cx + r), px(cy)),
        point(px(cx + kr), px(cy - r)),
        point(px(cx + r), px(cy - kr)),
    );
    b.cubic_bezier_to(
        point(px(cx), px(cy + r)),
        point(px(cx + r), px(cy + kr)),
        point(px(cx + kr), px(cy + r)),
    );
    b.cubic_bezier_to(
        point(px(cx - r), px(cy)),
        point(px(cx - kr), px(cy + r)),
        point(px(cx - r), px(cy + kr)),
    );
    b.cubic_bezier_to(
        point(px(cx), px(cy - r)),
        point(px(cx - r), px(cy - kr)),
        point(px(cx - kr), px(cy - r)),
    );
    b.close();
    b.build().ok()
}

fn draw_four_point_star(
    window: &mut gpui::Window,
    center: Point<Pixels>,
    r: f32,
    color: Rgba,
) {
    let cx = f32::from(center.x);
    let cy = f32::from(center.y);
    let inner = r * 0.28;
    let mut b = PathBuilder::fill();
    b.move_to(point(px(cx), px(cy - r)));
    b.line_to(point(px(cx + inner), px(cy - inner)));
    b.line_to(point(px(cx + r), px(cy)));
    b.line_to(point(px(cx + inner), px(cy + inner)));
    b.line_to(point(px(cx), px(cy + r)));
    b.line_to(point(px(cx - inner), px(cy + inner)));
    b.line_to(point(px(cx - r), px(cy)));
    b.line_to(point(px(cx - inner), px(cy - inner)));
    b.close();
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

pub fn fox_mascot(props: FoxMascotProps, width: f32, height: f32) -> impl IntoElement {
    canvas(
        |bounds, _, _| bounds,
        move |bounds, _, window, _| {
            let a = props.fade.clamp(0.0, 1.0);
            if a <= 0.001 {
                return;
            }

            let bw = f32::from(bounds.size.width);
            let bh = f32::from(bounds.size.height);
            let s = (bw / 320.0).min(bh / 290.0);
            let ox = f32::from(bounds.origin.x) + (bw - 320.0 * s) * 0.5;
            let oy = f32::from(bounds.origin.y) + (bh - 290.0 * s) * 0.5;
            let p = |x: f32, y: f32| point(px(ox + x * s), px(oy + y * s));

            let light = props.light;
            let t = props.time_s;

            let breath = (t * 1.65).sin() * 2.1;
            let head_bob = breath + props.shy * 5.0;
            let head_tilt_x = -props.shy * 3.5 + props.user_progress * 2.5 * (1.0 - props.shy);
            let tail_speed = if props.mood == MascotMood::LookingAtUser {
                3.1
            } else {
                1.45
            };
            let tail_sway = (t * tail_speed).sin() * (5.5 - props.shy * 2.5);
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

            // Multi-layered warm sunset aurora behind the fox mascot
            let glow_terracotta = faded(raw_rgba(if light { 0xd9775718 } else { 0xd9775722 }), a);
            let glow_amber = faded(raw_rgba(if light { 0xd99b3816 } else { 0xeab3541c }), a);
            let glow_rose = faded(raw_rgba(if light { 0xc4566a14 } else { 0xd46a7e1a }), a);
            let glow_sage = faded(raw_rgba(if light { 0x5a8a6c12 } else { 0x7fa88c16 }), a);

            for (pt, rad, col) in [
                (p(160.0, 154.0), 118.0 * s, glow_terracotta),
                (p(116.0, 132.0), 78.0 * s, glow_amber),
                (p(208.0, 118.0), 66.0 * s, glow_rose),
                (p(128.0, 198.0), 58.0 * s, glow_sage),
            ] {
                if let Some(path) = build_circle(pt, rad, None) {
                    window.paint_path(path, col);
                }
            }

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
                if let Some(path) = build_circle(p(dx, dy), dot_r, None) {
                    window.paint_path(path, faded(dot_col, 0.42 * edge_fade * pulse * a));
                }
            }

            // Crescent moon
            let moon_col = faded(raw_rgb(if light { 0xc78a2c } else { 0xf6dda4 }), 0.72 * a);
            let mut moon = PathBuilder::fill();
            moon.move_to(p(64.0, 56.0));
            cubic(&mut moon, p(50.0, 62.0), p(50.0, 82.0), p(66.0, 86.0));
            cubic(&mut moon, p(56.0, 78.0), p(57.0, 64.0), p(64.0, 56.0));
            moon.close();
            if let Ok(path) = moon.build() {
                window.paint_path(path, moon_col);
            }

            // Twinkling stars
            let star_1 = 0.45 + 0.55 * ((t * 1.8).sin() * 0.5 + 0.5);
            let star_2 = 0.45 + 0.55 * ((t * 1.5 + 2.1).sin() * 0.5 + 0.5);
            let star_3 = 0.40 + 0.60 * ((t * 2.1 + 4.0).sin() * 0.5 + 0.5);
            draw_four_point_star(
                window,
                p(254.0, 70.0 + (t * 1.1).sin() * 2.0),
                7.5 * s,
                faded(raw_rgb(if light { 0xc88e2e } else { 0xf6dc94 }), 0.80 * star_1 * a),
            );
            draw_four_point_star(
                window,
                p(84.0, 96.0 + (t * 0.9 + 1.2).sin() * 2.0),
                5.2 * s,
                faded(raw_rgb(if light { 0xb8536a } else { 0xed9aa8 }), 0.74 * star_2 * a),
            );
            draw_four_point_star(
                window,
                p(266.0, 146.0 + (t * 1.2 + 2.5).sin() * 2.0),
                4.8 * s,
                faded(raw_rgb(if light { 0x4c8262 } else { 0x94c7a6 }), 0.72 * star_3 * a),
            );

            // Floating dust dots
            for (pt, rad, col) in [
                (
                    p(56.0, 168.0 + (t * 1.0).cos() * 3.0),
                    3.2 * s,
                    faded(raw_rgb(if light { 0xc25937 } else { 0xf2ab88 }), 0.44 * a),
                ),
                (
                    p(236.0, 196.0 + (t * 1.3 + 1.0).sin() * 2.5),
                    2.8 * s,
                    faded(raw_rgb(if light { 0xc89a48 } else { 0xebd292 }), 0.44 * a),
                ),
                (
                    p(248.0, 110.0 + (t * 0.8 + 2.0).cos() * 2.5),
                    2.4 * s,
                    faded(raw_rgb(if light { 0x9b648a } else { 0xcfa0c4 }), 0.42 * a),
                ),
            ] {
                if let Some(path) = build_circle(pt, rad, None) {
                    window.paint_path(path, col);
                }
            }

            // Cushion & ground shadow
            let cushion_col = faded(raw_rgba(if light { 0xc2593722 } else { 0x7a3f303c }), a);
            let mut cushion = PathBuilder::fill();
            cushion.move_to(p(76.0, 248.0));
            cubic(&mut cushion, p(106.0, 234.0), p(214.0, 234.0), p(244.0, 248.0));
            cubic(&mut cushion, p(214.0, 260.0), p(106.0, 260.0), p(76.0, 248.0));
            cushion.close();
            if let Ok(path) = cushion.build() {
                window.paint_path(path, cushion_col);
            }

            let shadow_col = faded(raw_rgba(if light { 0x2818121a } else { 0x00000048 }), a);
            let mut ground = PathBuilder::fill();
            ground.move_to(p(106.0, 247.0));
            cubic(&mut ground, p(126.0, 240.0), p(194.0, 240.0), p(214.0, 247.0));
            cubic(&mut ground, p(194.0, 254.0), p(126.0, 254.0), p(106.0, 247.0));
            ground.close();
            if let Ok(path) = ground.build() {
                window.paint_path(path, shadow_col);
            }

            let fur_main = faded(raw_rgb(0xd97757), a);
            let fur_dark = faded(raw_rgb(0xb85a3d), a);
            let fur_deep = faded(raw_rgb(0x8d412b), a);
            let cream = faded(raw_rgb(0xf6eee6), a);
            let ear_inner = faded(raw_rgb(0xf2d3c4), a);
            let charcoal = faded(raw_rgb(0x26201e), a);
            let white = faded(raw_rgb(0xffffff), a);
            let collar = faded(raw_rgb(0x3a3230), a);
            let collar_tag = faded(raw_rgb(0xeab676), a);

            // Tail & cream tip
            let tx = 238.0 + tail_sway - props.shy * 5.0;
            let ty = 152.0 - tail_sway * 0.35 + props.shy * 6.0;
            let mut tail = PathBuilder::fill();
            tail.move_to(p(192.0, 214.0));
            cubic(
                &mut tail,
                p(244.0 + tail_sway * 0.4, 218.0),
                p(260.0 + tail_sway * 0.7, 174.0),
                p(tx, ty),
            );
            cubic(&mut tail, p(tx - 16.0, ty - 14.0), p(206.0, 158.0), p(206.0, 184.0));
            cubic(&mut tail, p(202.0, 198.0), p(192.0, 204.0), p(188.0, 214.0));
            tail.close();
            if let Ok(path) = tail.build() {
                window.paint_path(path, fur_dark);
            }

            let mut tail_tip = PathBuilder::fill();
            tail_tip.move_to(p(tx, ty));
            cubic(&mut tail_tip, p(tx + 11.0, ty + 10.0), p(tx + 9.0, ty + 24.0), p(tx - 2.0, ty + 32.0));
            cubic(&mut tail_tip, p(tx - 12.0, ty + 24.0), p(tx - 14.0, ty + 10.0), p(tx, ty));
            tail_tip.close();
            if let Ok(path) = tail_tip.build() {
                window.paint_path(path, cream);
            }

            // Body & chest
            let body_top = 178.0 + breath * 0.6;
            let mut body = PathBuilder::fill();
            body.move_to(p(122.0, body_top));
            cubic(&mut body, p(106.0, 208.0), p(110.0, 244.0), p(160.0, 246.0));
            cubic(&mut body, p(210.0, 244.0), p(214.0, 208.0), p(198.0, body_top));
            body.close();
            if let Ok(path) = body.build() {
                window.paint_path(path, fur_main);
            }

            let mut chest = PathBuilder::fill();
            chest.move_to(p(137.0, body_top + 4.0));
            cubic(&mut chest, p(132.0, 208.0), p(142.0, 234.0), p(160.0, 236.0));
            cubic(&mut chest, p(178.0, 234.0), p(188.0, 208.0), p(183.0, body_top + 4.0));
            chest.close();
            if let Ok(path) = chest.build() {
                window.paint_path(path, cream);
            }

            // Legs & paws
            let mut left_leg = PathBuilder::fill();
            left_leg.move_to(p(132.0, 204.0 + breath * 0.4));
            cubic(&mut left_leg, p(130.0, 222.0), p(134.0, 236.0), p(142.0, 244.0));
            left_leg.line_to(p(154.0, 244.0));
            cubic(&mut left_leg, p(154.0, 230.0), p(150.0, 214.0), p(144.0, 204.0 + breath * 0.4));
            left_leg.close();
            if let Ok(path) = left_leg.build() {
                window.paint_path(path, fur_dark);
            }

            let mut right_leg = PathBuilder::fill();
            right_leg.move_to(p(188.0, 204.0 + breath * 0.4));
            cubic(&mut right_leg, p(190.0, 222.0), p(186.0, 236.0), p(178.0, 244.0));
            right_leg.line_to(p(166.0, 244.0));
            cubic(&mut right_leg, p(166.0, 230.0), p(170.0, 214.0), p(176.0, 204.0 + breath * 0.4));
            right_leg.close();
            if let Ok(path) = right_leg.build() {
                window.paint_path(path, fur_dark);
            }

            for px_x in [145.0_f32, 175.0_f32] {
                let mut paw = PathBuilder::fill();
                let x0 = px_x - 10.5;
                let y0 = 236.0;
                let x1 = px_x + 10.5;
                let y1 = 248.0;
                paw.move_to(p(x0 + 5.0, y0));
                paw.line_to(p(x1 - 5.0, y0));
                cubic(&mut paw, p(x1, y0), p(x1, y1), p(x1 - 5.0, y1));
                paw.line_to(p(x0 + 5.0, y1));
                cubic(&mut paw, p(x0, y1), p(x0, y0), p(x0 + 5.0, y0));
                paw.close();
                if let Ok(path) = paw.build() {
                    window.paint_path(path, fur_deep);
                }
                for toe_dx in [-3.0_f32, 3.0_f32] {
                    if let Some(dot) = build_circle(p(px_x + toe_dx, 243.0), 1.4 * s, None) {
                        window.paint_path(dot, cream);
                    }
                }
            }

            // Collar & golden tag
            let collar_y = 179.0 + breath * 0.7;
            let mut collar_b = PathBuilder::stroke(px(5.5 * s)).with_style(stroke_opts(5.5 * s));
            collar_b.move_to(p(128.0, collar_y));
            cubic(&mut collar_b, p(144.0, collar_y + 10.0), p(176.0, collar_y + 10.0), p(192.0, collar_y));
            if let Ok(path) = collar_b.build() {
                window.paint_path(path, collar);
            }
            if let Some(tag) = build_circle(p(160.0, collar_y + 11.0), 4.2 * s, None) {
                window.paint_path(tag, collar_tag);
            }

            // Head & ears
            let hx = head_tilt_x;
            let hy = head_bob;
            let left_ear_drop = props.alert * 7.5 + props.shy * 6.0;
            let right_ear_drop = props.alert * 7.5 + props.shy * 6.0 - ear_twitch;

            let mut left_ear = PathBuilder::fill();
            left_ear.move_to(p(116.0 + hx, 122.0 + hy));
            left_ear.line_to(p(101.0 + hx - left_ear_drop * 0.6, 68.0 + hy + left_ear_drop));
            cubic(
                &mut left_ear,
                p(103.0 + hx - left_ear_drop * 0.3, 62.0 + hy + left_ear_drop),
                p(112.0 + hx, 62.0 + hy + left_ear_drop),
                p(142.0 + hx, 96.0 + hy),
            );
            left_ear.close();
            if let Ok(path) = left_ear.build() {
                window.paint_path(path, fur_dark);
            }

            let mut left_ear_in = PathBuilder::fill();
            left_ear_in.move_to(p(118.0 + hx, 114.0 + hy));
            left_ear_in.line_to(p(109.0 + hx - left_ear_drop * 0.4, 79.0 + hy + left_ear_drop));
            left_ear_in.line_to(p(134.0 + hx, 98.0 + hy));
            left_ear_in.close();
            if let Ok(path) = left_ear_in.build() {
                window.paint_path(path, ear_inner);
            }

            let mut right_ear = PathBuilder::fill();
            right_ear.move_to(p(204.0 + hx, 122.0 + hy));
            right_ear.line_to(p(219.0 + hx + right_ear_drop * 0.6, 68.0 + hy + right_ear_drop));
            cubic(
                &mut right_ear,
                p(217.0 + hx + right_ear_drop * 0.3, 62.0 + hy + right_ear_drop),
                p(208.0 + hx, 62.0 + hy + right_ear_drop),
                p(178.0 + hx, 96.0 + hy),
            );
            right_ear.close();
            if let Ok(path) = right_ear.build() {
                window.paint_path(path, fur_dark);
            }

            let mut right_ear_in = PathBuilder::fill();
            right_ear_in.move_to(p(202.0 + hx, 114.0 + hy));
            right_ear_in.line_to(p(211.0 + hx + right_ear_drop * 0.4, 79.0 + hy + right_ear_drop));
            right_ear_in.line_to(p(186.0 + hx, 98.0 + hy));
            right_ear_in.close();
            if let Ok(path) = right_ear_in.build() {
                window.paint_path(path, ear_inner);
            }

            let mut head = PathBuilder::fill();
            head.move_to(p(160.0 + hx, 88.0 + hy));
            cubic(&mut head, p(198.0 + hx, 88.0 + hy), p(222.0 + hx, 114.0 + hy), p(216.0 + hx, 146.0 + hy));
            cubic(&mut head, p(210.0 + hx, 168.0 + hy), p(182.0 + hx, 184.0 + hy), p(160.0 + hx, 184.0 + hy));
            cubic(&mut head, p(138.0 + hx, 184.0 + hy), p(110.0 + hx, 168.0 + hy), p(104.0 + hx, 146.0 + hy));
            cubic(&mut head, p(98.0 + hx, 114.0 + hy), p(122.0 + hx, 88.0 + hy), p(160.0 + hx, 88.0 + hy));
            head.close();
            if let Ok(path) = head.build() {
                window.paint_path(path, fur_main);
            }

            let mut left_cheek = PathBuilder::fill();
            left_cheek.move_to(p(104.0 + hx, 146.0 + hy));
            cubic(&mut left_cheek, p(116.0 + hx, 136.0 + hy), p(142.0 + hx, 142.0 + hy), p(160.0 + hx, 158.0 + hy));
            left_cheek.line_to(p(160.0 + hx, 184.0 + hy));
            cubic(&mut left_cheek, p(136.0 + hx, 184.0 + hy), p(110.0 + hx, 168.0 + hy), p(104.0 + hx, 146.0 + hy));
            left_cheek.close();
            if let Ok(path) = left_cheek.build() {
                window.paint_path(path, cream);
            }

            let mut right_cheek = PathBuilder::fill();
            right_cheek.move_to(p(216.0 + hx, 146.0 + hy));
            cubic(&mut right_cheek, p(204.0 + hx, 136.0 + hy), p(178.0 + hx, 142.0 + hy), p(160.0 + hx, 158.0 + hy));
            right_cheek.line_to(p(160.0 + hx, 184.0 + hy));
            cubic(&mut right_cheek, p(184.0 + hx, 184.0 + hy), p(210.0 + hx, 168.0 + hy), p(216.0 + hx, 146.0 + hy));
            right_cheek.close();
            if let Ok(path) = right_cheek.build() {
                window.paint_path(path, cream);
            }

            // Shy blush
            let blush_alpha = 0.42 * props.shy * a;
            if blush_alpha > 0.005 {
                let blush = faded(raw_rgb(0xf46b78), blush_alpha);
                for bx in [123.0 + hx, 197.0 + hx] {
                    if let Some(path) = build_circle(p(bx, 151.0 + hy), 6.8 * s, None) {
                        window.paint_path(path, blush);
                    }
                }
            }

            // Forehead tuft
            let mut tuft = PathBuilder::fill();
            tuft.move_to(p(154.0 + hx, 90.0 + hy));
            tuft.line_to(p(160.0 + hx, 79.0 + hy));
            tuft.line_to(p(166.0 + hx, 90.0 + hy));
            tuft.close();
            if let Ok(path) = tuft.build() {
                window.paint_path(path, fur_main);
            }

            // Eyes
            let gaze_x = match props.mood {
                MascotMood::LookingAtUser => 2.2 + props.user_progress * 1.4,
                MascotMood::Idle | MascotMood::Peeking => 1.6,
                _ => 0.0,
            };
            let gaze_y = match props.mood {
                MascotMood::LookingAtUser => 0.8,
                _ => 0.0,
            };
            let left_close = props.left_closed.max(natural_blink * (1.0 - props.alert));
            let right_close = props.right_closed.max(natural_blink * (1.0 - props.alert));

            let draw_eye = |window: &mut gpui::Window, cx: f32, cy: f32, closed: f32, is_left: bool| {
                let openness = (1.0 - closed).clamp(0.0, 1.0);
                if openness > 0.16 {
                    let ry = 6.3 * openness;
                    let rx = 6.2;
                    let mut eye = PathBuilder::fill();
                    eye.move_to(p(cx - rx, cy));
                    cubic(&mut eye, p(cx - rx, cy - ry * 1.32), p(cx + rx, cy - ry * 1.32), p(cx + rx, cy));
                    cubic(&mut eye, p(cx + rx, cy + ry * 1.32), p(cx - rx, cy + ry * 1.32), p(cx - rx, cy));
                    eye.close();
                    if let Ok(path) = eye.build() {
                        window.paint_path(path, charcoal);
                    }
                    if openness > 0.42 {
                        let hl = ((openness - 0.42) / 0.58).clamp(0.0, 1.0);
                        if let Some(h1) = build_circle(
                            p(cx + 1.8 + gaze_x * 0.45, cy - 2.0 * openness + gaze_y * 0.4),
                            2.1 * hl * s,
                            None,
                        ) {
                            window.paint_path(h1, white);
                        }
                        if let Some(h2) = build_circle(
                            p(cx - 1.8 + gaze_x * 0.2, cy + 1.8 * openness),
                            1.0 * hl * s,
                            None,
                        ) {
                            window.paint_path(h2, white);
                        }
                    }
                } else {
                    let mut lid = PathBuilder::stroke(px(2.0 * s)).with_style(stroke_opts(2.0 * s));
                    lid.move_to(p(cx - 6.0, cy));
                    cubic(&mut lid, p(cx - 2.4, cy + 3.8), p(cx + 2.4, cy + 3.8), p(cx + 6.0, cy));
                    if let Ok(path) = lid.build() {
                        window.paint_path(path, charcoal);
                    }
                    let lash_dir = if is_left { -1.0 } else { 1.0 };
                    let mut lash = PathBuilder::stroke(px(1.5 * s)).with_style(stroke_opts(1.5 * s));
                    lash.move_to(p(cx + lash_dir * 5.6, cy + 0.4));
                    lash.line_to(p(cx + lash_dir * 7.6, cy - 1.2));
                    if let Ok(path) = lash.build() {
                        window.paint_path(path, charcoal);
                    }
                }
            };

            draw_eye(window, 136.0 + hx + gaze_x * 0.35, 135.0 + hy, left_close, true);
            draw_eye(window, 184.0 + hx + gaze_x * 0.35, 135.0 + hy, right_close, false);

            // Alert brows
            if props.alert > 0.02 {
                let brow_col = faded(raw_rgb(0x8d412b), a * props.alert);
                let mut brows = PathBuilder::stroke(px(2.2 * s)).with_style(stroke_opts(2.2 * s));
                brows.move_to(p(127.0 + hx, 123.0 + hy));
                brows.line_to(p(142.0 + hx, 119.0 + hy));
                brows.move_to(p(193.0 + hx, 123.0 + hy));
                brows.line_to(p(178.0 + hx, 119.0 + hy));
                if let Ok(path) = brows.build() {
                    window.paint_path(path, brow_col);
                }
            }

            // Nose & highlight
            let mut nose = PathBuilder::fill();
            nose.move_to(p(153.5 + hx, 155.0 + hy));
            cubic(&mut nose, p(156.0 + hx, 151.5 + hy), p(164.0 + hx, 151.5 + hy), p(166.5 + hx, 155.0 + hy));
            cubic(&mut nose, p(164.0 + hx, 161.0 + hy), p(156.0 + hx, 161.0 + hy), p(153.5 + hx, 155.0 + hy));
            nose.close();
            if let Ok(path) = nose.build() {
                window.paint_path(path, charcoal);
            }
            if let Some(nh) = build_circle(p(158.0 + hx, 154.0 + hy), 1.2 * s, None) {
                window.paint_path(nh, white);
            }

            // Mouth
            if props.alert > 0.5 {
                if let Some(m) = build_circle(
                    p(160.0 + hx, 168.0 + hy),
                    3.2 * s,
                    Some(1.7 * s),
                ) {
                    window.paint_path(m, charcoal);
                }
            } else {
                let mut smile = PathBuilder::stroke(px(1.7 * s)).with_style(stroke_opts(1.7 * s));
                smile.move_to(p(151.0 + hx, 165.0 + hy));
                cubic(&mut smile, p(155.0 + hx, 170.5 + hy), p(165.0 + hx, 170.5 + hy), p(169.0 + hx, 165.0 + hy));
                if let Ok(path) = smile.build() {
                    window.paint_path(path, charcoal);
                }
            }
        },
    )
    .w(px(width))
    .h(px(height))
}
