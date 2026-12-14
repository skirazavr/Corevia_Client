//! Runtime loader for the external compressed theme palette (`theme.cvp`).

use crate::cvp::{normalize_sha256_hex, CvpArchive};
use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock};

static EXPECTED_SHA256: OnceLock<String> = OnceLock::new();

/// Registers the expected SHA-256 hex digest of `theme.cvp`.
pub fn set_expected_sha256(digest: Option<&str>) {
    if let Some(hex) = normalize_sha256_hex(digest) {
        let _ = EXPECTED_SHA256.set(hex);
    }
}

fn parse_rgb_table(bytes: &[u8]) -> HashMap<u32, u32> {
    let mut map = HashMap::with_capacity(bytes.len() / 8);
    for pair in bytes.chunks_exact(8) {
        let k = u32::from_le_bytes([pair[0], pair[1], pair[2], pair[3]]);
        let v = u32::from_le_bytes([pair[4], pair[5], pair[6], pair[7]]);
        map.insert(k, v);
    }
    map
}

struct ThemeTables {
    dark: HashMap<u32, u32>,
    light: HashMap<u32, u32>,
}

static EXTERNAL_THEME: LazyLock<Option<ThemeTables>> = LazyLock::new(|| {
    let allow_unsigned = cfg!(all(debug_assertions, feature = "embedded-theme"));
    let archive = CvpArchive::load_verified(
        "theme",
        EXPECTED_SHA256.get().map(String::as_str),
        allow_unsigned,
    )?;
    let dark_bytes = archive.get_vec("dark")?;
    let light_bytes = archive.get_vec("light")?;
    Some(ThemeTables {
        dark: parse_rgb_table(&dark_bytes),
        light: parse_rgb_table(&light_bytes),
    })
});

fn fallback_light_rgb(other: u32) -> u32 {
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

/// Maps a canonical `0xRRGGBB` color token into the dark palette.
pub fn map_dark_rgb(hex: u32) -> u32 {
    if let Some(tables) = EXTERNAL_THEME.as_ref() {
        return tables.dark.get(&hex).copied().unwrap_or(hex);
    }

    #[cfg(feature = "embedded-theme")]
    {
        theme_embedded::map_dark_rgb(hex)
    }
    #[cfg(not(feature = "embedded-theme"))]
    {
        hex
    }
}

/// Maps a canonical `0xRRGGBB` color token into the light palette.
pub fn map_light_rgb(hex: u32) -> u32 {
    if let Some(tables) = EXTERNAL_THEME.as_ref() {
        return tables
            .light
            .get(&hex)
            .copied()
            .unwrap_or_else(|| fallback_light_rgb(hex));
    }

    #[cfg(feature = "embedded-theme")]
    {
        theme_embedded::map_light_rgb(hex)
    }
    #[cfg(not(feature = "embedded-theme"))]
    {
        fallback_light_rgb(hex)
    }
}

/// Verifies that `theme.cvp` is present and passes SHA-256 integrity verification.
pub fn verify_libraries() -> bool {
    if EXTERNAL_THEME.is_some() {
        return true;
    }
    #[cfg(all(debug_assertions, feature = "embedded-theme"))]
    {
        true
    }
    #[cfg(not(all(debug_assertions, feature = "embedded-theme")))]
    {
        false
    }
}
