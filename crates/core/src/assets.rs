//! Runtime loader for external compressed binary assets (`assets.cvp`).

use crate::cvp::{normalize_sha256_hex, CvpArchive};
use std::sync::{LazyLock, OnceLock};

static EXPECTED_SHA256: OnceLock<String> = OnceLock::new();

/// Registers the expected SHA-256 hex digest of `assets.cvp`.
pub fn set_expected_sha256(digest: Option<&str>) {
    if let Some(hex) = normalize_sha256_hex(digest) {
        let _ = EXPECTED_SHA256.set(hex);
    }
}

static EXTERNAL_CVP: LazyLock<Option<CvpArchive>> = LazyLock::new(|| {
    let allow_unsigned = cfg!(all(debug_assertions, feature = "embedded-assets"));
    CvpArchive::load_verified(
        "assets",
        EXPECTED_SHA256.get().map(String::as_str),
        allow_unsigned,
    )
});

/// Pre-decompresses the requested asset `keys` in parallel across CPU cores.
pub fn preload_keys(keys: &[&str]) {
    if let Some(archive) = EXTERNAL_CVP.as_ref() {
        archive.preload_keys_parallel(keys);
    }
}

/// Returns the static byte slice for a named binary asset, or an empty slice if unavailable.
pub fn get(key: &str) -> &'static [u8] {
    if let Some(archive) = EXTERNAL_CVP.as_ref()
        && let Some(bytes) = archive.get_static(key)
    {
        return bytes;
    }

    #[cfg(feature = "embedded-assets")]
    if let Some(bytes) = assets_embedded::lookup(key) {
        return bytes;
    }

    &[]
}

/// Verifies that `assets.cvp` is present and passes SHA-256 integrity verification.
pub fn verify_libraries() -> bool {
    if EXTERNAL_CVP.is_some() {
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
