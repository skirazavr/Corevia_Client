//! Corevia typography (`Source Serif 4`), spaced display helper, cached logo &
//! radial Bayer-dithered backdrop textures, and dynamic Dark/Light theme palette
//! matching `crates/gui/src/theme.rs` and `backdrop.rs` 1-to-1.

use corevia_core::assets;
use corevia_core::theme_palette;
use gpui::{point, rgb, App, BoxShadow, Image, ImageFormat, Rgba};
use image::{ImageBuffer, ImageFormat as ImgFmt, Rgba as ImgRgba};
use std::borrow::Cow;
use std::io::Cursor;
use std::sync::{Arc, LazyLock};

pub const FONT_FAMILY: &str = "Source Serif 4";

/// Registers all 4 weights of `Source Serif 4` from `assets.{dll,dylib}` into GPUI's text system.
pub fn register_fonts(cx: &mut App) {
    let fonts: Vec<Cow<'static, [u8]>> = [
        "font_light_ttf",
        "font_regular_ttf",
        "font_semibold_ttf",
        "font_bold_ttf",
    ]
    .into_iter()
    .map(assets::get)
    .filter(|bytes| !bytes.is_empty())
    .map(Cow::Borrowed)
    .collect();

    if !fonts.is_empty() {
        let _ = cx.text_system().add_fonts(fonts);
    }
}

/// Inserts Unicode hair-spaces (`U+200A`) between characters to simulate letter-spacing / tracking,
/// matching `crates/gui/src/theme.rs::spaced` 1-to-1.
pub fn spaced(text: &str, spacing: f32, size: f32) -> String {
    let count = (spacing / (size * 0.1)).round().max(1.0) as usize;
    let gap = "\u{200A}".repeat(count);
    text.chars()
        .map(String::from)
        .collect::<Vec<_>>()
        .join(&gap)
}

pub fn faded(mut color: Rgba, k: f32) -> Rgba {
    color.a *= k.clamp(0.0, 1.0);
    color
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let x = 1.0 - t.clamp(0.0, 1.0);
    1.0 - x * x * x
}

pub fn ease_in_out_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) / 2.0
    }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

static LOGO_DARK: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        assets::get("icon_dark_png").to_vec(),
    ))
});

static LOGO_LIGHT: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        assets::get("icon_light_png").to_vec(),
    ))
});

/// Returns the cached Corevia PNG app logo matching the active Dark/Light theme.
pub fn logo_image(light: bool) -> Arc<Image> {
    if light {
        Arc::clone(&LOGO_LIGHT)
    } else {
        Arc::clone(&LOGO_DARK)
    }
}

const DARK_STOPS: [(f32, u32); 4] = [
    (0.00, 0x261713),
    (0.30, 0x1c1412),
    (0.65, 0x151110),
    (1.00, 0x0f0d0c),
];

const LIGHT_STOPS: [(f32, u32); 4] = [
    (0.00, 0xfdf4ef),
    (0.32, 0xfaf3ee),
    (0.68, 0xf4eae3),
    (1.00, 0xede0d7),
];

const TEX_SIZE: u32 = 256;

const BAYER4: [f32; 16] = [
    0.0 / 16.0,
    8.0 / 16.0,
    2.0 / 16.0,
    10.0 / 16.0,
    12.0 / 16.0,
    4.0 / 16.0,
    14.0 / 16.0,
    6.0 / 16.0,
    3.0 / 16.0,
    11.0 / 16.0,
    1.0 / 16.0,
    9.0 / 16.0,
    15.0 / 16.0,
    7.0 / 16.0,
    13.0 / 16.0,
    5.0 / 16.0,
];

fn stop_rgb(hex: u32) -> (f32, f32, f32) {
    (
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
    )
}

fn color_at(stops: &[(f32, u32)], t: f32) -> (f32, f32, f32) {
    let t = t.clamp(0.0, 1.0);
    for pair in stops.windows(2) {
        let (a_at, a) = pair[0];
        let (b_at, b) = pair[1];
        if t <= b_at {
            let k = (t - a_at) / (b_at - a_at);
            let ca = stop_rgb(a);
            let cb = stop_rgb(b);
            return (
                ca.0 + (cb.0 - ca.0) * k,
                ca.1 + (cb.1 - ca.1) * k,
                ca.2 + (cb.2 - ca.2) * k,
            );
        }
    }
    stop_rgb(stops[stops.len() - 1].1)
}

