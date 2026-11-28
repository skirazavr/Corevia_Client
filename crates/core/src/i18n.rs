//! Runtime localization engine (`EN` / `RU` / `BE`) with SHA-256 verified dynamic loading.
//!
//! Supports two complementary distribution modes:
//! - **Development (`debug_assertions` + `embedded-i18n`)**: falls back to the statically linked
//!   `i18n_embedded` crate so `cargo run` / `cargo test` works as a single binary.
//! - **Release (`not(debug_assertions)`)**: requires an external `i18n.{dll,so,dylib}` adjacent to
//!   the executable. Before calling `LoadLibraryW` / `dlopen`, `verify_library_digest` validates the
//!   file's SHA-256 digest in constant time (`ct_eq`) against `EXPECTED_SHA256` (registered at
//!   startup from `COREVIA_I18N_SHA256`) to prevent DLL hijacking.
//!
//! Also provides atomic active-language state (`CURRENT_LANG`), settings persistence, template
//! interpolation (`tf`), calendar labels, and East Slavic / English pluralization rules.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{LazyLock, OnceLock};

/// Supported UI localization languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    /// Russian (`"ru"`).
    Ru,
    /// Belarusian (`"be"`).
    Be,
    /// English (`"en"`, application default).
    En,
}

impl Language {
    /// Returns the canonical two-letter ISO language code (`"ru"`, `"be"`, or `"en"`).
    pub fn as_str(self) -> &'static str {
        match self {
            Language::Ru => "ru",
            Language::Be => "be",
            Language::En => "en",
        }
    }

    /// Parses a language code or name (case-insensitive) into a `Language`, returning `None` if unknown.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "ru" | "rus" | "russian" => Some(Language::Ru),
            "be" | "by" | "bel" | "belarusian" => Some(Language::Be),
            "en" | "eng" | "english" => Some(Language::En),
            _ => None,
        }
    }

    /// Returns the language's endonym for display in the language switcher.
    pub fn native_name(self) -> &'static str {
        match self {
            Language::Ru => "Русский",
            Language::Be => "Беларуская",
            Language::En => "English",
        }
    }

    /// Converts this language variant into the numeric ABI code expected by `corevia_i18n_lookup`.
    fn to_u8(self) -> u8 {
        match self {
            Language::Ru => 0,
            Language::Be => 1,
            Language::En => 2,
        }
    }

    /// Converts a numeric ABI language code back into `Language`, defaulting to `Language::En`.
    fn from_u8(v: u8) -> Self {
        match v {
            0 => Language::Ru,
            1 => Language::Be,
            _ => Language::En,
        }
    }
}

/// Default application language is English (`2`).
static CURRENT_LANG: AtomicU8 = AtomicU8::new(2);

/// Returns the currently active UI `Language`.
pub fn current() -> Language {
    Language::from_u8(CURRENT_LANG.load(Ordering::Relaxed))
}

/// Updates the active UI `Language` in memory for subsequent lookups.
pub fn set(lang: Language) {
    CURRENT_LANG.store(lang.to_u8(), Ordering::Relaxed);
}

/// Reads the persisted language preference from `settings.json`, defaulting to `Language::En`.
pub fn load_saved() -> Language {
    let settings = crate::settings::AppSettings::load_or_create();
    Language::from_str(&settings.language).unwrap_or(Language::En)
}

/// Persists `lang` to `settings.json`.
pub fn save(lang: Language) {
    let mut settings = crate::settings::AppSettings::load_or_create();
    settings.language = lang.as_str().to_string();
    settings.save();
}

/// C-ABI signature exported by the external `i18n` shared library (`corevia_i18n_lookup`).
type LookupFn = unsafe extern "C" fn(
    lang_id: u8,
    key_ptr: *const u8,
    key_len: usize,
    out_ptr: *mut *const u8,
    out_len: *mut usize,
) -> bool;

