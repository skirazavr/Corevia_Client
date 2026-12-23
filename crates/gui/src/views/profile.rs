//! User profile, avatar management, password update, and active-session view.
//!
//! Renders three stacked interactive cards inside `Profile`:
//! 1. **Avatar management** — circular image/placeholder canvas, native file
//!    picker via `pick_avatar_file`, pending upload highlight, and delete
//!    confirmation modal.
//! 2. **Password rotation** — secure inputs with an animated 5-step
//!    `StrengthBar` canvas driven by `corevia_core::security::password_strength`.
//! 3. **Active sessions** — list of signed-in devices with per-session or
//!    bulk revocation for non-current sessions.

use crate::views::shell::Page;
use crate::components::controls::{
    action_button, chip, confirm_modal, divider as hairline, field_caption, help_icon, page_scroll,
    ButtonKind,
};
use crate::theme::{at, faded, label, mix, rgb, rgba, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD};
use crate::Message;
use corevia_core::avatar::{prepare_picked_avatar, PendingAvatar, PreparedAvatar, AVATAR_PIXEL_SIZE};
use corevia_core::notifications::format_notification_date;
use corevia_core::platform::UserSessionEntry;
use corevia_core::security::{password_strength, password_strength_text};
use iced::alignment::{Horizontal, Vertical};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::text::LineHeight;
use crate::i18n::text;
use iced::widget::{column, container, image, mouse_area, row, space, stack, text_input};
use iced::{
    Animation, Background, Border, Color, ContentFit, Element, Length, Padding, Point, Rectangle,
    Renderer, Size, Theme,
};
use std::f32::consts::TAU;
use std::time::Instant;

/// Widget ID for the current-password input field.
pub const CURRENT_PASSWORD_ID: &str = "profile-current-password";
/// Widget ID for the new-password input field.
pub const NEW_PASSWORD_ID: &str = "profile-new-password";
/// Widget ID for the password-confirmation input field.
pub const CONFIRM_PASSWORD_ID: &str = "profile-confirm-password";

/// Identifies animated interactive buttons on the Profile page and its modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileButton {
    /// Opens the native file dialog to select a new avatar image.
    PickAvatar,
    /// Uploads the staged pending avatar image to the server.
    UploadAvatar,
    /// Opens the avatar removal confirmation modal.
    DeleteAvatar,
    /// Submits the password change form.
    ChangePassword,
    /// Cancels the avatar removal modal.
    ModalCancel,
    /// Confirms permanent removal of the current avatar.
    ModalConfirm,
}

impl ProfileButton {
    /// Total number of button variants tracked in hover/press animation arrays.
    const COUNT: usize = 6;

    /// Maps a button variant to its fixed index in `Profile::btn_hover` and `Profile::btn_press`.
    fn index(self) -> usize {
        match self {
            ProfileButton::PickAvatar => 0,
            ProfileButton::UploadAvatar => 1,
            ProfileButton::DeleteAvatar => 2,
            ProfileButton::ChangePassword => 3,
            ProfileButton::ModalCancel => 4,
            ProfileButton::ModalConfirm => 5,
        }
    }
}

/// Identifies the top-level profile section cards for hover animations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileCardId {
    /// Profile photo card.
    Avatar,
    /// Password change card.
    Password,
    /// Active device sessions card.
    Sessions,
}

impl ProfileCardId {
    /// Maps a card identifier to its slot in `Profile::card_hover`.
    fn index(self) -> usize {
        match self {
            ProfileCardId::Avatar => 0,
            ProfileCardId::Password => 1,
            ProfileCardId::Sessions => 2,
        }
    }
}

use crate::components::animation::anim_out;

use crate::components::animation::anim_in_out;

/// Opens an async native file dialog for JPEG/PNG images and prepares the
/// selected bytes into a resized `PreparedAvatar`.
///
/// Returns `None` if the user cancels the dialog, or `Some(Err(..))` if
/// image decoding or validation fails.
pub async fn pick_avatar_file() -> Option<Result<PreparedAvatar, String>> {
    let file = rfd::AsyncFileDialog::new()
        .set_title(crate::i18n::t("profile.choose_image"))
        .add_filter(crate::i18n::t("profile.images_jpeg_png"), &["jpg", "jpeg", "png"])
        .pick_file()
        .await?;

    let bytes = file.read().await;
    Some(prepare_picked_avatar(bytes))
}

/// Maps a 0–5 password strength score to its indicator color.
fn strength_color_for(score: u8) -> Color {
    match score {
        0 | 1 => rgb(0xfb7185),
        2 => rgb(0xfb923c),
        3 => rgb(0xfacc15),
        4 => rgb(0xa3e635),
        _ => rgb(0x34d399),
    }
}

/// State container for the Profile page, covering avatar staging, password
/// rotation, active sessions, and card/button hover animations.
pub struct Profile {
    pub username: String,
    pub avatar: Option<image::Handle>,
    pub has_avatar: bool,
    pub avatar_visible: bool,
    pub pending_avatar: Option<PendingAvatar>,
    pub avatar_message: String,
    pub avatar_success: bool,
    pub avatar_busy: bool,

    pub current_password: String,
    pub new_password: String,
    pub confirm_password: String,
    pub password_message: String,
    pub password_success: bool,
    pub password_busy: bool,
    pub password_strength: u8,

    pub confirm_delete: bool,
    confirm_anim: Animation<bool>,
    pending_border_anim: Animation<bool>,

    strength_from: f32,
    strength_to: f32,
    strength_color_from: Color,
    strength_color_to: Color,
    strength_anim: Animation<bool>,

    pub sessions: Vec<UserSessionEntry>,
    pub sessions_loading: bool,

    pub mfa_enabled: bool,
    pub mfa_remaining_codes: i64,
    pub mfa_setup_secret: Option<String>,
    pub mfa_setup_uri: Option<String>,
    pub mfa_qr_data: Option<iced::widget::qr_code::Data>,
    pub mfa_recovery_codes: Vec<String>,
    pub mfa_code_input: String,
    pub mfa_busy: bool,
    pub mfa_error: String,
    pub passkeys: Vec<corevia_core::flexibility::PasskeyEntry>,
    pub passkey_label: String,
    pub passkey_busy: bool,
    pub passkey_error: String,
    pub webauthn_available: bool,

