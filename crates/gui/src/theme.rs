//! Typography, dynamic Dark/Light theme palette mapping, shadows, and layout helpers.
//!
//! All views express colors using canonical legacy dark-mode hex constants passed to
//! `rgb` and `rgba`. At runtime those hex literals are mapped to either the
//! **Nordic Obsidian & Emerald Teal** dark palette (`map_dark_rgb`) or the
//! **Alabaster Mint & Deep Pine Teal** light palette (`map_light_rgb`), and smoothly
//! interpolated according to the atomic `THEME_BLEND` factor (`0.0` dark .. `1.0` light).
//! Also provides `spaced`, `label`, `at`, and `filled` layout utilities.

use iced::alignment::Vertical;
use iced::font::Weight;
use iced::widget::text::IntoFragment;
use iced::widget::{container, pin, space, text, Text};
use iced::{Background, Border, Color, Element, Font, Length, Shadow, Vector};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Light-weight body font (`Merriweather 24pt`, Light).
pub const FONT_LIGHT: Font = Font {
    weight: Weight::Light,
    ..Font::with_name("Merriweather 24pt")
};

/// Default body font (`Merriweather 24pt`, Normal).
pub const FONT: Font = Font {
    weight: Weight::Normal,
    ..Font::with_name("Merriweather 24pt")
};

/// Medium-weight body font (`Merriweather 24pt`, Medium).
pub const FONT_MEDIUM: Font = Font {
    weight: Weight::Medium,
    ..Font::with_name("Merriweather 24pt")
};

/// Semibold body font (`Merriweather 24pt`, Semibold).
pub const FONT_SEMIBOLD: Font = Font {
    weight: Weight::Semibold,
    ..Font::with_name("Merriweather 24pt")
};

/// Bold body font (`Merriweather 24pt`, Bold).
pub const FONT_BOLD: Font = Font {
    weight: Weight::Bold,
    ..Font::with_name("Merriweather 24pt")
};

/// Light-weight display font (`Merriweather 36pt`, Light).
#[allow(dead_code)]
pub const FONT_DISPLAY_LIGHT: Font = Font {
    weight: Weight::Light,
    ..Font::with_name("Merriweather 36pt")
};

/// Bold display font (`Merriweather 36pt`, Bold) used for splash and hero titles.
pub const FONT_DISPLAY: Font = Font {
    weight: Weight::Bold,
    ..Font::with_name("Merriweather 36pt")
};

/// User-selectable color theme preference persisted in `settings.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    /// Follow the operating system's light/dark setting dynamically.
    System,
    /// Force the Nordic Obsidian & Emerald Teal dark palette.
    Dark,
    /// Force the Alabaster Mint & Deep Pine Teal light palette.
    Light,
}

impl ThemeMode {
    /// Serializes this mode into its lowercase settings string (`"system"`, `"dark"`, `"light"`).
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeMode::System => "system",
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        }
    }

    /// Parses a persisted theme string (case-insensitive; `"auto"` aliases `System`).
    pub fn from_str(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "system" | "auto" => Some(ThemeMode::System),
            "dark" => Some(ThemeMode::Dark),
            "light" => Some(ThemeMode::Light),
            _ => None,
        }
    }
}

/// Boolean mirror of the active theme (`true` when `THEME_BLEND >= 0.5`).
static LIGHT_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Bit-packed `f32` blend factor (`0.0` = dark, `1.0` = light) updated each animation frame.
static THEME_BLEND: AtomicU32 = AtomicU32::new(0);

/// Snaps the global theme state immediately to dark (`false`) or light (`true`).
pub fn set_light(light: bool) {
    LIGHT_ACTIVE.store(light, Ordering::Relaxed);
    THEME_BLEND.store((if light { 1.0_f32 } else { 0.0_f32 }).to_bits(), Ordering::Relaxed);
}

