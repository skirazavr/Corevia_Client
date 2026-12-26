//! Background task schedule configuration view (admin-only).
//!
//! Allows administrators to inspect and adjust daily execution times (`HH:MM`)
//! for database backups, payment reminders, and overdue payment escalations,
//! as well as the outbox polling interval in seconds (`1..=3600`).
//!
//! # Architecture
//! - `Scheduler` holds the last saved `SystemTaskSettings` snapshot along
//!   with editable string buffers, change detection (`has_changes`), validation
//!   via `corevia_core::scheduler::validate_settings`, and per-card hover
//!   animations.
//! - Custom canvas glyphs (`SchedulerGlyph`, `ClockGlyph`, `InfoGlyph`)
//!   render crisp vector icons in each card badge and time stepper.

use crate::views::shell::Page;
use crate::components::controls::{action_button, page_scroll, divider, ButtonKind};
use crate::theme::{at, faded, label, rgb, rgba, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD};
use crate::Message;
use corevia_core::platform::{format_file_size, DatabaseBackupEntry};
use corevia_core::scheduler::{step_time_str, validate_settings, SystemTaskSettings};
use iced::alignment::{Horizontal, Vertical};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::widget::text::LineHeight;
use crate::i18n::text;
use iced::widget::{button, column, container, row, space, text_input};
use iced::{
    Animation, Background, Border, Color, Element, Length, Padding, Point, Rectangle, Renderer,
    Size, Theme,
};
use std::time::Instant;

/// Identifies one of the three daily `HH:MM` schedule fields on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchedulerTimeField {
    /// Daily automated database backup time.
    Backup,
    /// Daily upcoming-payment reminder dispatch time.
    Reminder,
    /// Daily overdue-payment escalation time.
    Escalation,
}

/// Severity classification for the scheduler footer status message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchedulerStatusKind {
    /// No status message displayed.
    None,
    /// Informational status (e.g., loading in progress).
    Info,
    /// Settings saved successfully.
    Success,
    /// Validation or network error.
    Error,
}

/// Vector icon variants drawn by `SchedulerGlyph`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum CardIcon {
    Backup,
    Reminder,
    Escalation,
    Outbox,
    Shield,
}

/// Pending confirmation target for a destructive database restore operation.
#[derive(Debug, Clone)]
pub enum PendingBackupRestore {
    /// Restore from a server-stored `.dump` file in the configured backups directory.
    Stored(String),
    /// Upload and restore from a locally selected `.dump` file.
    Uploaded {
        /// Original filename chosen by the administrator.
        file_name: String,
        /// Raw `.dump` bytes read from disk.
        bytes: Vec<u8>,
    },
}

impl PendingBackupRestore {
    /// Returns the display filename of the pending restore target.
    pub fn file_name(&self) -> &str {
        match self {
            Self::Stored(name) => name.as_str(),
            Self::Uploaded { file_name, .. } => file_name.as_str(),
        }
    }
}

/// Total number of hover-animated cards on the Scheduler page.
const CARD_COUNT: usize = 6;

/// State container for the Scheduler administration page.
///
/// Tracks editable schedule fields, the last persisted `SystemTaskSettings`
/// for dirty checking and reset, request busy flags, status feedback, and card
/// hover animations.
pub struct Scheduler {
    pub saved: Option<SystemTaskSettings>,
    pub backup_time: String,
    pub reminder_time: String,
    pub escalation_time: String,
    pub outbox_interval: String,

    pub loading: bool,
    pub saving: bool,
    pub status_text: String,
    pub status_kind: SchedulerStatusKind,

    pub backups: Vec<DatabaseBackupEntry>,
    pub backups_loading: bool,
    pub backup_creating: bool,
    pub backup_restoring: bool,
    pub pending_restore: Option<PendingBackupRestore>,

    content_anim: Animation<bool>,
    card_hover: [Animation<bool>; CARD_COUNT],
}

use crate::components::animation::anim_out;

use crate::components::animation::anim_in_out;

impl Scheduler {
    /// Creates a `Scheduler` initialized from `SystemTaskSettings::default()`.
    pub fn new() -> Self {
        let defaults = SystemTaskSettings::default();
        Self {
            saved: None,
            backup_time: defaults.backup_time,
            reminder_time: defaults.payment_reminder_time,
            escalation_time: defaults.payment_escalation_time,
            outbox_interval: defaults.outbox_interval_seconds.to_string(),

            loading: false,
            saving: false,
            status_text: String::new(),
            status_kind: SchedulerStatusKind::None,

            backups: Vec::new(),
            backups_loading: false,
            backup_creating: false,
            backup_restoring: false,
            pending_restore: None,

            content_anim: anim_out(true, 260),
            card_hover: std::array::from_fn(|_| anim_in_out(false, 150)),
        }
    }

    /// Resets all fields, status banners, and animations back to defaults.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Returns `true` while either loading or saving settings is in flight.
    pub fn busy(&self) -> bool {
        self.loading || self.saving
    }

    /// Enters loading state, displays an informational status banner, and
    /// triggers the content fade-in animation.
    pub fn begin_load(&mut self, now: Instant) {
        self.loading = true;
        self.status_text = crate::i18n::t("scheduler.loading_settings").to_string();
        self.status_kind = SchedulerStatusKind::Info;
        self.content_anim.go_mut(true, now);
    }

