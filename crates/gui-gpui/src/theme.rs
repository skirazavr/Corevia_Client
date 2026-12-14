//! Corevia typography (`Source Serif 4`) and dynamic Dark/Light theme palette
//! backed by `corevia_core::theme_palette`.

use corevia_core::assets;
use corevia_core::theme_palette;
use gpui::{rgb, App, Rgba};
use std::borrow::Cow;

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

    pub fn bg_root(self) -> Rgba {
        self.c(0x111010)
    }

    pub fn bg_sidebar(self) -> Rgba {
        self.c(0x151413)
    }

    pub fn bg_surface(self) -> Rgba {
        self.c(0x181615)
    }

    pub fn bg_surface2(self) -> Rgba {
        self.c(0x211d1b)
    }

    pub fn bg_input(self) -> Rgba {
        self.c(0x161413)
    }

    pub fn border(self) -> Rgba {
        self.c(0x2c2826)
    }

    pub fn border_strong(self) -> Rgba {
        self.c(0x3b3532)
    }

    pub fn accent(self) -> Rgba {
        self.c(0xd97757)
    }

    pub fn accent_hover(self) -> Rgba {
        self.c(0xe88c6d)
    }

    pub fn accent_soft(self) -> Rgba {
        self.c(0x2b1d18)
    }

    pub fn accent_text(self) -> Rgba {
        self.c(0xf7d8cc)
    }

    pub fn ok(self) -> Rgba {
        self.c(0x8faf9a)
    }

    pub fn ok_soft(self) -> Rgba {
        if self.light {
            rgb(0xe6f4ec)
        } else {
            rgb(0x1b2a22)
        }
    }

    pub fn danger(self) -> Rgba {
        self.c(0xe18b79)
    }

    pub fn danger_soft(self) -> Rgba {
        if self.light {
            rgb(0xfff1f2)
        } else {
            rgb(0x291318)
        }
    }

    pub fn info(self) -> Rgba {
        self.c(0x7fa8d1)
    }

    pub fn text_primary(self) -> Rgba {
        self.c(0xf5f0ec)
    }

    pub fn text_secondary(self) -> Rgba {
        self.c(0xb5a8a0)
    }

    pub fn text_muted(self) -> Rgba {
        self.c(0x857972)
    }

    pub fn btn_primary_fg(self) -> Rgba {
        if self.light {
            rgb(0xffffff)
        } else {
            rgb(0x141211)
        }
    }
}