/// Updates the global theme cross-fade factor (`0.0..=1.0`) and keeps `is_light` in sync.
pub fn set_blend(blend: f32) {
    let b = blend.clamp(0.0, 1.0);
    THEME_BLEND.store(b.to_bits(), Ordering::Relaxed);
    LIGHT_ACTIVE.store(b >= 0.5, Ordering::Relaxed);
}

/// Returns the current theme blend factor in `0.0..=1.0` (`0.0` dark, `1.0` light).
pub fn light_blend() -> f32 {
    f32::from_bits(THEME_BLEND.load(Ordering::Relaxed))
}

/// Returns `true` when the active theme is predominantly light (`light_blend() >= 0.5`).
pub fn is_light() -> bool {
    LIGHT_ACTIVE.load(Ordering::Relaxed)
}

/// Resolves a `ThemeMode` and OS light-theme flag into a concrete light/dark boolean.
pub fn resolve_light(mode: ThemeMode, system_is_light: bool) -> bool {
    match mode {
        ThemeMode::Dark => false,
        ThemeMode::Light => true,
        ThemeMode::System => system_is_light,
    }
}

/// Returns the soft drop shadow applied to elevated cards in light mode (transparent in dark mode).
pub fn card_shadow(alpha: f32) -> Shadow {
    let k = light_blend() * alpha.clamp(0.0, 1.0);
    if k > 0.001 {
        Shadow {
            color: Color::from_rgba8(0x0f, 0x17, 0x2a, 0.085 * k),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 22.0,
        }
    } else {
        Shadow::default()
    }
}

/// Returns the deeper drop shadow used for modal dialogs in light mode.
pub fn modal_shadow(alpha: f32) -> Shadow {
    let k = light_blend() * alpha.clamp(0.0, 1.0);
    if k > 0.001 {
        Shadow {
            color: Color::from_rgba8(0x0f, 0x17, 0x2a, 0.16 * k),
            offset: Vector::new(0.0, 16.0),
            blur_radius: 40.0,
        }
    } else {
        Shadow::default()
    }
}

/// Loads the persisted `ThemeMode` from `AppSettings`, defaulting to `ThemeMode::System`.
pub fn load_saved_mode() -> ThemeMode {
    let settings = corevia_core::settings::AppSettings::load_or_create();
    ThemeMode::from_str(&settings.theme).unwrap_or(ThemeMode::System)
}

/// Persists `mode` into `AppSettings` (`settings.json`).
pub fn save_mode(mode: ThemeMode) {
    let mut settings = corevia_core::settings::AppSettings::load_or_create();
    settings.theme = mode.as_str().to_string();
    settings.save();
}

/// Converts a raw `0xRRGGBB` hex integer directly to an opaque `Color` without theme remapping.
pub fn raw_rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Converts a raw `0xRRGGBBAA` hex integer directly to a `Color` without theme remapping.
pub fn raw_rgba(hex: u32) -> Color {
    Color::from_rgba8(
        (hex >> 24) as u8,
        (hex >> 16) as u8,
        (hex >> 8) as u8,
        (hex & 0xff) as f32 / 255.0,
    )
}

