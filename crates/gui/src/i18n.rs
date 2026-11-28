pub use corevia_core::i18n::*;

/// Drop-in replacement for `iced::widget::text` that resolves localization keys
/// (e.g. `"common.cancel"`) into the active [`Language`].
pub fn text<'a>(content: impl iced::widget::text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    let frag = content.into_fragment();
    iced::widget::text(t_owned(frag.into_owned()))
}
