//! First-run server initialization wizard models, validation, and error mapping.
//!
//! When connecting to an uninitialized Corevia backend, Corevia Client guides
//! the operator through a two-step setup wizard: creating the primary
//! administrator account (`SetupStep::Administrator`) and configuring initial
//! background task schedules (`SetupStep::Schedules`). This module provides
//! status parsing, strict client-side form validation, JSON payload builders,
//! and backend error-code localization.
//!
//! # Invariants
//! - Administrator usernames must be `3..=100` characters containing only ASCII
//!   alphanumerics, `.`, `_`, or `-`.
//! - Passwords must be `8..=128` characters and match `confirm_password`.
//! - Escalation time must be strictly later than payment reminder time, and
//!   outbox interval must be in `1..=3600` seconds.

use crate::scheduler::{format_time_parts, parse_time_parts};
use serde_json::{json, Value};

/// Active stage of the backend's initial setup wizard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupStep {
    /// Step 1: Create the initial protected administrator account.
    Administrator,
    /// Step 2: Configure initial backup, reminder, escalation, and outbox schedules.
    Schedules,
}

/// Current initialization state reported by the backend setup endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupStatus {
    /// Initial setup is already finished and normal login is active.
    Completed,
    /// Initial setup is required, starting at the indicated `SetupStep`.
    Required(SetupStep),
}

/// Structured error returned by setup endpoints, pairing a machine code with localized text.
#[derive(Debug, Clone)]
pub struct SetupApiError {
    /// Machine-readable backend error code (may be empty for generic failures).
    pub code: String,
    /// Localized or sanitized user-facing error message.
    pub message: String,
}

impl SetupApiError {
    /// Creates a new `SetupApiError` from any string-convertible `code` and `message`.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

/// Form inputs for creating the initial superuser administrator account.
#[derive(Debug, Clone, Default)]
pub struct SetupAdminInput {
    /// Desired administrator username (`3..=100` allowed ASCII characters).
    pub username: String,
    /// Optional given name (up to 100 characters).
    pub first_name: String,
    /// Optional family name (up to 100 characters).
    pub last_name: String,
    /// Password (`8..=128` characters).
    pub password: String,
    /// Password confirmation matching `password`.
    pub confirm_password: String,
}

/// Form inputs for configuring initial background task schedules during setup.
#[derive(Debug, Clone)]
pub struct SetupScheduleInput {
    /// Daily backup time in `HH:MM` format.
    pub backup_time: String,
    /// Daily payment reminder time in `HH:MM` format.
    pub payment_reminder_time: String,
    /// Daily overdue payment escalation time in `HH:MM` format.
    pub payment_escalation_time: String,
    /// Outbox worker polling interval in seconds (`1..=3600`).
    pub outbox_interval_seconds: String,
}

impl Default for SetupScheduleInput {
    fn default() -> Self {
        Self {
            backup_time: "03:00".to_string(),
            payment_reminder_time: "09:00".to_string(),
            payment_escalation_time: "11:00".to_string(),
            outbox_interval_seconds: "1".to_string(),
        }
    }
}

/// Returns `true` if `username` is non-empty and uses only ASCII alphanumerics, `.`, `_`, or `-`.
fn valid_username_chars(username: &str) -> bool {
    !username.is_empty()
        && username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Validates `SetupAdminInput` and builds the JSON payload for creating the initial administrator.
///
/// Enforces username presence, length (`3..=100`), allowed character set,
/// optional name length limits (`<= 100`), password length (`8..=128`), and
/// confirmation match before serializing.
pub fn build_setup_admin_payload(input: &SetupAdminInput) -> Result<Value, String> {
    let username = input.username.trim();
    let username_len = username.chars().count();
    if username.is_empty() {
        return Err(crate::i18n::t("users.enter_username").to_string());
    }
    if !(3..=100).contains(&username_len) {
        return Err(crate::i18n::t("common.username_must_be_between_3_and_100_characters").to_string());
    }
    if !valid_username_chars(username) {
        return Err(
            crate::i18n::t("setup.username_may_only_contain_latin_letters_digits_d")
                .to_string(),
        );
    }

    let first_name = input.first_name.trim();
    let last_name = input.last_name.trim();
    if first_name.chars().count() > 100 || last_name.chars().count() > 100 {
        return Err(crate::i18n::t("setup.first_or_last_name_cannot_exceed_100_characters").to_string());
    }

    let pass_len = input.password.chars().count();
    if input.password.is_empty() {
        return Err(crate::i18n::t("common.enter_password").to_string());
    }
    if !(8..=128).contains(&pass_len) {
        return Err(crate::i18n::t("setup.password_must_be_between_8_and_128_characters").to_string());
    }
    if input.confirm_password.is_empty() {
        return Err(crate::i18n::t("setup.confirm_password_3").to_string());
    }
    if input.password != input.confirm_password {
        return Err(crate::i18n::t("setup.passwords_do_not_match").to_string());
    }

    Ok(json!({
        "username": username,
        "firstName": first_name,
        "lastName": last_name,
        "password": input.password,
        "confirmPassword": input.confirm_password,
    }))
}

/// Validates `SetupScheduleInput` and builds the JSON payload for saving initial schedules.
///
/// Validates `HH:MM` format for all three daily schedules, ensures escalation
/// time is strictly later than reminder time, and validates `outbox_interval_seconds`
/// within `1..=3600`.
pub fn build_setup_schedule_payload(input: &SetupScheduleInput) -> Result<Value, String> {
    let Some((bh, bm)) = parse_time_parts(&input.backup_time) else {
        return Err(crate::i18n::t("setup.select_backup_time_in_hh_mm_format").to_string());
    };
    let Some((rh, rm)) = parse_time_parts(&input.payment_reminder_time) else {
        return Err(crate::i18n::t("setup.select_payment_reminder_time_in_hh_mm_format").to_string());
    };
    let Some((eh, em)) = parse_time_parts(&input.payment_escalation_time) else {
        return Err(crate::i18n::t("setup.select_overdue_escalation_time_in_hh_mm_format").to_string());
    };

    if (eh, em) <= (rh, rm) {
        return Err(crate::i18n::t("common.escalation_time_must_be_later_than_reminder_time").to_string());
    }

    let interval = input
        .outbox_interval_seconds
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|v| (1..=3600).contains(v))
        .ok_or_else(|| {
            crate::i18n::t("setup.queue_processing_interval_must_be_an_integer_bet").to_string()
        })?;

    Ok(json!({
        "backupTime": format_time_parts(bh, bm),
        "paymentReminderTime": format_time_parts(rh, rm),
        "paymentEscalationTime": format_time_parts(eh, em),
        "outboxIntervalSeconds": interval,
    }))
}

/// Maps a known backend setup error `code` to a localized static message, if recognized.
pub fn translate_setup_error_code(code: &str) -> Option<&'static str> {
    match code.trim() {
        "SETUP_ALREADY_COMPLETED" => Some(crate::i18n::t("setup.setup_is_already_completed")),
        "ADMINISTRATOR_ALREADY_CREATED" => {
            Some(crate::i18n::t("setup.superuser_is_already_created_continue_configurin"))
        }
        "PASSWORDS_DO_NOT_MATCH" => Some(crate::i18n::t("setup.passwords_do_not_match")),
        "SETUP_SESSION_EXPIRED" => Some(crate::i18n::t("setup.setup_session_expired")),
        "ESCALATION_AFTER_REMINDER" => {
            Some(crate::i18n::t("common.escalation_time_must_be_later_than_reminder_time"))
        }
        "USERNAME_REQUIRED" => Some(crate::i18n::t("users.enter_username")),
        "USERNAME_LENGTH" => Some(crate::i18n::t("common.username_must_be_between_3_and_100_characters")),
        "USERNAME_INVALID" => Some(
            crate::i18n::t("setup.username_may_only_contain_latin_letters_digits_d"),
        ),
        "PASSWORD_REQUIRED" => Some(crate::i18n::t("common.enter_password")),
        "PASSWORD_LENGTH" => Some(crate::i18n::t("setup.password_must_be_between_8_and_128_characters")),
        "CONFIRM_PASSWORD_REQUIRED" => Some(crate::i18n::t("setup.confirm_password_3")),
        "NAME_TOO_LONG" => Some(crate::i18n::t("setup.first_or_last_name_cannot_exceed_100_characters")),
        "BACKUP_TIME_REQUIRED" => Some(crate::i18n::t("setup.select_backup_time")),
        "PAYMENT_REMINDER_TIME_REQUIRED" => Some(crate::i18n::t("setup.select_payment_reminder_time")),
        "PAYMENT_ESCALATION_TIME_REQUIRED" => {
            Some(crate::i18n::t("setup.select_overdue_escalation_time"))
        }
        "OUTBOX_INTERVAL_REQUIRED" => Some(crate::i18n::t("setup.specify_queue_processing_interval")),
        "OUTBOX_INTERVAL_RANGE" => {
            Some(crate::i18n::t("setup.queue_processing_interval_must_be_between_1_and"))
        }
        "VALIDATION_FAILED" => Some(crate::i18n::t("setup.please_check_the_entered_fields")),
        _ => None,
    }
}