/// Loads the external Windows `i18n.dll` via `LoadLibraryW` and resolves `corevia_i18n_lookup`.
#[cfg(windows)]
fn load_symbol(path: &Path) -> Option<LookupFn> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut std::ffi::c_void;
        fn GetProcAddress(
            h_module: *mut std::ffi::c_void,
            lp_proc_name: *const u8,
        ) -> *const std::ffi::c_void;
    }

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
    if handle.is_null() {
        return None;
    }
    let sym = unsafe { GetProcAddress(handle, c"corevia_i18n_lookup".as_ptr().cast()) };
    if sym.is_null() {
        return None;
    }
    Some(unsafe { std::mem::transmute::<*const std::ffi::c_void, LookupFn>(sym) })
}

/// Loads the external Unix shared library (`dlopen` with `RTLD_NOW`) and resolves `corevia_i18n_lookup`.
#[cfg(unix)]
fn load_symbol(path: &Path) -> Option<LookupFn> {
    use std::ffi::{c_char, CString};
    use std::os::unix::ffi::OsStrExt;

    const RTLD_NOW: i32 = 2;

    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flags: i32) -> *mut std::ffi::c_void;
        fn dlsym(
            handle: *mut std::ffi::c_void,
            symbol: *const c_char,
        ) -> *const std::ffi::c_void;
    }

    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let handle = unsafe { dlopen(c_path.as_ptr(), RTLD_NOW) };
    if handle.is_null() {
        return None;
    }
    let sym = unsafe { dlsym(handle, c"corevia_i18n_lookup".as_ptr()) };
    if sym.is_null() {
        return None;
    }
    Some(unsafe { std::mem::transmute::<*const std::ffi::c_void, LookupFn>(sym) })
}

/// Fallback stub on unsupported targets where dynamic loading is unavailable.
#[cfg(not(any(windows, unix)))]
fn load_symbol(_path: &Path) -> Option<LookupFn> {
    None
}

/// Collects candidate filesystem paths for the external `i18n` shared library relative to the
/// running executable (same directory, plus `../Frameworks` on macOS and `../lib/corevia` on Unix).
fn candidate_library_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let Ok(exe) = std::env::current_exe() else {
        return paths;
    };
    let Some(dir) = exe.parent() else {
        return paths;
    };

    #[cfg(target_os = "windows")]
    let names: &[&str] = &["i18n.dll"];
    #[cfg(target_os = "macos")]
    let names: &[&str] = &["i18n.dylib", "libi18n.dylib"];
    #[cfg(all(unix, not(target_os = "macos")))]
    let names: &[&str] = &["i18n.so", "libi18n.so"];
    #[cfg(not(any(windows, unix)))]
    let names: &[&str] = &[];

    for name in names {
        paths.push(dir.join(name));
    }
    #[cfg(target_os = "macos")]
    for name in names {
        paths.push(dir.join("../Frameworks").join(name));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    for name in names {
        paths.push(dir.join("../lib/corevia").join(name));
    }

    paths
}

/// Build-time expected SHA-256 hex digest of the external `i18n` shared library.
static EXPECTED_SHA256: OnceLock<String> = OnceLock::new();

/// Registers the expected SHA-256 hex digest of the external `i18n` dynamic library.
///
/// Must be called before the first `i18n` lookup in release builds; ignores invalid or non-64-hex
/// values.
pub fn set_expected_sha256(digest: Option<&str>) {
    if let Some(hex) = digest
        && hex.len() == 64
        && hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        let _ = EXPECTED_SHA256.set(hex.to_ascii_lowercase());
    }
}

/// Computes the lowercase 64-character hex SHA-256 digest of `data`.
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write as _;
        let _ = write!(out, "{word:08x}");
    }
    out
}

