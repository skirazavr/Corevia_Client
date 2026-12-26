//! Typography, dynamic Dark/Light theme palette mapping, shadows, and layout helpers.
//!
//! All views express colors using canonical dark-mode hex constants passed to
//! `rgb` and `rgba`. At runtime those hex literals are mapped to either the
//! **Warm Charcoal & Terracotta** dark palette (`map_dark_rgb`) or the
//! **Warm Alabaster & Deep Terracotta** light palette (`map_light_rgb`), and smoothly
//! interpolated according to the atomic `THEME_BLEND` factor (`0.0` dark .. `1.0` light).
//! Also provides `spaced`, `label`, `at`, and `filled` layout utilities.

use iced::alignment::Vertical;
use iced::font::{Style, Weight};
use iced::widget::text::IntoFragment;
use iced::widget::{container, pin, space, text, Text};
use iced::{Background, Border, Color, Element, Font, Length, Shadow, Vector};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::{LazyLock, Mutex};

const COREVIA_FONT: Font = Font::with_name("Merriweather");

/// Light-weight body font (`Merriweather`, Light).
pub const FONT_LIGHT: Font = Font {
    weight: Weight::Light,
    ..COREVIA_FONT
};

/// Light italic body font (`Merriweather`, Light Italic).
#[allow(dead_code)]
pub const FONT_LIGHT_ITALIC: Font = Font {
    weight: Weight::Light,
    style: Style::Italic,
    ..COREVIA_FONT
};

static SEASON_PREV_U8: AtomicU8 = AtomicU8::new(0);
static SEASON_CURR_U8: AtomicU8 = AtomicU8::new(0);
static SEASON_BLEND_BITS: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0f32

fn season_from_u8(v: u8) -> corevia_core::season::Season {
    use corevia_core::season::Season;
    match v {
        1 => Season::Christmas,
        2 => Season::NewYear,
        3 => Season::Winter,
        4 => Season::Valentine,
        5 => Season::Spring,
        6 => Season::Summer,
        7 => Season::Autumn,
        8 => Season::Halloween,
        9 => Season::Easter,
        10 => Season::WomensDay,
        11 => Season::VictoryDay,
        12 => Season::KnowledgeDay,
        _ => Season::None,
    }
}

