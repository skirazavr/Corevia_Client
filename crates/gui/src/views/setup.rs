//! Redesigned 5-step first-run onboarding wizard and setup notice for Corevia Client.
//!
//! Supports both live server initialization and zero-touch `--preview-setup` preview mode
//! (so the full wizard can be inspected without wiping PostgreSQL):
//! 1. **Workspace** (`WizardStage::Welcome`) — language (EN/RU/BE), theme (Dark/Light/Auto),
//!    and server URL.
//! 2. **Administrator** (`WizardStage::Administrator`) — superuser credentials with a live
//!    4-level password strength meter and strong password generator.
//! 3. **Company & Currency** (`WizardStage::Company`) — optional primary company details,
//!    base currency (`BYN`/`RUB`/`EUR`/`USD`), and exchange rate source (`NBRB`/`CBR`/`ECB`).
//! 4. **Schedules** (`WizardStage::Schedules`) — one-click presets (Office 9–18, Night, Fast)
//!    plus fine-grained time steppers for backup, reminders, escalation, and outbox polling.
//! 5. **Modules & Launch** (`WizardStage::Modules`) — optional CRM module toggles (Leads,
//!    Quotes, AI Assistant, Webhooks) and final configuration summary.

use crate::components::controls::{
    action_button, app_scroll, brand_wordmark, divider, form_field, ButtonKind,
};
use crate::i18n::text;
use crate::theme::{
    faded, label, rgb, rgba, ThemeMode, FONT_BOLD, FONT_ITALIC, FONT_MEDIUM, FONT_SEMIBOLD,
};
use crate::Message;
use corevia_core::i18n::Language;
use corevia_core::scheduler::step_time_str;
use corevia_core::season::{Season, SeasonMode};
use corevia_core::setup::{SetupAdminInput, SetupScheduleInput, SetupStep};
use iced::alignment::Vertical;
use iced::animation::Easing;
use iced::widget::{button, column, container, row, space};
use iced::{Animation, Background, Border, Color, Element, Length, Padding, Shadow, Size, Vector};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Five visual stages of the redesigned setup wizard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WizardStage {
    Welcome = 0,
    Administrator = 1,
    Company = 2,
    Schedules = 3,
    Modules = 4,
}

impl WizardStage {
    pub const ALL: [WizardStage; 5] = [
        WizardStage::Welcome,
        WizardStage::Administrator,
        WizardStage::Company,
        WizardStage::Schedules,
        WizardStage::Modules,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    fn label_key(self) -> &'static str {
        match self {
            WizardStage::Welcome => "setup.step_welcome",
            WizardStage::Administrator => "setup.step_admin",
            WizardStage::Company => "setup.step_company",
            WizardStage::Schedules => "setup.step_schedules",
            WizardStage::Modules => "setup.step_modules",
        }
    }
}

/// Identifies editable inputs on Step 2 (Administrator creation) of the setup wizard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupAdminField {
    Username,
    FirstName,
    LastName,
    Password,
    ConfirmPassword,
}

/// Identifies editable inputs on Step 3 (Company & Currency).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupCompanyField {
    Name,
    VatId,
    Country,
}

/// Identifies editable inputs on Step 4 (Task schedules) of the setup wizard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupScheduleField {
    BackupTime,
    PaymentReminderTime,
    PaymentEscalationTime,
    OutboxIntervalSeconds,
}

/// One-click schedule presets for Step 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchedulePreset {
    Office,
    Night,
    Fast,
}

/// Optional workspace company + currency preferences collected on Step 3.
#[derive(Debug, Clone)]
pub struct SetupCompanyInput {
    pub name: String,
    pub vat_id: String,
    pub country: String,
    pub base_currency: String,
    pub rate_source: String,
}

impl Default for SetupCompanyInput {
    fn default() -> Self {
        Self {
            name: String::new(),
            vat_id: String::new(),
            country: String::new(),
            base_currency: "BYN".to_string(),
            rate_source: "NBRB".to_string(),
        }
    }
}

/// Optional CRM module toggles collected on Step 5.
#[derive(Debug, Clone)]
pub struct SetupModulesInput {
    pub leads: bool,
    pub quotes: bool,
    pub ai: bool,
    pub webhooks: bool,
}

impl Default for SetupModulesInput {
    fn default() -> Self {
        Self {
            leads: true,
            quotes: true,
            ai: true,
            webhooks: true,
        }
    }
}

fn anim(ms: u64) -> Animation<bool> {
    crate::components::animation::anim_out(false, ms)
}

/// State container for the initial setup notice modal and redesigned 5-step wizard.
pub struct Setup {
    pub required: bool,
    pub preview_mode: bool,
    pub step: SetupStep,
    pub stage: WizardStage,
    pub checking: bool,

    pub notice_open: bool,
    notice_anim: Animation<bool>,

    pub wizard_open: bool,
    wizard_anim: Animation<bool>,

    stage_anim: Animation<f32>,
    stage_fade_anim: Animation<bool>,
    season_picker_anim: Animation<bool>,
    pub active_schedule_preset: Option<SchedulePreset>,

    pub server_url_input: String,

    pub admin_form: SetupAdminInput,
    pub show_passwords: bool,
    pub admin_busy: bool,
    pub admin_error: String,
    pub admin_created: bool,

    pub company_form: SetupCompanyInput,

    pub schedule_form: SetupScheduleInput,
    pub schedule_busy: bool,
    pub schedule_error: String,
    pub session_expired: bool,

    pub modules_form: SetupModulesInput,
}

