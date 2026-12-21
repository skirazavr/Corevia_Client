//! External theme palette library (`theme.dll` / `theme.so` / `theme.dylib`).
//!
//! Maps canonical `0xRRGGBB` color tokens into the active Dark (**Warm Charcoal & Terracotta**)
//! or Light (**Warm Alabaster & Deep Terracotta**) palette over a stable C ABI
//! (`corevia_theme_map_rgb`).

macro_rules! define_palette {
    ($const_name:ident, $($src:literal => $dst:literal),* $(,)?) => {
        pub const $const_name: &[(u32, u32)] = &[ $(($src, $dst)),* ];
    };
}

define_palette!(
    DARK_ENTRIES,
        // Core surfaces — deep warm charcoal/obsidian
        0x111315 => 0x111010,
        0x14171a => 0x141211,
        0x171a1d => 0x161413,
        0x171a1e => 0x171514,
        0x181b1f => 0x171514,
        0x1a1d20 => 0x191716,
        0x1a1d21 => 0x191716,
        0x1b1d20 => 0x1a1817,
        0x1b1e21 => 0x1a1817,
        0x1b1e22 => 0x1b1817,
        0x1c1e21 => 0x1c1918,
        0x1c1f24 => 0x1d1a18,
        0x1f2226 => 0x211d1b,
        0x202326 => 0x221e1c,
        0x202327 => 0x231f1d,
        0x212428 => 0x24201e,
        0x212429 => 0x25211f,
        0x222426 => 0x25211f,
        0x222529 => 0x262220,
        0x23262a => 0x272321,
        0x242629 => 0x282422,
        0x24272b => 0x292523,
        0x25272a => 0x2a2624,
        0x25282c => 0x2b2725,
        0x26292d => 0x2c2826,
        0x282b30 => 0x302b28,
        0x292b2e => 0x312c29,
        0x292c31 => 0x322d2a,
        0x2a2d31 => 0x342f2c,
        0x2c2f33 => 0x37312e,
        0x2d3034 => 0x38332f,
        0x303338 => 0x3c3632,
        0x343638 => 0x413b37,
        0x34373b => 0x423c38,
        0x35393d => 0x453e3a,

        // Accent-tinted dark surfaces -> warm terracotta / clay dark tints
        0x211815 => 0x261a16,
        0x232224 => 0x281e1a,
        0x28211f => 0x2c201c,
        0x2b231b => 0x30261b,
        0x2d2420 => 0x31231e,
        0x30231f => 0x34241e,
        0x302522 => 0x352620,
        0x332521 => 0x382721,
        0x382923 => 0x3e2c25,
        0x49403c => 0x4d3f39,
        0x6b5d56 => 0x6e5b52,
        0x6b6460 => 0x70625b,
        0x76503f => 0x825340,
        0x865344 => 0x995d47,

        // Soft accent text on tinted surfaces -> warm peach-cream
        0xf2dcd3 => 0xf7ddd2,
        0xf7b79f => 0xf9bea8,
        0xe8c4b5 => 0xefc9b9,
        0x9b8178 => 0xa3877c,

        // Danger buttons & error surfaces -> crisp Rose/Crimson
        0x241c1b => 0x291418,
        0x292322 => 0x2c161b,
        0x3b2926 => 0x421c24,
        0x51312b => 0x52212b,
        0x654039 => 0x732a39,
        0x75443d => 0x8a2e42,
        0xa35b50 => 0xc4494f,
        0xe18b79 => 0xfb7185,
        0xedaa92 => 0xfda4af,
        0xe9b09d => 0xfecdd3,

        // Primary accent -> warm Terracotta
        0xd97757 => 0xd97757,
        0xe48768 => 0xe88c6d,
        0xb85f46 => 0xbf5f40,
        0xa75f49 => 0xad5337,

        // Primary & secondary text (warm off-white & stone)
        0xf5f2ee => 0xf5f0ec,
        0xf3f0ec => 0xf3eee9,
        0xf3eeea => 0xf2ede8,
        0xf1eeea => 0xf0eae5,
        0xf0ece8 => 0xefe8e3,
        0xeee9e5 => 0xede6e0,
        0xeae6e1 => 0xe8e0da,
        0xe8e4df => 0xe6ded7,
        0xe0dcd7 => 0xdfd6cf,
        0xd8d4cf => 0xd6ccc4,
        0xc8c4bf => 0xc7bcb4,
        0xc2beb9 => 0xc0b5ad,
        0xc0bbb6 => 0xbdb1a9,
        0xb8b4af => 0xb5a8a0,
        0xb8b3ae => 0xb4a79f,
        0xb5b0aa => 0xb0a39a,
        0xb4afaa => 0xafa299,
        0xb0aaa6 => 0xab9d94,
        0xa8a39e => 0xa3958c,
        0xa7a29d => 0xa1938a,
        0xa5a19d => 0x9f9188,
        0xa39f9a => 0x9c8e85,
        0xa0a3a5 => 0x988b83,
        0x9a9ea2 => 0x91857d,
        0x92969a => 0x8a7e77,
        0x8e9296 => 0x867a73,
        0x898d91 => 0x82766f,
        0x858994 => 0x7e726b,
        0x84898e => 0x7c7069,
        0x7d8286 => 0x756a63,
        0x787c80 => 0x70655e,
        0x777c81 => 0x6f645d,
        0x777b80 => 0x6e635c,
        0x777982 => 0x6e635c,
        0x6f7479 => 0x665c56,
        0x6b7075 => 0x625852,
        0x5e6266 => 0x564d48,
        0x5a5e62 => 0x524944,

        // Secondary warm clay accent
        0xa395c4 => 0xc98a73,
);

