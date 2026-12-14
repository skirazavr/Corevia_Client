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

use crate::cvp::{normalize_sha256_hex, CvpArchive};
use std::borrow::Cow;
use std::collections::HashMap;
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

/// Build-time expected SHA-256 hex digest of `i18n.cvp`.
static EXPECTED_SHA256: OnceLock<String> = OnceLock::new();

/// Registers the expected SHA-256 hex digest of `i18n.cvp`.
pub fn set_expected_sha256(digest: Option<&str>) {
    if let Some(hex) = normalize_sha256_hex(digest) {
        let _ = EXPECTED_SHA256.set(hex);
    }
}

type I18nMap = HashMap<&'static str, (&'static str, &'static str, &'static str)>;

fn read_str(buf: &[u8], cursor: &mut usize) -> Option<&'static str> {
    if *cursor + 2 > buf.len() {
        return None;
    }
    let len = u16::from_le_bytes([buf[*cursor], buf[*cursor + 1]]) as usize;
    *cursor += 2;
    if *cursor + len > buf.len() {
        return None;
    }
    let s = std::str::from_utf8(&buf[*cursor..*cursor + len]).ok()?;
    *cursor += len;
    Some(Box::leak(s.to_owned().into_boxed_str()))
}

fn parse_i18n_table(bytes: &[u8]) -> Option<I18nMap> {
    if bytes.len() < 4 {
        return None;
    }
    let count = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let mut cursor = 4usize;
    let mut map = HashMap::with_capacity(count);
    for _ in 0..count {
        let k = read_str(bytes, &mut cursor)?;
        let en = read_str(bytes, &mut cursor)?;
        let ru = read_str(bytes, &mut cursor)?;
        let be = read_str(bytes, &mut cursor)?;
        map.insert(k, (en, ru, be));
    }
    Some(map)
}

static EXTERNAL_I18N: LazyLock<Option<I18nMap>> = LazyLock::new(|| {
    let allow_unsigned = cfg!(all(debug_assertions, feature = "embedded-i18n"));
    let archive = CvpArchive::load_verified(
        "i18n",
        EXPECTED_SHA256.get().map(String::as_str),
        allow_unsigned,
    )?;
    let table_bytes = archive.get_vec("i18n_table")?;
    parse_i18n_table(&table_bytes)
});

/// Verifies that runtime localization (`i18n.cvp`) is available and passes SHA-256 verification.
pub fn verify_libraries() -> bool {
    if EXTERNAL_I18N.is_some() {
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
pub fn lookup_in(key: &str, lang: Language) -> Option<&'static str> {
    if let Some(map) = EXTERNAL_I18N.as_ref() {
        let &(en, ru, be) = map.get(key)?;
        return Some(match lang {
            Language::Ru => ru,
            Language::Be => be,
            Language::En => en,
        });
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
    use crate::cvp::{ct_eq_bytes as ct_eq, sha256_hex};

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
