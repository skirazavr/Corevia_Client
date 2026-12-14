//! Crisp vector icons rendered via GPUI `canvas` + `PathBuilder`, matching Iced's
//! `WindowControlGlyph`, `bell_icon`, `gear_icon`, `Eye`, and `help_icon` 1-to-1.

use gpui::{
    canvas, div, point, px, FontWeight, IntoElement, LineCap, LineJoin, ParentElement,
    PathBuilder, PathStyle, Pixels, Point, Rgba, StrokeOptions, Styled,
};
use std::f32::consts::PI;

fn stroke_opts(width: f32) -> PathStyle {
    PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    })
}

fn fill_circle_path(cx: f32, cy: f32, r: f32) -> Option<gpui::Path> {
    const K: f32 = 0.552_284_75;
    let kr = r * K;
    let mut b = PathBuilder::fill();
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

#[derive(Clone, Copy)]
pub enum WindowControlKind {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// Draws crisp 1.1 px vector strokes for Windows caption buttons matching `title_bar.rs`.
pub fn window_control_icon(kind: WindowControlKind, color: Rgba) -> impl IntoElement {
    canvas(
        |bounds, _, _| bounds,
        move |bounds, _, window, _| {
            let cx = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
            let style = stroke_opts(1.1);
            let p = |x: f32, y: f32| -> Point<Pixels> { point(px(x), px(y)) };

            let mut b = PathBuilder::stroke(px(1.1)).with_style(style);
            match kind {
                WindowControlKind::Minimize => {
                    b.move_to(p(cx - 5.0, cy));
                    b.line_to(p(cx + 5.0, cy));
                }
                WindowControlKind::Maximize => {
                    b.move_to(p(cx - 4.5, cy - 4.5));
                    b.line_to(p(cx + 4.5, cy - 4.5));
                    b.line_to(p(cx + 4.5, cy + 4.5));
                    b.line_to(p(cx - 4.5, cy + 4.5));
                    b.close();
                }
                WindowControlKind::Restore => {
                    b.move_to(p(cx - 4.5, cy - 2.5));
                    b.line_to(p(cx + 3.0, cy - 2.5));
                    b.line_to(p(cx + 3.0, cy + 5.0));
                    b.line_to(p(cx - 4.5, cy + 5.0));
                    b.close();
                    b.move_to(p(cx - 2.5, cy - 2.5));
                    b.line_to(p(cx - 2.5, cy - 4.5));
                    b.line_to(p(cx + 5.0, cy - 4.5));
                    b.line_to(p(cx + 5.0, cy + 3.0));
                    b.line_to(p(cx + 3.0, cy + 3.0));
                }
                WindowControlKind::Close => {
                    b.move_to(p(cx - 4.5, cy - 4.5));
                    b.line_to(p(cx + 4.5, cy + 4.5));
                    b.move_to(p(cx + 4.5, cy - 4.5));
                    b.line_to(p(cx - 4.5, cy + 4.5));
                }
            }
            if let Ok(path) = b.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size_full()
}

/// Crisp vector notification bell icon matching `notifications::bell_icon`.
pub fn bell_icon(color: Rgba, size: f32) -> impl IntoElement {
    canvas(
        |bounds, _, _| bounds,
        move |bounds, _, window, _| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let s = f32::from(bounds.size.width).min(f32::from(bounds.size.height)) / 18.0;
            let p = |x: f32, y: f32| point(px(ox + x * s), px(oy + y * s));

            let mut bell = PathBuilder::stroke(px(1.5 * s)).with_style(stroke_opts(1.5 * s));
            bell.move_to(p(4.2, 12.6));
            bell.cubic_bezier_to(p(4.2, 7.8), p(4.2, 9.8), p(4.5, 8.6));
            bell.cubic_bezier_to(p(9.0, 3.3), p(4.8, 4.4), p(6.7, 3.3));
            bell.cubic_bezier_to(p(13.8, 7.8), p(11.3, 3.3), p(13.2, 4.4));
            bell.cubic_bezier_to(p(13.8, 12.6), p(13.8, 9.8), p(14.0, 11.4));
            bell.line_to(p(15.2, 13.6));
            bell.line_to(p(2.8, 13.6));
            bell.close();
            if let Ok(path) = bell.build() {
                window.paint_path(path, color);
            }

            let mut clapper = PathBuilder::stroke(px(1.5 * s)).with_style(stroke_opts(1.5 * s));
            clapper.move_to(p(7.3, 14.3));
            clapper.cubic_bezier_to(p(10.7, 14.3), p(7.9, 16.2), p(10.1, 16.2));
            if let Ok(path) = clapper.build() {
                window.paint_path(path, color);
            }
        },
    )
    .w(px(size))
    .h(px(size))
}

/// Crisp vector settings gear icon matching `settings::gear_icon`.
pub fn gear_icon(color: Rgba, size: f32) -> impl IntoElement {
    canvas(
        |bounds, _, _| bounds,
        move |bounds, _, window, _| {
            let cx = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
            let s = f32::from(bounds.size.width).min(f32::from(bounds.size.height)) / 18.0;

            let mut ring = PathBuilder::stroke(px(1.5 * s)).with_style(stroke_opts(1.5 * s));
            let r = 4.4 * s;
            const K: f32 = 0.552_284_75;
            let kr = r * K;
            ring.move_to(point(px(cx), px(cy - r)));
            ring.cubic_bezier_to(
                point(px(cx + r), px(cy)),
                point(px(cx + kr), px(cy - r)),
                point(px(cx + r), px(cy - kr)),
            );
            ring.cubic_bezier_to(
                point(px(cx), px(cy + r)),
                point(px(cx + r), px(cy + kr)),
                point(px(cx + kr), px(cy + r)),
            );
            ring.cubic_bezier_to(
                point(px(cx - r), px(cy)),
                point(px(cx - kr), px(cy + r)),
                point(px(cx - r), px(cy + kr)),
            );
            ring.cubic_bezier_to(
                point(px(cx), px(cy - r)),
                point(px(cx - r), px(cy - kr)),
                point(px(cx - kr), px(cy - r)),
            );
            ring.close();

            for i in 0..8 {
                let ang = (i as f32) * (PI / 4.0);
                let (sin_a, cos_a) = ang.sin_cos();
                ring.move_to(point(px(cx + cos_a * 5.2 * s), px(cy + sin_a * 5.2 * s)));
                ring.line_to(point(px(cx + cos_a * 7.2 * s), px(cy + sin_a * 7.2 * s)));
            }
            if let Ok(path) = ring.build() {
                window.paint_path(path, color);
            }

            if let Some(dot) = fill_circle_path(cx, cy, 1.5 * s) {
                window.paint_path(dot, color);
            }
        },
    )
    .w(px(size))
    .h(px(size))
}

/// Crisp vector eye icon matching `crates/gui/src/views/login.rs::Eye`.
pub fn eye_icon(hidden: bool, color: Rgba) -> impl IntoElement {
    canvas(
        |bounds, _, _| bounds,
        move |bounds, _, window, _| {
            let ox = f32::from(bounds.origin.x) + (f32::from(bounds.size.width) - 19.0) * 0.5;
            let oy = f32::from(bounds.origin.y) + (f32::from(bounds.size.height) - 13.0) * 0.5;
            let p = |x: f32, y: f32| point(px(ox + x), px(oy + y));

            let mut outline = PathBuilder::stroke(px(1.5)).with_style(stroke_opts(1.5));
            outline.move_to(p(1.0, 6.5));
            outline.cubic_bezier_to(p(18.0, 6.5), p(4.0, 1.5), p(15.0, 1.5));
            outline.cubic_bezier_to(p(1.0, 6.5), p(15.0, 11.5), p(4.0, 11.5));
            outline.close();
            if let Ok(path) = outline.build() {
                window.paint_path(path, color);
            }

            if let Some(pupil) = fill_circle_path(ox + 9.5, oy + 6.5, 2.4) {
                window.paint_path(pupil, color);
            }

            if hidden {
                let mut slash = PathBuilder::stroke(px(1.5)).with_style(stroke_opts(1.5));
                slash.move_to(p(3.0, 1.0));
                slash.line_to(p(16.0, 12.0));
                if let Ok(path) = slash.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .w(px(28.0))
    .h(px(28.0))
}

/// Small circular `?` help badge shown next to page titles in Iced.
pub fn help_icon(color: Rgba, border: Rgba) -> impl IntoElement {
    div()
        .w(px(18.0))
        .h(px(18.0))
        .rounded(px(9.0))
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(10.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color)
        .child("?")
}
