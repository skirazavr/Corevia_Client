//! Unified design tokens (spacing, border radii, typography scale) for `corevia-ui`.

/// Standard spacing rhythm in logical pixels.
pub struct Spacing;

impl Spacing {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 24.0;
    pub const XXL: f32 = 32.0;
}

/// Standard corner radii in logical pixels.
pub struct Radius;

impl Radius {
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 22.0;
    pub const PILL: f32 = 999.0;
}

/// Standard typographic hierarchy sizes in logical pixels.
pub struct TypeScale;

impl TypeScale {
    pub const CAPTION: f32 = 10.0;
    pub const SMALL: f32 = 11.5;
    pub const BODY: f32 = 13.0;
    pub const SUBTITLE: f32 = 15.0;
    pub const SECTION: f32 = 18.0;
    pub const TITLE: f32 = 24.0;
    pub const HERO: f32 = 32.0;
}