/// Maps a canonical `0xRRGGBB` color token to the **Nordic Obsidian & Emerald Teal** dark palette.
fn map_dark_rgb(hex: u32) -> u32 {
    match hex {
        // Core surfaces — deep Nordic slate/obsidian
        0x111315 => 0x0b1016,
        0x171a1d => 0x0f151d,
        0x181b1f => 0x101720,
        0x1a1d20 => 0x111821,
        0x1a1d21 => 0x111821,
        0x1b1d20 => 0x121922,
        0x1b1e21 => 0x121922,
        0x1c1e21 => 0x131b24,
        0x1c1f24 => 0x131b25,
        0x1f2226 => 0x161f2a,
        0x202326 => 0x17202b,
        0x202327 => 0x17212c,
        0x212428 => 0x18222e,
        0x212429 => 0x18232f,
        0x222426 => 0x19232f,
        0x222529 => 0x192430,
        0x23262a => 0x1a2633,
        0x242629 => 0x1b2734,
        0x24272b => 0x1c2836,
        0x25272a => 0x1d2937,
        0x25282c => 0x1d2a38,
        0x26292d => 0x1e2b3a,
        0x282b30 => 0x212f3f,
        0x292b2e => 0x223040,
        0x292c31 => 0x223142,
        0x2a2d31 => 0x243344,
        0x2c2f33 => 0x263547,
        0x2d3034 => 0x273749,
        0x303338 => 0x2a3b4e,
        0x343638 => 0x2e4054,
        0x34373b => 0x2f4156,
        0x35393d => 0x33465c,

        // Accent-tinted dark surfaces (formerly warm terracotta/brown) -> deep ocean teal
        0x211815 => 0x0e2124,
        0x232224 => 0x12262b,
        0x2d2420 => 0x123032,
        0x30231f => 0x112d2f,
        0x302522 => 0x123032,
        0x332521 => 0x143537,
        0x382923 => 0x173d40,
        0x49403c => 0x2d414a,
        0x6b5d56 => 0x3e5964,
        0x6b6460 => 0x445e69,
        0x76503f => 0x206865,
        0x865344 => 0x277f7b,

        // Soft accent text on tinted surfaces -> crisp aqua-mint
        0xf2dcd3 => 0xcbf5ef,
        0xf7b79f => 0x99ebe0,
        0xe8c4b5 => 0xb0efe6,
        0x9b8178 => 0x6f9696,

        // Danger buttons & error surfaces -> crisp modern Rose/Crimson
        0x241c1b => 0x241219,
        0x292322 => 0x26131a,
        0x3b2926 => 0x3d1924,
        0x51312b => 0x4c1d2a,
        0x654039 => 0x6e2639,
        0x75443d => 0x882940,
        0xa35b50 => 0xe11d48,
        0xe18b79 => 0xfb7185,
        0xedaa92 => 0xfda4af,
        0xe9b09d => 0xfecdd3,

        // Primary accent (formerly orange/terracotta) -> luminous emerald-teal
        0xd97757 => 0x22b8a6,
        0xe48768 => 0x38d2be,
        0xb85f46 => 0x179184,
        0xa75f49 => 0x148276,

        // Primary & secondary text (cool crisp slate-white instead of warm beige)
        0xf5f2ee => 0xeef4f8,
        0xf3f0ec => 0xeaf1f6,
        0xf3eeea => 0xe8eff5,
        0xf1eeea => 0xe5edf3,
        0xf0ece8 => 0xe2ebf2,
        0xeee9e5 => 0xdee8f0,
        0xeae6e1 => 0xd8e4ee,
        0xe8e4df => 0xd5e1eb,
        0xe0dcd7 => 0xd2dfe9,
        0xd8d4cf => 0xc2d0dc,
        0xc8c4bf => 0xb0c0ce,
        0xc2beb9 => 0xa9bac9,
        0xc0bbb6 => 0xa6b7c6,
        0xb8b4af => 0x9eb0c0,
        0xb8b3ae => 0x9cb0c0,
        0xb5b0aa => 0x97abba,
        0xb4afaa => 0x95a9b8,
        0xb0aaa6 => 0x8fa3b3,
        0xa8a39e => 0x879cab,
        0xa7a29d => 0x859aa9,
        0xa5a19d => 0x8297a6,
        0xa39f9a => 0x7f94a3,
        0xa0a3a5 => 0x7c91a1,
        0x9a9ea2 => 0x758b9c,
        0x92969a => 0x6e8394,
        0x8e9296 => 0x6a7f90,
        0x898d91 => 0x657a8b,
        0x858994 => 0x627788,
        0x84898e => 0x607586,
        0x7d8286 => 0x596e7f,
        0x787c80 => 0x546879,
        0x777c81 => 0x536778,
        0x777b80 => 0x526677,
        0x777982 => 0x526677,
        0x6f7479 => 0x4b5e6f,
        0x6b7075 => 0x475a6b,
        0x5e6266 => 0x3d4f5f,
        0x5a5e62 => 0x394a59,

        // Replace any purple accent with cool steel-cyan
        0xa395c4 => 0x5da9c9,

        other => other,
    }
}