fn build_radial_png(stops: &[(f32, u32)]) -> Arc<Image> {
    let mut img = ImageBuffer::<ImgRgba<u8>, Vec<u8>>::new(TEX_SIZE, TEX_SIZE);
    let half = TEX_SIZE as f32 * 0.5;
    let norm = 1.0_f32.hypot(9.0 / 16.0);

    for y in 0..TEX_SIZE {
        let v = (y as f32 + 0.5 - half) / half;
        for x in 0..TEX_SIZE {
            let u = (x as f32 + 0.5 - half) / half;
            let t = (u.hypot(v) / norm).clamp(0.0, 1.0);
            let (r, g, b) = color_at(stops, t);
            let dither = (BAYER4[((y & 3) * 4 + (x & 3)) as usize] - 0.5) / 255.0;
            let px_rgba = ImgRgba([
                ((r + dither).clamp(0.0, 1.0) * 255.0).round() as u8,
                ((g + dither).clamp(0.0, 1.0) * 255.0).round() as u8,
                ((b + dither).clamp(0.0, 1.0) * 255.0).round() as u8,
                255,
            ]);
            img.put_pixel(x, y, px_rgba);
        }
    }

    let mut png_bytes = Vec::with_capacity(16 * 1024);
    let _ = img.write_to(&mut Cursor::new(&mut png_bytes), ImgFmt::Png);
    Arc::new(Image::from_bytes(ImageFormat::Png, png_bytes))
}

static BACKDROP_DARK: LazyLock<Arc<Image>> = LazyLock::new(|| build_radial_png(&DARK_STOPS));
static BACKDROP_LIGHT: LazyLock<Arc<Image>> = LazyLock::new(|| build_radial_png(&LIGHT_STOPS));

/// Returns the cached `256x256` Bayer-dithered radial backdrop matching `backdrop.rs`.
pub fn backdrop_image(light: bool) -> Arc<Image> {
    if light {
        Arc::clone(&BACKDROP_LIGHT)
    } else {
        Arc::clone(&BACKDROP_DARK)
    }
}

/// Runtime theme palette mapping canonical dark-mode hex colors through `corevia_core::theme_palette`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub light: bool,
}

impl Palette {
    pub fn c(self, dark_hex: u32) -> Rgba {
        let mapped = if self.light {
            theme_palette::map_light_rgb(dark_hex)
        } else {
            theme_palette::map_dark_rgb(dark_hex)
        };
        rgb(mapped)
    }

    /// Maps `0xRRGGBBAA` through `theme_palette` while preserving/attenuating alpha in light mode,
    /// matching `crates/gui/src/theme.rs::rgba` 1-to-1.
    pub fn rgba(self, dark_rgba: u32) -> Rgba {
        let dark_rgb = (dark_rgba >> 8) & 0x00ff_ffff;
        let alpha = (dark_rgba & 0xff) as f32 / 255.0;
        if !self.light {
            let mapped = theme_palette::map_dark_rgb(dark_rgb);
            let mut color = rgb(mapped);
            color.a = alpha;
            return color;
        }
        match dark_rgb {
            0xffffff => {
                let adj = if alpha <= 0.06 {
                    alpha * 0.85
                } else if alpha <= 0.16 {
                    alpha * 0.72
                } else if alpha <= 0.28 {
                    alpha * 0.70
                } else {
                    (alpha * 0.55).min(0.32)
                };
                let mut c = rgb(0x281812);
                c.a = adj;
                c
            }
            0x000000 => {
                let mut c = rgb(0x281812);
                c.a = (alpha * 0.16).min(0.20);
                c
            }
            0x090a0b => {
                let mut c = rgb(0x281812);
                c.a = (alpha * 0.42).min(0.36);
                c
            }
            0x111315 => {
                let mut c = rgb(0xf2eae4);
                c.a = alpha;
                c
            }
            other => {
                let mapped = theme_palette::map_light_rgb(other);
                let mut c = rgb(mapped);
                c.a = alpha;
                c
            }
        }
    }

    pub fn card_shadow(self, alpha: f32) -> Vec<BoxShadow> {
        if self.light && alpha > 0.001 {
            let mut c = rgb(0x281812);
            c.a = 0.075 * alpha.clamp(0.0, 1.0);
            vec![BoxShadow {
                color: c.into(),
                offset: point(gpui::px(0.0), gpui::px(4.0)),
                blur_radius: gpui::px(12.0),
                spread_radius: gpui::px(0.0),
                inset: false,
            }]
        } else {
            Vec::new()
        }
    }

