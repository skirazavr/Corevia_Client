use crate::components::controls::{
    action_button, app_scroll, chip, divider, form_field, modal_dialog, ButtonKind,
};
use crate::theme::{at, faded, label, rgb, rgba, spaced, FONT, FONT_BOLD, FONT_DISPLAY, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD};
use crate::Message;
use corevia_core::scheduler::step_time_str;
use corevia_core::setup::{SetupAdminInput, SetupScheduleInput, SetupStep};
use iced::alignment::{Horizontal, Vertical};
use crate::i18n::text;
use iced::widget::{column, container, row, space};
use iced::{Animation, Background, Border, Color, Element, Length, Padding, Size};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupAdminField {
    Username,
    FirstName,
    LastName,
    Password,
    ConfirmPassword,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupScheduleField {
    BackupTime,
    PaymentReminderTime,
    PaymentEscalationTime,
    OutboxIntervalSeconds,
}

fn anim(ms: u64) -> Animation<bool> {
    crate::components::animation::anim_out(false, ms)
}

pub struct Setup {
    pub required: bool,
    pub step: SetupStep,
    pub checking: bool,

    pub notice_open: bool,
    notice_anim: Animation<bool>,

    pub wizard_open: bool,
    wizard_anim: Animation<bool>,

    pub admin_form: SetupAdminInput,
    pub show_passwords: bool,
    pub admin_busy: bool,
    pub admin_error: String,

    pub schedule_form: SetupScheduleInput,
    pub schedule_busy: bool,
    pub schedule_error: String,
    pub session_expired: bool,
}

impl Setup {
    pub fn new() -> Self {
        Self {
            required: false,
            step: SetupStep::Administrator,
            checking: false,

            notice_open: false,
            notice_anim: anim(260),

            wizard_open: false,
            wizard_anim: anim(280),

            admin_form: SetupAdminInput::default(),
            show_passwords: false,
            admin_busy: false,
            admin_error: String::new(),

            schedule_form: SetupScheduleInput::default(),
            schedule_busy: false,
            schedule_error: String::new(),
            session_expired: false,
        }
    }

    pub fn mark_required(&mut self, step: SetupStep, now: Instant) {
        self.checking = false;
        self.required = true;
        self.step = step;
        if !self.wizard_open {
            self.notice_open = true;
            self.notice_anim.go_mut(true, now);
        }
    }

    pub fn mark_completed(&mut self, now: Instant) {
        self.checking = false;
        self.required = false;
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
        self.admin_error.clear();
        self.schedule_error.clear();
        self.session_expired = false;
    }

    pub fn exit_wizard_to_notice(&mut self, now: Instant) {
        self.wizard_open = false;
        self.wizard_anim.go_mut(false, now);
        if self.required {
            self.notice_open = true;
            self.notice_anim.go_mut(true, now);
        }
    }

    pub fn dismiss_to_login(&mut self, now: Instant) {
        self.notice_open = false;
        self.wizard_open = false;
        self.notice_anim.go_mut(false, now);
        self.wizard_anim.go_mut(false, now);
    }

    pub fn advance_to_schedules(&mut self) {
        self.step = SetupStep::Schedules;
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
        self.notice_anim.is_animating(now) || self.wizard_anim.is_animating(now)
    }
}

fn step_row<'a>(
    number: &'a str,
    title: &'a str,
    status: &'a str,
    done: bool,
    alpha: f32,
) -> Element<'a, Message> {
    let badge_color = if done { rgb(0x8faf9a) } else { rgb(0xd97757) };

    container(
        row![
            container(
                label(number, 11.0, faded(badge_color, alpha))
                    .font(FONT_BOLD)
                    .align_x(Horizontal::Center),
            )
            .width(26.0)
            .height(26.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(badge_color, 0.16 * alpha))),
                border: Border {
                    color: faded(badge_color, 0.45 * alpha),
                    width: 1.0,
                    radius: 13.0.into(),
                },
                ..container::Style::default()
            }),
            text(title)
                .font(FONT_SEMIBOLD)
                .size(11.0)
                .color(faded(rgb(0xf0ece8), alpha))
                .width(Length::Fill),
            chip(status, badge_color, alpha),
        ]
        .spacing(10.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
    )
    .padding(12.0)
    .width(Length::Fill)
    .style(crate::components::styles::inset_card_style(alpha))
    .into()
}

