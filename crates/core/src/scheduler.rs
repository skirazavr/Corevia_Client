use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemTaskSettings {
    pub backup_time: String,
    pub payment_reminder_time: String,
    pub payment_escalation_time: String,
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
    pub fn normalized(&self) -> Self {
        Self {
            backup_time: normalize_time(&self.backup_time),
            payment_reminder_time: normalize_time(&self.payment_reminder_time),
            payment_escalation_time: normalize_time(&self.payment_escalation_time),
            outbox_interval_seconds: self.outbox_interval_seconds.clamp(1, 3600),
        }
    }
}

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

pub fn format_time_parts(hour: u32, minute: u32) -> String {
    format!("{:02}:{:02}", hour % 24, minute % 60)
}

pub fn normalize_time(value: &str) -> String {
    parse_time_parts(value)
        .map(|(h, m)| format_time_parts(h, m))
        .unwrap_or_default()
}

pub fn step_time_str(value: &str, delta_minutes: i32) -> String {
    let (h, m) = parse_time_parts(value).unwrap_or((0, 0));
    let total = (h as i32 * 60 + m as i32 + delta_minutes).rem_euclid(24 * 60);
    format_time_parts((total / 60) as u32, (total % 60) as u32)
}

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