impl Setup {
    pub fn new() -> Self {
        Self {
            required: false,
            preview_mode: false,
            step: SetupStep::Administrator,
            stage: WizardStage::Welcome,
            checking: false,

            notice_open: false,
            notice_anim: anim(260),

            wizard_open: false,
            wizard_anim: anim(280),

            stage_anim: Animation::new(0.0_f32)
                .easing(Easing::EaseInOutCubic)
                .duration(Duration::from_millis(280)),
            stage_fade_anim: Animation::new(true)
                .easing(Easing::EaseOutCubic)
                .duration(Duration::from_millis(220)),
            season_picker_anim: anim(240),
            active_schedule_preset: Some(SchedulePreset::Office),

            server_url_input: "http://localhost:8080".to_string(),

            admin_form: SetupAdminInput::default(),
            show_passwords: false,
            admin_busy: false,
            admin_error: String::new(),
            admin_created: false,

            company_form: SetupCompanyInput::default(),

            schedule_form: SetupScheduleInput::default(),
            schedule_busy: false,
            schedule_error: String::new(),
            session_expired: false,

            modules_form: SetupModulesInput::default(),
        }
    }

    /// Switches to `stage` with smooth progress-line and content fade-in animations.
    pub fn go_to_stage(&mut self, stage: WizardStage, now: Instant) {
        if self.stage == stage {
            return;
        }
        self.stage = stage;
        self.stage_anim.go_mut(stage.index() as f32, now);
        self.stage_fade_anim = Animation::new(false)
            .easing(Easing::EaseOutCubic)
            .duration(Duration::from_millis(220));
        self.stage_fade_anim.go_mut(true, now);
    }

    /// Animates the manual seasonal theme picker dropdown open or closed.
    pub fn sync_season_picker(&mut self, manual_open: bool, now: Instant) {
        self.season_picker_anim.go_mut(manual_open, now);
    }

    /// Launches the 5-step setup wizard in non-destructive preview mode (`--preview-setup`).
    pub fn open_preview(&mut self, server_url: String, now: Instant) {
        self.preview_mode = true;
        self.required = true;
        self.checking = false;
        self.server_url_input = server_url;
        self.stage = WizardStage::Welcome;
        self.stage_anim = Animation::new(0.0_f32)
            .easing(Easing::EaseInOutCubic)
            .duration(Duration::from_millis(280));
        self.stage_fade_anim = Animation::new(true)
            .easing(Easing::EaseOutCubic)
            .duration(Duration::from_millis(220));
        self.notice_open = false;
        self.notice_anim.go_mut(false, now);
        self.wizard_open = true;
        self.wizard_anim.go_mut(true, now);
    }

    pub fn mark_required(&mut self, step: SetupStep, now: Instant) {
        if self.preview_mode {
            return;
        }
        self.checking = false;
        self.required = true;
        self.step = step;
        if step == SetupStep::Schedules {
            self.admin_created = true;
            if matches!(self.stage, WizardStage::Welcome | WizardStage::Administrator) {
                self.stage = WizardStage::Company;
            }
        }
        if !self.wizard_open {
            self.notice_open = true;
            self.notice_anim.go_mut(true, now);
        }
    }

    pub fn mark_completed(&mut self, now: Instant) {
        self.checking = false;
        self.required = false;
        self.preview_mode = false;
        self.notice_open = false;
        self.wizard_open = false;
        self.notice_anim.go_mut(false, now);
        self.wizard_anim.go_mut(false, now);
        self.admin_form = SetupAdminInput::default();
        self.admin_error.clear();
        self.schedule_error.clear();
        self.session_expired = false;
    }

    pub fn enter_wizard(&mut self, now: Instant) {
        self.notice_open = false;
        self.notice_anim.go_mut(false, now);
        self.wizard_open = true;
        self.wizard_anim.go_mut(true, now);
        self.stage = match self.step {
            SetupStep::Administrator => WizardStage::Welcome,
            SetupStep::Schedules => WizardStage::Company,
        };
        self.admin_error.clear();
        self.schedule_error.clear();
        self.session_expired = false;
    }

    pub fn exit_wizard_to_notice(&mut self, now: Instant) {
        self.wizard_open = false;
        self.wizard_anim.go_mut(false, now);
        if self.required && !self.preview_mode {
            self.notice_open = true;
            self.notice_anim.go_mut(true, now);
        } else {
            self.preview_mode = false;
            self.required = false;
        }
    }

    pub fn dismiss_to_login(&mut self, now: Instant) {
        self.notice_open = false;
        self.wizard_open = false;
        self.preview_mode = false;
        self.notice_anim.go_mut(false, now);
        self.wizard_anim.go_mut(false, now);
    }

    pub fn advance_to_schedules(&mut self, now: Instant) {
        self.step = SetupStep::Schedules;
        self.admin_created = true;
        self.go_to_stage(WizardStage::Company, now);
        self.admin_busy = false;
        self.admin_error.clear();
        self.admin_form.password.clear();
        self.admin_form.confirm_password.clear();
        self.schedule_error.clear();
        self.session_expired = false;
    }

    pub fn set_admin_field(&mut self, field: SetupAdminField, value: String) {
        let take = |n: usize| value.chars().take(n).collect::<String>();
        match field {
            SetupAdminField::Username => self.admin_form.username = take(100),
            SetupAdminField::FirstName => self.admin_form.first_name = take(100),
            SetupAdminField::LastName => self.admin_form.last_name = take(100),
            SetupAdminField::Password => self.admin_form.password = take(128),
            SetupAdminField::ConfirmPassword => self.admin_form.confirm_password = take(128),
        }
        self.admin_error.clear();
    }

    pub fn generate_strong_password(&mut self) {
        const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
        const LOWER: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
        const DIGITS: &[u8] = b"23456789";
        const SYMBOLS: &[u8] = b"!@#$%^&*-_+=";
        const ALL: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%^&*-_+=";

        let mut seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15);
        let mut next = || -> usize {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as usize
        };

