//! `corevia-ui` — Reusable Desktop UI Engine for Corevia Applications.
//!
//! Provides out-of-the-box Corevia visual design for any new Iced 0.14 desktop app:
//! - Frameless custom title bar with raster `AppIcon` (zero texture flicker), window drag,
//!   Dark/Light toggle, and crisp vector window controls ([`chrome`]).
//! - Smoothly interpolated Dark/Light palettes and Merriweather typography ([`theme`]).
//! - Drifting multi-layer atmospheric obsidian/alabaster backdrop ([`chrome::AmbientBackdrop`]).
//! - Sleek 4 px floating scrollbar ([`widgets::app_scroll`]), Bento cards, KPI tiles, collapsible
//!   sidebar shell with raster brand header, pill selectors, buttons, inputs, and live charts
//!   ([`widgets`]).

pub mod chrome;
pub mod icon;
pub mod motion;
pub mod shaders;
pub mod theme;
pub mod tokens;
pub mod widgets;

#[cfg(test)]
mod tests {
    use super::theme::{palette, palette_blended};

    #[test]
    fn palette_blends_smoothly_between_dark_and_light() {
        let dark = palette(false);
        let light = palette(true);
        let mid = palette_blended(0.5);

        assert!(!dark.light);
        assert!(light.light);
        assert!(mid.bg_base.r > dark.bg_base.r && mid.bg_base.r < light.bg_base.r);
    }
}
