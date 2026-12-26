//! Zero-flicker cached raster application icon loader for window chrome and in-app branding.

use iced::widget::image as iced_image;
use iced::{window, Element};

/// Pre-decoded RGBA application icon holding a stable `iced::widget::image::Handle` (no texture
/// flicker across animation frames) and an OS `window::Icon` builder.
pub struct AppIcon {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    handle: iced_image::Handle,
}

impl AppIcon {
    /// Decodes an embedded PNG byte slice once into cached RGBA pixels.
    pub fn from_png_bytes(png_bytes: &'static [u8]) -> Self {
        if let Ok(decoded) = image::load_from_memory(png_bytes) {
            let rgba_img = decoded.to_rgba8();
            let (width, height) = rgba_img.dimensions();
            let rgba = rgba_img.into_raw();
            let handle = iced_image::Handle::from_rgba(width, height, rgba.clone());
            Self {
                width,
                height,
                rgba,
                handle,
            }
        } else {
            Self {
                width: 0,
                height: 0,
                rgba: Vec::new(),
                handle: iced_image::Handle::from_bytes(png_bytes),
            }
        }
    }

    /// Returns a cheap clone of the cached `image::Handle` (stable GPU texture ID).
    pub fn handle(&self) -> iced_image::Handle {
        self.handle.clone()
    }

    /// Builds an OS window/taskbar icon from the cached RGBA pixels.
    pub fn window_icon(&self) -> Option<window::Icon> {
        if self.width == 0 || self.height == 0 || self.rgba.is_empty() {
            return None;
        }
        window::icon::from_rgba(self.rgba.clone(), self.width, self.height).ok()
    }

    /// Renders this raster app icon at `size x size` pixels.
    pub fn widget<'a, M: 'a>(&self, size: f32) -> Element<'a, M> {
        iced_image(self.handle()).width(size).height(size).into()
    }
}
