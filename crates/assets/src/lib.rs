//! External binary assets library (`assets.dll` / `assets.so` / `assets.dylib`).
//!
//! Stores runtime UI icons (`app_dark.png`, `app_light.png`) and audio chimes
//! (`notification.mp3`, `chat_message.mp3`) outside the main executable, exporting a stable
//! zero-copy C ABI (`corevia_asset_lookup`) returning `'static` slices.

const ICON_DARK_PNG: &[u8] = include_bytes!("../../gui/assets/icons/app_dark.png");
const ICON_LIGHT_PNG: &[u8] = include_bytes!("../../gui/assets/icons/app_light.png");
const NOTIFICATION_MP3: &[u8] = include_bytes!("../../gui/assets/sounds/notification.mp3");
const CHAT_MESSAGE_MP3: &[u8] = include_bytes!("../../gui/assets/sounds/chat_message.mp3");
const FONT_LIGHT_TTF: &[u8] = include_bytes!("../../gui/assets/fonts/Merriweather-Light.ttf");
const FONT_LIGHT_ITALIC_TTF: &[u8] = include_bytes!("../../gui/assets/fonts/Merriweather-LightItalic.ttf");
const FONT_REGULAR_TTF: &[u8] = include_bytes!("../../gui/assets/fonts/Merriweather-Regular.ttf");
const FONT_ITALIC_TTF: &[u8] = include_bytes!("../../gui/assets/fonts/Merriweather-Italic.ttf");
const FONT_MEDIUM_TTF: &[u8] = include_bytes!("../../gui/assets/fonts/Merriweather-Medium.ttf");
const FONT_MEDIUM_ITALIC_TTF: &[u8] = include_bytes!("../../gui/assets/fonts/Merriweather-MediumItalic.ttf");
const FONT_SEMIBOLD_TTF: &[u8] = include_bytes!("../../gui/assets/fonts/Merriweather-SemiBold.ttf");
const FONT_SEMIBOLD_ITALIC_TTF: &[u8] = include_bytes!("../../gui/assets/fonts/Merriweather-SemiBoldItalic.ttf");
const FONT_BOLD_TTF: &[u8] = include_bytes!("../../gui/assets/fonts/Merriweather-Bold.ttf");
const FONT_BOLD_ITALIC_TTF: &[u8] = include_bytes!("../../gui/assets/fonts/Merriweather-BoldItalic.ttf");

/// Looks up a static binary asset by its canonical key.
pub fn lookup(key: &str) -> Option<&'static [u8]> {
    match key {
        "icon_dark_png" => Some(ICON_DARK_PNG),
        "icon_light_png" => Some(ICON_LIGHT_PNG),
        "notification_mp3" => Some(NOTIFICATION_MP3),
        "chat_message_mp3" => Some(CHAT_MESSAGE_MP3),
        "font_light_ttf" => Some(FONT_LIGHT_TTF),
        "font_light_italic_ttf" => Some(FONT_LIGHT_ITALIC_TTF),
        "font_regular_ttf" => Some(FONT_REGULAR_TTF),
        "font_italic_ttf" => Some(FONT_ITALIC_TTF),
        "font_medium_ttf" => Some(FONT_MEDIUM_TTF),
        "font_medium_italic_ttf" => Some(FONT_MEDIUM_ITALIC_TTF),
        "font_semibold_ttf" => Some(FONT_SEMIBOLD_TTF),
        "font_semibold_italic_ttf" => Some(FONT_SEMIBOLD_ITALIC_TTF),
        "font_bold_ttf" => Some(FONT_BOLD_TTF),
        "font_bold_italic_ttf" => Some(FONT_BOLD_ITALIC_TTF),
        _ => None,
    }
}

/// C-ABI entry point resolved dynamically by `corevia-core::assets`.
///
/// # Safety
/// `key_ptr` must point to `key_len` valid UTF-8 bytes; `out_ptr` and `out_len` must be valid
/// writable pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn corevia_asset_lookup(
    key_ptr: *const u8,
    key_len: usize,
    out_ptr: *mut *const u8,
    out_len: *mut usize,
) -> bool {
    if key_ptr.is_null() || out_ptr.is_null() || out_len.is_null() {
        return false;
    }
    let key_bytes = unsafe { std::slice::from_raw_parts(key_ptr, key_len) };
    let Ok(key) = std::str::from_utf8(key_bytes) else {
        return false;
    };
    if let Some(bytes) = lookup(key) {
        unsafe {
            *out_ptr = bytes.as_ptr();
            *out_len = bytes.len();
        }
        true
    } else {
        false
    }
}