    /// Populates form buffers from loaded `settings`, stores them as the clean
    /// baseline in `saved`, and clears any prior status banner.
    pub fn apply_loaded(&mut self, settings: SystemTaskSettings, now: Instant) {
        self.loading = false;
        self.populate(&settings);
        self.saved = Some(settings);
        self.clear_status();
        self.content_anim.go_mut(true, now);
    }

    /// Clears `loading` and records an error status message.
    pub fn apply_load_error(&mut self, error: String) {
        self.loading = false;
        self.status_text = error;
        self.status_kind = SchedulerStatusKind::Error;
    }

    /// Updates `saved` with the persisted `settings` and displays a success banner.
    pub fn apply_saved(&mut self, settings: SystemTaskSettings) {
        self.saving = false;
        self.populate(&settings);
        self.saved = Some(settings);
        self.status_text = crate::i18n::t("scheduler.schedule_settings_saved").to_string();
        self.status_kind = SchedulerStatusKind::Success;
    }

    /// Clears `saving` and records a save error message.
    pub fn apply_save_error(&mut self, error: String) {
        self.saving = false;
        self.status_text = error;
        self.status_kind = SchedulerStatusKind::Error;
    }

    /// Copies values from `settings` into the editable string buffers.
    pub fn populate(&mut self, settings: &SystemTaskSettings) {
        self.backup_time = settings.backup_time.clone();
        self.reminder_time = settings.payment_reminder_time.clone();
        self.escalation_time = settings.payment_escalation_time.clone();
        self.outbox_interval = settings.outbox_interval_seconds.to_string();
    }

    /// Reverts editable fields to `saved` if present and not currently busy.
    ///
    /// Returns `true` if a reset was performed.
    pub fn reset_to_saved(&mut self) -> bool {
        if self.busy() {
            return false;
        }
        let Some(saved) = self.saved.clone() else {
            return false;
        };
        self.populate(&saved);
        self.clear_status();
        true
    }

    /// Clears any footer status banner.
    pub fn clear_status(&mut self) {
        self.status_text.clear();
        self.status_kind = SchedulerStatusKind::None;
    }

    /// Sets the footer status banner text and severity kind.
    pub fn set_status(&mut self, text: impl Into<String>, kind: SchedulerStatusKind) {
        self.status_text = text.into();
        self.status_kind = kind;
    }

    /// Adjusts `field` by `delta_minutes` using `step_time_str`, ignoring input
    /// while a load/save request is in flight.
    pub fn step_time(&mut self, field: SchedulerTimeField, delta_minutes: i32) {
        if self.busy() {
            return;
        }
        let target = match field {
            SchedulerTimeField::Backup => &mut self.backup_time,
            SchedulerTimeField::Reminder => &mut self.reminder_time,
            SchedulerTimeField::Escalation => &mut self.escalation_time,
        };
        *target = step_time_str(target, delta_minutes);
        self.clear_status();
    }

    /// Adjusts `outbox_interval` by `delta` seconds, clamping to `1..=3600`.
    pub fn step_outbox(&mut self, delta: i32) {
        if self.busy() {
            return;
        }
        let current = self.outbox_interval.trim().parse::<i32>().unwrap_or(1);
        let next = (current + delta).clamp(1, 3600);
        self.outbox_interval = next.to_string();
        self.clear_status();
    }

    /// Validates all four schedule buffers and returns normalized
    /// `SystemTaskSettings` or a localized validation error string.
    pub fn validate(&self) -> Result<SystemTaskSettings, String> {
        validate_settings(
            &self.backup_time,
            &self.reminder_time,
            &self.escalation_time,
            &self.outbox_interval,
        )
    }

    /// Returns `true` if `saved` is missing, current inputs fail validation, or
    /// the validated settings differ from `saved`.
    pub fn has_changes(&self) -> bool {
        let Some(saved) = self.saved.as_ref() else {
            return true;
        };

        let Ok(current) = self.validate() else {
            return true;
        };

        current != *saved
    }

    /// Updates the hover animation state for the card at `index`.
    pub fn set_card_hover(&mut self, index: usize, hovered: bool, now: Instant) {
        if let Some(anim) = self.card_hover.get_mut(index) {
            anim.go_mut(hovered, now);
        }
    }

    /// Returns `true` while the content or any card hover animation is running.
    pub fn animating(&self, now: Instant) -> bool {
        self.content_anim.is_animating(now) || self.card_hover.iter().any(|a| a.is_animating(now))
    }
}

/// Canvas program rendering 24x24-scaled vector icons for scheduler cards.
struct SchedulerGlyph {
    icon: CardIcon,
    color: Color,
}