pub fn notice_modal(s: &Setup, size: Size, now: Instant) -> Element<'_, Message> {
    let progress = s.notice_anim.interpolate(0.0, 1.0, now);
    if progress <= 0.001 {
        return space().into();
    }

    let admin_done = s.step == SetupStep::Schedules;
    let description = if admin_done {
        "setup.a_superuser_already_exists_but_background_task_s"
    } else {
        "setup.initial_setup_has_not_been_completed_yet_create"
    };

    let body = column![
        text(description)
            .font(FONT)
            .size(11.0)
            .color(faded(rgb(0xb5b0aa), progress))
            .width(Length::Fill),
        space().height(4.0),
        step_row(
            "1",
            "setup.create_superuser",
            if admin_done { "common.completed" } else { "setup.required" },
            admin_done,
            progress,
        ),
        step_row(
            "2",
            "setup.task_schedule_settings",
            "setup.required",
            false,
            progress,
        ),
    ]
    .spacing(10.0)
    .width(Length::Fill)
    .into();

    let footer = row![
        container(action_button(
            if s.checking {
                "common.checking"
            } else {
                "setup.check_again"
            },
            ButtonKind::Default,
            44.0,
            s.checking,
            Message::SetupCheckStatus,
            progress,
        ))
        .width(Length::FillPortion(1)),
        container(action_button(
            if admin_done {
                "setup.continue_setup"
            } else {
                "setup.set_up_crm"
            },
            ButtonKind::Primary,
            44.0,
            s.checking,
            Message::SetupStartWizard,
            progress,
        ))
        .width(Length::FillPortion(1)),
    ]
    .spacing(10.0)
    .height(44.0)
    .width(Length::Fill)
    .into();

    let badge = chip(
        if admin_done {
            "setup.step_2_of_2"
        } else {
            "setup.step_1_of_2"
        },
        rgb(0xd97757),
        progress,
    );

    modal_dialog(
        size,
        520.0,
        520.0,
        progress,
        1.0,
        "setup.crm_not_configured",
        Some(crate::i18n::t("setup.initial_corevia_setup_is_required").to_string()),
        Some(badge),
        body,
        None,
        footer,
        Message::Noop,
        Message::Noop,
    )
}

fn time_stepper_field<'a>(
    caption: &'static str,
    value: &'a str,
    field: SetupScheduleField,
    busy: bool,
    alpha: f32,
) -> Element<'a, Message> {
    row![
        container(form_field(
            caption,
            "09:00",
            value,
            false,
            move |v| Message::SetupScheduleFieldChanged(field, v),
            alpha,
        ))
        .width(Length::Fill),
        container(action_button(
            "setup.15m_2",
            ButtonKind::Default,
            54.0,
            busy,
            Message::SetupScheduleStep(field, -15),
            alpha,
        ))
        .width(64.0)
        .height(78.0)
        .align_y(Vertical::Bottom),
        container(action_button(
            "setup.15m",
            ButtonKind::Default,
            54.0,
            busy,
            Message::SetupScheduleStep(field, 15),
            alpha,
        ))
        .width(64.0)
        .height(78.0)
        .align_y(Vertical::Bottom),
    ]
    .spacing(8.0)
    .width(Length::Fill)
    .into()
}