/// Updates the smooth cross-fade state between `prev` and `curr` seasonal themes (`blend` in `0.0..=1.0`).
pub fn set_season_transition(
    prev: corevia_core::season::Season,
    curr: corevia_core::season::Season,
    blend: f32,
) {
    SEASON_PREV_U8.store(prev as u8, Ordering::Relaxed);
    SEASON_CURR_U8.store(curr as u8, Ordering::Relaxed);
    SEASON_BLEND_BITS.store(blend.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}

/// Returns `(prev_season, curr_season, blend)` for smooth seasonal transitions.
pub fn season_transition() -> (
    corevia_core::season::Season,
    corevia_core::season::Season,
    f32,
) {
    let curr = corevia_core::season::active_season();
    let stored_curr = season_from_u8(SEASON_CURR_U8.load(Ordering::Relaxed));
    if stored_curr != curr {
        return (curr, curr, 1.0);
    }
    let prev = season_from_u8(SEASON_PREV_U8.load(Ordering::Relaxed));
    let blend = f32::from_bits(SEASON_BLEND_BITS.load(Ordering::Relaxed)).clamp(0.0, 1.0);
    (prev, curr, blend)
}

fn seasonal_heading_for(season: corevia_core::season::Season, light: bool) -> Color {
    use corevia_core::season::Season;
    match season {
        Season::None => raw_rgb(if light { map_light_rgb(0xf0ece8) } else { map_dark_rgb(0xf0ece8) }),
        Season::Christmas => raw_rgb(if light { 0x991b1b } else { 0xfde68a }),
        Season::NewYear => raw_rgb(if light { 0x312e81 } else { 0xfef08a }),
        Season::Winter => raw_rgb(if light { 0x1e3a5f } else { 0xdbeafe }),
        Season::Valentine => raw_rgb(if light { 0x881337 } else { 0xfecdd3 }),
        Season::Spring => raw_rgb(if light { 0x065f46 } else { 0xfce7f3 }),
        Season::Summer => raw_rgb(if light { 0x92400e } else { 0xfef9c3 }),
        Season::Autumn => raw_rgb(if light { 0x7c2d12 } else { 0xffedd5 }),
        Season::Halloween => raw_rgb(if light { 0x4c1d95 } else { 0xf3e8ff }),
        Season::Easter => raw_rgb(if light { 0x5b21b6 } else { 0xf5f3ff }),
        Season::WomensDay => raw_rgb(if light { 0x9d174d } else { 0xfdf2f8 }),
        Season::VictoryDay => raw_rgb(if light { 0x991b1b } else { 0xfef3c7 }),
        Season::KnowledgeDay => raw_rgb(if light { 0x1e3a8a } else { 0xfef3c7 }),
    }
}

fn seasonal_accent_for(season: corevia_core::season::Season, light: bool) -> Color {
    use corevia_core::season::Season;
    match season {
        Season::None => raw_rgb(if light { 0xc86443 } else { 0xd97757 }),
        Season::Christmas => raw_rgb(if light { 0xb91c1c } else { 0xe65c5c }),
        Season::NewYear => raw_rgb(if light { 0x4338ca } else { 0xf0b93b }),
        Season::Winter => raw_rgb(if light { 0x0284c7 } else { 0x5bb8e8 }),
        Season::Valentine => raw_rgb(if light { 0xdb2777 } else { 0xf46b89 }),
        Season::Spring => raw_rgb(if light { 0x059669 } else { 0xe879a9 }),
        Season::Summer => raw_rgb(if light { 0xd97706 } else { 0xf2ad36 }),
        Season::Autumn => raw_rgb(if light { 0xc2410c } else { 0xe07b39 }),
        Season::Halloween => raw_rgb(if light { 0x7c3aed } else { 0xb374f7 }),
        Season::Easter => raw_rgb(if light { 0x7c3aed } else { 0xb794f4 }),
        Season::WomensDay => raw_rgb(if light { 0xdb2777 } else { 0xf472b6 }),
        Season::VictoryDay => raw_rgb(if light { 0xb91c1c } else { 0xf59e0b }),
        Season::KnowledgeDay => raw_rgb(if light { 0x1d4ed8 } else { 0xea9836 }),
    }
}

/// Returns the active seasonal accent color for buttons, active tabs, badges, and highlights,
/// smoothly interpolated during seasonal theme transitions.
pub fn seasonal_accent_color() -> Color {
    let light = is_light();
    let (prev, curr, blend) = season_transition();
    if blend >= 0.999 || prev == curr {
        seasonal_accent_for(curr, light)
    } else if blend <= 0.001 {
        seasonal_accent_for(prev, light)
    } else {
        mix(
            seasonal_accent_for(prev, light),
            seasonal_accent_for(curr, light),
            blend,
        )
    }
}

static FRAME_TIME_BITS: AtomicU32 = AtomicU32::new(0);
static CURSOR_X_BITS: AtomicU32 = AtomicU32::new(0);
static CURSOR_Y_BITS: AtomicU32 = AtomicU32::new(0);
static RIPPLE_X_BITS: AtomicU32 = AtomicU32::new(0);
static RIPPLE_Y_BITS: AtomicU32 = AtomicU32::new(0);
static RIPPLE_START_BITS: AtomicU32 = AtomicU32::new(0xbf80_0000); // -1.0f32

/// Stores the latest monotonic animation timestamp in seconds for GPU shaders.
pub fn set_frame_time_s(t: f32) {
    FRAME_TIME_BITS.store(t.to_bits(), Ordering::Relaxed);
    cryoglyph::set_text_gradient_time(t);
}

/// Returns the latest monotonic animation timestamp in seconds.
pub fn frame_time_s() -> f32 {
    f32::from_bits(FRAME_TIME_BITS.load(Ordering::Relaxed))
}

/// Stores the latest logical window cursor coordinates for GPU spotlight shaders.
pub fn set_cursor_pos(x: f32, y: f32) {
    CURSOR_X_BITS.store(x.to_bits(), Ordering::Relaxed);
    CURSOR_Y_BITS.store(y.to_bits(), Ordering::Relaxed);
}

/// Returns the latest logical window cursor coordinates `[x, y]`.
pub fn cursor_pos() -> [f32; 2] {
    [
        f32::from_bits(CURSOR_X_BITS.load(Ordering::Relaxed)),
        f32::from_bits(CURSOR_Y_BITS.load(Ordering::Relaxed)),
    ]
}

/// Triggers a GPU click ripple anchored at the current cursor coordinates.
pub fn trigger_ripple() {
    let [x, y] = cursor_pos();
    RIPPLE_X_BITS.store(x.to_bits(), Ordering::Relaxed);
    RIPPLE_Y_BITS.store(y.to_bits(), Ordering::Relaxed);
    RIPPLE_START_BITS.store(frame_time_s().to_bits(), Ordering::Relaxed);
}

/// Returns `([x, y], normalized_age)` for the active GPU click ripple (`age > 1.0` when idle).
pub fn ripple_state() -> ([f32; 2], f32) {
    let start = f32::from_bits(RIPPLE_START_BITS.load(Ordering::Relaxed));
    if start < 0.0 {
        return ([0.0, 0.0], 2.0);
    }
    let dt = (frame_time_s() - start).max(0.0);
    let age = dt / 0.45;
    (
        [
            f32::from_bits(RIPPLE_X_BITS.load(Ordering::Relaxed)),
            f32::from_bits(RIPPLE_Y_BITS.load(Ordering::Relaxed)),
        ],
        age,
    )
}

/// Returns `true` while a GPU click ripple wave is actively expanding.
pub fn is_ripple_active() -> bool {
    let (_, age) = ripple_state();
    age < 1.0
}

fn seasonal_gradient_stops_for(
    season: corevia_core::season::Season,
    light: bool,
) -> (u32, u32, u32) {
    use corevia_core::season::Season;
    match season {
        Season::None => {
            let h = if light { map_light_rgb(0xf0ece8) } else { map_dark_rgb(0xf0ece8) };
            (h, h, h)
        }
        Season::Christmas => {
            if light { (0x7f1d1d, 0xb91c1c, 0x166534) } else { (0xfffbeb, 0xfde68a, 0xfca5a5) }
        }
        Season::NewYear => {
            if light { (0x312e81, 0xb45309, 0x4338ca) } else { (0xfef9c3, 0xfbbf24, 0xc4b5fd) }
        }
        Season::Winter => {
            if light { (0x0f172a, 0x1e3a5f, 0x0369a1) } else { (0xf8fafc, 0xe0f2fe, 0xbae6fd) }
        }
        Season::Valentine => {
            if light { (0x881337, 0xe11d48, 0xbe185d) } else { (0xfff1f2, 0xfda4af, 0xf472b6) }
        }
        Season::Spring => {
            if light { (0x065f46, 0xdb2777, 0x047857) } else { (0xfdf2f8, 0xfbcfe8, 0x86efac) }
        }
        Season::Summer => {
            if light { (0x92400e, 0xd97706, 0x0284c7) } else { (0xfefce8, 0xfde047, 0x38bdf8) }
        }
        Season::Autumn => {
            if light { (0x7c2d12, 0xc2410c, 0xb45309) } else { (0xfff7ed, 0xfdba74, 0xf59e0b) }
        }
        Season::Halloween => {
            if light { (0x4c1d95, 0x7c3aed, 0xea580c) } else { (0xf3e8ff, 0xc084fc, 0xfb923c) }
        }
        Season::Easter => {
            if light { (0x5b21b6, 0x059669, 0xd97706) } else { (0xf5f3ff, 0xc4b5fd, 0xfde68a) }
        }
        Season::WomensDay => {
            if light { (0x9d174d, 0xdb2777, 0xca8a04) } else { (0xfdf2f8, 0xf9a8d4, 0xfde047) }
        }
        Season::VictoryDay => {
            if light { (0x991b1b, 0xb45309, 0xdc2626) } else { (0xfef3c7, 0xf59e0b, 0xf87171) }
        }
        Season::KnowledgeDay => {
            if light { (0x1e3a8a, 0xb45309, 0x2563eb) } else { (0xfef3c7, 0xfdba74, 0x93c5fd) }
        }
    }
}

fn mix_hex(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |ca: u32, cb: u32| -> u32 {
        (ca as f32 + (cb as f32 - ca as f32) * t).round().clamp(0.0, 255.0) as u32
    };
    let r = lerp((a >> 16) & 0xff, (b >> 16) & 0xff);
    let g = lerp((a >> 8) & 0xff, (b >> 8) & 0xff);
    let bl = lerp(a & 0xff, b & 0xff);
    (r << 16) | (g << 8) | bl
}

/// Returns the 3-stop seasonal gradient hexes `(start, mid, end)` matching the website's heading gradients,
/// smoothly interpolated during seasonal theme transitions.
pub fn seasonal_gradient_hexes() -> Option<(u32, u32, u32)> {
    use corevia_core::season::Season;
    let light = is_light();
    let (prev, curr, blend) = season_transition();
    if curr == Season::None && (blend >= 0.999 || prev == Season::None) {
        return None;
    }
    if blend >= 0.999 || prev == curr {
        return Some(seasonal_gradient_stops_for(curr, light));
    }
    let (a0, b0, c0) = seasonal_gradient_stops_for(prev, light);
    let (a1, b1, c1) = seasonal_gradient_stops_for(curr, light);
    Some((
        mix_hex(a0, a1, blend),
        mix_hex(b0, b1, blend),
        mix_hex(c0, c1, blend),
    ))
}

/// Renders a heading string with a true per-pixel 120° diagonal 3-stop WGSL gradient
/// inside every glyph via `patches/cryoglyph` (sentinel RGB `0xfe01fd`).
/// Falls back to a standard `text` widget when `Season::None` is active.
pub fn seasonal_gradient_text<'a, M: 'a>(
    content: impl Into<String>,
    font: Font,
    size: f32,
    alpha: f32,
) -> Element<'a, M> {
    let s: String = content.into();
    let Some((a, b, c)) = seasonal_gradient_hexes() else {
        return text(s)
            .font(font)
            .size(size)
            .color(faded(rgb(0xf0ece8), alpha))
            .into();
    };
    cryoglyph::set_text_gradient(a, b, c);
    text(s)
        .font(font)
        .size(size)
        .color(faded(raw_rgb(0xfe01fd), alpha))
        .into()
}