impl canvas::Program<Message> for SchedulerGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let sx = bounds.width / 24.0;
        let sy = bounds.height / 24.0;
        let p = |x: f32, y: f32| Point::new(x * sx, y * sy);

        let stroke = Stroke::default()
            .with_width(1.8)
            .with_color(self.color)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        match self.icon {
            CardIcon::Backup => {
                let top = Path::new(|b| {
                    b.move_to(p(4.0, 7.0));
                    b.line_to(p(4.0, 4.0));
                    b.line_to(p(20.0, 4.0));
                    b.line_to(p(20.0, 7.0));
                });
                frame.stroke(&top, stroke);
                frame.stroke(
                    &Path::rounded_rectangle(p(3.0, 7.0), Size::new(18.0 * sx, 14.0 * sy), 2.0.into()),
                    stroke,
                );
                frame.stroke(&Path::line(p(12.0, 11.0), p(12.0, 17.0)), stroke);
                let arrow = Path::new(|b| {
                    b.move_to(p(9.0, 14.0));
                    b.line_to(p(12.0, 11.0));
                    b.line_to(p(15.0, 14.0));
                });
                frame.stroke(&arrow, stroke);
            }
            CardIcon::Reminder => {
                let bell = Path::new(|b| {
                    b.move_to(p(6.0, 10.0));
                    b.bezier_curve_to(p(6.0, 5.5), p(8.7, 3.5), p(12.0, 3.5));
                    b.bezier_curve_to(p(15.3, 3.5), p(18.0, 5.5), p(18.0, 10.0));
                    b.line_to(p(18.0, 15.0));
                    b.line_to(p(20.5, 17.5));
                    b.line_to(p(3.5, 17.5));
                    b.line_to(p(6.0, 15.0));
                    b.close();
                });
                frame.stroke(&bell, stroke);
                frame.stroke(&Path::line(p(10.0, 21.0), p(14.0, 21.0)), stroke);
            }
            CardIcon::Escalation => {
                let tri = Path::new(|b| {
                    b.move_to(p(12.0, 3.0));
                    b.line_to(p(21.5, 19.5));
                    b.line_to(p(2.5, 19.5));
                    b.close();
                });
                frame.stroke(&tri, stroke);
                frame.stroke(&Path::line(p(12.0, 9.0), p(12.0, 14.0)), stroke);
                frame.fill(&Path::circle(p(12.0, 17.0), 1.1 * sx), self.color);
            }
            CardIcon::Outbox => {
                frame.stroke(
                    &Path::rounded_rectangle(p(3.0, 4.0), Size::new(18.0 * sx, 16.0 * sy), 2.0.into()),
                    stroke,
                );
                frame.stroke(&Path::line(p(3.0, 8.0), p(21.0, 8.0)), stroke);
                frame.stroke(&Path::line(p(8.0, 12.0), p(16.0, 12.0)), stroke);
                frame.stroke(&Path::line(p(8.0, 16.0), p(13.0, 16.0)), stroke);
            }
            CardIcon::Shield => {
                let shield = Path::new(|b| {
                    b.move_to(p(12.0, 3.0));
                    b.line_to(p(20.0, 6.0));
                    b.line_to(p(20.0, 11.5));
                    b.bezier_curve_to(p(20.0, 16.0), p(16.5, 19.5), p(12.0, 21.0));
                    b.bezier_curve_to(p(7.5, 19.5), p(4.0, 16.0), p(4.0, 11.5));
                    b.line_to(p(4.0, 6.0));
                    b.close();
                });
                frame.stroke(&shield, stroke);
                let check = Path::new(|b| {
                    b.move_to(p(9.0, 12.0));
                    b.line_to(p(11.0, 14.0));
                    b.line_to(p(15.0, 10.0));
                });
                frame.stroke(&check, stroke);
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Canvas program drawing a minimalist circular clock icon for time controls.
struct ClockGlyph {
    color: Color,
}

impl canvas::Program<Message> for ClockGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width / 2.0;
        let cy = bounds.height / 2.0;
        let r = (bounds.width.min(bounds.height) / 2.0) - 2.0;
        let stroke = Stroke::default()
            .with_width(1.6)
            .with_color(self.color)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        frame.stroke(&Path::circle(Point::new(cx, cy), r), stroke);
        let hands = Path::new(|b| {
            b.move_to(Point::new(cx, cy - r * 0.52));
            b.line_to(Point::new(cx, cy));
            b.line_to(Point::new(cx + r * 0.36, cy + r * 0.24));
        });
        frame.stroke(&hands, stroke);

        vec![frame.into_geometry()]
    }
}

/// Canvas program drawing an `i`-in-circle info glyph for schedule hint banners.
struct InfoGlyph {
    color: Color,
}

impl canvas::Program<Message> for InfoGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width / 2.0;
        let cy = bounds.height / 2.0;
        let r = (bounds.width.min(bounds.height) / 2.0) - 1.5;
        let stroke = Stroke::default()
            .with_width(1.5)
            .with_color(self.color)
            .with_line_cap(LineCap::Round);

        frame.stroke(&Path::circle(Point::new(cx, cy), r), stroke);
        frame.stroke(
            &Path::line(Point::new(cx, cy - 0.5), Point::new(cx, cy + r * 0.48)),
            stroke,
        );
        frame.fill(&Path::circle(Point::new(cx, cy - r * 0.42), 0.9), self.color);

        vec![frame.into_geometry()]
    }
}

