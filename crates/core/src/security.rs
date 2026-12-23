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

/// Overwrites every byte in `buf` with zeroes using volatile writes and a compiler fence
/// so the optimizer cannot elide secret scrubbing.
pub fn zeroize_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        // SAFETY: `b` is a valid, aligned, mutable reference within `buf`.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

/// Volatile-zeroes the underlying UTF-8 bytes of `secret` and clears its length to `0`.
pub fn zeroize_string(secret: &mut String) {
    // SAFETY: We immediately call `secret.clear()`, so setting bytes to 0 (valid ASCII)
    // and truncating to length 0 preserves UTF-8 invariants.
    let bytes = unsafe { secret.as_bytes_mut() };
    zeroize_bytes(bytes);
    secret.clear();
}

/// Heap string wrapper that redacts `Debug` output and volatile-zeroes its buffer on `Drop`.
#[derive(Clone, Default)]
pub struct SecretString(String);

impl SecretString {
    /// Wraps a `String` as a zeroize-on-drop secret.
    pub fn new(value: String) -> Self {
        Self(value)
    }

    /// Exposes the inner secret slice for immediate use.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Scrubs and empties the inner buffer immediately.
    pub fn clear(&mut self) {
        zeroize_string(&mut self.0);
    }
}

impl std::fmt::Debug for SecretString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretString(***)")
    }
}

impl Drop for SecretString {
    fn drop(&mut self) {
        zeroize_string(&mut self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeroizes_string_and_redacts_debug() {
        let mut s = String::from("super-secret-token");
        zeroize_string(&mut s);
        assert!(s.is_empty());

        let sec = SecretString::new("api-key-123".to_string());
        assert_eq!(sec.expose(), "api-key-123");
        assert_eq!(format!("{sec:?}"), "SecretString(***)");
    }
}