/// Standard responsive top page title font size shared across all workspace views.
pub fn page_title_size(ww: f32) -> f32 {
    (ww * 0.028).clamp(22.0, 27.0)
}

/// Default body font (`Merriweather`, Normal).
pub const FONT: Font = Font {
    weight: Weight::Normal,
    ..COREVIA_FONT
};

/// Italic body font (`Merriweather`, Normal Italic).
pub const FONT_ITALIC: Font = Font {
    weight: Weight::Normal,
    style: Style::Italic,
    ..COREVIA_FONT
};

/// Medium-weight body font (`Merriweather`, Medium).
pub const FONT_MEDIUM: Font = Font {
    weight: Weight::Medium,
    ..COREVIA_FONT
};

/// Medium italic body font (`Merriweather`, Medium Italic).
#[allow(dead_code)]
pub const FONT_MEDIUM_ITALIC: Font = Font {
    weight: Weight::Medium,
    style: Style::Italic,
    ..COREVIA_FONT
};

/// Semibold body font (`Merriweather`, Semibold).
pub const FONT_SEMIBOLD: Font = Font {
    weight: Weight::Semibold,
    ..COREVIA_FONT
};

/// Semibold italic body font (`Merriweather`, Semibold Italic).
pub const FONT_SEMIBOLD_ITALIC: Font = Font {
    weight: Weight::Semibold,
    style: Style::Italic,
    ..COREVIA_FONT
};