fn icon_badge<'a>(icon: CardIcon, accent: Color, alpha: f32) -> Element<'a, Message> {
    container(
        Canvas::new(SchedulerGlyph {
            icon,
            color: faded(accent, alpha),
        })
        .width(20.0)
        .height(20.0),
    )
    .width(42.0)
    .height(42.0)
    .align_x(Horizontal::Center)
    .align_y(Vertical::Center)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(accent, 0.14 * alpha))),
        border: Border {
            color: faded(accent, 0.38 * alpha),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

fn step_button<'a>(
    glyph: &'static str,
    disabled: bool,
    on_press: Message,
    alpha: f32,
) -> Element<'a, Message> {
    let fg = if disabled { rgb(0x5a5e62) } else { rgb(0xd8d4cf) };

    button(
        label(glyph, 14.0, faded(fg, alpha))
            .font(FONT_SEMIBOLD)
            .align_x(Horizontal::Center),
    )
    .width(34.0)
    .height(34.0)
    .padding(0.0)
    .on_press_maybe((!disabled).then_some(on_press))
    .style(move |_, status| {
        let hovered = !disabled
            && matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                faded(rgb(0x303338), alpha)
            } else {
                Color::TRANSPARENT
            })),
            border: Border {
                radius: 7.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    })
    .into()
}

/// Renders a 15-minute `-`/`+` stepper input control for an `HH:MM` schedule field.
fn time_control(
    value: &str,
    field: SchedulerTimeField,
    disabled: bool,
    on_input: fn(String) -> Message,
    alpha: f32,
) -> Element<'_, Message> {
    let mut input = text_input("00:00", value)
        .font(FONT)
        .size(13)
        .line_height(LineHeight::Absolute(16.0.into()))
        .padding(Padding {
            top: 8.0,
            bottom: 8.0,
            left: 6.0,
            right: 6.0,
        })
        .width(62.0)
        .style(crate::components::styles::inline_stepper_input_style(
            disabled, alpha,
        ));

    if !disabled {
        input = input.on_input(on_input).on_submit(Message::SchedulerSave);
    }

    container(
        row![
            container(
                Canvas::new(ClockGlyph {
                    color: faded(rgb(0xd97757), alpha),
                })
                .width(18.0)
                .height(18.0),
            )
            .width(26.0)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
            step_button("−", disabled, Message::SchedulerStepTime(field, -15), alpha),
            container(input)
                .height(Length::Fill)
                .align_y(Vertical::Center),
            step_button("+", disabled, Message::SchedulerStepTime(field, 15), alpha),
        ]
        .spacing(4.0)
        .align_y(Vertical::Center)
        .height(Length::Fill),
    )
    .height(48.0)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 10.0,
        right: 8.0,
    })
    .style(crate::components::styles::bordered_surface_style(rgb(0x1a1d21), rgba(0xffffff1a), 10.0, alpha))
    .into()
}

/// Renders a 1-second `-`/`+` stepper input control for the outbox polling interval.
fn number_control(
    value: &str,
    disabled: bool,
    alpha: f32,
) -> Element<'_, Message> {
    let mut input = text_input("1", value)
        .font(FONT)
        .size(13)
        .line_height(LineHeight::Absolute(16.0.into()))
        .padding(Padding {
            top: 8.0,
            bottom: 8.0,
            left: 8.0,
            right: 8.0,
        })
        .width(64.0)
        .style(crate::components::styles::inline_stepper_input_style(
            disabled, alpha,
        ));

    if !disabled {
        input = input
            .on_input(Message::SchedulerOutboxIntervalChanged)
            .on_submit(Message::SchedulerSave);
    }

    container(
        row![
            step_button("−", disabled, Message::SchedulerStepOutbox(-1), alpha),
            container(input)
                .height(Length::Fill)
                .align_y(Vertical::Center),
            text("scheduler.s")
                .font(FONT_LIGHT)
                .size(11.0)
                .color(faded(rgb(0x898d91), alpha))
                .height(Length::Fill)
                .align_y(Vertical::Center),
            step_button("+", disabled, Message::SchedulerStepOutbox(1), alpha),
        ]
        .spacing(6.0)
        .align_y(Vertical::Center)
        .height(Length::Fill),
    )
    .height(48.0)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 8.0,
        right: 8.0,
    })
    .style(crate::components::styles::bordered_surface_style(rgb(0x1a1d21), rgba(0xffffff1a), 10.0, alpha))
    .into()
}

fn parse_hhmm_frac(raw: &str) -> Option<f32> {
    let mut parts = raw.trim().split(':');
    let h: f32 = parts.next()?.parse().ok()?;
    let m: f32 = parts.next()?.parse().ok()?;
    Some(((h * 60.0 + m) / 1440.0).clamp(0.0, 1.0))
}

struct DayTimelineCanvas {
    backup_time: String,
    reminder_time: String,
    escalation_time: String,
    alpha: f32,
}