    card_hover: [Animation<bool>; 3],
    btn_hover: [Animation<bool>; ProfileButton::COUNT],
    btn_press: [Animation<bool>; ProfileButton::COUNT],
}

impl Profile {
    /// Creates a fresh `Profile` state with empty credentials and reset animations.
    pub fn new() -> Self {
        Self {
            username: String::new(),
            avatar: None,
            has_avatar: false,
            avatar_visible: false,
            pending_avatar: None,
            avatar_message: String::new(),
            avatar_success: false,
            avatar_busy: false,

            current_password: String::new(),
            new_password: String::new(),
            confirm_password: String::new(),
            password_message: String::new(),
            password_success: false,
            password_busy: false,
            password_strength: 0,

            confirm_delete: false,
            confirm_anim: anim_out(false, 220),
            pending_border_anim: anim_out(false, 160),

            strength_from: 0.0,
            strength_to: 0.0,
            strength_color_from: strength_color_for(0),
            strength_color_to: strength_color_for(0),
            strength_anim: anim_out(true, 200),

            sessions: Vec::new(),
            sessions_loading: false,

            mfa_enabled: false,
            mfa_remaining_codes: 0,
            mfa_setup_secret: None,
            mfa_setup_uri: None,
            mfa_qr_data: None,
            mfa_recovery_codes: Vec::new(),
            mfa_code_input: String::new(),
            mfa_busy: false,
            mfa_error: String::new(),
            passkeys: Vec::new(),
            passkey_label: String::new(),
            passkey_busy: false,
            passkey_error: String::new(),
            webauthn_available: corevia_core::webauthn::is_available(),

            card_hover: std::array::from_fn(|_| anim_in_out(false, 150)),
            btn_hover: std::array::from_fn(|_| anim_in_out(false, 150)),
            btn_press: std::array::from_fn(|_| anim_in_out(false, 120)),
        }
    }

    /// Initializes profile state when entering an authenticated session for
    /// `username`, clearing any stale passwords, sessions, and animations.
    pub fn enter(&mut self, username: String, has_avatar: bool) {
        self.username = username;
        self.avatar = None;
        self.has_avatar = has_avatar;
        self.avatar_visible = false;
        self.pending_avatar = None;
        self.avatar_message.clear();
        self.avatar_success = false;
        self.avatar_busy = false;

        self.current_password.clear();
        self.new_password.clear();
        self.confirm_password.clear();
        self.password_message.clear();
        self.password_success = false;
        self.password_busy = false;
        self.password_strength = 0;

        self.confirm_delete = false;
        self.confirm_anim = anim_out(false, 220);
        self.pending_border_anim = anim_out(false, 160);
        self.strength_from = 0.0;
        self.strength_to = 0.0;
        self.strength_color_from = strength_color_for(0);
        self.strength_color_to = strength_color_for(0);
        self.strength_anim = anim_out(true, 200);
        self.sessions.clear();
        self.sessions_loading = false;
        self.mfa_enabled = false;
        self.mfa_remaining_codes = 0;
        self.mfa_setup_secret = None;
        self.mfa_setup_uri = None;
        self.mfa_qr_data = None;
        self.mfa_recovery_codes.clear();
        self.mfa_code_input.clear();
        self.mfa_busy = false;
        self.mfa_error.clear();
        self.passkeys.clear();
        self.passkey_label.clear();
        self.passkey_busy = false;
        self.passkey_error.clear();
        self.card_hover = std::array::from_fn(|_| anim_in_out(false, 150));
        self.btn_hover = std::array::from_fn(|_| anim_in_out(false, 150));
        self.btn_press = std::array::from_fn(|_| anim_in_out(false, 120));
    }

    /// Stores freshly generated 2FA setup secret and pre-encodes the `otpauth://` QR matrix.
    pub fn set_mfa_setup(&mut self, secret: String, otpauth_uri: String) {
        self.mfa_qr_data = iced::widget::qr_code::Data::new(&otpauth_uri).ok();
        self.mfa_setup_secret = Some(secret);
        self.mfa_setup_uri = Some(otpauth_uri);
        self.mfa_code_input.clear();
    }

    /// Clears transient 2FA setup secret, URI, and cached QR matrix after confirmation.
    pub fn clear_mfa_setup(&mut self) {
        self.mfa_setup_secret = None;
        self.mfa_setup_uri = None;
        self.mfa_qr_data = None;
        self.mfa_code_input.clear();
    }

    /// Clears sensitive password fields and closes the avatar deletion modal.
    pub fn clear_sensitive(&mut self) {
        self.current_password.clear();
        self.new_password.clear();
        self.confirm_password.clear();
        self.confirm_delete = false;
        self.confirm_anim = anim_out(false, 220);
    }

    /// Returns `true` when a newly picked avatar is staged for upload.
    pub fn avatar_pending(&self) -> bool {
        self.pending_avatar.is_some()
    }

    /// Updates the displayed avatar from decoded RGBA pixels fetched from the
    /// server, or clears the avatar state if `rgba` is `None`.
    pub fn set_loaded_avatar(&mut self, rgba: Option<Vec<u8>>, now: Instant) {
        match rgba {
            Some(pixels) => {
                self.avatar = Some(image::Handle::from_rgba(
                    AVATAR_PIXEL_SIZE,
                    AVATAR_PIXEL_SIZE,
                    pixels,
                ));
                self.avatar_visible = true;
            }
            None => {
                self.clear_avatar(now);
            }
        }
    }

    /// Stages a locally picked `PreparedAvatar` for preview and activates the
    /// accent border animation until uploaded or cleared.
    pub fn set_picked_avatar(&mut self, picked: PreparedAvatar, now: Instant) {
        self.pending_avatar = Some(picked.pending);
        self.avatar = Some(image::Handle::from_rgba(
            AVATAR_PIXEL_SIZE,
            AVATAR_PIXEL_SIZE,
            picked.rgba,
        ));
        self.avatar_visible = true;
        self.avatar_message.clear();
        self.pending_border_anim.go_mut(true, now);
    }