        let mut chars = Vec::with_capacity(16);
        chars.push(UPPER[next() % UPPER.len()] as char);
        chars.push(LOWER[next() % LOWER.len()] as char);
        chars.push(DIGITS[next() % DIGITS.len()] as char);
        chars.push(SYMBOLS[next() % SYMBOLS.len()] as char);
        for _ in 0..12 {
            chars.push(ALL[next() % ALL.len()] as char);
        }
        // Fisher-Yates shuffle
        for i in (1..chars.len()).rev() {
            let j = next() % (i + 1);
            chars.swap(i, j);
        }

        let pw: String = chars.into_iter().collect();
        self.admin_form.password = pw.clone();
        self.admin_form.confirm_password = pw;
        self.show_passwords = true;
        self.admin_error.clear();
    }

    pub fn set_company_field(&mut self, field: SetupCompanyField, value: String) {
        let take = |n: usize| value.chars().take(n).collect::<String>();
        match field {
            SetupCompanyField::Name => self.company_form.name = take(120),
            SetupCompanyField::VatId => self.company_form.vat_id = take(60),
            SetupCompanyField::Country => self.company_form.country = take(80),
        }
    }

    pub fn apply_schedule_preset(&mut self, preset: SchedulePreset) {
        self.active_schedule_preset = Some(preset);
        let (b, r, e, o) = match preset {
            SchedulePreset::Office => ("03:00", "09:00", "11:00", "1"),
            SchedulePreset::Night => ("02:00", "10:00", "14:00", "5"),
            SchedulePreset::Fast => ("04:00", "08:30", "10:30", "1"),
        };
        self.schedule_form.backup_time = b.to_string();
        self.schedule_form.payment_reminder_time = r.to_string();
        self.schedule_form.payment_escalation_time = e.to_string();
        self.schedule_form.outbox_interval_seconds = o.to_string();
        self.schedule_error.clear();
    }

    pub fn set_schedule_field(&mut self, field: SetupScheduleField, value: String) {
        match field {
            SetupScheduleField::BackupTime => {
                self.schedule_form.backup_time = value.chars().take(5).collect();
            }
            SetupScheduleField::PaymentReminderTime => {
                self.schedule_form.payment_reminder_time = value.chars().take(5).collect();
            }
            SetupScheduleField::PaymentEscalationTime => {
                self.schedule_form.payment_escalation_time = value.chars().take(5).collect();
            }
            SetupScheduleField::OutboxIntervalSeconds => {
                self.schedule_form.outbox_interval_seconds = value
                    .chars()
                    .filter(|c| c.is_ascii_digit())
                    .take(4)
                    .collect();
            }
        }
        self.schedule_error.clear();
    }

    pub fn step_schedule_time(&mut self, field: SetupScheduleField, delta_minutes: i32) {
        match field {
            SetupScheduleField::BackupTime => {
                self.schedule_form.backup_time =
                    step_time_str(&self.schedule_form.backup_time, delta_minutes);
            }
            SetupScheduleField::PaymentReminderTime => {
                self.schedule_form.payment_reminder_time =
                    step_time_str(&self.schedule_form.payment_reminder_time, delta_minutes);
            }
            SetupScheduleField::PaymentEscalationTime => {
                self.schedule_form.payment_escalation_time =
                    step_time_str(&self.schedule_form.payment_escalation_time, delta_minutes);
            }
            SetupScheduleField::OutboxIntervalSeconds => {
                let current = self
                    .schedule_form
                    .outbox_interval_seconds
                    .trim()
                    .parse::<i32>()
                    .unwrap_or(1);
                let next = (current + delta_minutes).clamp(1, 3600);
                self.schedule_form.outbox_interval_seconds = next.to_string();
            }
        }
        self.schedule_error.clear();
    }

    pub fn notice_visible(&self, now: Instant) -> bool {
        self.notice_open || self.notice_anim.interpolate(0.0, 1.0, now) > 0.001
    }

    pub fn wizard_visible(&self, now: Instant) -> bool {
        self.wizard_open || self.wizard_anim.interpolate(0.0, 1.0, now) > 0.001
    }

    pub fn active(&self, now: Instant) -> bool {
        self.notice_visible(now) || self.wizard_visible(now)
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.notice_anim.is_animating(now)
            || self.wizard_anim.is_animating(now)
            || self.stage_anim.is_animating(now)
            || self.stage_fade_anim.is_animating(now)
            || self.season_picker_anim.is_animating(now)
    }
}

/// Computes a 0..=4 password strength score.
fn password_strength(pw: &str) -> u8 {
    if pw.is_empty() {
        return 0;
    }
    let mut score = 0u8;
    if pw.chars().count() >= 8 {
        score += 1;
    }
    if pw.chars().count() >= 12 {
        score += 1;
    }
    let has_upper = pw.chars().any(|c| c.is_uppercase());
    let has_lower = pw.chars().any(|c| c.is_lowercase());
    let has_digit = pw.chars().any(|c| c.is_ascii_digit());
    let has_sym = pw.chars().any(|c| !c.is_alphanumeric());
    if (has_upper && has_lower) || has_digit {
        score += 1;
    }
    if has_digit && (has_sym || (has_upper && has_lower && pw.chars().count() >= 10)) {
        score += 1;
    }
    score.min(4)
}

/// Renders either the full-screen 5-step setup wizard or the initial setup notice modal.
pub fn overlay_view<'a>(
    state: &'a Setup,
    viewport: Size,
    now: Instant,
    current_theme: ThemeMode,
    current_lang: Language,
    current_season_mode: SeasonMode,
) -> Element<'a, Message> {
    let wizard_t = state.wizard_anim.interpolate(0.0_f32, 1.0_f32, now);
    if wizard_t > 0.001 {
        return wizard_view(
            state,
            viewport,
            now,
            wizard_t,
            current_theme,
            current_lang,
            current_season_mode,
        );
    }

    let notice_t = state.notice_anim.interpolate(0.0_f32, 1.0_f32, now);
    if notice_t > 0.001 {
        return notice_modal(state, notice_t);
    }

    space().into()
}

