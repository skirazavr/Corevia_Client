use crate::scheduler::{format_time_parts, parse_time_parts};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupStep {
    Administrator,
    Schedules,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupStatus {
    Completed,
    Required(SetupStep),
}

#[derive(Debug, Clone)]
pub struct SetupApiError {
    pub code: String,
    pub message: String,
}

impl SetupApiError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SetupAdminInput {
    pub username: String,
    pub first_name: String,
    pub last_name: String,
    pub password: String,
    pub confirm_password: String,
}

#[derive(Debug, Clone)]
pub struct SetupScheduleInput {
    pub backup_time: String,
    pub payment_reminder_time: String,
    pub payment_escalation_time: String,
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

fn valid_username_chars(username: &str) -> bool {
    !username.is_empty()
        && username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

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