/// Constant-time byte-slice equality check used for comparing SHA-256 hex digests.
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Verifies the SHA-256 digest of the candidate external library at `path` against `EXPECTED_SHA256`.
///
/// In release builds, missing `EXPECTED_SHA256` or any read/hash mismatch rejects the library.
fn verify_library_digest(path: &Path) -> bool {
    let Some(expected) = EXPECTED_SHA256.get() else {
        #[cfg(all(debug_assertions, feature = "embedded-i18n"))]
        {
            return true;
        }
        #[cfg(not(all(debug_assertions, feature = "embedded-i18n")))]
        {
            crate::log_error!("i18n", "Missing embedded SHA-256 signature for external library");
            return false;
        }
    };

    let Ok(bytes) = std::fs::read(path) else {
        crate::log_error!("i18n", "Failed to read library for integrity check: {}", path.display());
        return false;
    };
    let actual = sha256_hex(&bytes);
    if ct_eq(actual.as_bytes(), expected.as_bytes()) {
        crate::log_debug!("i18n", "Verified SHA-256 signature for {}", path.display());
        true
    } else {
        crate::log_error!(
            "i18n",
            "Integrity check failed for {}: SHA-256 mismatch (refusing to load)",
            path.display()
        );
        false
    }
}

/// Lazily probes `candidate_library_paths`, verifies SHA-256, and loads `corevia_i18n_lookup`.
static EXTERNAL_LOOKUP: LazyLock<Option<LookupFn>> = LazyLock::new(|| {
    for path in candidate_library_paths() {
        if path.is_file() {
            if !verify_library_digest(&path) {
                continue;
            }
            if let Some(sym) = load_symbol(&path) {
                crate::log_debug!("i18n", "Loaded verified external localization library: {}", path.display());
                return Some(sym);
            }
            crate::log_warn!("i18n", "Found library file but failed to resolve symbol: {}", path.display());
        }
    }
    #[cfg(not(all(debug_assertions, feature = "embedded-i18n")))]
    crate::log_error!("i18n", "Verified external localization library not found");
    None
});

/// Verifies that runtime localization libraries are available.
///
/// - In `dev` builds (`debug_assertions` + `embedded-i18n`), localization is embedded in the
///   single executable.
/// - In `release` builds, an external SHA-256-verified `i18n.{dll,so,dylib}` is strictly required
///   and probed via `"common.ready"`.
pub fn verify_libraries() -> bool {
    if EXTERNAL_LOOKUP.is_some() {
        return lookup_in("common.ready", Language::En).is_some();
    }
    #[cfg(all(debug_assertions, feature = "embedded-i18n"))]
    {
        true
    }
    #[cfg(not(all(debug_assertions, feature = "embedded-i18n")))]
    {
        false
    }
}

/// Resolves a localization key (e.g. `common.cancel`) for a specific `Language`.
///
/// Prefers the verified external shared library when loaded, otherwise delegating to
/// `i18n_embedded::lookup_raw` in `dev` builds.
pub fn lookup_in(key: &str, lang: Language) -> Option<&'static str> {
    if let Some(func) = *EXTERNAL_LOOKUP {
        let mut out_ptr: *const u8 = std::ptr::null();
        let mut out_len: usize = 0;
        let ok = unsafe {
            func(
                lang.to_u8(),
                key.as_ptr(),
                key.len(),
                &mut out_ptr,
                &mut out_len,
            )
        };
        if ok && !out_ptr.is_null() {
            let bytes = unsafe { std::slice::from_raw_parts(out_ptr, out_len) };
            return std::str::from_utf8(bytes).ok();
        }
        return None;
    }

    #[cfg(all(debug_assertions, feature = "embedded-i18n"))]
    {
        i18n_embedded::lookup_raw(lang.to_u8(), key)
    }

    #[cfg(not(all(debug_assertions, feature = "embedded-i18n")))]
    {
        let _ = (key, lang);
        None
    }
}

/// Resolves a localization key (e.g. `common.cancel`) to the active language string.
pub fn lookup(key: &str) -> Option<&'static str> {
    lookup_in(key, current())
}

/// Returns the localized string for `key`, falling back to `key` itself if unknown.
pub fn t(key: &'static str) -> &'static str {
    lookup(key).unwrap_or(key)
}

/// Resolves `key` for borrowed `&str` values, returning `Cow::Borrowed` without allocation.
pub fn t_str(key: &str) -> Cow<'_, str> {
    match lookup(key) {
        Some(val) => Cow::Borrowed(val),
        None => Cow::Borrowed(key),
    }
}