fn btn<'a>(
    caption: &'a str,
    kind: ButtonKind,
    disabled: bool,
    on_press: Message,
    t: f32,
) -> Element<'a, Message> {
    container(action_button(caption, kind, 38.0, disabled, on_press, t))
        .width(Length::Shrink)
        .into()
}

fn notice_modal<'a>(state: &'a Setup, t: f32) -> Element<'a, Message> {
    let subtitle = match state.step {
        SetupStep::Administrator => "setup.create_initial_superuser_and_configure_schedules",
        SetupStep::Schedules => "setup.superuser_created_configure_background_schedules",
    };

    let card = container(
        column![
            row![
                text("setup.initial_setup_required")
                    .font(FONT_BOLD)
                    .size(20)
                    .color(faded(rgb(0xf5f0ec), t)),
                space().width(Length::Fill),
                btn("common.close", ButtonKind::Default, false, Message::SetupGoToLogin, t),
            ]
            .align_y(Vertical::Center),
            text(subtitle).size(13).color(faded(rgb(0xa3978e), t)),
            row![
                btn(
                    "setup.check_again",
                    ButtonKind::Default,
                    state.checking,
                    Message::SetupCheckStatus,
                    t,
                ),
                space().width(Length::Fill),
                btn(
                    "setup.start_setup",
                    ButtonKind::Primary,
                    false,
                    Message::SetupStartWizard,
                    t,
                ),
            ]
            .spacing(10)
            .align_y(Vertical::Center),
        ]
        .spacing(16),
    )
    .width(Length::Fixed(480.0))
    .padding(Padding::from([24, 28]))
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgb(0x1f1b22), t))),
        border: Border {
            color: faded(rgba(0xfff4f01c), t),
            width: 1.0,
            radius: 20.0.into(),
        },
        shadow: Shadow {
            color: Color {
                a: 0.35 * t,
                ..Color::BLACK
            },
            offset: Vector::new(0.0, 12.0),
            blur_radius: 32.0,
        },
        ..container::Style::default()
    });

    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color {
                r: 0.05,
                g: 0.04,
                b: 0.05,
                a: 0.72 * t,
            })),
            ..container::Style::default()
        })
        .into()
}

fn wizard_view<'a>(
    state: &'a Setup,
    viewport: Size,
    now: Instant,
    t: f32,
    current_theme: ThemeMode,
    current_lang: Language,
    current_season_mode: SeasonMode,
) -> Element<'a, Message> {
    let card_w = (viewport.width - 64.0).clamp(420.0, 760.0);
    let anim_stage = state.stage_anim.interpolate_with(|v| v, now);
    let content_t = t * state.stage_fade_anim.interpolate(0.0_f32, 1.0_f32, now);
    let picker_t = state.season_picker_anim.interpolate(0.0_f32, 1.0_f32, now);

    // Top bar: brand + special highlighted preview label + close
    let mut header_row = row![brand_wordmark(22.0, t)]
        .spacing(14)
        .align_y(Vertical::Center);
    if state.preview_mode {
        header_row = header_row.push(
            text("setup.preview_badge")
                .font(FONT_ITALIC)
                .size(13)
                .color(faded(rgb(0xd97757), t)),
        );
    }
    header_row = header_row
        .push(space().width(Length::Fill))
        .push(btn(
            "common.close",
            ButtonKind::Default,
            false,
            Message::SetupBackToNotice,
            t,
        ));

    // Horizontal animated 5-step stepper
    let stepper = stepper_bar(
        state.stage,
        anim_stage,
        state.preview_mode,
        state.admin_created,
        t,
    );

    // Stage body with smooth entrance fade
    let body: Element<'a, Message> = match state.stage {
        WizardStage::Welcome => stage_welcome(
            state,
            current_theme,
            current_lang,
            current_season_mode,
            picker_t,
            content_t,
        ),
        WizardStage::Administrator => stage_administrator(state, content_t),
        WizardStage::Company => stage_company(state, content_t),
        WizardStage::Schedules => stage_schedules(state, content_t),
        WizardStage::Modules => stage_modules(state, content_t),
    };

    let card = container(
        column![header_row, stepper, divider(rgba(0xfff4f014), t), body]
            .spacing(18)
            .width(Length::Fill),
    )
    .width(Length::Fixed(card_w))
    .padding(Padding::from([26, 30]))
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgb(0x1f1b22), t))),
        border: Border {
            color: faded(rgba(0xfff4f01c), t),
            width: 1.0,
            radius: 20.0.into(),
        },
        shadow: Shadow {
            color: Color {
                a: 0.32 * t,
                ..Color::BLACK
            },
            offset: Vector::new(0.0, 12.0),
            blur_radius: 32.0,
        },
        ..container::Style::default()
    });

    let centered = container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::from([28, 32]))
        .center_x(Length::Fill)
        .center_y(Length::Fill);

    container(app_scroll(centered, 4.0, 6.0, 16.0, t))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(rgb(0x110f14), t))),
            ..container::Style::default()
        })
        .into()
}

