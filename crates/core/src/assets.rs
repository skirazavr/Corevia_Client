//! Runtime loader for external binary assets (`assets.dll` / `assets.so` / `assets.dylib`).
//!
//! Mirrors `corevia-core::i18n`:
//! - In `debug_assertions` with `embedded-assets`, falls back to the statically linked
//!   `assets_embedded` crate so `cargo run` / `cargo test` works without building the external DLL.
//! - In release builds, verifies the SHA-256 digest of `assets.{dll,so,dylib}` against
//!   `COREVIA_ASSETS_SHA256` before calling `LoadLibraryW` / `dlopen`.

use crate::dynlib::{load_verified_symbol_ptr, normalize_sha256_hex};
use std::sync::{LazyLock, OnceLock};

type AssetLookupFn = unsafe extern "C" fn(
    key_ptr: *const u8,
    key_len: usize,
    out_ptr: *mut *const u8,
    out_len: *mut usize,
) -> bool;

static EXPECTED_SHA256: OnceLock<String> = OnceLock::new();

/// Registers the expected SHA-256 hex digest of the external `assets` dynamic library.
pub fn set_expected_sha256(digest: Option<&str>) {
    if let Some(hex) = normalize_sha256_hex(digest) {
        let _ = EXPECTED_SHA256.set(hex);
    }
}

static EXTERNAL_LOOKUP: LazyLock<Option<AssetLookupFn>> = LazyLock::new(|| {
    let allow_unsigned = cfg!(all(debug_assertions, feature = "embedded-assets"));
    let sym = load_verified_symbol_ptr(
        "assets",
        c"corevia_asset_lookup",
        EXPECTED_SHA256.get().map(String::as_str),
        allow_unsigned,
    )?;
    Some(unsafe { std::mem::transmute::<*const std::ffi::c_void, AssetLookupFn>(sym) })
});

/// Returns the static byte slice for a named binary asset, or an empty slice if unavailable.
pub fn get(key: &str) -> &'static [u8] {
    if let Some(lookup) = *EXTERNAL_LOOKUP {
        let mut ptr: *const u8 = std::ptr::null();
        let mut len: usize = 0;
        let ok = unsafe { lookup(key.as_ptr(), key.len(), &mut ptr, &mut len) };
        if ok && !ptr.is_null() {
            return unsafe { std::slice::from_raw_parts(ptr, len) };
        }
    }

    #[cfg(feature = "embedded-assets")]
    if let Some(bytes) = assets_embedded::lookup(key) {
        return bytes;
    }

    &[]
}

/// Verifies that the external `assets.{dll,so,dylib}` library is present and passes SHA-256
/// integrity verification in release builds (or embedded assets are enabled in dev builds).
pub fn verify_libraries() -> bool {
    if EXTERNAL_LOOKUP.is_some() {
        return !get("font_regular_ttf").is_empty();
    }
    #[cfg(all(debug_assertions, feature = "embedded-assets"))]
    {
        !get("font_regular_ttf").is_empty()
    }
    #[cfg(not(all(debug_assertions, feature = "embedded-assets")))]
    {
        false
    }
}