/// Resolves `text` as a localization key for owned `String` values, returning `text` unchanged if not found.
pub fn t_owned(text: String) -> String {
    if let Some(val) = lookup(&text) {
        return val.to_string();
    }
    text
}

/// Formats a localized template string by substituting `{0}`, `{1}`, ... with `args`.
pub fn tf(key: &'static str, args: &[&str]) -> String {
    let mut out = t(key).to_string();
    for (i, arg) in args.iter().enumerate() {
        let placeholder = format!("{{{i}}}");
        out = out.replace(&placeholder, arg);
    }
    out
}

/// Returns the localized month name for a zero-based month `index` (`0..=11`), clamped at `11`.
pub fn calendar_month(index: usize) -> &'static str {
    const KEYS: [&str; 12] = [
        "calendar.month.0", "calendar.month.1", "calendar.month.2", "calendar.month.3",
        "calendar.month.4", "calendar.month.5", "calendar.month.6", "calendar.month.7",
        "calendar.month.8", "calendar.month.9", "calendar.month.10", "calendar.month.11",
    ];
    t(KEYS[index.min(11)])
}

/// Returns the seven localized short weekday headers starting from index `0` (Monday..Sunday).
pub fn calendar_weekdays() -> [&'static str; 7] {
    [
        t("calendar.weekday.0"),
        t("calendar.weekday.1"),
        t("calendar.weekday.2"),
        t("calendar.weekday.3"),
        t("calendar.weekday.4"),
        t("calendar.weekday.5"),
        t("calendar.weekday.6"),
    ]
}

/// Computes the Slavic/English plural category (`0` = one, `1` = few, `2` = many) for `count`.
fn plural_form(count: usize) -> usize {
    match current() {
        Language::En => if count == 1 { 0 } else { 2 },
        Language::Ru | Language::Be => {
            let mod100 = count % 100;
            let mod10 = count % 10;
            if (11..=14).contains(&mod100) {
                2
            } else if mod10 == 1 {
                0
            } else if (2..=4).contains(&mod10) {
                1
            } else {
                2
            }
        }
    }
}

/// Formats a localized pluralized item count label (e.g. `"1 item"` / `"3 items"`).
pub fn plural_items(count: usize) -> String {
    let key = match plural_form(count) {
        0 => "orders.items.one",
        1 => "orders.items.few",
        _ => "orders.items.many",
    };
    tf(key, &[&count.to_string()])
}

/// Formats a localized unread-notifications counter, or `"no new notifications"` when `count == 0`.
pub fn plural_unread(count: usize) -> String {
    if count == 0 {
        return t("notifications.no_new_notifications").to_string();
    }
    let key = match plural_form(count) {
        0 => "notifications.unread.one",
        1 => "notifications.unread.few",
        _ => "notifications.unread.many",
    };
    tf(key, &[&count.to_string()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_keys_across_all_languages() {
        assert_eq!(Language::from_str("ru"), Some(Language::Ru));
        assert_eq!(Language::from_str("be"), Some(Language::Be));
        assert_eq!(Language::from_str("en"), Some(Language::En));
        assert_eq!(Language::from_str("unknown"), None);

        assert!(verify_libraries());
        assert_eq!(lookup_in("common.cancel", Language::En), Some("Cancel"));
        assert_eq!(lookup_in("common.delete", Language::En), Some("Delete"));
        assert_eq!(lookup_in("common.cancel", Language::Ru), Some("Отмена"));
        assert_eq!(lookup_in("common.delete", Language::Ru), Some("Удалить"));
        assert_eq!(lookup_in("common.cancel", Language::Be), Some("Адмена"));
        assert_eq!(lookup_in("common.delete", Language::Be), Some("Выдаліць"));
        assert_eq!(lookup_in("unknown.key", Language::En), None);

        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(ct_eq(b"hello", b"hello"));
        assert!(!ct_eq(b"hello", b"world"));
    }
}