fn stepper_bar<'a>(
    active: WizardStage,
    anim_stage: f32,
    preview_mode: bool,
    admin_created: bool,
    t: f32,
) -> Element<'a, Message> {
    let mut items = row![].spacing(6).align_y(Vertical::Center);
    let active_idx = active.index();

    for (idx, stage) in WizardStage::ALL.iter().enumerate() {
        let is_done = idx < active_idx;
        let is_current = idx == active_idx;
        let can_jump = preview_mode || is_done || (admin_created && idx >= 2);

        let badge_bg = if is_current {
            faded(rgb(0xd97757), t)
        } else if is_done {
            faded(rgb(0x8faf9a), t)
        } else {
            faded(rgb(0x524858), t)
        };
        // Dark digits inside all step circles (active, completed, and inactive)
        let badge_fg = faded(rgb(0x141112), t);

        let num_badge = container(
            text(if is_done {
                "✓".to_string()
            } else {
                format!("{}", idx + 1)
            })
            .font(FONT_BOLD)
            .size(11)
            .color(badge_fg),
        )
        .width(22)
        .height(22)
        .center_x(22)
        .center_y(22)
        .style(move |_| container::Style {
            background: Some(Background::Color(badge_bg)),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });

        let lbl = text(stage.label_key())
            .font(if is_current { FONT_SEMIBOLD } else { FONT_MEDIUM })
            .size(11.5)
            .color(if is_current {
                faded(rgb(0xf5f0ec), t)
            } else if is_done {
                faded(rgb(0xc8beb6), t)
            } else {
                faded(rgb(0x7c726c), t)
            });

        let mut step_btn = button(row![num_badge, lbl].spacing(6).align_y(Vertical::Center))
            .padding([5, 8])
            .style(move |_, status| button::Style {
                background: Some(Background::Color(
                    if matches!(status, button::Status::Hovered) && can_jump {
                        faded(rgba(0xfff4f010), t)
                    } else {
                        Color::TRANSPARENT
                    },
                )),
                border: Border {
                    radius: 999.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            });
        if can_jump && !is_current {
            step_btn = step_btn.on_press(Message::SetupGoToStage(*stage));
        }

        items = items.push(step_btn);
        if idx + 1 < WizardStage::ALL.len() {
            let fill_frac = (anim_stage - idx as f32).clamp(0.0, 1.0);
            let filled_portion = (fill_frac * 100.0).round() as u16;
            let empty_portion = 100u16.saturating_sub(filled_portion);

            let mut line_row = row![].width(Length::Fill).height(2.0);
            if filled_portion > 0 {
                line_row = line_row.push(
                    container(space().height(2.0))
                        .width(Length::FillPortion(filled_portion))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(faded(rgb(0x8faf9a), t))),
                            border: Border {
                                radius: 999.0.into(),
                                ..Border::default()
                            },
                            ..container::Style::default()
                        }),
                );
            }
            if empty_portion > 0 {
                line_row = line_row.push(
                    container(space().height(2.0))
                        .width(Length::FillPortion(empty_portion))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(faded(rgba(0xfff4f018), t))),
                            border: Border {
                                radius: 999.0.into(),
                                ..Border::default()
                            },
                            ..container::Style::default()
                        }),
                );
            }
            items = items.push(line_row);
        }
    }

    items.width(Length::Fill).into()
}

fn pill_choice<'a>(
    label_text: &'a str,
    selected: bool,
    on_press: Message,
    t: f32,
) -> Element<'a, Message> {
    button(
        text(label_text)
            .font(if selected { FONT_SEMIBOLD } else { FONT_MEDIUM })
            .size(12),
    )
    .padding([8, 16])
    .on_press(on_press)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if selected {
                faded(rgba(0xd9775738), t)
            } else if hovered {
                faded(rgb(0x2d2731), t)
            } else {
                faded(rgb(0x18151a), t)
            })),
            text_color: if selected {
                faded(rgb(0xf5f0ec), t)
            } else {
                faded(rgb(0xb8ada5), t)
            },
            border: Border {
                color: if selected {
                    faded(rgb(0xd97757), t)
                } else {
                    faded(rgba(0xfff4f018), t)
                },
                width: 1.0,
                radius: 999.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

fn season_label_key(s: Season) -> &'static str {
    match s {
        Season::None => "setup.season_off",
        Season::Christmas => "settings.season_christmas",
        Season::NewYear => "settings.season_new_year",
        Season::Winter => "settings.season_winter",
        Season::Valentine => "settings.season_valentine",
        Season::WomensDay => "settings.season_womens_day",
        Season::Spring => "settings.season_spring",
        Season::Easter => "settings.season_easter",
        Season::Summer => "settings.season_summer",
        Season::KnowledgeDay => "settings.season_knowledge_day",
        Season::Autumn => "settings.season_autumn",
        Season::Halloween => "settings.season_halloween",
    }
}