/// Maps a canonical `0xRRGGBB` color token to the **Warm Charcoal & Terracotta** dark palette.
pub fn map_dark_rgb(hex: u32) -> u32 {
    DARK_ENTRIES
        .iter()
        .find(|&&(k, _)| k == hex)
        .map(|&(_, v)| v)
        .unwrap_or(hex)
}

define_palette!(
    LIGHT_ENTRIES,
        0x111315 => 0xf2eae4,
        0x14171a => 0xf6f1ec,
        0x171a1e => 0xf9f5f1,
        0x1a1d21 => 0xffffff,
        0x1b1d20 => 0xffffff,
        0x1b1e22 => 0xfbf7f4,
        0x1c1e21 => 0xffffff,
        0x1c1f24 => 0xffffff,
        0x171a1d => 0xf8f3ef,
        0x181b1f => 0xffffff,
        0x1a1d20 => 0xfaf6f3,
        0x1b1e21 => 0xfaf6f3,
        0x1f2226 => 0xfbf7f4,
        0x202326 => 0xffffff,
        0x202327 => 0xf9f4f0,
        0x212428 => 0xfaf6f2,
        0x212429 => 0xfaf5f1,
        0x222426 => 0xfaf6f2,
        0x222529 => 0xf9f4f0,
        0x232224 => 0xfcf0ea,
        0x23262a => 0xf8f3ee,
        0x242629 => 0xffffff,
        0x24272b => 0xf6f0eb,
        0x25272a => 0xffffff,
        0x25282c => 0xfaf6f2,
        0x26292d => 0xffffff,
        0x282b30 => 0xf2e9e2,
        0x292b2e => 0xf4ece6,
        0x292c31 => 0xf1e8e1,
        0x2a2d31 => 0xefe5de,
        0x2c2f33 => 0xf1e8e1,
        0x2d3034 => 0xf2eae4,
        0x303338 => 0xebe0d8,
        0x343638 => 0xeee4dd,
        0x34373b => 0xe9ddd4,
        0x35393d => 0xdfd0c6,
        0x1f252c => 0xfcf1eb,
        0x272f38 => 0xf7dfd3,
        0x28211f => 0xfbece5,
        0x2b231b => 0xfbf0df,
        0x2d2420 => 0xfceee8,
        0x30231f => 0xfceee8,
        0x302522 => 0xfdf0ea,
        0x332521 => 0xf9e2d8,
        0x382923 => 0xf5d6c9,
        0x241c1b => 0xfff1f2,
        0x292322 => 0xfff1f2,
        0x3b2926 => 0xffe4e6,
        0x51312b => 0xfecdd3,
        0x49403c => 0xe2d4cc,
        0x654039 => 0xfda4af,
        0x6b5d56 => 0xd1bdb2,
        0x6b6460 => 0xd8c6bc,
        0x75443d => 0xfda4af,
        0x76503f => 0xebb19b,
        0x865344 => 0xe09377,
        0xa35b50 => 0xb83c43,
        0xa75f49 => 0xc25937,
        0x211815 => 0xffffff,
        0xf5f2ee => 0x1c1614,
        0xf3f0ec => 0x221b18,
        0xf3eeea => 0x221b18,
        0xf1eeea => 0x271f1c,
        0xf0ece8 => 0x29201d,
        0xeee9e5 => 0x302622,
        0xeae6e1 => 0x322824,
        0xe8e4df => 0x322824,
        0xe0dcd7 => 0x3d312c,
        0xd8d4cf => 0x4a3d37,
        0xc8c4bf => 0x594b45,
        0xc2beb9 => 0x594b45,
        0xc0bbb6 => 0x594b45,
        0xb8b4af => 0x5f504a,
        0xb8b3ae => 0x5f504a,
        0xb5b0aa => 0x665750,
        0xb4afaa => 0x685952,
        0xb0aaa6 => 0x594b45,
        0xa8a39e => 0x6e5f58,
        0xa7a29d => 0x6e5f58,
        0xa5a19d => 0x73645d,
        0xa39f9a => 0x75665f,
        0xa0a3a5 => 0x74655e,
        0x9a9ea2 => 0x7d6e67,
        0x92969a => 0x85766f,
        0x8e9296 => 0x85766f,
        0x898d91 => 0x7d6e67,
        0x858994 => 0x7d6e67,
        0x84898e => 0x85766f,
        0x7d8286 => 0x8d7e77,
        0x787c80 => 0x92837c,
        0x777c81 => 0x9e8f88,
        0x777b80 => 0x95867f,
        0x777982 => 0x95867f,
        0x6f7479 => 0xad9f98,
        0x6b7075 => 0xa69891,
        0x5e6266 => 0xb3a59e,
        0x5a5e62 => 0xad9f98,
        0xf2dcd3 => 0x9c3f21,
        0xf7b79f => 0x9c3f21,
        0xedaa92 => 0xbe123c,
        0xe9b09d => 0x9f1239,
        0xe8c4b5 => 0x7c2f17,
        0x9b8178 => 0x7d6e67,
        0xd97757 => 0xc25937,
        0xe48768 => 0xa84828,
        0xb85f46 => 0x913b1f,
        0x8faf9a => 0x2e6b4a,
        0xa4c7a6 => 0x2e6b4a,
        0x72b58e => 0x2e6b4a,
        0x34d399 => 0x2e6b4a,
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
        0xa395c4 => 0xa6583d,
);

/// Maps a canonical `0xRRGGBB` color token to the **Warm Alabaster & Deep Terracotta** light palette,
/// automatically inverting low-saturation grays and darkening saturated accents for unmapped values.
pub fn map_light_rgb(hex: u32) -> u32 {
    if let Some(&(_, mapped)) = LIGHT_ENTRIES.iter().find(|&&(k, _)| k == hex) {
        return mapped;
    }
    let other = hex;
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