    pub fn modal_shadow(self, alpha: f32) -> Vec<BoxShadow> {
        if alpha <= 0.001 {
            return Vec::new();
        }
        if self.light {
            let mut c = rgb(0x281812);
            c.a = 0.16 * alpha.clamp(0.0, 1.0);
            vec![BoxShadow {
                color: c.into(),
                offset: point(gpui::px(0.0), gpui::px(16.0)),
                blur_radius: gpui::px(40.0),
                spread_radius: gpui::px(0.0),
                inset: false,
            }]
        } else {
            let mut c = rgb(0x000000);
            c.a = 0.32 * alpha.clamp(0.0, 1.0);
            vec![BoxShadow {
                color: c.into(),
                offset: point(gpui::px(0.0), gpui::px(10.0)),
                blur_radius: gpui::px(28.0),
                spread_radius: gpui::px(0.0),
                inset: false,
            }]
        }
    }

    pub fn submit_glow_shadow(self, alpha: f32) -> Vec<BoxShadow> {
        if alpha <= 0.001 {
            return Vec::new();
        }
        vec![BoxShadow {
            color: faded(self.rgba(0xd9775738), alpha).into(),
            offset: point(gpui::px(0.0), gpui::px(6.0)),
            blur_radius: gpui::px(16.0),
            spread_radius: gpui::px(0.0),
            inset: false,
        }]
    }

    pub fn bg_root(self) -> Rgba {
        if self.light {
            rgb(0xf4eae3)
        } else {
            rgb(0x111010)
        }
    }

    pub fn bg_card(self) -> Rgba {
        self.c(0x1b1d20)
    }

    pub fn bg_card_hover(self) -> Rgba {
        self.c(0x23262a)
    }

    pub fn bg_sidebar(self) -> Rgba {
        self.rgba(0x1b1d20d8)
    }

    pub fn bg_input(self) -> Rgba {
        self.c(0x1a1d20)
    }

    pub fn bg_input_hover(self) -> Rgba {
        self.c(0x1f2226)
    }

    pub fn bg_input_focus(self) -> Rgba {
        self.c(0x242629)
    }

    pub fn bg_nav_hover(self) -> Rgba {
        self.c(0x25282c)
    }

    pub fn bg_nav_active(self) -> Rgba {
        self.c(0x30231f)
    }

    pub fn border_nav_active(self) -> Rgba {
        self.rgba(0x76503fb8)
    }

    pub fn border_subtle(self) -> Rgba {
        self.rgba(0xffffff14)
    }

    pub fn border_card(self) -> Rgba {
        self.rgba(0xffffff1a)
    }

    pub fn border_login_card(self) -> Rgba {
        self.rgba(0xffffff1e)
    }

    pub fn border_sidebar(self) -> Rgba {
        self.rgba(0xffffff26)
    }

    pub fn border_input_focus(self) -> Rgba {
        self.c(0xd97757)
    }

    pub fn accent(self) -> Rgba {
        self.c(0xd97757)
    }

    pub fn accent_hover(self) -> Rgba {
        self.c(0xe48768)
    }

    pub fn accent_fg(self) -> Rgba {
        self.c(0x211815)
    }

    pub fn ok(self) -> Rgba {
        self.c(0x8faf9a)
    }

    pub fn info(self) -> Rgba {
        self.c(0x7fa8d1)
    }

    pub fn warn(self) -> Rgba {
        self.c(0xd9a857)
    }

    pub fn danger(self) -> Rgba {
        self.c(0xe18b79)
    }

    pub fn text_primary(self) -> Rgba {
        self.c(0xf5f2ee)
    }

    pub fn text_bright(self) -> Rgba {
        self.c(0xf0ece8)
    }

    pub fn text_secondary(self) -> Rgba {
        self.c(0xc8c4bf)
    }

    pub fn text_label(self) -> Rgba {
        self.c(0xb8b3ae)
    }

    pub fn text_muted(self) -> Rgba {
        self.c(0x898d91)
    }

    pub fn text_section(self) -> Rgba {
        self.c(0x7d8286)
    }

    pub fn text_nav_idle(self) -> Rgba {
        self.c(0xa8a39e)
    }

    pub fn text_nav_active(self) -> Rgba {
        self.c(0xf2dcd3)
    }

    pub fn text_placeholder(self) -> Rgba {
        self.c(0x777c81)
    }

    pub fn chip_bg(self, tint: Rgba) -> Rgba {
        let mut c = tint;
        c.a = if self.light { 0.14 } else { 0.16 };
        c
    }

    pub fn chip_border(self, tint: Rgba) -> Rgba {
        let mut c = tint;
        c.a = if self.light { 0.36 } else { 0.42 };
        c
    }
}