    /// Finalizes a successful avatar upload, clearing the pending payload and
    /// displaying a localized confirmation message.
    pub fn set_avatar_uploaded(&mut self, now: Instant) {
        self.avatar_busy = false;
        self.pending_avatar = None;
        self.has_avatar = true;
        self.avatar_success = true;
        self.avatar_message = crate::i18n::t("profile.profile_photo_updated").to_string();
        self.pending_border_anim.go_mut(false, now);
    }

    /// Removes the active and pending avatar handles and resets `has_avatar`.
    pub fn clear_avatar(&mut self, now: Instant) {
        self.pending_avatar = None;
        self.avatar = None;
        self.has_avatar = false;
        self.avatar_visible = false;
        self.pending_border_anim.go_mut(false, now);
    }

    /// Records an avatar operation failure message and clears `avatar_busy`.
    pub fn set_avatar_error(&mut self, message: impl Into<String>) {
        self.avatar_busy = false;
        self.avatar_success = false;
        self.avatar_message = message.into();
    }

    /// Updates `new_password`, clears previous feedback, and smoothly animates
    /// the strength meter to the newly computed score.
    pub fn set_new_password(&mut self, value: String, now: Instant) {
        self.new_password = value;
        self.password_message.clear();
        let next = password_strength(&self.new_password);
        self.animate_strength(next, now);
    }

    /// Clears all password inputs after a successful password change and
    /// animates the strength bar back to zero.
    pub fn reset_passwords_success(&mut self, now: Instant) {
        self.password_busy = false;
        self.current_password.clear();
        self.new_password.clear();
        self.confirm_password.clear();
        self.animate_strength(0, now);
        self.password_success = true;
        self.password_message = crate::i18n::t("profile.password_updated").to_string();
    }

    /// Records a password-change error message and clears `password_busy`.
    pub fn set_password_error(&mut self, message: impl Into<String>) {
        self.password_busy = false;
        self.password_success = false;
        self.password_message = message.into();
    }

    /// Transitions the strength-bar fraction and tint from their current
    /// interpolated values to the target score `next`.
    fn animate_strength(&mut self, next: u8, now: Instant) {
        if next == self.password_strength {
            return;
        }

        let t = self.strength_anim.interpolate(0.0, 1.0, now);
        self.strength_from = self.strength_from + (self.strength_to - self.strength_from) * t;
        self.strength_color_from = mix(self.strength_color_from, self.strength_color_to, t);

        self.password_strength = next;
        self.strength_to = next as f32 / 5.0;
        self.strength_color_to = strength_color_for(next);
        self.strength_anim = anim_out(false, 200);
        self.strength_anim.go_mut(true, now);
    }

    /// Opens or closes the avatar deletion confirmation modal, resetting modal
    /// button hover/press states when closing.
    pub fn set_confirm_delete(&mut self, open: bool, now: Instant) {
        self.confirm_delete = open;
        self.confirm_anim.go_mut(open, now);

        if !open {
            for btn in [ProfileButton::ModalCancel, ProfileButton::ModalConfirm] {
                self.btn_hover[btn.index()].go_mut(false, now);
                self.btn_press[btn.index()].go_mut(false, now);
            }
        }
    }

    /// Updates the hover animation for `card`.
    pub fn set_card_hover(&mut self, card: ProfileCardId, hovered: bool, now: Instant) {
        self.card_hover[card.index()].go_mut(hovered, now);
    }

    /// Updates the hover animation for `btn`, clearing its press state on exit.
    pub fn set_button_hover(&mut self, btn: ProfileButton, hovered: bool, now: Instant) {
        self.btn_hover[btn.index()].go_mut(hovered, now);

        if !hovered {
            self.btn_press[btn.index()].go_mut(false, now);
        }
    }

    /// Updates the press animation for `btn`.
    pub fn set_button_press(&mut self, btn: ProfileButton, pressed: bool, now: Instant) {
        self.btn_press[btn.index()].go_mut(pressed, now);
    }

    /// Returns `true` if the avatar deletion modal is open or fading out.
    pub fn modal_visible(&self, now: Instant) -> bool {
        self.confirm_delete || self.confirm_anim.interpolate(0.0, 1.0, now) > 0.001
    }

    /// Returns `true` while any profile card, button, border, strength, or
    /// confirmation modal animation is running.
    pub fn animating(&self, now: Instant) -> bool {
        self.confirm_anim.is_animating(now)
            || self.pending_border_anim.is_animating(now)
            || self.strength_anim.is_animating(now)
            || self.card_hover.iter().any(|a| a.is_animating(now))
            || self.btn_hover.iter().any(|a| a.is_animating(now))
            || self.btn_press.iter().any(|a| a.is_animating(now))
    }
}

#[allow(clippy::too_many_arguments)]
fn app_button<'a>(
    p: &'a Profile,
    id: ProfileButton,
    caption: &'a str,
    kind: ButtonKind,
    height: f32,
    disabled: bool,
    on_click: Message,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let idx = id.index();
    let hov = if disabled {
        0.0
    } else {
        p.btn_hover[idx].interpolate(0.0, 1.0, now)
    };
    let prs = if disabled {
        0.0
    } else {
        p.btn_press[idx].interpolate(0.0, 1.0, now)
    };

    let bg = if disabled {
        rgb(0x292b2e)
    } else {
        match kind {
            ButtonKind::Primary => {
                let h = mix(rgb(0xd97757), rgb(0xe48768), hov);
                mix(h, rgb(0xb85f46), prs)
            }
            ButtonKind::Danger => mix(rgb(0x292322), rgb(0x3b2926), hov),
            ButtonKind::Default => mix(rgb(0x222426), rgb(0x343638), hov),
        }
    };

    let border_color = match kind {
        ButtonKind::Primary => rgb(0xd97757),
        ButtonKind::Danger => rgb(0x75443d),
        ButtonKind::Default => rgb(0x49403c),
    };

    let text_color = kind.text_color(disabled);

    let font_size = (height * 0.29).max(11.0);

    let box_el = container(
        label(caption, font_size, faded(text_color, alpha))
            .font(FONT_SEMIBOLD)
            .align_x(Horizontal::Center),
    )
    .width(Length::Fill)
    .height(height)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 8.0,
        right: 8.0,
    })
    .style(crate::components::styles::bordered_surface_style(
        bg,
        border_color,
        10.0,
        alpha,
    ));

    if disabled {
        box_el.into()
    } else {
        mouse_area(box_el)
            .on_enter(Message::ProfileButtonHover(id, true))
            .on_exit(Message::ProfileButtonHover(id, false))
            .on_press(Message::ProfileButtonPress(id, true))
            .on_release(on_click)
            .interaction(mouse::Interaction::Pointer)
            .into()
    }
}