impl canvas::Program<Message> for DayTimelineCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let pad_x = 18.0;
        let track_w = (w - pad_x * 2.0).max(40.0);
        let track_y = 22.0;

        // Base 24h track
        let track = Path::rounded_rectangle(
            Point::new(pad_x, track_y - 3.0),
            Size::new(track_w, 6.0),
            3.0.into(),
        );
        frame.fill(&track, faded(rgba(0xffffff14), self.alpha));

        // Subtle hour ticks every 3h, labeled every 6h
        for hour in (0..=24).step_by(3) {
            let x = pad_x + (hour as f32 / 24.0) * track_w;
            let major = hour % 6 == 0;
            let th = if major { 10.0 } else { 5.0 };
            frame.stroke(
                &Path::line(Point::new(x, track_y + 6.0), Point::new(x, track_y + 6.0 + th)),
                Stroke::default()
                    .with_width(1.0)
                    .with_color(faded(rgba(0xffffff22), self.alpha)),
            );
            if major {
                frame.fill_text(canvas::Text {
                    content: format!("{hour:02}:00"),
                    position: Point::new(x - 14.0, track_y + 20.0),
                    color: faded(rgb(0x898d91), self.alpha),
                    size: 9.0.into(),
                    font: FONT_LIGHT,
                    ..canvas::Text::default()
                });
            }
        }

        // Colored pins for each daily job
        let pins = [
            (self.backup_time.as_str(), rgb(0x7fa8d1)),
            (self.reminder_time.as_str(), rgb(0x8faf9a)),
            (self.escalation_time.as_str(), rgb(0xe18b79)),
        ];
        for (raw, col) in pins {
            if let Some(frac) = parse_hhmm_frac(raw) {
                let px = pad_x + frac * track_w;
                frame.fill(&Path::circle(Point::new(px, track_y), 9.0), faded(col, 0.22 * self.alpha));
                frame.fill(&Path::circle(Point::new(px, track_y), 4.6), faded(col, self.alpha));
                frame.fill_text(canvas::Text {
                    content: raw.to_string(),
                    position: Point::new((px - 14.0).clamp(pad_x, w - pad_x - 32.0), 2.0),
                    color: faded(col, self.alpha),
                    size: 9.5.into(),
                    font: FONT_SEMIBOLD,
                    ..canvas::Text::default()
                });
            }
        }

        vec![frame.into_geometry()]
    }
}

fn hint_box(hint: &str, alpha: f32) -> Element<'_, Message> {
    row![
        Canvas::new(InfoGlyph {
            color: faded(rgb(0x898d91), alpha),
        })
        .width(13.0)
        .height(13.0),
        text(hint)
            .font(FONT_LIGHT)
            .size(9.5)
            .color(faded(rgb(0x898d91), alpha))
            .width(Length::Fill),
    ]
    .spacing(6.0)
    .align_y(Vertical::Center)
    .width(Length::Fill)
    .into()
}

fn scheduler_card<'a>(
    s: &'a Scheduler,
    card_idx: usize,
    padding: f32,
    alpha: f32,
    now: Instant,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    crate::components::styles::hover_surface_card(
        content,
        padding,
        s.card_hover[card_idx].interpolate(0.0, 1.0, now),
        alpha,
        Message::SchedulerCardHover(card_idx, true),
        Message::SchedulerCardHover(card_idx, false),
    )
}

#[allow(clippy::too_many_arguments)]
fn setting_card<'a>(
    s: &'a Scheduler,
    card_idx: usize,
    icon: CardIcon,
    accent: Color,
    title: &'a str,
    subtitle: &'a str,
    field_label: &'a str,
    _field_desc: &'a str,
    badge_value: String,
    control: Element<'a, Message>,
    hint: Option<&'a str>,
    card_padding: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let header = row![
        icon_badge(icon, accent, alpha),
        column![
            text(title)
                .font(FONT_BOLD)
                .size(14.0)
                .color(faded(rgb(0xf5f2ee), alpha))
                .width(Length::Fill),
            text(subtitle)
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), alpha))
                .width(Length::Fill),
        ]
        .spacing(2.0)
        .width(Length::Fill),
        container(
            iced::widget::text(badge_value)
                .font(FONT_SEMIBOLD)
                .size(10.5)
                .color(faded(accent, alpha)),
        )
        .padding([4.0, 10.0])
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(accent, 0.14 * alpha))),
            border: Border {
                color: faded(accent, 0.35 * alpha),
                width: 1.0,
                radius: 999.0.into(),
            },
            ..container::Style::default()
        }),
    ]
    .spacing(12.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let control_tray = container(
        row![
            text(field_label)
                .font(FONT_MEDIUM)
                .size(10.5)
                .color(faded(rgb(0xc8c4bf), alpha))
                .width(Length::Fill),
            control,
        ]
        .spacing(12.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
    )
    .padding([8.0, 12.0])
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgba(0xffffff05), alpha))),
        border: Border {
            color: faded(rgba(0xffffff10), alpha),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    });

    let mut items: Vec<Element<'a, Message>> = vec![header.into(), control_tray.into()];

    if let Some(hint_text) = hint {
        items.push(hint_box(hint_text, alpha));
    }

    scheduler_card(
        s,
        card_idx,
        card_padding,
        alpha,
        now,
        column(items).spacing(10.0).width(Length::Fill).into(),
    )
}