pub fn wizard_view<'a>(s: &'a Setup, size: Size, now: Instant) -> Element<'a, Message> {
    let progress = s.wizard_anim.interpolate(0.0, 1.0, now);
    if progress <= 0.001 {
        return space().into();
    }

    let (w, h) = (size.width, size.height);
    let pad = (w * 0.03).clamp(16.0, 36.0);
    let card_w = (w - pad * 2.0).clamp(280.0, 560.0);

    let (step_label, fill_portion, empty_portion, heading, description) = match s.step {
        SetupStep::Administrator => (
            "setup.step_1_of_2",
            1u16,
            1u16,
            "common.welcome",
            "setup.create_the_corevia_superuser_first",
        ),
        SetupStep::Schedules => (
            "setup.step_2_of_2",
            2u16,
            0u16,
            "setup.task_schedules",
            "setup.choose_when_corevia_runs_background_maintenance",
        ),
    };

    let progress_bar: Element<'a, Message> = {
        let mut segments: Vec<Element<'a, Message>> = vec![container(space())
            .width(Length::FillPortion(fill_portion))
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(rgb(0xd97757), progress))),
                border: Border {
                    radius: 3.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into()];
        if empty_portion > 0 {
            segments.push(
                space()
                    .width(Length::FillPortion(empty_portion))
                    .height(Length::Fill)
                    .into(),
            );
        }
        container(row(segments).width(Length::Fill).height(Length::Fill))
            .width(120.0)
            .height(6.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(rgba(0xffffff16), progress))),
                border: Border {
                    radius: 3.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into()
    };

    let topbar = row![
        text(spaced("COREVIA", 2.2, 16.0))
            .font(FONT_BOLD)
            .size(16.0)
            .color(faded(rgb(0xeee9e5), progress)),
        space().width(Length::Fill),
        row![
            text(step_label)
                .font(FONT_MEDIUM)
                .size(10.5)
                .color(faded(rgb(0xa8a39e), progress)),
            progress_bar,
        ]
        .spacing(10.0)
        .align_y(Vertical::Center),
        space().width(Length::Fill),
        text(crate::version_text())
            .font(FONT_LIGHT)
            .size(10.0)
            .color(faded(rgb(0x777b80), progress)),
    ]
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let form_content: Element<'a, Message> = match s.step {
        SetupStep::Administrator => {
            let mut items: Vec<Element<'a, Message>> = vec![
                form_field(
                    "setup.superuser_username",
                    "setup.e_g_nikita",
                    &s.admin_form.username,
                    false,
                    |v| Message::SetupAdminFieldChanged(SetupAdminField::Username, v),
                    progress,
                ),
                row![
                    container(form_field(
                        "common.first_name",
                        "setup.optional",
                        &s.admin_form.first_name,
                        false,
                        |v| Message::SetupAdminFieldChanged(SetupAdminField::FirstName, v),
                        progress,
                    ))
                    .width(Length::FillPortion(1)),
                    container(form_field(
                        "common.last_name",
                        "setup.optional",
                        &s.admin_form.last_name,
                        false,
                        |v| Message::SetupAdminFieldChanged(SetupAdminField::LastName, v),
                        progress,
                    ))
                    .width(Length::FillPortion(1)),
                ]
                .spacing(10.0)
                .width(Length::Fill)
                .into(),
                form_field(
                    "common.password",
                    "setup.at_least_8_characters",
                    &s.admin_form.password,
                    !s.show_passwords,
                    |v| Message::SetupAdminFieldChanged(SetupAdminField::Password, v),
                    progress,
                ),
                form_field(
                    "setup.confirm_password",
                    "setup.confirm_password_2",
                    &s.admin_form.confirm_password,
                    !s.show_passwords,
                    |v| Message::SetupAdminFieldChanged(SetupAdminField::ConfirmPassword, v),
                    progress,
                ),
                row![
                    text("setup.this_username_and_password_will_be_used_to_sign")
                        .font(FONT_LIGHT)
                        .size(10.0)
                        .color(faded(rgb(0x898d91), progress))
                        .width(Length::Fill),
                    container(action_button(
                        if s.show_passwords {
                            "setup.hide_passwords"
                        } else {
                            "setup.show_passwords"
                        },
                        ButtonKind::Default,
                        32.0,
                        false,
                        Message::SetupToggleShowPasswords,
                        progress,
                    ))
                    .width(134.0),
                ]
                .spacing(10.0)
                .align_y(Vertical::Center)
                .width(Length::Fill)
                .into(),
            ];

            if !s.admin_error.is_empty() {
                items.push(
                    container(
                        text(s.admin_error.as_str())
                            .font(FONT_MEDIUM)
                            .size(10.5)
                            .color(faded(rgb(0xe18b79), progress))
                            .width(Length::Fill),
                    )
                    .padding(12.0)
                    .width(Length::Fill)
                    .style(crate::components::styles::bordered_surface_style(rgb(0x241c1b), rgb(0x654039), 9.0, progress))
                    .into(),
                );
            }

            items.push(divider(rgba(0xffffff16), progress));
            items.push(
                row![
                    container(action_button(
                        "common.back",
                        ButtonKind::Default,
                        44.0,
                        s.admin_busy,
                        Message::SetupBackToNotice,
                        progress,
                    ))
                    .width(120.0),
                    container(action_button(
                        if s.admin_busy {
                            "common.creating"
                        } else {
                            "setup.continue"
                        },
                        ButtonKind::Primary,
                        44.0,
                        s.admin_busy,
                        Message::SetupSubmitAdministrator,
                        progress,
                    ))
                    .width(Length::Fill),
                ]
                .spacing(10.0)
                .height(44.0)
                .width(Length::Fill)
                .into(),
            );

            column(items).spacing(12.0).width(Length::Fill).into()
        }
        SetupStep::Schedules => {
            let mut items: Vec<Element<'a, Message>> = vec![
                time_stepper_field(
                    "setup.database_backup",
                    &s.schedule_form.backup_time,
                    SetupScheduleField::BackupTime,
                    s.schedule_busy,
                    progress,
                ),
                time_stepper_field(
                    "setup.payment_reminders",
                    &s.schedule_form.payment_reminder_time,
                    SetupScheduleField::PaymentReminderTime,
                    s.schedule_busy,
                    progress,
                ),
                time_stepper_field(
                    "setup.overdue_escalation",
                    &s.schedule_form.payment_escalation_time,
                    SetupScheduleField::PaymentEscalationTime,
                    s.schedule_busy,
                    progress,
                ),
                row![
                    container(form_field(
                        "setup.integration_queue_polling_sec",
                        "1",
                        &s.schedule_form.outbox_interval_seconds,
                        false,
                        |v| Message::SetupScheduleFieldChanged(
                            SetupScheduleField::OutboxIntervalSeconds,
                            v,
                        ),
                        progress,
                    ))
                    .width(Length::Fill),
                    container(action_button(
                        "−",
                        ButtonKind::Default,
                        54.0,
                        s.schedule_busy,
                        Message::SetupScheduleStep(SetupScheduleField::OutboxIntervalSeconds, -1),
                        progress,
                    ))
                    .width(54.0)
                    .height(78.0)
                    .align_y(Vertical::Bottom),
                    container(action_button(
                        "+",
                        ButtonKind::Default,
                        54.0,
                        s.schedule_busy,
                        Message::SetupScheduleStep(SetupScheduleField::OutboxIntervalSeconds, 1),
                        progress,
                    ))
                    .width(54.0)
                    .height(78.0)
                    .align_y(Vertical::Bottom),
                ]
                .spacing(8.0)
                .width(Length::Fill)
                .into(),
                text("setup.interval_in_seconds_1_3600_schedules_take_effect")
                    .font(FONT_LIGHT)
                    .size(10.0)
                    .color(faded(rgb(0x898d91), progress))
                    .width(Length::Fill)
                    .into(),
            ];

            if !s.schedule_error.is_empty() {
                items.push(
                    container(
                        text(s.schedule_error.as_str())
                            .font(FONT_MEDIUM)
                            .size(10.5)
                            .color(faded(rgb(0xe18b79), progress))
                            .width(Length::Fill),
                    )
                    .padding(12.0)
                    .width(Length::Fill)
                    .style(crate::components::styles::bordered_surface_style(rgb(0x241c1b), rgb(0x654039), 9.0, progress))
                    .into(),
                );
            }

            items.push(divider(rgba(0xffffff16), progress));

            let mut footer_buttons: Vec<Element<'a, Message>> = Vec::new();
            if s.session_expired {
                footer_buttons.push(
                    container(action_button(
                        "setup.go_to_sign_in",
                        ButtonKind::Default,
                        44.0,
                        s.schedule_busy,
                        Message::SetupGoToLogin,
                        progress,
                    ))
                    .width(164.0)
                    .into(),
                );
            }
            footer_buttons.push(
                container(action_button(
                    if s.schedule_busy {
                        "setup.completing"
                    } else {
                        "setup.finish_setup"
                    },
                    ButtonKind::Primary,
                    44.0,
                    s.schedule_busy,
                    Message::SetupSubmitSchedules,
                    progress,
                ))
                .width(Length::Fill)
                .into(),
            );

            items.push(
                row(footer_buttons)
                    .spacing(10.0)
                    .height(44.0)
                    .width(Length::Fill)
                    .into(),
            );

            column(items).spacing(12.0).width(Length::Fill).into()
        }
    };

    let card = container(form_content)
        .padding(24.0)
        .width(card_w)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(rgb(0x1b1d20), progress))),
            border: Border {
                color: faded(rgba(0xffffff22), progress),
                width: 1.0,
                radius: 14.0.into(),
            },
            ..container::Style::default()
        });

    let hero = column![
        text(heading)
            .font(FONT_DISPLAY)
            .size(26.0)
            .color(faded(rgb(0xf0ece8), progress))
            .width(Length::Fill)
            .align_x(Horizontal::Center),
        text(description)
            .font(FONT_LIGHT)
            .size(11.5)
            .color(faded(rgb(0x9a9ea2), progress))
            .width(Length::Fill)
            .align_x(Horizontal::Center),
    ]
    .spacing(6.0)
    .width(card_w);

    let scroll_body = app_scroll(
        container(
            column![hero, card]
                .spacing(18.0)
                .align_x(Horizontal::Center)
                .width(Length::Fill),
        )
        .padding(Padding {
            top: 12.0 + (1.0 - progress) * 18.0,
            bottom: 24.0,
            left: 0.0,
            right: 0.0,
        })
        .width(Length::Fill)
        .align_x(Horizontal::Center),
        4.0,
        8.0,
        8.0,
        progress,
    );

    let backdrop = container(
        column![
            space().height(crate::components::title_bar::HEIGHT),
            container(topbar)
                .padding(Padding {
                    top: 12.0,
                    bottom: 12.0,
                    left: pad,
                    right: pad,
                })
                .width(Length::Fill),
            divider(rgba(0xffffff16), progress),
            container(scroll_body)
                .width(Length::Fill)
                .height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(w)
    .height(h)
    .style(move |_| container::Style {
        background: Some(Background::Color(Color {
            r: 0.067,
            g: 0.075,
            b: 0.082,
            a: progress,
        })),
        ..container::Style::default()
    });

    at(0.0, 0.0, w, h, backdrop)
}

pub fn overlay_view<'a>(s: &'a Setup, size: Size, now: Instant) -> Element<'a, Message> {
    let mut layers: Vec<Element<'a, Message>> = Vec::new();

    if s.wizard_visible(now) {
        layers.push(wizard_view(s, size, now));
    }

    if s.notice_visible(now) {
        layers.push(notice_modal(s, size, now));
    }

    crate::components::crud_modal::modal_layers(layers)
}
