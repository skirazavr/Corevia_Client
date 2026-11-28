//! Background task schedule configuration, time-of-day math, and validation.
//!
//! This module supports the admin Scheduler settings view in Corevia Client. It
//! defines `SystemTaskSettings` (serialized as camelCase JSON matching the
//! backend API), strict `HH:MM` time parsing/formatting/stepping helpers, and
//! aggregated form validation via `validate_settings`.
//!
//! # Invariants
//! - All scheduled times use 24-hour `HH:MM` format (`00..=23` hours, `00..=59`
//!   minutes).
//! - Payment overdue escalation time must be strictly later than the payment
//!   reminder time.
//! - Outbox polling interval is bounded to `1..=3600` seconds.

use serde::{Deserialize, Serialize};

/// Admin-configurable daily execution times and outbox polling interval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemTaskSettings {
    /// Daily database backup time in `HH:MM` 24-hour format.
    pub backup_time: String,
    /// Daily upcoming/due payment reminder time in `HH:MM` 24-hour format.
    pub payment_reminder_time: String,
    /// Daily overdue payment escalation time in `HH:MM` 24-hour format.
    pub payment_escalation_time: String,
    /// Polling interval in seconds (`1..=3600`) for the transactional outbox worker.
    pub outbox_interval_seconds: i32,
}

impl Default for SystemTaskSettings {
    fn default() -> Self {
        Self {
            backup_time: "03:00".to_string(),
            payment_reminder_time: "09:00".to_string(),
            payment_escalation_time: "11:00".to_string(),
            outbox_interval_seconds: 1,
        }
    }
}

impl SystemTaskSettings {
    /// Returns a copy with all time fields normalized to `HH:MM` and the interval clamped to `1..=3600`.
    pub fn normalized(&self) -> Self {
        Self {
            backup_time: normalize_time(&self.backup_time),
            payment_reminder_time: normalize_time(&self.payment_reminder_time),
            payment_escalation_time: normalize_time(&self.payment_escalation_time),
            outbox_interval_seconds: self.outbox_interval_seconds.clamp(1, 3600),
        }
    }
}

/// Parses an `HH:MM` (or `HH:MM:SS`) string into `(hour, minute)` if valid.
///
/// Requires a two-digit hour in `0..=23` and at least two digits for minutes in
/// `0..=59`. Any trailing seconds component is ignored.
pub fn parse_time_parts(value: &str) -> Option<(u32, u32)> {
    let trimmed = value.trim();
    let mut parts = trimmed.split(':');
    let h_str = parts.next()?;
    let m_str = parts.next()?;

    if h_str.len() != 2 || m_str.len() < 2 {
        return None;
    }

    let hour: u32 = h_str.parse().ok()?;
    let minute: u32 = m_str.get(0..2)?.parse().ok()?;

    if hour <= 23 && minute <= 59 {
        Some((hour, minute))
    } else {
        None
    }
}

/// Formats `(hour, minute)` modulo 24h/60m as a zero-padded `HH:MM` string.
pub fn format_time_parts(hour: u32, minute: u32) -> String {
    format!("{:02}:{:02}", hour % 24, minute % 60)
}

/// Normalizes a time string to `HH:MM`, returning an empty string if parsing fails.
pub fn normalize_time(value: &str) -> String {
    parse_time_parts(value)
        .map(|(h, m)| format_time_parts(h, m))
        .unwrap_or_default()
}

/// Shifts a `HH:MM` string by `delta_minutes` with wrap-around across midnight (`1440` minutes).
///
/// Unparseable inputs start from `00:00` before applying `delta_minutes`.
pub fn step_time_str(value: &str, delta_minutes: i32) -> String {
    let (h, m) = parse_time_parts(value).unwrap_or((0, 0));
    let total = (h as i32 * 60 + m as i32 + delta_minutes).rem_euclid(24 * 60);
    format_time_parts((total / 60) as u32, (total % 60) as u32)
}

/// Validates all scheduler form inputs and returns a normalized `SystemTaskSettings`.
///
/// Collects all validation failures (invalid `HH:MM` values, escalation time not
/// strictly after reminder time, and outbox interval outside `1..=3600`) and
/// joins them with `"; "` into a single localized error message.
pub fn validate_settings(
    backup_time: &str,
    reminder_time: &str,
    escalation_time: &str,
    outbox_interval_raw: &str,
) -> Result<SystemTaskSettings, String> {
    let mut errors = Vec::new();

    let backup = parse_time_parts(backup_time);
    if backup.is_none() {
        errors.push(crate::i18n::t("scheduler.specify_backup_time_hh_mm"));
    }

    let reminder = parse_time_parts(reminder_time);
    if reminder.is_none() {
        errors.push(crate::i18n::t("scheduler.specify_payment_reminder_time_hh_mm"));
    }

    let escalation = parse_time_parts(escalation_time);
    if escalation.is_none() {
        errors.push(crate::i18n::t("scheduler.specify_payment_escalation_time_hh_mm"));
    }

    if let (Some((rh, rm)), Some((eh, em))) = (reminder, escalation)
        && (eh, em) <= (rh, rm) {
            errors.push(crate::i18n::t("common.escalation_time_must_be_later_than_reminder_time"));
        }

    let interval = outbox_interval_raw.trim().parse::<i32>().ok();
    match interval {
        Some(v) if (1..=3600).contains(&v) => {}
        _ => errors.push(crate::i18n::t("scheduler.outbox_interval_must_be_an_integer_between_1_and")),
    }

    if !errors.is_empty() {
        return Err(errors.join("; "));
    }

    let (bh, bm) = backup.unwrap();
    let (rh, rm) = reminder.unwrap();
    let (eh, em) = escalation.unwrap();

    Ok(SystemTaskSettings {
        backup_time: format_time_parts(bh, bm),
        payment_reminder_time: format_time_parts(rh, rm),
        payment_escalation_time: format_time_parts(eh, em),
        outbox_interval_seconds: interval.unwrap(),
    })
}