/// Canvas program drawing the circular avatar ring and, when no photo is
/// loaded, a clipped head-and-shoulders silhouette placeholder.
struct AvatarCanvas {
    show_placeholder: bool,
    border_color: Color,
    alpha: f32,
}

impl canvas::Program<Message> for AvatarCanvas {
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
        let s = bounds.width.min(bounds.height);
        let cx = bounds.width / 2.0;
        let cy = bounds.height / 2.0;
        let r = s / 2.0;

        if self.show_placeholder {
            frame.fill(
                &Path::circle(Point::new(cx, cy), r),
                faded(rgb(0x2a2d31), self.alpha),
            );

            let glyph = faded(rgb(0x6b6460), self.alpha);

            let head_r = s * 0.17;
            frame.fill(&Path::circle(Point::new(cx, s * 0.20 + head_r), head_r), glyph);

            let sh_rx = s * 0.32;
            let sh_ry = s * 0.25;
            let sh_cy = s * 0.62 + sh_ry;
            let clip_r = (r - 0.5).max(1.0);
            let steps = 64usize;

            let shoulders = Path::new(|b| {
                for i in 0..=steps {
                    let angle = TAU * (i as f32 / steps as f32);
                    let mut px = cx + sh_rx * angle.cos();
                    let mut py = sh_cy + sh_ry * angle.sin();
                    let dx = px - cx;
                    let dy = py - cy;
                    let dist = dx.hypot(dy);

                    if dist > clip_r {
                        let scale = clip_r / dist;
                        px = cx + dx * scale;
                        py = cy + dy * scale;
                    }

                    if i == 0 {
                        b.move_to(Point::new(px, py));
                    } else {
                        b.line_to(Point::new(px, py));
                    }
                }
                b.close();
            });

            frame.fill(&shoulders, glyph);
        }

        frame.stroke(
            &Path::circle(Point::new(cx, cy), (r - 0.5).max(1.0)),
            Stroke::default()
                .with_width(1.0)
                .with_color(faded(self.border_color, self.alpha)),
        );

        vec![frame.into_geometry()]
    }
}

/// Canvas program rendering the rounded pill password-strength progress bar.
struct StrengthBar {
    fraction: f32,
    color: Color,
    alpha: f32,
}

impl canvas::Program<Message> for StrengthBar {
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
        let h = bounds.height;
        let radius = (h / 2.0).into();

        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, bounds.size(), radius),
            faded(rgba(0xffffff14), self.alpha),
        );

        let fill_w = (bounds.width * self.fraction.clamp(0.0, 1.0)).max(0.0);
        if fill_w >= 1.0 {
            frame.fill(
                &Path::rounded_rectangle(Point::ORIGIN, Size::new(fill_w, h), radius),
                faded(self.color, self.alpha),
            );
        }

        vec![frame.into_geometry()]
    }
}

fn card_header<'a>(
    title: &'a str,
    subtitle: &'a str,
    help_key: &'static str,
    alpha: f32,
) -> Element<'a, Message> {
    column![
        container(
            row![
                text(title)
                    .font(FONT_BOLD)
                    .size(17.0)
                    .color(faded(rgb(0xf5f2ee), alpha)),
                help_icon(help_key, alpha),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center),
        )
        .width(Length::Fill)
        .height(28.0)
        .align_y(Vertical::Center),
        space().height(2.0),
        container(label(subtitle, 10.0, faded(rgb(0x898d91), alpha)).font(FONT_LIGHT))
            .width(Length::Fill)
            .height(18.0),
    ]
    .width(Length::Fill)
    .into()
}

fn divider<'a>(alpha: f32) -> Element<'a, Message> {
    hairline(rgba(0xffffff1c), alpha)
}

fn profile_card<'a>(
    p: &'a Profile,
    id: ProfileCardId,
    padding: f32,
    alpha: f32,
    now: Instant,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    crate::components::styles::hover_surface_card(
        content,
        padding,
        p.card_hover[id.index()].interpolate(0.0, 1.0, now),
        alpha,
        Message::ProfileCardHover(id, true),
        Message::ProfileCardHover(id, false),
    )
}

fn profile_field<'a>(
    id: &'static str,
    caption: &str,
    placeholder: &'static str,
    hint: Option<&'a str>,
    value: &'a str,
    on_input: fn(String) -> Message,
    alpha: f32,
) -> Element<'a, Message> {
    let input = text_input(crate::i18n::t(placeholder), value)
        .id(id)
        .secure(true)
        .on_input(on_input)
        .on_submit(Message::ProfileChangePassword)
        .font(FONT)
        .size(12)
        .line_height(LineHeight::Absolute(16.0.into()))
        .padding(Padding {
            top: 18.0,
            bottom: 18.0,
            left: 16.0,
            right: 16.0,
        })
        .width(Length::Fill)
        .style(crate::components::styles::form_input_style(alpha));

    let mut items: Vec<Element<'a, Message>> = vec![
        field_caption(caption, alpha),
        space().height(8.0).into(),
        container(input).width(Length::Fill).height(54.0).into(),
    ];

    if let Some(hint_text) = hint {
        items.push(space().height(4.0).into());
        items.push(
            container(label(hint_text, 9.0, faded(rgb(0x7d8286), alpha)).font(FONT_LIGHT))
                .width(Length::Fill)
                .height(16.0)
                .into(),
        );
    }

    column(items).width(Length::Fill).into()
}