fn stage_welcome<'a>(
    _state: &'a Setup,
    current_theme: ThemeMode,
    current_lang: Language,
    current_season_mode: SeasonMode,
    picker_t: f32,
    t: f32,
) -> Element<'a, Message> {
    let is_auto = matches!(current_season_mode, SeasonMode::Auto);
    let is_off = matches!(current_season_mode, SeasonMode::Off);
    let is_manual = matches!(current_season_mode, SeasonMode::Fixed(_));
    let selected_fixed = match current_season_mode {
        SeasonMode::Fixed(s) => s,
        _ => Season::Winter,
    };

    let lang_row = row![
        pill_choice(
            "English",
            current_lang == Language::En,
            Message::SettingsSetLanguage(Language::En),
            t,
        ),
        pill_choice(
            "Русский",
            current_lang == Language::Ru,
            Message::SettingsSetLanguage(Language::Ru),
            t,
        ),
        pill_choice(
            "Беларуская",
            current_lang == Language::Be,
            Message::SettingsSetLanguage(Language::Be),
            t,
        ),
    ]
    .spacing(8);

    let theme_row = row![
        pill_choice(
            "settings.theme_dark",
            current_theme == ThemeMode::Dark,
            Message::SettingsSetTheme(ThemeMode::Dark),
            t,
        ),
        pill_choice(
            "settings.theme_light",
            current_theme == ThemeMode::Light,
            Message::SettingsSetTheme(ThemeMode::Light),
            t,
        ),
        pill_choice(
            "settings.theme_system",
            current_theme == ThemeMode::System,
            Message::SettingsSetTheme(ThemeMode::System),
            t,
        ),
    ]
    .spacing(8);

    let season_row = row![
        pill_choice(
            "setup.season_auto",
            is_auto,
            Message::SettingsSetSeasonMode(SeasonMode::Auto),
            t,
        ),
        pill_choice(
            "setup.season_manual",
            is_manual,
            Message::SettingsSetSeasonMode(SeasonMode::Fixed(selected_fixed)),
            t,
        ),
        pill_choice(
            "setup.season_off",
            is_off,
            Message::SettingsSetSeasonMode(SeasonMode::Off),
            t,
        ),
    ]
    .spacing(8);

    let manual_picker: Element<'a, Message> = if picker_t > 0.01 {
        let p_alpha = t * picker_t;
        let mut r1 = row![].spacing(6);
        for s in &Season::ALL[..4] {
            r1 = r1.push(pill_choice(
                season_label_key(*s),
                current_season_mode == SeasonMode::Fixed(*s),
                Message::SettingsSetSeasonMode(SeasonMode::Fixed(*s)),
                p_alpha,
            ));
        }
        let mut r2 = row![].spacing(6);
        for s in &Season::ALL[4..8] {
            r2 = r2.push(pill_choice(
                season_label_key(*s),
                current_season_mode == SeasonMode::Fixed(*s),
                Message::SettingsSetSeasonMode(SeasonMode::Fixed(*s)),
                p_alpha,
            ));
        }
        let mut r3 = row![].spacing(6);
        for s in &Season::ALL[8..] {
            r3 = r3.push(pill_choice(
                season_label_key(*s),
                current_season_mode == SeasonMode::Fixed(*s),
                Message::SettingsSetSeasonMode(SeasonMode::Fixed(*s)),
                p_alpha,
            ));
        }
        container(column![r1, r2, r3].spacing(6))
            .padding(Padding::from([10, 12]))
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(rgb(0x18151a), p_alpha))),
                border: Border {
                    color: faded(rgba(0xfff4f014), p_alpha),
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    } else {
        space().height(0).into()
    };

    column![
        text("setup.welcome_title")
            .font(FONT_BOLD)
            .size(26)
            .color(faded(rgb(0xf5f0ec), t)),
        text("setup.welcome_sub")
            .size(13)
            .color(faded(rgb(0x968a84), t)),
        column![
            label("setup.language_label", 11.5, faded(rgb(0xb0a49b), t)),
            lang_row,
        ]
        .spacing(8),
        column![
            label("setup.theme_label", 11.5, faded(rgb(0xb0a49b), t)),
            theme_row,
        ]
        .spacing(8),
        column![
            label("setup.season_label", 11.5, faded(rgb(0xb0a49b), t)),
            season_row,
            manual_picker,
        ]
        .spacing(8),
        row![
            space().width(Length::Fill),
            btn(
                "setup.continue_btn",
                ButtonKind::Primary,
                false,
                Message::SetupGoToStage(WizardStage::Administrator),
                t,
            ),
        ],
    ]
    .spacing(16)
    .into()
}

fn stage_administrator<'a>(state: &'a Setup, t: f32) -> Element<'a, Message> {
    let score = password_strength(&state.admin_form.password);
    let (strength_key, strength_col) = match score {
        0..=1 => ("setup.pw_strength_weak", rgb(0xe18b79)),
        2 => ("setup.pw_strength_fair", rgb(0xfbbf24)),
        3 => ("setup.pw_strength_good", rgb(0x7eb8da)),
        _ => ("setup.pw_strength_strong", rgb(0x8faf9a)),
    };

    let mut meter_bars = row![].spacing(6).width(Length::Fill);
    for i in 1..=4u8 {
        let bar_col = if i <= score {
            faded(strength_col, t)
        } else {
            faded(rgb(0x2a252e), t)
        };
        meter_bars = meter_bars.push(
            container(space().height(5.0))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(bar_col)),
                    border: Border {
                        radius: 999.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                }),
        );
    }

    let strength_block: Element<'a, Message> = if state.admin_form.password.is_empty() {
        space().height(0).into()
    } else {
        column![
            meter_bars,
            text(strength_key)
                .font(FONT_MEDIUM)
                .size(11.5)
                .color(faded(strength_col, t)),
        ]
        .spacing(5)
        .into()
    };

    let err_el: Element<'a, Message> = if state.admin_error.is_empty() {
        space().height(0).into()
    } else {
        text(&state.admin_error)
            .size(12.5)
            .color(faded(rgb(0xe18b79), t))
            .into()
    };

    column![
        text("setup.step_1_create_administrator")
            .font(FONT_BOLD)
            .size(24)
            .color(faded(rgb(0xf5f0ec), t)),
        form_field(
            "common.username",
            "admin",
            &state.admin_form.username,
            false,
            |v| Message::SetupAdminFieldChanged(SetupAdminField::Username, v),
            t,
        ),
        row![
            form_field(
                "common.first_name",
                "users.enter_first_name",
                &state.admin_form.first_name,
                false,
                |v| Message::SetupAdminFieldChanged(SetupAdminField::FirstName, v),
                t,
            ),
            form_field(
                "common.last_name",
                "users.enter_last_name",
                &state.admin_form.last_name,
                false,
                |v| Message::SetupAdminFieldChanged(SetupAdminField::LastName, v),
                t,
            ),
        ]
        .spacing(12),
        row![
            form_field(
                "common.password",
                "setup.min_8_characters",
                &state.admin_form.password,
                !state.show_passwords,
                |v| Message::SetupAdminFieldChanged(SetupAdminField::Password, v),
                t,
            ),
            form_field(
                "setup.confirm_password",
                "setup.repeat_password",
                &state.admin_form.confirm_password,
                !state.show_passwords,
                |v| Message::SetupAdminFieldChanged(SetupAdminField::ConfirmPassword, v),
                t,
            ),
        ]
        .spacing(12),
        strength_block,
        row![
            btn(
                "setup.generate_password",
                ButtonKind::Default,
                false,
                Message::SetupGeneratePassword,
                t,
            ),
            btn(
                if state.show_passwords {
                    "setup.hide_passwords"
                } else {
                    "setup.show_passwords"
                },
                ButtonKind::Default,
                false,
                Message::SetupToggleShowPasswords,
                t,
            ),
        ]
        .spacing(10),
        err_el,
        row![
            btn(
                "setup.back_btn",
                ButtonKind::Default,
                false,
                Message::SetupGoToStage(WizardStage::Welcome),
                t,
            ),
            space().width(Length::Fill),
            btn(
                if state.admin_busy {
                    "common.saving"
                } else {
                    "setup.continue_btn"
                },
                ButtonKind::Primary,
                state.admin_busy,
                Message::SetupSubmitAdministrator,
                t,
            ),
        ],
    ]
    .spacing(14)
    .into()
}

