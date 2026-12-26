//! Corevia UI Engine typography, Dark/Light palettes, and smooth color interpolation.

use iced::font::Weight;
use iced::{Color, Font};

/// Primary UI font family name (`Merriweather`).
pub const UI_FONT_NAME: &str = "Merriweather";

/// Regular Merriweather UI font.
pub const SANS: Font = Font::with_name(UI_FONT_NAME);

/// Medium-weight Merriweather UI font.
pub const SANS_MEDIUM: Font = Font {
    weight: Weight::Medium,
    ..Font::with_name(UI_FONT_NAME)
};

/// Semibold Merriweather UI font.
pub const SANS_SEMIBOLD: Font = Font {
    weight: Weight::Semibold,
    ..Font::with_name(UI_FONT_NAME)
};

/// Bold Merriweather UI font.
pub const SANS_BOLD: Font = Font {
    weight: Weight::Bold,
    ..Font::with_name(UI_FONT_NAME)
};

/// Returns all 5 embedded Merriweather font slices for `.font(...)` registration.
pub fn corevia_fonts() -> [&'static [u8]; 5] {
    [
        corevia_core::assets::get("font_light_ttf"),
        corevia_core::assets::get("font_regular_ttf"),
        corevia_core::assets::get("font_medium_ttf"),
        corevia_core::assets::get("font_semibold_ttf"),
        corevia_core::assets::get("font_bold_ttf"),
    ]
}

/// Complete resolved color palette for Corevia UI components.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub light: bool,
    pub bg_base: Color,
    pub bg_sidebar: Color,
    pub bg_card: Color,
    pub bg_elevated: Color,
    pub bg_input: Color,
    pub bg_input_focus: Color,
    pub border_subtle: Color,
    pub border_strong: Color,
    pub border_divider: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub text_dim: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_dark: Color,
    pub accent_text: Color,
    pub mint: Color,
    pub amber: Color,
    pub rose: Color,
    pub rose_hover: Color,
    pub sky: Color,
}

/// Converts a 24-bit RGB hex literal into an opaque `Color`.
pub const fn rgb(hex: u32) -> Color {
    Color {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

/// Converts a 32-bit RGBA hex literal into a `Color`.
pub const fn rgba(hex: u32) -> Color {
    Color {
        r: ((hex >> 24) & 0xff) as f32 / 255.0,
        g: ((hex >> 16) & 0xff) as f32 / 255.0,
        b: ((hex >> 8) & 0xff) as f32 / 255.0,
        a: (hex & 0xff) as f32 / 255.0,
    }
}

/// Linearly interpolates two colors by `t` in `0.0..=1.0`.
pub fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// Returns the canonical Corevia Dark or Light `Palette`.
pub fn palette(light: bool) -> Palette {
    if light {
        Palette {
            light: true,
            bg_base: rgb(0xf6f2ec),
            bg_sidebar: rgb(0xefeae2),
            bg_card: rgb(0xffffff),
            bg_elevated: rgb(0xf3eee6),
            bg_input: rgb(0xf8f5f0),
            bg_input_focus: rgb(0xffffff),
            border_subtle: rgba(0x2c221b1a),
            border_strong: rgba(0x2c221b30),
            border_divider: rgba(0x2c221b12),
            text_primary: rgb(0x221b16),
            text_secondary: rgb(0x4c4038),
            text_muted: rgb(0x786a60),
            text_dim: rgb(0x9a8d83),
            accent: rgb(0xc86443),
            accent_hover: rgb(0xd97757),
            accent_dark: rgb(0xa84828),
            accent_text: rgb(0x181310),
            mint: rgb(0x2f7d57),
            amber: rgb(0xc27803),
            rose: rgb(0xd65a63),
            rose_hover: rgb(0xe17078),
            sky: rgb(0x2563eb),
        }
    } else {
        Palette {
            light: false,
            bg_base: rgb(0x121012),
            bg_sidebar: rgb(0x171417),
            bg_card: rgb(0x241f27),
            bg_elevated: rgb(0x2d2731),
            bg_input: rgb(0x18151a),
            bg_input_focus: rgb(0x28222c),
            border_subtle: rgba(0xfff4f014),
            border_strong: rgba(0xfff4f026),
            border_divider: rgba(0xfff4f00e),
            text_primary: rgb(0xf5f0ec),
            text_secondary: rgb(0xd6ccc4),
            text_muted: rgb(0x968a84),
            text_dim: rgb(0x6d6360),
            accent: rgb(0xd97757),
            accent_hover: rgb(0xe88c6d),
            accent_dark: rgb(0xa84828),
            accent_text: rgb(0x141112),
            mint: rgb(0x8faf9a),
            amber: rgb(0xfbbf24),
            rose: rgb(0xe18b79),
            rose_hover: rgb(0xeb9e8e),
            sky: rgb(0x7eb8da),
        }
    }
}

/// Returns a smoothly interpolated `Palette` between Dark (`0.0`) and Light (`1.0`).
pub fn palette_blended(light_blend: f32) -> Palette {
    let d = palette(false);
    let l = palette(true);
    let t = light_blend.clamp(0.0, 1.0);
    Palette {
        light: t > 0.5,
        bg_base: mix_color(d.bg_base, l.bg_base, t),
        bg_sidebar: mix_color(d.bg_sidebar, l.bg_sidebar, t),
        bg_card: mix_color(d.bg_card, l.bg_card, t),
        bg_elevated: mix_color(d.bg_elevated, l.bg_elevated, t),
        bg_input: mix_color(d.bg_input, l.bg_input, t),
        bg_input_focus: mix_color(d.bg_input_focus, l.bg_input_focus, t),
        border_subtle: mix_color(d.border_subtle, l.border_subtle, t),
        border_strong: mix_color(d.border_strong, l.border_strong, t),
        border_divider: mix_color(d.border_divider, l.border_divider, t),
        text_primary: mix_color(d.text_primary, l.text_primary, t),
        text_secondary: mix_color(d.text_secondary, l.text_secondary, t),
        text_muted: mix_color(d.text_muted, l.text_muted, t),
        text_dim: mix_color(d.text_dim, l.text_dim, t),
        accent: mix_color(d.accent, l.accent, t),
        accent_hover: mix_color(d.accent_hover, l.accent_hover, t),
        accent_dark: mix_color(d.accent_dark, l.accent_dark, t),
        accent_text: mix_color(d.accent_text, l.accent_text, t),
        mint: mix_color(d.mint, l.mint, t),
        amber: mix_color(d.amber, l.amber, t),
        rose: mix_color(d.rose, l.rose, t),
        rose_hover: mix_color(d.rose_hover, l.rose_hover, t),
        sky: mix_color(d.sky, l.sky, t),
    }
}