/// Parses a raw HTTP error response body from a setup endpoint into a localized `SetupApiError`.
///
/// Checks `code` (falling back to `message`) against `translate_setup_error_code`,
/// then falls back to any non-empty `message` field, and finally to a generic
/// localized failure message if the body is unparseable or empty.
pub fn parse_setup_error(body: &str) -> SetupApiError {
    if let Ok(json) = serde_json::from_str::<Value>(body) {
        let code = json
            .get("code")
            .and_then(Value::as_str)
            .or_else(|| json.get("message").and_then(Value::as_str))
            .unwrap_or("")
            .trim()
            .to_string();

        if let Some(translated) = translate_setup_error_code(&code) {
            return SetupApiError::new(code, translated);
        }

        if let Some(msg) = json
            .get("message")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return SetupApiError::new(code, msg.trim_end_matches('.'));
        }
    }

    SetupApiError::new("", crate::i18n::t("setup.request_failed_please_try_again"))
}

/// Parses the backend's setup status JSON response into `SetupStatus`.
///
/// Requires a boolean `"required"` field. When `true`, maps `"step": "schedules"`
/// to `SetupStep::Schedules` and defaults any other step value to
/// `SetupStep::Administrator`.
pub fn parse_setup_status(value: &Value) -> Result<SetupStatus, String> {
    let required = value
        .get("required")
        .and_then(Value::as_bool)
        .ok_or_else(|| crate::i18n::t("setup.server_returned_an_invalid_setup_status").to_string())?;

    if !required {
        return Ok(SetupStatus::Completed);
    }

    let step = match value
        .get("step")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("schedules") => SetupStep::Schedules,
        _ => SetupStep::Administrator,
    };

    Ok(SetupStatus::Required(step))
}