/// Renders the redesigned Scheduler workspace page with a top action header,
/// a 2×2 bento grid of schedule cards, and a streamlined Database Backups panel.
pub fn view<'a>(
    s: &'a Scheduler,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let page_padding = (ww * 0.035).clamp(16.0, 34.0);
    let content_w = (ww - page_padding * 2.0).max(0.0);
    let content_h = (ph - page_padding * 2.0).max(0.0);
    let two_col = content_w >= 860.0;
    let compact = content_w < 680.0;
    let narrow = ww < 480.0;
    let card_padding = if narrow { 16.0 } else { 20.0 };
    let title_size = crate::theme::page_title_size(ww);
    let body_alpha = alpha * s.content_anim.interpolate(0.0, 1.0, now);
    let disabled = s.busy();

    let save_caption = if s.busy() {
        "scheduler.processing"
    } else {
        "scheduler.save_settings"
    };

    let reset_btn = action_button(
        "scheduler.reset_changes",
        ButtonKind::Default,
        38.0,
        disabled || s.saved.is_none() || !s.has_changes(),
        Message::SchedulerReset,
        body_alpha,
    );

    let save_btn = action_button(
        save_caption,
        ButtonKind::Primary,
        38.0,
        disabled,
        Message::SchedulerSave,
        body_alpha,
    );

    let title_col = column![
        container(crate::components::controls::page_title_with_help(
            "scheduler.schedule_settings",
            "help.page.scheduler",
            title_size,
            alpha,
        ))
        .width(Length::Fill)
        .height(34.0),
        text("scheduler.automated_system_jobs_and_execution_schedules")
            .font(FONT_LIGHT)
            .size(10.5)
            .color(faded(rgb(0x898d91), alpha)),
    ]
    .spacing(3.0)
    .width(Length::Fill);

    let has_unsaved = s.saved.is_some() && s.has_changes();
    let header_bar: Element<'a, Message> = title_col.into();

    let accent = rgb(0xd97757);
    let col_backup = rgb(0x7fa8d1);
    let col_reminder = rgb(0x8faf9a);
    let col_escalation = rgb(0xe18b79);

    let timeline_card = container(
        column![
            row![
                crate::components::controls::chip("scheduler.database_backup", col_backup, body_alpha),
                crate::components::controls::chip("scheduler.payment_reminders", col_reminder, body_alpha),
                crate::components::controls::chip("scheduler.payment_escalation", col_escalation, body_alpha),
                space().width(Length::Fill),
                crate::components::controls::chip(
                    format!("Outbox · {}s", s.outbox_interval.trim()),
                    accent,
                    body_alpha,
                ),
            ]
            .spacing(12.0)
            .align_y(Vertical::Center)
            .wrap(),
            Canvas::new(DayTimelineCanvas {
                backup_time: s.backup_time.clone(),
                reminder_time: s.reminder_time.clone(),
                escalation_time: s.escalation_time.clone(),
                alpha: body_alpha,
            })
            .width(Length::Fill)
            .height(54.0),
        ]
        .spacing(10.0)
        .width(Length::Fill),
    )
    .padding(Padding {
        top: 14.0,
        bottom: 12.0,
        left: card_padding,
        right: card_padding,
    })
    .width(Length::Fill)
    .style(crate::components::styles::surface_card_style(body_alpha));

    let backup_card = setting_card(
        s,
        0,
        CardIcon::Backup,
        col_backup,
        "scheduler.database_backup",
        "scheduler.configure_automated_daily_backup_schedule",
        "scheduler.run_time",
        "scheduler.daily_time_to_run_automated_database_backups",
        s.backup_time.clone(),
        time_control(
            &s.backup_time,
            SchedulerTimeField::Backup,
            disabled,
            Message::SchedulerBackupTimeChanged,
            body_alpha,
        ),
        None,
        card_padding,
        body_alpha,
        now,
    );

    let reminder_card = setting_card(
        s,
        1,
        CardIcon::Reminder,
        col_reminder,
        "scheduler.payment_reminders",
        "scheduler.configure_automated_payment_reminder_schedule",
        "scheduler.reminder_time",
        "scheduler.daily_time_to_check_and_send_upcoming_payment_re",
        s.reminder_time.clone(),
        time_control(
            &s.reminder_time,
            SchedulerTimeField::Reminder,
            disabled,
            Message::SchedulerReminderTimeChanged,
            body_alpha,
        ),
        None,
        card_padding,
        body_alpha,
        now,
    );

    let escalation_card = setting_card(
        s,
        2,
        CardIcon::Escalation,
        col_escalation,
        "scheduler.payment_escalation",
        "scheduler.configure_overdue_payment_escalation_schedule",
        "scheduler.escalation_time",
        "scheduler.daily_time_to_escalate_overdue_payments",
        s.escalation_time.clone(),
        time_control(
            &s.escalation_time,
            SchedulerTimeField::Escalation,
            disabled,
            Message::SchedulerEscalationTimeChanged,
            body_alpha,
        ),
        Some("scheduler.escalation_time_must_be_later_than_payment_remin"),
        card_padding,
        body_alpha,
        now,
    );

    let outbox_card = setting_card(
        s,
        3,
        CardIcon::Outbox,
        accent,
        "scheduler.outbox_publisher",
        "scheduler.configure_event_outbox_polling_frequency",
        "scheduler.polling_interval",
        "scheduler.interval_between_consecutive_outbox_event_pollin",
        format!("{}s", s.outbox_interval.trim()),
        number_control(&s.outbox_interval, disabled, body_alpha),
        Some("scheduler.minimum_polling_interval_is_1_second"),
        card_padding,
        body_alpha,
        now,
    );

    let schedule_grid: Element<'a, Message> = if two_col {
        column![
            row![
                container(backup_card).width(Length::Fill),
                container(reminder_card).width(Length::Fill),
            ]
            .spacing(14.0)
            .width(Length::Fill),
            row![
                container(escalation_card).width(Length::Fill),
                container(outbox_card).width(Length::Fill),
            ]
            .spacing(14.0)
            .width(Length::Fill),
        ]
        .spacing(14.0)
        .width(Length::Fill)
        .into()
    } else {
        column![backup_card, reminder_card, escalation_card, outbox_card]
            .spacing(14.0)
            .width(Length::Fill)
            .into()
    };

    let backups_busy = s.backup_creating || s.backup_restoring;
    let create_backup_label = if s.backup_creating {
        "scheduler.backup_creating"
    } else {
        "scheduler.backup_create_now"
    };
    let create_backup_btn = action_button(
        create_backup_label,
        ButtonKind::Primary,
        36.0,
        backups_busy,
        Message::SchedulerBackupCreate,
        body_alpha,
    );
    let upload_restore_btn = action_button(
        "scheduler.backup_upload_restore",
        ButtonKind::Default,
        36.0,
        backups_busy,
        Message::SchedulerBackupPickFile,
        body_alpha,
    );
    let refresh_backups_btn = crate::components::controls::refresh_button(
        36.0,
        s.backups_loading || s.backup_restoring,
        Message::SchedulerBackupsRefresh,
        body_alpha,
        now,
    );

    let backups_title = row![
        icon_badge(CardIcon::Backup, accent, body_alpha),
        column![
            text("scheduler.backups_title")
                .font(FONT_BOLD)
                .size(14.5)
                .color(faded(rgb(0xf5f2ee), body_alpha))
                .width(Length::Fill),
            text("scheduler.backups_subtitle")
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), body_alpha))
                .width(Length::Fill),
        ]
        .spacing(2.0)
        .width(Length::Fill),
    ]
    .spacing(12.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let backups_header_bar: Element<'a, Message> = if compact {
        column![
            backups_title,
            column![create_backup_btn, upload_restore_btn, refresh_backups_btn]
                .spacing(8.0)
                .width(Length::Fill),
        ]
        .spacing(12.0)
        .width(Length::Fill)
        .into()
    } else {
        row![
            backups_title,
            container(create_backup_btn).width(164.0),
            container(upload_restore_btn).width(184.0),
            container(refresh_backups_btn).width(148.0),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into()
    };

    let mut backups_items: Vec<Element<'a, Message>> = vec![
        backups_header_bar,
        divider(rgba(0xffffff14), body_alpha),
    ];

    if let Some(pending) = s.pending_restore.as_ref() {
        let warn_msg = crate::i18n::tf("scheduler.backup_confirm_warning", &[pending.file_name()]);
        let confirm_label = if s.backup_restoring {
            "scheduler.backup_restoring"
        } else {
            "scheduler.backup_confirm_btn"
        };
        let confirm_box = container(
            column![
                text("scheduler.backup_confirm_title")
                    .font(FONT_SEMIBOLD)
                    .size(12.0)
                    .color(faded(rgb(0xe18b79), body_alpha)),
                iced::widget::text(warn_msg)
                    .font(FONT)
                    .size(10.5)
                    .color(faded(rgb(0xf5f2ee), body_alpha))
                    .width(Length::Fill),
                row![
                    container(action_button(
                        confirm_label,
                        ButtonKind::Danger,
                        36.0,
                        s.backup_restoring,
                        Message::SchedulerBackupConfirmRestore,
                        body_alpha,
                    ))
                    .width(210.0),
                    container(action_button(
                        "common.cancel",
                        ButtonKind::Default,
                        36.0,
                        s.backup_restoring,
                        Message::SchedulerBackupCancelRestore,
                        body_alpha,
                    ))
                    .width(120.0),
                ]
                .spacing(10.0)
                .height(36.0),
            ]
            .spacing(8.0)
            .width(Length::Fill),
        )
        .padding(Padding {
            top: 12.0,
            bottom: 12.0,
            left: 14.0,
            right: 14.0,
        })
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(rgba(0xe18b791a), body_alpha))),
            border: Border {
                color: faded(rgba(0xe18b7966), body_alpha),
                width: 1.0,
                radius: 10.0.into(),
            },
            ..container::Style::default()
        });
        backups_items.push(confirm_box.into());
    }

    if s.backups_loading && s.backups.is_empty() {
        backups_items.push(
            text("common.loading")
                .font(FONT_LIGHT)
                .size(11.0)
                .color(faded(rgb(0x898d91), body_alpha))
                .into(),
        );
    } else if s.backups.is_empty() {
        let empty_box = container(
            column![
                icon_badge(CardIcon::Backup, accent, body_alpha),
                text("scheduler.backup_empty")
                    .font(FONT_SEMIBOLD)
                    .size(12.0)
                    .color(faded(rgb(0xf5f2ee), body_alpha)),
                text("scheduler.backup_empty_hint")
                    .font(FONT_LIGHT)
                    .size(10.5)
                    .color(faded(rgb(0x898d91), body_alpha)),
            ]
            .spacing(6.0)
            .align_x(Horizontal::Center)
            .width(Length::Fill),
        )
        .padding([20, 16])
        .width(Length::Fill)
        .style(crate::components::styles::bordered_surface_style(
            rgb(0x1a1d21),
            rgba(0xffffff10),
            10.0,
            body_alpha,
        ));
        backups_items.push(empty_box.into());
    } else {
        for (idx, entry) in s.backups.iter().enumerate() {
            let is_latest = idx == 0;
            let meta = format!(
                "{}  ·  {}",
                format_file_size(entry.size_bytes),
                entry
                    .modified_at
                    .get(..19)
                    .unwrap_or(entry.modified_at.as_str())
                    .replace('T', " ")
            );
            let restore_btn = action_button(
                "scheduler.backup_restore",
                ButtonKind::Default,
                32.0,
                backups_busy,
                Message::SchedulerBackupRequestRestore(entry.file.clone()),
                body_alpha,
            );
            let dot_col = if is_latest { col_reminder } else { rgb(0x6c7075) };
            let item_row = container(
                row![
                    container(space().width(8.0).height(8.0))
                        .width(8.0)
                        .height(8.0)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(faded(dot_col, body_alpha))),
                            border: Border {
                                radius: 999.0.into(),
                                ..Border::default()
                            },
                            ..container::Style::default()
                        }),
                    column![
                        iced::widget::text(entry.file.as_str())
                            .font(FONT_SEMIBOLD)
                            .size(12.0)
                            .color(faded(rgb(0xf5f2ee), body_alpha)),
                        iced::widget::text(meta)
                            .font(FONT_LIGHT)
                            .size(10.0)
                            .color(faded(rgb(0x898d91), body_alpha)),
                    ]
                    .spacing(2.0)
                    .width(Length::Fill),
                    container(restore_btn).width(126.0),
                ]
                .spacing(12.0)
                .align_y(Vertical::Center)
                .width(Length::Fill),
            )
            .padding(Padding {
                top: 10.0,
                bottom: 10.0,
                left: 14.0,
                right: 14.0,
            })
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(
                    if is_latest { rgba(0xffffff08) } else { rgba(0xffffff04) },
                    body_alpha,
                ))),
                border: Border {
                    color: faded(
                        if is_latest { rgba(0x8faf9a44) } else { rgba(0xffffff10) },
                        body_alpha,
                    ),
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..container::Style::default()
            });
            backups_items.push(item_row.into());
        }
    }

    let backups_mgmt_card = scheduler_card(
        s,
        5,
        card_padding,
        body_alpha,
        now,
        column(backups_items).spacing(12.0).width(Length::Fill).into(),
    );

    let scroll_items: Vec<Element<'a, Message>> = vec![
        crate::components::styles::with_spotlight(timeline_card, body_alpha),
        schedule_grid,
        backups_mgmt_card,
    ];

    let scroll_extra = 11.0_f32.min(page_padding);
    let scroll_body = page_scroll(
        Page::Scheduler,
        column(crate::components::animation::stagger_items(scroll_items, 1))
            .spacing(16.0)
            .width(Length::Fill),
        4.0,
        scroll_extra,
        8.0,
        alpha,
    );

    let mut main_col = column![
        container(column![header_bar, space().height(16.0)].width(Length::Fill))
            .width(content_w),
        container(scroll_body)
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(content_h);

    if has_unsaved || s.saving {
        let dot = container(space().width(8.0).height(8.0)).style(move |_| container::Style {
            background: Some(Background::Color(faded(accent, body_alpha))),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
        let bar_content: Element<'a, Message> = if compact {
            column![
                row![
                    dot,
                    text("scheduler.unsaved_changes")
                        .font(FONT_MEDIUM)
                        .size(11.0)
                        .color(faded(rgb(0xf5f2ee), body_alpha))
                        .width(Length::Fill),
                ]
                .spacing(8.0)
                .align_y(Vertical::Center),
                row![
                    container(reset_btn).width(Length::Fill),
                    container(save_btn).width(Length::Fill),
                ]
                .spacing(10.0)
                .height(38.0),
            ]
            .spacing(10.0)
            .width(Length::Fill)
            .into()
        } else {
            row![
                dot,
                text("scheduler.unsaved_changes")
                    .font(FONT_MEDIUM)
                    .size(11.5)
                    .color(faded(rgb(0xf5f2ee), body_alpha))
                    .width(Length::Fill),
                container(reset_btn).width(168.0),
                container(save_btn).width(184.0),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center)
            .width(Length::Fill)
            .into()
        };

        let sticky_bar = container(
            container(bar_content)
                .padding([10, 14])
                .width(content_w)
                .style(crate::components::styles::bordered_surface_style(
                    rgb(0x212428),
                    rgba(0xd9775766),
                    12.0,
                    body_alpha,
                )),
        )
        .padding(Padding {
            top: 10.0,
            ..Padding::ZERO
        })
        .width(Length::Fill);

        main_col = main_col.push(sticky_bar);
    }

    let body = container(main_col)
    .padding(Padding {
        top: 24.0,
        bottom: page_padding,
        left: page_padding,
        right: (page_padding - scroll_extra).max(0.0),
    })
    .width(ww)
    .height(ph);

    at(wx, wy, ww, ph, body)
}