/// Maps a canonical `0xRRGGBB` color token to the **Alabaster Mint & Deep Pine Teal** light palette,
/// automatically inverting low-saturation grays and darkening saturated accents for unmapped values.
fn map_light_rgb(hex: u32) -> u32 {
    match hex {
        0x111315 => 0xe6edf2,
        0x1a1d21 => 0xffffff,
        0x1b1d20 => 0xffffff,
        0x1c1e21 => 0xffffff,
        0x1c1f24 => 0xffffff,
        0x171a1d => 0xf0f5f8,
        0x181b1f => 0xffffff,
        0x1a1d20 => 0xf3f7f9,
        0x1b1e21 => 0xf3f7f9,
        0x1f2226 => 0xf5f8fa,
        0x202326 => 0xffffff,
        0x202327 => 0xf4f8fa,
        0x212428 => 0xf6f9fb,
        0x212429 => 0xf5f9fb,
        0x222426 => 0xf6f9fb,
        0x222529 => 0xf4f8fa,
        0x232224 => 0xedf9f7,
        0x23262a => 0xf3f7fa,
        0x242629 => 0xffffff,
        0x24272b => 0xf1f6f9,
        0x25272a => 0xffffff,
        0x25282c => 0xf6f9fb,
        0x26292d => 0xffffff,
        0x282b30 => 0xeaf1f5,
        0x292b2e => 0xedf3f7,
        0x292c31 => 0xe8f0f4,
        0x2a2d31 => 0xe6eef3,
        0x2c2f33 => 0xe8f0f4,
        0x2d3034 => 0xeaf2f6,
        0x303338 => 0xe1eaf0,
        0x343638 => 0xe5edf2,
        0x34373b => 0xe0e9ef,
        0x35393d => 0xd0dce4,
        0x1f252c => 0xebf6fa,
        0x272f38 => 0xd7eef6,
        0x2d2420 => 0xe6f7f4,
        0x30231f => 0xe6f7f4,
        0x302522 => 0xe8f8f5,
        0x332521 => 0xdcf4ef,
        0x382923 => 0xcdeee8,
        0x241c1b => 0xfff1f2,
        0x292322 => 0xfff1f2,
        0x3b2926 => 0xffe4e6,
        0x51312b => 0xfecdd3,
        0x49403c => 0xd0dde3,
        0x654039 => 0xfda4af,
        0x6b5d56 => 0xb4c7d1,
        0x6b6460 => 0xbccdd6,
        0x75443d => 0xfda4af,
        0x76503f => 0x99dcd4,
        0x865344 => 0x66c7bc,
        0xa35b50 => 0xe11d48,
        0xa75f49 => 0x0d9488,
        0x211815 => 0xffffff,
        0xf5f2ee => 0x0f172a,
        0xf3f0ec => 0x131d2e,
        0xf3eeea => 0x131d2e,
        0xf1eeea => 0x172234,
        0xf0ece8 => 0x172335,
        0xeee9e5 => 0x1d293b,
        0xeae6e1 => 0x1e293b,
        0xe8e4df => 0x1e293b,
        0xe0dcd7 => 0x263447,
        0xd8d4cf => 0x334155,
        0xc8c4bf => 0x475569,
        0xc2beb9 => 0x475569,
        0xc0bbb6 => 0x475569,
        0xb8b4af => 0x4b5868,
        0xb8b3ae => 0x4b5868,
        0xb5b0aa => 0x526173,
        0xb4afaa => 0x546375,
        0xb0aaa6 => 0x475569,
        0xa8a39e => 0x5a697b,
        0xa7a29d => 0x5a697b,
        0xa5a19d => 0x5e6d7e,
        0xa39f9a => 0x606f80,
        0xa0a3a5 => 0x5f6e7f,
        0x9a9ea2 => 0x64748b,
        0x92969a => 0x6b7b8f,
        0x8e9296 => 0x6b7b8f,
        0x898d91 => 0x64748b,
        0x858994 => 0x64748b,
        0x84898e => 0x6b7b8f,
        0x7d8286 => 0x738396,
        0x787c80 => 0x78889b,
        0x777c81 => 0x8493a5,
        0x777b80 => 0x7b8b9e,
        0x777982 => 0x7b8b9e,
        0x6f7479 => 0x94a3b8,
        0x6b7075 => 0x8c9bad,
        0x5e6266 => 0x9aa8b8,
        0x5a5e62 => 0x94a3b8,
        0xf2dcd3 => 0x0f766e,
        0xf7b79f => 0x0f766e,
        0xedaa92 => 0xbe123c,
        0xe9b09d => 0x9f1239,
        0xe8c4b5 => 0x134e4a,
        0x9b8178 => 0x64748b,
        0xd97757 => 0x0d9488,
        0xe48768 => 0x0f766e,
        0xb85f46 => 0x115e59,
        0x8faf9a => 0x15803d,
        0xa4c7a6 => 0x16804a,
        0x72b58e => 0x15803d,
        0x34d399 => 0x059669,
        0xa3e635 => 0x4d7c0f,

        0xe18b79 => 0xbe123c,
        0xfb7185 => 0xd92d4a,
        0xd83b45 => 0xc81e2b,
        0xE81123 => 0xE81123,

        0xd9a857 => 0xb4690e,
        0xd8b16d => 0xa16207,
        0xfacc15 => 0xb47b00,
        0xfb923c => 0xc2540a,

        0x7fa8d1 => 0x0284c7,
        0x8ea9c4 => 0x0369a1,
        0xa395c4 => 0x0e7490,

        other => {
            let r = ((other >> 16) & 0xff) as f32 / 255.0;
            let g = ((other >> 8) & 0xff) as f32 / 255.0;
            let b = (other & 0xff) as f32 / 255.0;
            let max = r.max(g).max(b);
            let min = r.min(g).min(b);
            let sat = if max > 0.001 { (max - min) / max } else { 0.0 };
            if sat < 0.22 {
                let l = 0.299 * r + 0.587 * g + 0.114 * b;
                let inv = (1.0 - l).clamp(0.08, 0.99);
                let nr = (inv * 255.0).round() as u32;
                let ng = (inv * 255.0).round() as u32;
                let nb = ((inv * 1.01).min(1.0) * 255.0).round() as u32;
                (nr << 16) | (ng << 8) | nb
            } else {
                let nr = ((r * 0.78) * 255.0).round() as u32;
                let ng = ((g * 0.78) * 255.0).round() as u32;
                let nb = ((b * 0.78) * 255.0).round() as u32;
                (nr << 16) | (ng << 8) | nb
            }
        }
    }
}