fn stage_company<'a>(state: &'a Setup, t: f32) -> Element<'a, Message> {
    let currencies = row![
        pill_choice(
            "BYN",
            state.company_form.base_currency == "BYN",
            Message::SetupSetCurrency("BYN"),
            t,
        ),
        pill_choice(
            "RUB",
            state.company_form.base_currency == "RUB",
            Message::SetupSetCurrency("RUB"),
            t,
        ),
        pill_choice(
            "EUR",
            state.company_form.base_currency == "EUR",
            Message::SetupSetCurrency("EUR"),
            t,
        ),
        pill_choice(
            "USD",
            state.company_form.base_currency == "USD",
            Message::SetupSetCurrency("USD"),
            t,
        ),
    ]
    .spacing(8);

    let sources = row![
        pill_choice(
            "NBRB",
            state.company_form.rate_source == "NBRB",
            Message::SetupSetRateSource("NBRB"),
            t,
        ),
        pill_choice(
            "CBR",
            state.company_form.rate_source == "CBR",
            Message::SetupSetRateSource("CBR"),
            t,
        ),
        pill_choice(
            "ECB",
            state.company_form.rate_source == "ECB",
            Message::SetupSetRateSource("ECB"),
            t,
        ),
    ]
    .spacing(8);

    column![
        text("setup.company_title")
            .font(FONT_BOLD)
            .size(24)
            .color(faded(rgb(0xf5f0ec), t)),
        text("setup.company_sub")
            .size(13)
            .color(faded(rgb(0x968a84), t)),
        form_field(
            "setup.company_name_label",
            "setup.company_name_ph",
            &state.company_form.name,
            false,
            |v| Message::SetupCompanyFieldChanged(SetupCompanyField::Name, v),
            t,
        ),
        row![
            form_field(
                "setup.company_vat_label",
                "123456789",
                &state.company_form.vat_id,
                false,
                |v| Message::SetupCompanyFieldChanged(SetupCompanyField::VatId, v),
                t,
            ),
            form_field(
                "setup.company_country_label",
                "Belarus",
                &state.company_form.country,
                false,
                |v| Message::SetupCompanyFieldChanged(SetupCompanyField::Country, v),
                t,
            ),
        ]
        .spacing(12),
        column![
            label("setup.currency_label", 11.5, faded(rgb(0xb0a49b), t)),
            currencies,
        ]
        .spacing(8),
        column![
            label("setup.rate_source_label", 11.5, faded(rgb(0xb0a49b), t)),
            sources,
        ]
        .spacing(8),
        row![
            btn(
                "setup.back_btn",
                ButtonKind::Default,
                false,
                Message::SetupGoToStage(WizardStage::Administrator),
                t,
            ),
            space().width(Length::Fill),
            btn(
                "setup.skip_btn",
                ButtonKind::Default,
                false,
                Message::SetupGoToStage(WizardStage::Schedules),
                t,
            ),
            btn(
                "setup.continue_btn",
                ButtonKind::Primary,
                false,
                Message::SetupGoToStage(WizardStage::Schedules),
                t,
            ),
        ]
        .spacing(10),
    ]
    .spacing(14)
    .into()
}

fn schedule_row<'a>(
    label_key: &'a str,
    value: &'a str,
    field: SetupScheduleField,
    step_delta: i32,
    t: f32,
) -> Element<'a, Message> {
    row![
        form_field(
            label_key,
            "00:00",
            value,
            false,
            move |v| Message::SetupScheduleFieldChanged(field, v),
            t,
        ),
        container(action_button(
            "−",
            ButtonKind::Default,
            46.0,
            false,
            Message::SetupScheduleStep(field, -step_delta),
            t,
        ))
        .width(Length::Fixed(42.0)),
        container(action_button(
            "+",
            ButtonKind::Default,
            46.0,
            false,
            Message::SetupScheduleStep(field, step_delta),
            t,
        ))
        .width(Length::Fixed(42.0)),
    ]
    .spacing(6)
    .align_y(Vertical::Bottom)
    .into()
}

