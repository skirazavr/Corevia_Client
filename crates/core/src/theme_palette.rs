//! Runtime loader for the external theme palette (`theme.dll` / `theme.so` / `theme.dylib`).
//!
//! Mirrors `corevia-core::i18n`:
//! - In `debug_assertions` with `embedded-theme`, falls back to the statically linked
//!   `theme_embedded` crate so `cargo run` / `cargo test` works as a single binary.
//! - In release builds, verifies the SHA-256 digest of `theme.{dll,so,dylib}` against
//!   `COREVIA_THEME_SHA256` before calling `LoadLibraryW` / `dlopen`.

use crate::dynlib::{load_verified_symbol_ptr, normalize_sha256_hex};
use std::sync::{LazyLock, OnceLock};

type MapRgbFn = extern "C" fn(mode: u8, hex: u32) -> u32;

static EXPECTED_SHA256: OnceLock<String> = OnceLock::new();

/// Registers the expected SHA-256 hex digest of the external `theme` dynamic library.
pub fn set_expected_sha256(digest: Option<&str>) {
    if let Some(hex) = normalize_sha256_hex(digest) {
        let _ = EXPECTED_SHA256.set(hex);
    }
}

static EXTERNAL_MAP_RGB: LazyLock<Option<MapRgbFn>> = LazyLock::new(|| {
    let allow_unsigned = cfg!(all(debug_assertions, feature = "embedded-theme"));
    let sym = load_verified_symbol_ptr(
        "theme",
        c"corevia_theme_map_rgb",
        EXPECTED_SHA256.get().map(String::as_str),
        allow_unsigned,
    )?;
    Some(unsafe { std::mem::transmute::<*const std::ffi::c_void, MapRgbFn>(sym) })
});

/// Maps a canonical `0xRRGGBB` color token into the dark palette.
pub fn map_dark_rgb(hex: u32) -> u32 {
    if let Some(map_fn) = *EXTERNAL_MAP_RGB {
        return map_fn(0, hex);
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
    if let Some(map_fn) = *EXTERNAL_MAP_RGB {
        return map_fn(1, hex);
    }

    #[cfg(feature = "embedded-theme")]
    {
        theme_embedded::map_light_rgb(hex)
    }
    #[cfg(not(feature = "embedded-theme"))]
    {
        hex
    }
}

/// Verifies that the external `theme.{dll,so,dylib}` library is present and passes SHA-256
/// integrity verification in release builds (or embedded theme is enabled in dev builds).
pub fn verify_libraries() -> bool {
    if EXTERNAL_MAP_RGB.is_some() {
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