/// Resolves a canonical `0xRRGGBB` token through the active dark/light palette and blends smoothly.
pub fn rgb(hex: u32) -> Color {
    let t = light_blend();
    let dark = raw_rgb(map_dark_rgb(hex));
    if t <= 0.001 {
        dark
    } else if t >= 0.999 {
        raw_rgb(map_light_rgb(hex))
    } else {
        mix(dark, raw_rgb(map_light_rgb(hex)), t)
    }
}

/// Maps a canonical `0xRRGGBBAA` token into the dark palette while preserving its alpha byte.
fn dark_rgba(hex: u32) -> Color {
    let rgb_part = (hex >> 8) & 0x00ff_ffff;
    let alpha = (hex & 0xff) as f32 / 255.0;
    let mapped = map_dark_rgb(rgb_part);
    Color::from_rgba8(
        ((mapped >> 16) & 0xff) as u8,
        ((mapped >> 8) & 0xff) as u8,
        (mapped & 0xff) as u8,
        alpha,
    )
}

/// Maps a canonical `0xRRGGBBAA` token into the light palette, attenuating white/black overlays
/// into crisp slate-tinted borders and scrims.
fn light_rgba(hex: u32) -> Color {
    let rgb_part = (hex >> 8) & 0x00ff_ffff;
    let alpha = (hex & 0xff) as f32 / 255.0;

    match rgb_part {
        0xffffff => {
            let adjusted_alpha = if alpha <= 0.06 {
                alpha * 0.85
            } else if alpha <= 0.16 {
                alpha * 0.72
            } else if alpha <= 0.28 {
                alpha * 0.70
            } else {
                (alpha * 0.55).min(0.32)
            };
            Color::from_rgba8(0x0f, 0x17, 0x2a, adjusted_alpha)
        }
        0x000000 => Color::from_rgba8(0x0f, 0x17, 0x2a, (alpha * 0.16).min(0.20)),
        0x090a0b => Color::from_rgba8(0x0f, 0x17, 0x2a, (alpha * 0.42).min(0.36)),
        0x111315 => Color::from_rgba8(0xe3, 0xea, 0xf0, alpha),
        other => {
            let mapped = map_light_rgb(other);
            Color::from_rgba8(
                ((mapped >> 16) & 0xff) as u8,
                ((mapped >> 8) & 0xff) as u8,
                (mapped & 0xff) as u8,
                alpha,
            )
        }
    }
}