fn stage_schedules<'a>(state: &'a Setup, t: f32) -> Element<'a, Message> {
    let presets = row![
        pill_choice(
            "setup.preset_office",
            state.active_schedule_preset == Some(SchedulePreset::Office),
            Message::SetupApplySchedulePreset(SchedulePreset::Office),
            t,
        ),
        pill_choice(
            "setup.preset_night",
            state.active_schedule_preset == Some(SchedulePreset::Night),
            Message::SetupApplySchedulePreset(SchedulePreset::Night),
            t,
        ),
        pill_choice(
            "setup.preset_fast",
            state.active_schedule_preset == Some(SchedulePreset::Fast),
            Message::SetupApplySchedulePreset(SchedulePreset::Fast),
            t,
        ),
    ]
    .spacing(8);

    let err_el: Element<'a, Message> = if state.schedule_error.is_empty() {
        space().height(0).into()
    } else {
        text(&state.schedule_error)
            .size(12.5)
            .color(faded(rgb(0xe18b79), t))
            .into()
    };

    column![
        text("setup.step_2_configure_schedules")
            .font(FONT_BOLD)
            .size(24)
            .color(faded(rgb(0xf5f0ec), t)),
        column![
            label("setup.preset_label", 11.5, faded(rgb(0xb0a49b), t)),
            presets,
        ]
        .spacing(8),
        row![
            schedule_row(
                "scheduler.database_backup",
                &state.schedule_form.backup_time,
                SetupScheduleField::BackupTime,
                30,
                t,
            ),
            schedule_row(
                "scheduler.payment_reminders",
                &state.schedule_form.payment_reminder_time,
                SetupScheduleField::PaymentReminderTime,
                30,
                t,
            ),
        ]
        .spacing(14),
        row![
            schedule_row(
                "scheduler.overdue_escalation",
                &state.schedule_form.payment_escalation_time,
                SetupScheduleField::PaymentEscalationTime,
                30,
                t,
            ),
            schedule_row(
                "scheduler.outbox_interval_seconds",
                &state.schedule_form.outbox_interval_seconds,
                SetupScheduleField::OutboxIntervalSeconds,
                1,
                t,
            ),
        ]
        .spacing(14),
        err_el,
        row![
            btn(
                "setup.back_btn",
                ButtonKind::Default,
                false,
                Message::SetupGoToStage(WizardStage::Company),
                t,
            ),
            space().width(Length::Fill),
            btn(
                "setup.continue_btn",
                ButtonKind::Primary,
                false,
                Message::SetupGoToStage(WizardStage::Modules),
                t,
            ),
        ],
    ]
    .spacing(14)
    .into()
}

fn module_toggle_tile<'a>(
    title_key: &'a str,
    enabled: bool,
    on_press: Message,
    t: f32,
) -> Element<'a, Message> {
    let dot_col = if enabled {
        faded(rgb(0x8faf9a), t)
    } else {
        faded(rgb(0x6d6360), t)
    };
    let dot = container(space().width(8).height(8)).style(move |_| container::Style {
        background: Some(Background::Color(dot_col)),
        border: Border {
            radius: 999.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    });

    button(
        row![
            dot,
            text(title_key)
                .font(FONT_MEDIUM)
                .size(13)
                .color(if enabled {
                    faded(rgb(0xf5f0ec), t)
                } else {
                    faded(rgb(0x968a84), t)
                }),
            space().width(Length::Fill),
            text(if enabled {
                "custom.module_enabled"
            } else {
                "custom.module_disabled"
            })
            .font(FONT_SEMIBOLD)
            .size(11)
            .color(dot_col),
        ]
        .spacing(10)
        .align_y(Vertical::Center),
    )
    .padding([12, 14])
    .width(Length::Fill)
    .on_press(on_press)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if enabled {
                faded(rgba(0x8faf9a1e), t)
            } else if hovered {
                faded(rgb(0x2a252e), t)
            } else {
                faded(rgb(0x18151a), t)
            })),
            border: Border {
                color: if enabled {
                    faded(rgba(0x8faf9a55), t)
                } else {
                    faded(rgba(0xfff4f014), t)
                },
                width: 1.0,
                radius: 12.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

fn stage_modules<'a>(state: &'a Setup, t: f32) -> Element<'a, Message> {
    let summary_text = format!(
        "{} · {} ({}) · {} / {}",
        if state.admin_form.username.is_empty() {
            "admin"
        } else {
            &state.admin_form.username
        },
        state.company_form.base_currency,
        state.company_form.rate_source,
        state.schedule_form.backup_time,
        state.schedule_form.payment_reminder_time,
    );

    let summary_card = container(
        column![
            text("setup.summary_title")
                .font(FONT_SEMIBOLD)
                .size(12.5)
                .color(faded(rgb(0xd97757), t)),
            text(summary_text)
                .font(FONT_MEDIUM)
                .size(13)
                .color(faded(rgb(0xf5f0ec), t)),
        ]
        .spacing(4),
    )
    .padding([12, 16])
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgb(0x18151a), t))),
        border: Border {
            color: faded(rgba(0xfff4f018), t),
            width: 1.0,
            radius: 12.0.into(),
        },
        ..container::Style::default()
    });

    let err_el: Element<'a, Message> = if state.schedule_error.is_empty() {
        space().height(0).into()
    } else {
        text(&state.schedule_error)
            .size(12.5)
            .color(faded(rgb(0xe18b79), t))
            .into()
    };

    column![
        text("setup.modules_title")
            .font(FONT_BOLD)
            .size(24)
            .color(faded(rgb(0xf5f0ec), t)),
        text("setup.modules_sub")
            .size(13)
            .color(faded(rgb(0x968a84), t)),
        row![
            module_toggle_tile(
                "setup.mod_leads",
                state.modules_form.leads,
                Message::SetupToggleModule("leads"),
                t,
            ),
            module_toggle_tile(
                "setup.mod_quotes",
                state.modules_form.quotes,
                Message::SetupToggleModule("quotes"),
                t,
            ),
        ]
        .spacing(10),
        row![
            module_toggle_tile(
                "setup.mod_ai",
                state.modules_form.ai,
                Message::SetupToggleModule("ai"),
                t,
            ),
            module_toggle_tile(
                "setup.mod_webhooks",
                state.modules_form.webhooks,
                Message::SetupToggleModule("webhooks"),
                t,
            ),
        ]
        .spacing(10),
        summary_card,
        err_el,
        row![
            btn(
                "setup.back_btn",
                ButtonKind::Default,
                false,
                Message::SetupGoToStage(WizardStage::Schedules),
                t,
            ),
            space().width(Length::Fill),
            btn(
                if state.schedule_busy {
                    "common.saving"
                } else {
                    "setup.finish_btn"
                },
                ButtonKind::Primary,
                state.schedule_busy,
                Message::SetupSubmitSchedules,
                t,
            ),
        ],
    ]
    .spacing(14)
    .into()
}
