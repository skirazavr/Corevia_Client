//! Glyphon provides a simple way to render 2D text with [wgpu], [cosmic-text] and [etagere].
//!
//! [wpgu]: https://github.com/gfx-rs/wgpu
//! [cosmic-text]: https://github.com/pop-os/cosmic-text
//! [etagere]: https://github.com/nical/etagere

mod cache;
mod error;
mod text_atlas;
mod text_render;
mod viewport;

pub use cache::Cache;
pub use error::{PrepareError, RenderError};
pub use text_atlas::{ColorMode, TextAtlas};
pub use text_render::TextRenderer;
pub use viewport::Viewport;

use std::sync::atomic::{AtomicU32, Ordering};
use text_render::ContentType;

static GRAD_C0: AtomicU32 = AtomicU32::new(0xfffbeb);
static GRAD_C1: AtomicU32 = AtomicU32::new(0xfde68a);
static GRAD_C2: AtomicU32 = AtomicU32::new(0xfca5a5);
static GRAD_VER: AtomicU32 = AtomicU32::new(1);
static GRAD_TIME_BITS: AtomicU32 = AtomicU32::new(0);

/// Updates the 3-stop RGB hex colors (`0xRRGGBB`) used by the per-pixel diagonal
/// text gradient shader for glyphs tagged with the sentinel RGB `0xfe01fd`.
pub fn set_text_gradient(c0: u32, c1: u32, c2: u32) {
    let prev0 = GRAD_C0.swap(c0, Ordering::Relaxed);
    let prev1 = GRAD_C1.swap(c1, Ordering::Relaxed);
    let prev2 = GRAD_C2.swap(c2, Ordering::Relaxed);
    if prev0 != c0 || prev1 != c1 || prev2 != c2 {
        GRAD_VER.fetch_add(1, Ordering::Relaxed);
    }
}

/// Updates the elapsed animation time (in seconds) used for live GPU text gradient shimmer.
pub fn set_text_gradient_time(time_s: f32) {
    GRAD_TIME_BITS.store(time_s.to_bits(), Ordering::Relaxed);
}

pub(crate) fn current_text_gradient() -> (u32, u32, u32, u32, f32) {
    (
        GRAD_VER.load(Ordering::Relaxed),
        GRAD_C0.load(Ordering::Relaxed),
        GRAD_C1.load(Ordering::Relaxed),
        GRAD_C2.load(Ordering::Relaxed),
        f32::from_bits(GRAD_TIME_BITS.load(Ordering::Relaxed)),
    )
}

// Re-export all top-level types from `cosmic-text` for convenience.
#[doc(no_inline)]
pub use cosmic_text::{
    self, Action, Affinity, Attrs, AttrsList, AttrsOwned, Buffer, BufferLine, CacheKey, Color,
    Command, Cursor, Edit, Editor, Family, FamilyOwned, Font, FontSystem, LayoutCursor,
    LayoutGlyph, LayoutLine, LayoutRun, LayoutRunIter, Metrics, ShapeGlyph, ShapeLine, ShapeSpan,
    ShapeWord, Shaping, Stretch, Style, SubpixelBin, SwashCache, SwashContent, SwashImage, Weight,
    Wrap, fontdb,
};

use etagere::AllocId;

pub(crate) enum GpuCacheStatus {
    InAtlas {
        x: u16,
        y: u16,
        content_type: ContentType,
    },
    SkipRasterization,
}

pub(crate) struct GlyphDetails {
    width: u16,
    height: u16,
    gpu_cache: GpuCacheStatus,
    atlas_id: Option<AllocId>,
    top: i16,
    left: i16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct GlyphToRender {
    pos: [i32; 2],
    dim: [u16; 2],
    uv: [u16; 2],
    color: u32,
    content_type_with_srgb: [u16; 2],
    depth: f32,
}

/// The screen resolution to use when rendering text.
#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Resolution {
    /// The width of the screen in pixels.
    pub width: u32,
    /// The height of the screen in pixels.
    pub height: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Params {
    screen_resolution: Resolution,
    _pad: [u32; 2],
    grad_c0: [f32; 4],
    grad_c1: [f32; 4],
    grad_c2: [f32; 4],
}

/// Controls the visible area of the text. Any text outside of the visible area will be clipped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TextBounds {
    /// The position of the left edge of the visible area.
    pub left: i32,
    /// The position of the top edge of the visible area.
    pub top: i32,
    /// The position of the right edge of the visible area.
    pub right: i32,
    /// The position of the bottom edge of the visible area.
    pub bottom: i32,
}

/// The default visible area doesn't clip any text.
impl Default for TextBounds {
    fn default() -> Self {
        Self {
            left: i32::MIN,
            top: i32::MIN,
            right: i32::MAX,
            bottom: i32::MAX,
        }
    }
}

/// A text area containing text to be rendered along with its overflow behavior.
#[derive(Clone)]
pub struct TextArea<'a> {
    /// The buffer containing the text to be rendered.
    pub buffer: &'a Buffer,
    /// The left edge of the buffer.
    pub left: f32,
    /// The top edge of the buffer.
    pub top: f32,
    /// The scaling to apply to the buffer.
    pub scale: f32,
    /// The visible bounds of the text area. This is used to clip the text and doesn't have to
    /// match the `left` and `top` values.
    pub bounds: TextBounds,
    // The default color of the text area.
    pub default_color: Color,
}