/// Renders the Profile workspace page (avatar photo controls, password change
/// form with strength meter, and active session list).
pub fn view<'a>(
    p: &'a Profile,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let compact = ww < 760.0;
    let narrow = ww < 480.0;
    let page_padding = (ww * 0.035).clamp(16.0, 34.0);
    let content_w = (ww - page_padding * 2.0).max(0.0);
    let content_h = (ph - page_padding * 2.0).max(0.0);
    let card_padding = if narrow { 18.0 } else { 24.0 };
    let avatar_size = if narrow { 80.0 } else { 96.0 };
    let stacked_buttons = content_w < 680.0;
    let avatar_row_h = if stacked_buttons { 140.0 } else { avatar_size };
    let title_size = crate::theme::page_title_size(ww);

    let header = row![
        text("profile.profile")
            .font(FONT_BOLD)
            .size(title_size)
            .color(faded(rgb(0xf0ece8), alpha))
            .height(Length::Fill)
            .align_y(Vertical::Center),
        text(p.username.as_str())
            .font(FONT_BOLD)
            .size(title_size)
            .color(faded(rgb(0xd97757), alpha))
            .height(Length::Fill)
            .align_y(Vertical::Center),
    ]
    .spacing(10.0)
    .height(38.0)
    .width(Length::Fill);

    let pending_t = p.pending_border_anim.interpolate(0.0, 1.0, now);
    let avatar_border = mix(rgba(0xffffff24), rgb(0xd97757), pending_t);
    let has_photo = p.avatar_visible && p.avatar.is_some();

    let mut avatar_layers: Vec<Element<'a, Message>> = Vec::new();
    if let (true, Some(handle)) = (has_photo, p.avatar.as_ref()) {
        avatar_layers.push(
            container(
                image(handle.clone())
                    .width(avatar_size)
                    .height(avatar_size)
                    .content_fit(ContentFit::Cover)
                    .opacity(alpha),
            )
            .width(avatar_size)
            .height(avatar_size)
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(rgb(0x2a2d31), alpha))),
                border: Border {
                    radius: (avatar_size / 2.0).into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into(),
        );
    }

    avatar_layers.push(
        Canvas::new(AvatarCanvas {
            show_placeholder: !has_photo,
            border_color: avatar_border,
            alpha,
        })
        .width(avatar_size)
        .height(avatar_size)
        .into(),
    );

    let avatar_circle = stack(avatar_layers).width(avatar_size).height(avatar_size);
    let avatar_slot = container(avatar_circle)
        .width(avatar_size)
        .height(avatar_row_h)
        .align_y(if stacked_buttons {
            Vertical::Top
        } else {
            Vertical::Center
        });

    let upload_caption = if p.avatar_busy {
        "common.loading"
    } else {
        "profile.upload_avatar"
    };

    let pick_btn = app_button(
        p,
        ProfileButton::PickAvatar,
        "profile.choose_file",
        ButtonKind::Default,
        40.0,
        p.avatar_busy,
        Message::ProfilePickAvatar,
        alpha,
        now,
    );
    let upload_btn = app_button(
        p,
        ProfileButton::UploadAvatar,
        upload_caption,
        ButtonKind::Primary,
        40.0,
        p.avatar_busy || !p.avatar_pending(),
        Message::ProfileUploadAvatar,
        alpha,
        now,
    );
    let delete_btn = app_button(
        p,
        ProfileButton::DeleteAvatar,
        "profile.remove_avatar",
        ButtonKind::Danger,
        40.0,
        p.avatar_busy || !p.has_avatar,
        Message::ProfileOpenDeleteModal,
        alpha,
        now,
    );

    let buttons_block: Element<'a, Message> = if stacked_buttons {
        container(column![pick_btn, upload_btn, delete_btn].spacing(10.0).width(Length::Fill))
            .width(Length::Fill)
            .height(avatar_row_h)
            .align_y(Vertical::Center)
            .into()
    } else {
        container(
            row![
                container(pick_btn).width(Length::FillPortion(1)),
                container(upload_btn).width(Length::FillPortion(1)),
                container(delete_btn).width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .height(40.0)
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(avatar_row_h)
        .align_y(Vertical::Center)
        .into()
    };

    let avatar_row = row![avatar_slot, buttons_block]
        .spacing(if narrow { 16.0 } else { 24.0 })
        .height(avatar_row_h)
        .width(Length::Fill);

    let avatar_status_text: &str = if !p.avatar_message.is_empty() {
        p.avatar_message.as_str()
    } else if p.avatar_pending() {
        "profile.file_selected_click_upload_avatar_to_save"
    } else {
        ""
    };

    let avatar_status_color = if p.avatar_message.is_empty() {
        rgb(0xa8a39e)
    } else if p.avatar_success {
        rgb(0xa4c7a6)
    } else {
        rgb(0xe18b79)
    };

    let mut avatar_items: Vec<Element<'a, Message>> = vec![
        card_header("common.profile", "profile.your_account_settings", "help.card.avatar", alpha),
        divider(alpha),
        column![
            container(label("profile.profile_photo", 13.0, faded(rgb(0xf0ece8), alpha)).font(FONT_SEMIBOLD))
                .width(Length::Fill)
                .height(22.0),
            space().height(2.0),
            container(
                label("profile.jpeg_or_png_up_to_5_mb", 10.0, faded(rgb(0x898d91), alpha))
                    .font(FONT_LIGHT)
            )
            .width(Length::Fill)
            .height(18.0),
        ]
        .height(44.0)
        .width(Length::Fill)
        .into(),
        avatar_row.into(),
    ];

    if !avatar_status_text.is_empty() {
        avatar_items.push(
            container(label(avatar_status_text, 10.0, faded(avatar_status_color, alpha)).font(FONT))
                .width(Length::Fill)
                .height(20.0)
                .into(),
        );
    }

    let avatar_card = profile_card(
        p,
        ProfileCardId::Avatar,
        card_padding,
        alpha,
        now,
        column(avatar_items).spacing(16.0).width(Length::Fill).into(),
    );

    let st_t = p.strength_anim.interpolate(0.0, 1.0, now);
    let strength_frac = p.strength_from + (p.strength_to - p.strength_from) * st_t;
    let strength_col = mix(p.strength_color_from, p.strength_color_to, st_t);

    let strength_row = row![
        container(
            Canvas::new(StrengthBar {
                fraction: strength_frac,
                color: strength_col,
                alpha,
            })
            .width(Length::Fill)
            .height(6.0),
        )
        .width(Length::Fill)
        .height(20.0)
        .align_y(Vertical::Center),
        container(
            label(
                password_strength_text(p.password_strength),
                10.0,
                faded(rgb(0xa8a39e), alpha),
            )
            .font(FONT),
        )
        .width(if narrow { 124.0 } else { 170.0 })
        .height(20.0),
    ]
    .spacing(14.0)
    .height(20.0)
    .width(Length::Fill);

    let change_btn_caption = if p.password_busy {
        "profile.updating"
    } else {
        "profile.change_password_2"
    };

    let change_btn = app_button(
        p,
        ProfileButton::ChangePassword,
        change_btn_caption,
        ButtonKind::Primary,
        44.0,
        p.password_busy,
        Message::ProfileChangePassword,
        alpha,
        now,
    );

    let mut pwd_items: Vec<Element<'a, Message>> = vec![
        card_header(
            "profile.change_password",
            "profile.update_your_password_periodically_to_keep_your_a",
            "help.card.password",
            alpha,
        ),
        divider(alpha),
        profile_field(
            CURRENT_PASSWORD_ID,
            "profile.current_password",
            "common.enter_current_password",
            None,
            &p.current_password,
            Message::ProfileCurrentPasswordChanged,
            alpha,
        ),
        profile_field(
            NEW_PASSWORD_ID,
            "profile.new_password",
            "profile.enter_new_password",
            Some("profile.use_at_least_8_characters"),
            &p.new_password,
            Message::ProfileNewPasswordChanged,
            alpha,
        ),
        profile_field(
            CONFIRM_PASSWORD_ID,
            "profile.confirm_new_password",
            "profile.confirm_new_password_2",
            None,
            &p.confirm_password,
            Message::ProfileConfirmPasswordChanged,
            alpha,
        ),
        strength_row.into(),
    ];

    if compact {
        pwd_items.push(
            container(
                label(
                    "profile.do_not_reuse_passwords_from_other_services",
                    10.0,
                    faded(rgb(0x7d8286), alpha),
                )
                .font(FONT_LIGHT),
            )
            .width(Length::Fill)
            .height(18.0)
            .into(),
        );
        pwd_items.push(change_btn);
    } else {
        pwd_items.push(
            row![
                container(
                    label(
                        "profile.do_not_reuse_passwords_from_other_services",
                        10.0,
                        faded(rgb(0x7d8286), alpha),
                    )
                    .font(FONT_LIGHT),
                )
                .width(Length::Fill)
                .height(44.0),
                container(change_btn).width(200.0).height(44.0),
            ]
            .spacing(16.0)
            .height(44.0)
            .width(Length::Fill)
            .into(),
        );
    }

    let pwd_msg_color = if p.password_success {
        rgb(0xa4c7a6)
    } else {
        rgb(0xe18b79)
    };

    if !p.password_message.is_empty() {
        pwd_items.push(
            container(label(p.password_message.as_str(), 10.0, faded(pwd_msg_color, alpha)).font(FONT_MEDIUM))
                .width(Length::Fill)
                .height(20.0)
                .into(),
        );
    }

    let password_card = profile_card(
        p,
        ProfileCardId::Password,
        card_padding,
        alpha,
        now,
        column(pwd_items).spacing(16.0).width(Length::Fill).into(),
    );

    let has_other_sessions = p.sessions.iter().any(|s| !s.current);
    let mut sess_items: Vec<Element<'a, Message>> = vec![
        row![
            card_header(
                "profile.active_sessions",
                "profile.devices_currently_signed_in_to_your_account",
                "help.card.sessions",
                alpha,
            ),
            container(action_button(
                "profile.revoke_other_sessions",
                ButtonKind::Danger,
                36.0,
                !has_other_sessions || p.sessions_loading,
                Message::ProfileRevokeOtherSessions,
                alpha,
            ))
            .width(172.0),
        ]
        .spacing(12.0)
        .align_y(Vertical::Center)
        .into(),
        divider(alpha),
    ];

    if p.sessions_loading && p.sessions.is_empty() {
        sess_items.push(
            text("profile.loading_active_sessions")
                .font(FONT_LIGHT)
                .size(10.5)
                .color(faded(rgb(0x898d91), alpha))
                .into(),
        );
    } else if p.sessions.is_empty() {
        sess_items.push(
            text("profile.no_active_sessions_found")
                .font(FONT_LIGHT)
                .size(10.5)
                .color(faded(rgb(0x898d91), alpha))
                .into(),
        );
    } else {
        for sess in &p.sessions {
            let ua_short: String = if sess.user_agent.trim().is_empty() {
                "Corevia Desktop".to_string()
            } else {
                sess.user_agent.chars().take(68).collect()
            };
            let ip_label = if sess.ip_address.trim().is_empty() {
                crate::i18n::t("profile.unknown_ip").to_string()
            } else {
                sess.ip_address.clone()
            };
            let active_time = format_notification_date(&sess.last_active_at);
            let mut row_els: Vec<Element<'a, Message>> = vec![
                column![
                    row![
                        text(ua_short)
                            .font(FONT_SEMIBOLD)
                            .size(11.0)
                            .color(faded(rgb(0xf0ece8), alpha)),
                        if sess.current {
                            chip("common.current", rgb(0x8faf9a), alpha)
                        } else {
                            space().width(0.0).into()
                        },
                    ]
                    .spacing(8.0)
                    .align_y(Vertical::Center),
                    text(format!("IP: {ip_label} · {}: {active_time}", crate::i18n::t("profile.last_active")))
                        .font(FONT_LIGHT)
                        .size(9.5)
                        .color(faded(rgb(0x898d91), alpha)),
                ]
                .spacing(3.0)
                .width(Length::Fill)
                .into(),
            ];
            if !sess.current {
                row_els.push(
                    container(action_button(
                        "common.complete",
                        ButtonKind::Danger,
                        32.0,
                        false,
                        Message::ProfileRevokeSession(sess.id.clone()),
                        alpha,
                    ))
                    .width(104.0)
                    .into(),
                );
            }
            sess_items.push(
                container(row(row_els).spacing(10.0).align_y(Vertical::Center))
                    .padding(10.0)
                    .width(Length::Fill)
                    .style(crate::components::styles::bordered_surface_style(
                        rgba(0xffffff06),
                        rgba(0xffffff14),
                        10.0,
                        alpha,
                    ))
                    .into(),
            );
        }
    }

    let mut mfa_items: Vec<Element<'_, Message>> = vec![
        row![
            column![
                row![
                    text("profile.mfa_title")
                        .font(FONT_BOLD)
                        .size(14.0)
                        .color(faded(rgb(0xf0ece8), alpha)),
                    help_icon("help.card.mfa", alpha),
                ]
                .spacing(8.0)
                .align_y(Vertical::Center),
                text("profile.mfa_desc")
                    .font(FONT_LIGHT)
                    .size(10.5)
                    .color(faded(rgb(0x898d91), alpha)),
            ]
            .spacing(3.0)
            .width(Length::Fill),
            if p.mfa_enabled {
                chip("profile.mfa_enabled", rgb(0x8faf9a), alpha)
            } else {
                chip("profile.mfa_disabled", rgb(0x898d91), alpha)
            },
        ]
        .spacing(10.0)
        .align_y(Vertical::Center)
        .into(),
        hairline(rgba(0xffffff12), alpha),
    ];

    if !p.mfa_error.is_empty() {
        mfa_items.push(
            text(&p.mfa_error)
                .font(FONT_MEDIUM)
                .size(10.5)
                .color(faded(rgb(0xe18b79), alpha))
                .into(),
        );
    }

    if !p.mfa_recovery_codes.is_empty() {
        mfa_items.push(
            container(
                column![
                    text("profile.mfa_recovery_once")
                        .font(FONT_SEMIBOLD)
                        .size(10.5)
                        .color(faded(rgb(0xd97757), alpha)),
                    text(p.mfa_recovery_codes.join("   "))
                        .font(FONT_BOLD)
                        .size(11.5)
                        .color(faded(rgb(0xf0ece8), alpha)),
                ]
                .spacing(4.0),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(crate::components::styles::bordered_surface_style(
                rgb(0x30231f),
                rgb(0xd97757),
                10.0,
                alpha,
            ))
            .into(),
        );
    }

    if p.mfa_enabled {
        mfa_items.push(
            text(format!(
                "{}: {}",
                crate::i18n::t("profile.mfa_recovery_left"),
                p.mfa_remaining_codes
            ))
            .font(FONT_LIGHT)
            .size(10.5)
            .color(faded(rgb(0xa8a39e), alpha))
            .into(),
        );
        mfa_items.push(
            row![
                text_input(crate::i18n::t("login.mfa_placeholder"), &p.mfa_code_input)
                    .font(FONT)
                    .size(11.5)
                    .padding(10.0)
                    .on_input(Message::ProfileMfaCodeChanged)
                    .style(crate::components::styles::form_input_style(alpha))
                    .width(Length::Fill),
                container(action_button(
                    "profile.mfa_disable",
                    ButtonKind::Danger,
                    36.0,
                    p.mfa_busy || p.mfa_code_input.trim().is_empty(),
                    Message::ProfileMfaDisable,
                    alpha,
                ))
                .width(140.0),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center)
            .into(),
        );
    } else if let Some(secret) = &p.mfa_setup_secret {
        let secret_col = column![
            text("profile.mfa_scan_qr")
                .font(FONT_LIGHT)
                .size(10.5)
                .color(faded(rgb(0xb0aaa6), alpha)),
            space().height(4.0),
            text("profile.mfa_secret_label")
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), alpha)),
            text(secret)
                .font(FONT_BOLD)
                .size(13.0)
                .color(faded(rgb(0xd97757), alpha)),
        ]
        .spacing(4.0)
        .width(Length::Fill);

        if let Some(qr_data) = &p.mfa_qr_data {
            let qr_widget = container(
                iced::widget::qr_code(qr_data)
                    .cell_size(4.2)
                    .style(move |_| iced::widget::qr_code::Style {
                        cell: faded(Color::from_rgb8(0x14, 0x14, 0x14), alpha),
                        background: faded(Color::WHITE, alpha),
                    }),
            )
            .padding(12.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(Color::WHITE, alpha))),
                border: Border {
                    color: faded(rgba(0xffffff28), alpha),
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..container::Style::default()
            });

            mfa_items.push(
                row![qr_widget, secret_col]
                    .spacing(16.0)
                    .align_y(Vertical::Center)
                    .width(Length::Fill)
                    .into(),
            );
        } else {
            mfa_items.push(secret_col.into());
        }
        mfa_items.push(
            row![
                text_input(crate::i18n::t("login.mfa_placeholder"), &p.mfa_code_input)
                    .font(FONT)
                    .size(11.5)
                    .padding(10.0)
                    .on_input(Message::ProfileMfaCodeChanged)
                    .style(crate::components::styles::form_input_style(alpha))
                    .width(Length::Fill),
                container(action_button(
                    "profile.mfa_confirm",
                    ButtonKind::Primary,
                    36.0,
                    p.mfa_busy || p.mfa_code_input.trim().is_empty(),
                    Message::ProfileMfaConfirm,
                    alpha,
                ))
                .width(176.0),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center)
            .into(),
        );
    } else {
        mfa_items.push(
            container(action_button(
                "profile.mfa_enable",
                ButtonKind::Primary,
                34.0,
                p.mfa_busy,
                Message::ProfileMfaBeginSetup,
                alpha,
            ))
            .width(150.0)
            .into(),
        );
    }

    let mfa_card = container(column(mfa_items).spacing(10.0).width(Length::Fill))
        .padding(card_padding)
        .width(Length::Fill)
        .style(crate::components::styles::surface_card_style(alpha));

    // Passkeys & Hardware Security Keys (FIDO2 / Windows Hello) card
    let mut pk_items: Vec<Element<'_, Message>> = vec![
        row![
            column![
                text("profile.passkeys_title")
                    .font(FONT_BOLD)
                    .size(13.5)
                    .color(faded(rgb(0xf5f2ee), alpha)),
                text("profile.passkeys_desc")
                    .font(FONT_LIGHT)
                    .size(10.5)
                    .color(faded(rgb(0x898d91), alpha)),
            ]
            .spacing(3.0)
            .width(Length::Fill),
            chip(
                if p.webauthn_available {
                    "Windows Hello · FIDO2"
                } else {
                    "profile.mfa_disabled"
                },
                if p.webauthn_available {
                    rgb(0x8faf9a)
                } else {
                    rgb(0x898d91)
                },
                alpha,
            ),
        ]
        .spacing(12.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into(),
    ];

    if !p.passkey_error.is_empty() {
        pk_items.push(
            text(&p.passkey_error)
                .font(FONT_MEDIUM)
                .size(10.5)
                .color(faded(rgb(0xe18b79), alpha))
                .into(),
        );
    }

    if p.passkeys.is_empty() {
        pk_items.push(
            text("profile.passkey_none")
                .font(FONT_LIGHT)
                .size(10.5)
                .color(faded(rgb(0x898d91), alpha))
                .into(),
        );
    } else {
        for key in &p.passkeys {
            let cid = key.credential_id.clone();
            let meta = if !key.last_used.is_empty() {
                format!("{} · {}", key.created.get(..10).unwrap_or(&key.created), key.last_used.get(..10).unwrap_or(&key.last_used))
            } else {
                key.created.get(..10).unwrap_or(&key.created).to_string()
            };
            pk_items.push(
                container(
                    row![
                        column![
                            text(&key.label)
                                .font(FONT_SEMIBOLD)
                                .size(11.5)
                                .color(faded(rgb(0xf0ece8), alpha)),
                            text(meta)
                                .font(FONT_LIGHT)
                                .size(9.5)
                                .color(faded(rgb(0x898d91), alpha)),
                        ]
                        .spacing(2.0)
                        .width(Length::Fill),
                        container(action_button(
                            "common.delete",
                            ButtonKind::Danger,
                            30.0,
                            p.passkey_busy,
                            Message::ProfilePasskeyDelete(cid),
                            alpha,
                        ))
                        .width(96.0),
                    ]
                    .spacing(10.0)
                    .align_y(Vertical::Center)
                    .width(Length::Fill),
                )
                .padding([8, 12])
                .width(Length::Fill)
                .style(crate::components::styles::bordered_surface_style(
                    rgb(0x212428),
                    rgba(0xffffff14),
                    10.0,
                    alpha,
                ))
                .into(),
            );
        }
    }

    if p.webauthn_available {
        pk_items.push(
            row![
                text_input(
                    crate::i18n::t("profile.passkey_label_placeholder"),
                    &p.passkey_label,
                )
                .font(FONT)
                .size(11.5)
                .padding(10.0)
                .on_input(Message::ProfilePasskeyLabelChanged)
                .style(crate::components::styles::form_input_style(alpha))
                .width(Length::Fill),
                container(action_button(
                    "profile.passkey_add",
                    ButtonKind::Primary,
                    36.0,
                    p.passkey_busy,
                    Message::ProfilePasskeyAdd,
                    alpha,
                ))
                .width(168.0),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center)
            .into(),
        );
    } else {
        pk_items.push(
            text("profile.passkey_unavailable")
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), alpha))
                .into(),
        );
    }

    let passkeys_card = container(column(pk_items).spacing(10.0).width(Length::Fill))
        .padding(card_padding)
        .width(Length::Fill)
        .style(crate::components::styles::surface_card_style(alpha));

    let sessions_card = profile_card(
        p,
        ProfileCardId::Sessions,
        card_padding,
        alpha,
        now,
        column(sess_items).spacing(12.0).width(Length::Fill).into(),
    );

    let scroll_extra = 11.0_f32.min(page_padding);
    let scroll_body = page_scroll(Page::Profile, 
        column![
            crate::components::animation::stagger_block(avatar_card, 1),
            crate::components::animation::stagger_block(password_card, 2),
            crate::components::animation::stagger_block(mfa_card, 3),
            crate::components::animation::stagger_block(passkeys_card, 4),
            crate::components::animation::stagger_block(sessions_card, 5),
        ]
            .spacing(20.0)
            .width(Length::Fill),
        4.0,
        scroll_extra,
        8.0,
        alpha,
    );

    let body_h = (content_h - 38.0 - 18.0).max(0.0);

    let page_content = stack![
        at(page_padding, 24.0, content_w, 38.0, header),
        at(
            page_padding,
            24.0 + 38.0 + 18.0,
            content_w + scroll_extra,
            body_h,
            scroll_body,
        ),
    ];

    at(wx, wy, ww, ph, page_content)
}

/// Renders the confirmation modal before permanently deleting the user's
/// profile photo.
pub fn modal_view(
    p: &Profile,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'_, Message> {
    let progress = p.confirm_anim.interpolate(0.0, 1.0, now);

    confirm_modal(
        size,
        progress,
        shell_alpha,
        "profile.remove_profile_photo",
        None,
        "profile.your_current_profile_photo_will_be_removed",
        "common.delete",
        ButtonKind::Danger,
        p.avatar_busy,
        Message::ProfileCloseDeleteModal,
        Message::ProfileConfirmDeleteAvatar,
        Message::Noop,
    )
}