/// Resolves a canonical `0xRRGGBBAA` token through the active dark/light palette and blends smoothly.
pub fn rgba(hex: u32) -> Color {
    let t = light_blend();
    let dark = dark_rgba(hex);
    if t <= 0.001 {
        dark
    } else if t >= 0.999 {
        light_rgba(hex)
    } else {
        mix(dark, light_rgba(hex), t)
    }
}

/// Multiplies `color.a` by `k` (clamped to `0.0..=1.0`) for animated opacity fade-ins/outs.
pub fn faded(color: Color, k: f32) -> Color {
    Color {
        a: color.a * k.clamp(0.0, 1.0),
        ..color
    }
}

/// Linearly interpolates RGBA channels between `a` and `b` using `t` (clamped to `0.0..=1.0`).
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);

    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// Resolves `content` via `crate::i18n::t_str` and inserts Unicode hair-spaces (`U+200A`)
/// between characters to simulate letter-spacing / tracking in Iced text widgets.
pub fn spaced(content: &str, spacing: f32, size: f32) -> String {
    let resolved = crate::i18n::t_str(content);
    let count = (spacing / (size * 0.1)).round().max(1.0) as usize;
    let gap = "\u{200A}".repeat(count);

    resolved
        .chars()
        .map(String::from)
        .collect::<Vec<_>>()
        .join(&gap)
}

/// Creates a vertically centered, full-size localized `Text` widget with `size` and `color`.
pub fn label<'a>(content: impl IntoFragment<'a>, size: f32, color: Color) -> Text<'a> {
    let fragment = content.into_fragment();
    let translated = crate::i18n::t_owned(fragment.into_owned());
    text(translated)
        .size(size)
        .color(color)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Vertical::Center)
}

/// Pins `content` at absolute coordinates `(x, y)` with fixed dimensions `(w, h)`.
pub fn at<'a, M: 'a>(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    pin(container(content).width(w).height(h))
        .x(x)
        .y(y)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Renders a full-size rounded rectangle filled with `background` and optional `(width, color)` border,
/// automatically adding `card_shadow` on bright white light-mode cards.
pub fn filled<'a, M: 'a>(
    radius: f32,
    background: Color,
    border: Option<(f32, Color)>,
) -> Element<'a, M> {
    let shadow = if is_light()
        && radius >= 10.0
        && background.r > 0.96
        && background.g > 0.96
        && background.b > 0.96
        && background.a > 0.05
    {
        card_shadow(background.a)
    } else {
        Shadow::default()
    };

    container(space())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(background)),
            border: match border {
                Some((width, color)) => Border {
                    color,
                    width,
                    radius: radius.into(),
                },
                None => Border {
                    radius: radius.into(),
                    ..Border::default()
                },
            },
            shadow,
            ..container::Style::default()
        })
        .into()
}
