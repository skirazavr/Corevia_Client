//! GUI localization bridge re-exporting `corevia_core::i18n` and wrapping `iced::widget::text`.
//!
//! Ensures all `text("domain.key")` calls in views automatically resolve dot-notation keys
//! against the active language (`EN` / `RU` / `BE`) loaded from `corevia-core`.

pub use corevia_core::i18n::*;

/// Drop-in replacement for `iced::widget::text` that resolves localization keys
/// (e.g. `"common.cancel"`) into the active `Language`.
pub fn text<'a>(content: impl iced::widget::text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    let frag = content.into_fragment();
    iced::widget::text(t_owned(frag.into_owned()))
}
