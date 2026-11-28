//! Password strength scoring and localized feedback helpers.
//!
//! This module provides client-side password quality heuristics used in the
//! profile password-change form, user creation modal, and initial setup wizard
//! of Corevia Client.
//!
//! # Invariants
//! - `password_strength` returns `0` only for an empty password and `1..=5`
//!   for any non-empty password.

/// Evaluates `password` on a `0..=5` strength scale based on length and character diversity.
///
/// Returns `0` for an empty string. For non-empty passwords, awards up to 5
/// points—one each for length `>= 12`, length `>= 16`, mixed lowercase and
/// uppercase letters, ASCII digits, and non-alphanumeric symbols—with a minimum
/// score of `1`.
pub fn password_strength(password: &str) -> u8 {
    if password.is_empty() {
        return 0;
    }

    let length = password.chars().count();
    let mut score = 0u8;

    if length >= 12 {
        score += 1;
    }
    if length >= 16 {
        score += 1;
    }
    if password.chars().any(char::is_lowercase) && password.chars().any(char::is_uppercase) {
        score += 1;
    }
    if password.chars().any(|c| c.is_ascii_digit()) {
        score += 1;
    }
    if password.chars().any(|c| !c.is_alphanumeric()) {
        score += 1;
    }

    score.max(1)
}

/// Maps a `password_strength` score (`0..=5`) to its localized descriptive label.
pub fn password_strength_text(score: u8) -> &'static str {
    match score {
        0 => crate::i18n::t("profile.enter_new_password"),
        1 => crate::i18n::t("security.very_weak_password"),
        2 => crate::i18n::t("security.weak_password"),
        3 => crate::i18n::t("security.medium_password"),
        4 => crate::i18n::t("security.good_password"),
        _ => crate::i18n::t("security.strong_password"),
    }
}