/// Bold body font (`Merriweather`, Bold).
pub const FONT_BOLD: Font = Font {
    weight: Weight::Bold,
    ..COREVIA_FONT
};

/// Bold italic body font (`Merriweather`, Bold Italic).
#[allow(dead_code)]
pub const FONT_BOLD_ITALIC: Font = Font {
    weight: Weight::Bold,
    style: Style::Italic,
    ..COREVIA_FONT
};

/// Light-weight display font (`Merriweather`, Light).
#[allow(dead_code)]
pub const FONT_DISPLAY_LIGHT: Font = Font {
    weight: Weight::Light,
    ..COREVIA_FONT
};

/// Bold display font (`Merriweather`, Bold) used for splash and hero titles.
pub const FONT_DISPLAY: Font = Font {
    weight: Weight::Bold,
    ..COREVIA_FONT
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
/// Global UI density flag (`false` = comfortable, `true` = compact).
static COMPACT_MODE: AtomicBool = AtomicBool::new(false);

/// Sets the global UI density mode (`true` = compact, `false` = comfortable).
pub fn set_compact(compact: bool) {
    COMPACT_MODE.store(compact, Ordering::Relaxed);
}

/// Returns `true` when compact UI density mode is enabled.
pub fn is_compact() -> bool {
    COMPACT_MODE.load(Ordering::Relaxed)
}

/// Picks `compact` spacing/padding when compact mode is active, otherwise `comfortable`.
pub fn density(comfortable: f32, compact: f32) -> f32 {
    if is_compact() {
        compact
    } else {
        comfortable
    }
}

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
            color: Color::from_rgba8(0x28, 0x18, 0x12, 0.075 * k),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 12.0,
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
            color: Color::from_rgba8(0x28, 0x18, 0x12, 0.16 * k),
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

/// Maps a canonical `0xRRGGBB` color token to the active dark palette via `theme.{dll,so,dylib}`.
fn map_dark_rgb(hex: u32) -> u32 {
    corevia_core::theme_palette::map_dark_rgb(hex)
}

/// Maps a canonical `0xRRGGBB` color token to the active light palette via `theme.{dll,so,dylib}`.
fn map_light_rgb(hex: u32) -> u32 {
    corevia_core::theme_palette::map_light_rgb(hex)
}

/// Resolves a canonical `0xRRGGBB` token through the active dark/light palette and blends smoothly.
pub fn rgb(hex: u32) -> Color {
    let t = light_blend();
    let dark = raw_rgb(map_dark_rgb(hex));
    let base = if t <= 0.001 {
        dark
    } else if t >= 0.999 {
        raw_rgb(map_light_rgb(hex))
    } else {
        mix(dark, raw_rgb(map_light_rgb(hex)), t)
    };
    fn apply_rgb_for_season(
        season: corevia_core::season::Season,
        hex: u32,
        base: Color,
        light: bool,
    ) -> Color {
        if season == corevia_core::season::Season::None {
            return base;
        }
        let accent = seasonal_accent_for(season, light);
        match hex {
            0xf0ece8 => mix(base, seasonal_heading_for(season, light), 0.78),
            0xd97757 => accent,
            0xe08666 | 0xe28364 | 0xe38a6d | 0xe48768 | 0xe68b6b | 0xeb9070 | 0xee9170
            | 0xef9575 => mix(accent, Color::WHITE, 0.16),
            0xb85c3f | 0xb85f46 | 0xbf6346 | 0xc7694b | 0xc86443 => {
                mix(accent, Color::BLACK, 0.14)
            }
            0x49403c => mix(base, accent, 0.16),
            0x6b5d56 => mix(base, accent, 0.42),
            0x30231f | 0x2b201d | 0x382824 | 0x28211f => {
                let surface = if light {
                    raw_rgb(0xf4f2ee)
                } else {
                    raw_rgb(0x1b1e21)
                };
                mix(surface, accent, 0.18)
            }
            _ => {
                let r = ((hex >> 16) & 0xff) as i32;
                let g = ((hex >> 8) & 0xff) as i32;
                let b = (hex & 0xff) as i32;
                let max_c = r.max(g).max(b);
                let min_c = r.min(g).min(b);
                if (0x10..=0x44).contains(&max_c) && (max_c - min_c) <= 14 {
                    let tint = if let Some((left_hex, _)) = season.backdrop_tint_hexes() {
                        raw_rgb(left_hex)
                    } else {
                        accent
                    };
                    let strength = if max_c >= 0x28 {
                        if light { 0.08 } else { 0.16 }
                    } else if light {
                        0.045
                    } else {
                        0.075
                    };
                    mix(base, tint, strength)
                } else {
                    base
                }
            }
        }
    }

    let light = is_light();
    let (prev, curr, s_blend) = season_transition();
    if s_blend >= 0.999 || prev == curr {
        apply_rgb_for_season(curr, hex, base, light)
    } else if s_blend <= 0.001 {
        apply_rgb_for_season(prev, hex, base, light)
    } else {
        mix(
            apply_rgb_for_season(prev, hex, base, light),
            apply_rgb_for_season(curr, hex, base, light),
            s_blend,
        )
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
            Color::from_rgba8(0x28, 0x18, 0x12, adjusted_alpha)
        }
        0x000000 => Color::from_rgba8(0x28, 0x18, 0x12, (alpha * 0.16).min(0.20)),
        0x090a0b => Color::from_rgba8(0x28, 0x18, 0x12, (alpha * 0.42).min(0.36)),
        0x111315 => Color::from_rgba8(0xf2, 0xea, 0xe4, alpha),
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
    let base = if t <= 0.001 {
        dark
    } else if t >= 0.999 {
        light_rgba(hex)
    } else {
        mix(dark, light_rgba(hex), t)
    };
    fn apply_rgba_for_season(
        season: corevia_core::season::Season,
        hex: u32,
        base: Color,
        light: bool,
    ) -> Color {
        if season == corevia_core::season::Season::None {
            return base;
        }
        let accent = seasonal_accent_for(season, light);
        let rgb_part = (hex >> 8) & 0x00ff_ffff;
        let alpha = (hex & 0xff) as f32 / 255.0;
        match rgb_part {
            0xd97757 => faded(accent, alpha),
            0xe08666 | 0xe38a6d | 0xe48768 | 0xe68b6b => {
                faded(mix(accent, Color::WHITE, 0.16), alpha)
            }
            0xb85f46 | 0xbf6346 | 0xc7694b | 0xc86443 => {
                faded(mix(accent, Color::BLACK, 0.14), alpha)
            }
            0xffffff if (0x0c..=0x26).contains(&(hex & 0xff)) => {
                mix(base, faded(accent, base.a), 0.24)
            }
            _ => base,
        }
    }

    let light = is_light();
    let (prev, curr, s_blend) = season_transition();
    if s_blend >= 0.999 || prev == curr {
        apply_rgba_for_season(curr, hex, base, light)
    } else if s_blend <= 0.001 {
        apply_rgba_for_season(prev, hex, base, light)
    } else {
        mix(
            apply_rgba_for_season(prev, hex, base, light),
            apply_rgba_for_season(curr, hex, base, light),
            s_blend,
        )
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

type SpacedCacheMap = HashMap<(String, u32, u32), String>;

/// Cache for `spaced(...)` outputs keyed by `(resolved_text, spacing_bits, size_bits)`
/// to avoid per-frame Unicode hair-space allocations during 60–144 FPS animations.
static SPACED_CACHE: LazyLock<Mutex<SpacedCacheMap>> =
    LazyLock::new(|| Mutex::new(HashMap::with_capacity(64)));

/// Resolves `content` via `crate::i18n::t_str` and inserts Unicode hair-spaces (`U+200A`)
/// between characters to simulate letter-spacing / tracking in Iced text widgets.
pub fn spaced(content: &str, spacing: f32, size: f32) -> String {
    let resolved = crate::i18n::t_str(content);
    let key = (resolved.to_string(), spacing.to_bits(), size.to_bits());
    if let Ok(cache) = SPACED_CACHE.lock()
        && let Some(hit) = cache.get(&key)
    {
        return hit.clone();
    }

    let count = (spacing / (size * 0.064)).round().max(1.0) as usize;
    let gap = "\u{200A}".repeat(count);

    let out = resolved
        .chars()
        .map(String::from)
        .collect::<Vec<_>>()
        .join(&gap);

    if let Ok(mut cache) = SPACED_CACHE.lock() {
        if cache.len() > 512 {
            cache.clear();
        }
        cache.insert(key, out.clone());
    }
    out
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
