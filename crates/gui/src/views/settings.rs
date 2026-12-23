//! Application settings popover, account menu, About dialog, and AI setup modal.
//!
//! Provides two top-bar popover modes backed by `Settings`:
//! - **Pre-login settings panel** (`panel_view`) — theme switcher
//!   (`Dark`/`Light`/`System`), interface language selector (`RU`/`BE`/`EN`),
//!   and the About trigger.
//! - **Authenticated account panel** (`account_panel_view`) — user avatar,
//!   role badge, Profile navigation, Sign Out, and an animated subview slide
//!   into the full settings menu (which exposes AI assistant configuration for
//!   authorized roles).
//!
//! Also hosts `about_modal_view` (client/server metadata) and
//! `ai_modal_view` (OpenAI-compatible endpoint configuration and connection
//! test).

use crate::components::controls::{
    action_button, chip, divider, form_field, modal_dialog, person_avatar, popover_overlay,
    ButtonKind,
};
use crate::components::styles::bordered_surface_style;
use crate::components::title_bar;
use crate::i18n::{self, Language};
use crate::theme::{
    faded, is_light, rgb, rgba, ThemeMode, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD,
};
use crate::Message;
use corevia_core::ai::{
    localize_ai_error, localize_check_result, AiAdminSettings, AiConnectionCheck, AiProvider,
};
use corevia_core::mail::{EmailLogEntry, MailSettings};
use corevia_core::session::Session;
use iced::alignment::{Horizontal, Vertical};
use iced::animation::Easing;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use crate::i18n::text;
use iced::widget::{button, column, container, image, row, space, stack};
use iced::{
    Animation, Background, Border, Color, ContentFit, Element, Length, Padding, Point, Rectangle,
    Renderer, Size, Theme,
};
use std::f32::consts::PI;
use std::time::{Duration, Instant};

/// Identifies editable fields inside the AI assistant configuration modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiSettingsField {
    /// API base URL.
    BaseUrl,
    /// Secret API key input (blank keeps the server-stored key).
    ApiKey,
    /// Target chat/completion model identifier.
    Model,
}

/// Identifies editable text fields inside the SMTP Mail & Portal configuration modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailSettingsField {
    Host,
    Port,
    Username,
    Password,
    FromAddress,
    FromName,
    PublicBaseUrl,
    TestRecipient,
}

/// Identifies boolean toggles inside the SMTP Mail configuration modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailSettingsToggle {
    Enabled,
    StartTls,
    SslEnabled,
}

/// Fetch lifecycle state for the backend server version shown in the About dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerVersionState {
    /// No version fetch has been initiated yet.
    Idle,
    /// Version request is currently in flight.
    Loading,
    /// Version string returned by the server.
    Loaded(String),
    /// Server version request failed with an error description.
    Failed(String),
}

/// Active section tab inside the full-page Settings workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Appearance,
    Notifications,
    Updates,
    Ai,
    Mail,
    About,
}

/// Lifecycle state for the GitHub Releases auto-updater.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(corevia_api::UpdateInfo),
    Downloading(corevia_api::UpdateInfo),
    Installing(String),
    Failed(String),
}

/// State container for the Settings/Account popover, About modal, Updates modal, and AI setup modal.
pub struct Settings {
    pub panel_open: bool,
    pub in_settings_subview: bool,
    pub in_appearance_subview: bool,
    pub active_tab: SettingsTab,
    pub sound_enabled: bool,
    pub about_open: bool,
    pub updates_open: bool,
    pub update_state: UpdateState,
    pub ai_modal_open: bool,
    pub ai_loading: bool,
    pub ai_saving: bool,
    pub ai_checking: bool,
    pub ai_provider: AiProvider,
    pub ai_base_url: String,
    pub ai_api_key: String,
    pub ai_model: String,
    pub ai_has_key: bool,
    pub ai_masked_key: String,
    pub ai_configured: bool,
    pub ai_status_text: String,
    pub ai_status_ok: Option<bool>,
    pub mail_modal_open: bool,
    pub mail_loading: bool,
    pub mail_saving: bool,
    pub mail_testing: bool,
    pub mail_enabled: bool,
    pub mail_configured: bool,
    pub mail_host: String,
    pub mail_port: String,
    pub mail_username: String,
    pub mail_password: String,
    pub mail_has_password: bool,
    pub mail_from_address: String,
    pub mail_from_name: String,
    pub mail_starttls: bool,
    pub mail_ssl_enabled: bool,
    pub mail_public_base_url: String,
    pub mail_test_recipient: String,
    pub mail_status_text: String,
    pub mail_status_ok: Option<bool>,
    pub mail_logs: Vec<EmailLogEntry>,
    pub theme_mode: ThemeMode,
    pub language: Language,
    pub help_hints_enabled: bool,
    pub reset_page_on_switch: bool,
    pub idle_lock_minutes: u32,
    pub compact_mode: bool,
    pub season_mode: corevia_core::season::SeasonMode,
    pub server_version: ServerVersionState,
    panel_anim: Animation<bool>,
    subview_anim: Animation<bool>,
    appearance_anim: Animation<bool>,
    about_anim: Animation<bool>,
    updates_anim: Animation<bool>,
    ai_modal_anim: Animation<bool>,
    mail_modal_anim: Animation<bool>,
}

impl Settings {
    /// Creates a `Settings` state seeded with `theme_mode` and the active
    /// `crate::i18n::current()` language.
    pub fn new(theme_mode: ThemeMode) -> Self {
        Self {
            panel_open: false,
            in_settings_subview: false,
            in_appearance_subview: false,
            active_tab: SettingsTab::Appearance,
            sound_enabled: corevia_core::settings::AppSettings::load_or_create().sound_enabled,
            about_open: false,
            updates_open: false,
            update_state: UpdateState::Idle,
            ai_modal_open: false,
            ai_loading: false,
            ai_saving: false,
            ai_checking: false,
            ai_provider: AiProvider::OpenAiCompatible,
            ai_base_url: String::new(),
            ai_api_key: String::new(),
            ai_model: String::new(),
            ai_has_key: false,
            ai_masked_key: String::new(),
            ai_configured: false,
            ai_status_text: String::new(),
            ai_status_ok: None,
            mail_modal_open: false,
            mail_loading: false,
            mail_saving: false,
            mail_testing: false,
            mail_enabled: false,
            mail_configured: false,
            mail_host: String::new(),
            mail_port: "587".to_string(),
            mail_username: String::new(),
            mail_password: String::new(),
            mail_has_password: false,
            mail_from_address: String::new(),
            mail_from_name: "Corevia CRM".to_string(),
            mail_starttls: true,
            mail_ssl_enabled: false,
            mail_public_base_url: "http://localhost:8080".to_string(),
            mail_test_recipient: String::new(),
            mail_status_text: String::new(),
            mail_status_ok: None,
            mail_logs: Vec::new(),
            theme_mode,
            language: i18n::current(),
            help_hints_enabled: true,
            reset_page_on_switch: corevia_core::settings::AppSettings::load_or_create()
                .reset_page_on_switch,
            idle_lock_minutes: corevia_core::settings::AppSettings::load_or_create()
                .idle_lock_minutes,
            compact_mode: {
                let c = corevia_core::settings::AppSettings::load_or_create().compact_mode;
                crate::theme::set_compact(c);
                c
            },
            season_mode: {
                let raw = corevia_core::settings::AppSettings::load_or_create().seasonal_theme;
                let mode = corevia_core::season::SeasonMode::parse(&raw);
                corevia_core::season::set_active_season(mode.resolve());
                mode
            },
            server_version: ServerVersionState::Idle,
            panel_anim: Animation::new(false)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(260)),
            subview_anim: Animation::new(false)
                .easing(Easing::EaseInOutCubic)
                .duration(Duration::from_millis(280)),
            appearance_anim: Animation::new(false)
                .easing(Easing::EaseInOutCubic)
                .duration(Duration::from_millis(280)),
            about_anim: Animation::new(false)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(260)),
            updates_anim: Animation::new(false)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(260)),
            ai_modal_anim: Animation::new(false)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(260)),
            mail_modal_anim: Animation::new(false)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(260)),
        }
    }

    /// Toggles the top-bar settings/account popover, resetting `in_settings_subview`
    /// whenever the popover is opened so it always starts on the main view.
    pub fn toggle_panel(&mut self, now: Instant) {
        self.panel_open = !self.panel_open;
        if self.panel_open {
            self.in_settings_subview = false;
            self.in_appearance_subview = false;
            self.subview_anim = Animation::new(false)
                .easing(Easing::EaseInOutCubic)
                .duration(Duration::from_millis(280));
            self.appearance_anim = Animation::new(false)
                .easing(Easing::EaseInOutCubic)
                .duration(Duration::from_millis(280));
        }
        self.panel_anim.go_mut(self.panel_open, now);
    }

    /// Closes the popover panel if open and animates it out.
    pub fn close_panel(&mut self, now: Instant) {
        if self.panel_open {
            self.panel_open = false;
            self.panel_anim.go_mut(false, now);
        }
    }

    /// Slides the account popover into the nested settings subview.
    pub fn open_settings_subview(&mut self, now: Instant) {
        if !self.in_settings_subview {
            self.in_settings_subview = true;
            self.subview_anim.go_mut(true, now);
        }
    }

    /// Slides the nested settings subview back to the account card.
    pub fn close_settings_subview(&mut self, now: Instant) {
        if self.in_settings_subview {
            self.in_settings_subview = false;
            self.in_appearance_subview = false;
            self.subview_anim.go_mut(false, now);
            self.appearance_anim.go_mut(false, now);
        }
    }

    /// Closes the popover and opens the spacious centered Appearance modal.
    pub fn open_appearance_subview(&mut self, now: Instant) {
        self.close_panel(now);
        self.in_appearance_subview = true;
        self.appearance_anim.go_mut(true, now);
    }

    /// Closes the Appearance modal.
    pub fn close_appearance_subview(&mut self, now: Instant) {
        if self.in_appearance_subview {
            self.in_appearance_subview = false;
            self.appearance_anim.go_mut(false, now);
        }
    }

    /// Returns `true` while the Appearance modal is open or animating out.
    pub fn appearance_modal_visible(&self, now: Instant) -> bool {
        self.in_appearance_subview || self.appearance_anim.interpolate(0.0, 1.0, now) > 0.005
    }

    /// Closes the popover and opens the About application modal.
    pub fn open_about(&mut self, now: Instant) {
        self.close_panel(now);
        self.about_open = true;
        self.about_anim.go_mut(true, now);
    }

    /// Closes the About modal if open.
    pub fn close_about(&mut self, now: Instant) {
        if self.about_open {
            self.about_open = false;
            self.about_anim.go_mut(false, now);
        }
    }

    /// Closes the popover and opens the GitHub Releases Updates modal.
    pub fn open_updates(&mut self, now: Instant) {
        self.close_panel(now);
        self.updates_open = true;
        self.updates_anim.go_mut(true, now);
    }

    /// Closes the Updates modal if open.
    pub fn close_updates(&mut self, now: Instant) {
        if self.updates_open {
            self.updates_open = false;
            self.updates_anim.go_mut(false, now);
        }
    }

    /// Returns `true` if the Updates modal is open or still fading out.
    pub fn updates_visible(&self, now: Instant) -> bool {
        self.updates_open || self.updates_anim.interpolate(0.0, 1.0, now) > 0.001
    }

    /// Closes the popover, resets transient AI key/status state, marks AI
    /// settings as loading, and opens the AI configuration modal.
    pub fn open_ai_modal(&mut self, now: Instant) {
        self.close_panel(now);
        self.ai_modal_open = true;
        self.ai_loading = true;
        corevia_core::security::zeroize_string(&mut self.ai_api_key);
        self.ai_status_text.clear();
        self.ai_status_ok = None;
        self.ai_modal_anim.go_mut(true, now);
    }

    /// Closes the AI configuration modal if open.
    pub fn close_ai_modal(&mut self, now: Instant) {
        if self.ai_modal_open {
            self.ai_modal_open = false;
            self.ai_modal_anim.go_mut(false, now);
        }
    }

    /// Applies fetched or saved `AiAdminSettings`, clears the raw API key
    /// input buffer, and optionally shows a saved confirmation banner.
    pub fn apply_ai_settings(&mut self, loaded: AiAdminSettings, show_saved_banner: bool) {
        self.ai_loading = false;
        self.ai_saving = false;
        self.ai_provider = loaded.provider;
        self.ai_base_url = loaded.base_url;
        self.ai_model = loaded.model;
        self.ai_has_key = loaded.has_api_key;
        self.ai_masked_key = loaded.masked_api_key;
        self.ai_configured = loaded.configured;
        corevia_core::security::zeroize_string(&mut self.ai_api_key);
        if show_saved_banner {
            self.ai_status_ok = Some(true);
            self.ai_status_text = if loaded.configured {
                i18n::t("settings.ai_settings_saved").to_string()
            } else {
                i18n::t("settings.settings_saved_connection_incomplete_fill_in_all").to_string()
            };
        }
    }

    /// Switches the active AI provider and updates `ai_base_url` to its default if empty or still a
    /// known provider default.
    pub fn select_ai_provider(&mut self, provider: AiProvider) {
        let is_default_or_empty = self.ai_base_url.trim().is_empty()
            || AiProvider::ALL
                .iter()
                .any(|p| self.ai_base_url.trim() == p.default_base_url());
        self.ai_provider = provider;
        if is_default_or_empty {
            self.ai_base_url = provider.default_base_url().to_string();
        }
    }

    /// Opens the SMTP Mail & Portal configuration modal.
    pub fn open_mail_modal(&mut self, now: Instant) {
        self.close_panel(now);
        self.mail_modal_open = true;
        self.mail_loading = true;
        corevia_core::security::zeroize_string(&mut self.mail_password);
        self.mail_status_text.clear();
        self.mail_status_ok = None;
        self.mail_modal_anim.go_mut(true, now);
    }

    /// Closes the SMTP Mail modal if open.
    pub fn close_mail_modal(&mut self, now: Instant) {
        if self.mail_modal_open {
            self.mail_modal_open = false;
            self.mail_modal_anim.go_mut(false, now);
        }
    }

    /// Applies fetched or saved `MailSettings`.
    pub fn apply_mail_settings(&mut self, loaded: MailSettings, show_saved_banner: bool) {
        self.mail_loading = false;
        self.mail_saving = false;
        self.mail_enabled = loaded.enabled;
        self.mail_configured = loaded.configured;
        self.mail_host = loaded.host;
        self.mail_port = loaded.port.to_string();
        self.mail_username = loaded.username;
        self.mail_has_password = loaded.has_password;
        corevia_core::security::zeroize_string(&mut self.mail_password);
        self.mail_from_address = loaded.from_address;
        self.mail_from_name = loaded.from_name;
        self.mail_starttls = loaded.starttls;
        self.mail_ssl_enabled = loaded.ssl_enabled;
        self.mail_public_base_url = loaded.public_base_url;
        if show_saved_banner {
            self.mail_status_ok = Some(true);
            self.mail_status_text = i18n::t("mail.settings_saved").to_string();
        }
    }

    /// Records a mail operation error banner.
    pub fn apply_mail_error(&mut self, err: String) {
        self.mail_loading = false;
        self.mail_saving = false;
        self.mail_testing = false;
        self.mail_status_ok = Some(false);
        self.mail_status_text = err;
    }

    /// Returns `true` if the SMTP Mail modal is open or still fading out.
    pub fn mail_modal_visible(&self, now: Instant) -> bool {
        self.mail_modal_open || self.mail_modal_anim.interpolate(0.0, 1.0, now) > 0.001
    }

    /// Records the result of an AI connectivity check and clears `ai_checking`.
    pub fn apply_ai_check(&mut self, check: AiConnectionCheck) {
        self.ai_checking = false;
        self.ai_status_ok = Some(check.connected);
        self.ai_status_text = localize_check_result(&check);
    }

    /// Clears AI busy flags and displays a localized AI error banner.
    pub fn apply_ai_error(&mut self, raw: String) {
        self.ai_loading = false;
        self.ai_saving = false;
        self.ai_checking = false;
        self.ai_status_ok = Some(false);
        self.ai_status_text = localize_ai_error(&raw);
    }

    /// Returns `true` if the settings/account popover is open or still fading out.
    pub fn panel_visible(&self, now: Instant) -> bool {
        self.panel_open || self.panel_anim.interpolate(0.0, 1.0, now) > 0.001
    }

    /// Returns `true` if the About modal is open or still fading out.
    pub fn about_visible(&self, now: Instant) -> bool {
        self.about_open || self.about_anim.interpolate(0.0, 1.0, now) > 0.001
    }

    /// Returns `true` if the AI configuration modal is open or still fading out.
    pub fn ai_modal_visible(&self, now: Instant) -> bool {
        self.ai_modal_open || self.ai_modal_anim.interpolate(0.0, 1.0, now) > 0.001
    }

    /// Returns `true` while any popover, subview, or modal animation is active.
    pub fn animating(&self, now: Instant) -> bool {
        self.panel_anim.is_animating(now)
            || self.subview_anim.is_animating(now)
            || self.appearance_anim.is_animating(now)
            || self.about_anim.is_animating(now)
            || self.updates_anim.is_animating(now)
            || self.ai_modal_anim.is_animating(now)
            || self.mail_modal_anim.is_animating(now)
            || matches!(self.server_version, ServerVersionState::Loading)
            || matches!(
                self.update_state,
                UpdateState::Checking | UpdateState::Downloading(_) | UpdateState::Installing(_)
            )
    }

    /// Handles `Escape` by closing the topmost settings overlay (Updates modal, Mail modal,
    /// AI modal, About modal, nested settings subview, or popover panel).
    ///
    /// Returns `true` if an overlay or subview state changed.
    pub fn handle_escape(&mut self, now: Instant) -> bool {
        if self.updates_open {
            self.close_updates(now);
            return true;
        }
        if self.mail_modal_open {
            self.close_mail_modal(now);
            return true;
        }
        if self.ai_modal_open {
            self.close_ai_modal(now);
            return true;
        }
        if self.about_open {
            self.close_about(now);
            return true;
        }
        if self.in_appearance_subview {
            self.close_appearance_subview(now);
            return true;
        }
        if self.panel_open && self.in_settings_subview {
            self.close_settings_subview(now);
            return true;
        }
        if self.panel_open {
            self.close_panel(now);
            return true;
        }
        false
    }
}

/// Returns the capitalized application binary name (defaulting to `"Corevia"`).
pub fn app_display_name() -> String {
    let raw = env!("CARGO_BIN_NAME");
    let mut chars = raw.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Corevia".to_string(),
    }
}

/// Formats the crate version prefixed with `'v'` (e.g. `"v1.0.0"`).
pub fn app_version_display() -> String {
    format!("v{}", env!("CARGO_PKG_VERSION"))
}

/// Formats the `CARGO_PKG_AUTHORS` list as a comma-separated string or `"—"`.
pub fn app_authors_display() -> String {
    let raw = env!("CARGO_PKG_AUTHORS").trim();
    if raw.is_empty() {
        return "—".to_string();
    }
    raw.split(':')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Returns the package license from `CARGO_PKG_LICENSE` or `"—"` when empty.
pub fn app_license_display() -> String {
    let raw = env!("CARGO_PKG_LICENSE").trim();
    if raw.is_empty() {
        "—".to_string()
    } else {
        raw.to_string()
    }
}

/// Returns the compile-time `CARGO_PKG_DESCRIPTION` metadata string.
pub fn app_description() -> &'static str {
    env!("CARGO_PKG_DESCRIPTION")
}

/// Maps `std::env::consts::OS` to a human-readable operating system label.
fn os_label() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    }
}

/// Formats the host OS and CPU architecture (e.g. `"Windows (x86_64)"`).
pub fn platform_display() -> String {
    format!("{} ({})", os_label(), std::env::consts::ARCH)
}

#[derive(Debug, Clone, Copy)]
enum MenuGlyphKind {
    Gear,
    Profile,
    Logout,
    ThemeDark,
    ThemeLight,
    Language,
    Notifications,
    Mail,
    Update,
    Ai,
    About,
}

/// Canvas program rendering 24x24-scaled vector glyphs for settings and account menu rows.
struct MenuGlyph {
    kind: MenuGlyphKind,
    color: Color,
}

impl canvas::Program<Message> for MenuGlyph {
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
        let side = bounds.width.min(bounds.height);
        let s = side / 24.0;
        let ox = (bounds.width - side) * 0.5;
        let oy = (bounds.height - side) * 0.5;
        let p = |x: f32, y: f32| Point::new(ox + x * s, oy + y * s);

        let stroke_w = (1.6 * s).max(1.25);
        let stroke = Stroke::default()
            .with_width(stroke_w)
            .with_color(self.color)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        match self.kind {
            MenuGlyphKind::Gear => {
                let cx = 12.0_f32;
                let cy = 12.0_f32;
                frame.stroke(&Path::circle(p(cx, cy), 3.1 * s), stroke);
                frame.stroke(&Path::circle(p(cx, cy), 6.4 * s), stroke);
                for i in 0..8 {
                    let angle = (i as f32) * (PI / 4.0);
                    let (sin_a, cos_a) = angle.sin_cos();
                    let inner = p(cx + cos_a * 6.9, cy + sin_a * 6.9);
                    let outer = p(cx + cos_a * 9.3, cy + sin_a * 9.3);
                    frame.stroke(&Path::line(inner, outer), stroke);
                }
            }
            MenuGlyphKind::Profile => {
                frame.stroke(&Path::circle(p(12.0, 8.2), 3.6 * s), stroke);
                let shoulders = Path::new(|b| {
                    b.move_to(p(5.2, 19.4));
                    b.bezier_curve_to(p(5.8, 15.2), p(8.6, 13.8), p(12.0, 13.8));
                    b.bezier_curve_to(p(15.4, 13.8), p(18.2, 15.2), p(18.8, 19.4));
                });
                frame.stroke(&shoulders, stroke);
            }
            MenuGlyphKind::Logout => {
                let door = Path::new(|b| {
                    b.move_to(p(10.5, 4.8));
                    b.line_to(p(6.5, 4.8));
                    b.bezier_curve_to(p(5.4, 4.8), p(4.8, 5.4), p(4.8, 6.5));
                    b.line_to(p(4.8, 17.5));
                    b.bezier_curve_to(p(4.8, 18.6), p(5.4, 19.2), p(6.5, 19.2));
                    b.line_to(p(10.5, 19.2));
                });
                frame.stroke(&door, stroke);
                frame.stroke(&Path::line(p(10.0, 12.0), p(19.2, 12.0)), stroke);
                let arrow = Path::new(|b| {
                    b.move_to(p(15.6, 8.6));
                    b.line_to(p(19.2, 12.0));
                    b.line_to(p(15.6, 15.4));
                });
                frame.stroke(&arrow, stroke);
            }
            MenuGlyphKind::ThemeDark => {
                let moon = Path::new(|b| {
                    b.move_to(p(16.8, 15.6));
                    b.bezier_curve_to(p(13.2, 16.4), p(9.5, 13.8), p(9.5, 9.8));
                    b.bezier_curve_to(p(9.5, 7.6), p(10.5, 5.7), p(12.1, 4.5));
                    b.bezier_curve_to(p(7.8, 4.7), p(4.5, 8.2), p(4.5, 12.6));
                    b.bezier_curve_to(p(4.5, 17.0), p(8.1, 20.5), p(12.5, 20.5));
                    b.bezier_curve_to(p(16.0, 20.5), p(18.9, 18.4), p(20.0, 15.3));
                    b.bezier_curve_to(p(19.0, 15.7), p(17.9, 15.8), p(16.8, 15.6));
                    b.close();
                });
                frame.stroke(&moon, stroke);
            }
            MenuGlyphKind::ThemeLight => {
                let cx = 12.0_f32;
                let cy = 12.0_f32;
                frame.stroke(&Path::circle(p(cx, cy), 4.2 * s), stroke);
                for i in 0..8 {
                    let angle = (i as f32) * (PI / 4.0);
                    let (sin_a, cos_a) = angle.sin_cos();
                    let inner = p(cx + cos_a * 7.0, cy + sin_a * 7.0);
                    let outer = p(cx + cos_a * 9.3, cy + sin_a * 9.3);
                    frame.stroke(&Path::line(inner, outer), stroke);
                }
            }
            MenuGlyphKind::Language => {
                frame.stroke(&Path::circle(p(12.0, 12.0), 8.2 * s), stroke);
                frame.stroke(&Path::line(p(3.8, 12.0), p(20.2, 12.0)), stroke);
                let left_arc = Path::new(|b| {
                    b.move_to(p(12.0, 3.8));
                    b.bezier_curve_to(p(8.4, 7.2), p(8.4, 16.8), p(12.0, 20.2));
                });
                let right_arc = Path::new(|b| {
                    b.move_to(p(12.0, 3.8));
                    b.bezier_curve_to(p(15.6, 7.2), p(15.6, 16.8), p(12.0, 20.2));
                });
                frame.stroke(&left_arc, stroke);
                frame.stroke(&right_arc, stroke);
            }
            MenuGlyphKind::Notifications => {
                // Minimalist bell (Lucide-style)
                let dome = Path::new(|b| {
                    b.move_to(p(6.4, 15.2));
                    b.line_to(p(6.4, 10.6));
                    b.bezier_curve_to(p(6.4, 6.9), p(8.9, 4.6), p(12.0, 4.6));
                    b.bezier_curve_to(p(15.1, 4.6), p(17.6, 6.9), p(17.6, 10.6));
                    b.line_to(p(17.6, 15.2));
                    b.line_to(p(19.2, 17.0));
                    b.line_to(p(4.8, 17.0));
                    b.close();
                });
                frame.stroke(&dome, stroke);
                let clapper = Path::new(|b| {
                    b.move_to(p(10.2, 19.2));
                    b.bezier_curve_to(p(11.1, 20.3), p(12.9, 20.3), p(13.8, 19.2));
                });
                frame.stroke(&clapper, stroke);
            }
            MenuGlyphKind::Mail => {
                // Minimalist rounded envelope with crisp V-flap
                let box_path = Path::new(|b| {
                    b.move_to(p(5.8, 6.2));
                    b.line_to(p(18.2, 6.2));
                    b.bezier_curve_to(p(19.4, 6.2), p(20.0, 6.8), p(20.0, 8.0));
                    b.line_to(p(20.0, 16.0));
                    b.bezier_curve_to(p(20.0, 17.2), p(19.4, 17.8), p(18.2, 17.8));
                    b.line_to(p(5.8, 17.8));
                    b.bezier_curve_to(p(4.6, 17.8), p(4.0, 17.2), p(4.0, 16.0));
                    b.line_to(p(4.0, 8.0));
                    b.bezier_curve_to(p(4.0, 6.8), p(4.6, 6.2), p(5.8, 6.2));
                    b.close();
                });
                frame.stroke(&box_path, stroke);
                let flap = Path::new(|b| {
                    b.move_to(p(4.8, 7.4));
                    b.line_to(p(12.0, 12.6));
                    b.line_to(p(19.2, 7.4));
                });
                frame.stroke(&flap, stroke);
            }
            MenuGlyphKind::Update => {
                let arc = Path::new(|b| {
                    b.move_to(p(18.8, 11.4));
                    b.bezier_curve_to(p(18.4, 7.5), p(15.5, 4.8), p(11.8, 4.8));
                    b.bezier_curve_to(p(7.8, 4.8), p(4.8, 7.9), p(4.8, 12.0));
                    b.bezier_curve_to(p(4.8, 16.1), p(7.9, 19.2), p(12.0, 19.2));
                    b.bezier_curve_to(p(14.8, 19.2), p(17.1, 17.8), p(18.3, 15.6));
                });
                frame.stroke(&arc, stroke);
                let arrow = Path::new(|b| {
                    b.move_to(p(15.8, 11.4));
                    b.line_to(p(18.8, 11.4));
                    b.line_to(p(18.8, 8.4));
                });
                frame.stroke(&arrow, stroke);
            }
            MenuGlyphKind::Ai => {
                // Smooth minimalist 4-point sparkle + micro accent star
                let star = Path::new(|b| {
                    b.move_to(p(11.4, 4.4));
                    b.bezier_curve_to(p(12.1, 9.2), p(13.6, 10.7), p(18.4, 11.4));
                    b.bezier_curve_to(p(13.6, 12.1), p(12.1, 13.6), p(11.4, 18.4));
                    b.bezier_curve_to(p(10.7, 13.6), p(9.2, 12.1), p(4.4, 11.4));
                    b.bezier_curve_to(p(9.2, 10.7), p(10.7, 9.2), p(11.4, 4.4));
                    b.close();
                });
                frame.stroke(&star, stroke);
                frame.fill(&Path::circle(p(18.2, 5.8), (1.15 * s).max(1.0)), self.color);
            }
            MenuGlyphKind::About => {
                frame.stroke(&Path::circle(p(12.0, 12.0), 8.2 * s), stroke);
                frame.fill(&Path::circle(p(12.0, 8.2), (1.15 * s).max(1.0)), self.color);
                frame.stroke(&Path::line(p(12.0, 11.4), p(12.0, 16.2)), stroke);
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Renders a standalone vector gear icon with the given `color` and square `size`.
pub fn gear_icon<'a>(color: Color, size: f32) -> Element<'a, Message> {
    Canvas::new(MenuGlyph {
        kind: MenuGlyphKind::Gear,
        color,
    })
    .width(size)
    .height(size)
    .into()
}

fn glyph_badge<'a>(kind: MenuGlyphKind, accent: Color, alpha: f32) -> Element<'a, Message> {
    container(
        Canvas::new(MenuGlyph {
            kind,
            color: faded(accent, alpha),
        })
        .width(16.0)
        .height(16.0),
    )
    .width(30.0)
    .height(30.0)
    .align_x(Horizontal::Center)
    .align_y(Vertical::Center)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(accent, 0.14 * alpha))),
        border: Border {
            color: faded(accent, 0.34 * alpha),
            width: 1.0,
            radius: 15.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

fn settings_menu_item<'a>(
    kind: MenuGlyphKind,
    accent: Color,
    title: &'a str,
    subtitle: String,
    badge: Option<(&'a str, Color)>,
    on_press: Option<Message>,
    alpha: f32,
) -> Element<'a, Message> {
    let interactive = on_press.is_some();

    let mut right_parts: Vec<Element<'a, Message>> = Vec::new();
    if let Some((label_text, tint)) = badge {
        right_parts.push(chip(label_text, tint, alpha));
    }
    if interactive {
        right_parts.push(
            text("›")
                .font(FONT)
                .size(16.0)
                .color(faded(rgb(0xa8a39e), alpha))
                .into(),
        );
    }

    let content = row![
        glyph_badge(kind, accent, alpha),
        column![
            text(title)
                .font(FONT_SEMIBOLD)
                .size(11.5)
                .color(faded(
                    if interactive {
                        rgb(0xf5f2ee)
                    } else {
                        rgb(0xd8d4cf)
                    },
                    alpha,
                ))
                .width(Length::Fill),
            text(subtitle)
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x898d91), alpha))
                .width(Length::Fill),
        ]
        .spacing(2.0)
        .width(Length::Fill),
        row(right_parts).spacing(6.0).align_y(Vertical::Center),
    ]
    .spacing(10.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let mut btn = button(content)
        .width(Length::Fill)
        .padding(Padding {
            top: 9.0,
            bottom: 9.0,
            left: 10.0,
            right: 10.0,
        })
        .style(crate::components::controls::row_item_button_style(
            interactive,
            alpha,
        ));

    if let Some(msg) = on_press {
        btn = btn.on_press(msg);
    }

    btn.into()
}

fn theme_segment(
    caption: &str,
    mode: ThemeMode,
    active: bool,
    alpha: f32,
) -> Element<'_, Message> {
    button(
        text(caption)
            .font(if active { FONT_SEMIBOLD } else { FONT_MEDIUM })
            .size(10.0)
            .color(faded(
                if active { rgb(0x211815) } else { rgb(0xb8b4af) },
                alpha,
            ))
            .width(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(28.0)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 6.0,
        right: 6.0,
    })
    .on_press(Message::SettingsSetTheme(mode))
    .style(segment_button_style(active, alpha))
    .into()
}

fn segment_button_style(
    active: bool,
    alpha: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if active {
            if hovered {
                rgb(0xe48768)
            } else {
                rgb(0xd97757)
            }
        } else if hovered {
            if is_light() {
                rgb(0x1b1d20)
            } else {
                rgb(0x2a2d31)
            }
        } else {
            Color::TRANSPARENT
        };

        button::Style {
            background: Some(Background::Color(faded(bg, alpha))),
            border: Border {
                color: if active {
                    faded(rgb(0xd97757), alpha)
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: 7.0.into(),
            },
            ..button::Style::default()
        }
    }
}

fn toggle_chip_style(
    active: bool,
    alpha: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if active {
            rgb(0x30231f)
        } else if hovered {
            rgb(0x282b30)
        } else {
            rgb(0x1b1e21)
        };
        let border_c = if active {
            rgb(0xd97757)
        } else {
            rgba(0xffffff1a)
        };
        crate::components::styles::bordered_button_style(bg, border_c, 8.0, alpha)
    }
}

fn status_banner<'a>(
    text_str: impl Into<String>,
    ok: Option<bool>,
    padding: f32,
    alpha: f32,
) -> Element<'a, Message> {
    let (bg, border, text_color) = match ok {
        Some(true) => (rgb(0x1b241f), rgb(0x466d57), rgb(0x8faf9a)),
        Some(false) => (rgb(0x241c1b), rgb(0x654039), rgb(0xe18b79)),
        None => (rgb(0x212428), rgba(0xffffff16), rgb(0xc8c4bf)),
    };
    container(
        text(text_str.into())
            .font(FONT_MEDIUM)
            .size(10.5)
            .color(faded(text_color, alpha)),
    )
    .padding(padding)
    .width(Length::Fill)
    .style(bordered_surface_style(bg, border, 10.0, alpha))
    .into()
}

fn seasonal_chip<'a>(
    label_str: &'a str,
    target: corevia_core::season::SeasonMode,
    active: bool,
    alpha: f32,
) -> Element<'a, Message> {
    button(
        text(label_str)
            .font(if active { FONT_SEMIBOLD } else { FONT_MEDIUM })
            .size(10.0)
            .color(faded(
                if active { rgb(0x211815) } else { rgb(0xb8b4af) },
                alpha,
            ))
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .height(28.0)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 6.0,
        right: 6.0,
    })
    .on_press(Message::SettingsSetSeasonMode(target))
    .style(segment_button_style(active, alpha))
    .into()
}

fn seasonal_selector_card<'a>(
    mode: corevia_core::season::SeasonMode,
    alpha: f32,
) -> Element<'a, Message> {
    use corevia_core::season::{current_calendar_season, Season, SeasonMode};
    let subtitle = match mode {
        SeasonMode::Auto => format!(
            "{} ({})",
            i18n::t("season.auto"),
            i18n::t(current_calendar_season().i18n_key())
        ),
        SeasonMode::Off => i18n::t("season.off").to_string(),
        SeasonMode::Fixed(s) => i18n::t(s.i18n_key()).to_string(),
    };

    let mode_bar = container(
        row![
            seasonal_chip(i18n::t("season.auto"), SeasonMode::Auto, mode == SeasonMode::Auto, alpha),
            seasonal_chip(i18n::t("season.off"), SeasonMode::Off, mode == SeasonMode::Off, alpha),
        ]
        .spacing(4.0)
        .width(Length::Fill),
    )
    .padding(3.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x1a1d20), rgba(0xffffff14), 9.0, alpha));

    let pair_row = |a: Season, b: Season| {
        row![
            seasonal_chip(
                i18n::t(a.i18n_key()),
                SeasonMode::Fixed(a),
                mode == SeasonMode::Fixed(a),
                alpha
            ),
            seasonal_chip(
                i18n::t(b.i18n_key()),
                SeasonMode::Fixed(b),
                mode == SeasonMode::Fixed(b),
                alpha
            ),
        ]
        .spacing(4.0)
        .width(Length::Fill)
    };

    let seasons_grid = container(
        column![
            pair_row(Season::Christmas, Season::NewYear),
            pair_row(Season::Winter, Season::Valentine),
            pair_row(Season::Spring, Season::Summer),
            pair_row(Season::Autumn, Season::Halloween),
        ]
        .spacing(4.0)
        .width(Length::Fill),
    )
    .padding(3.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x1a1d20), rgba(0xffffff14), 9.0, alpha));

    container(
        column![
            row![
                glyph_badge(MenuGlyphKind::ThemeLight, crate::theme::seasonal_accent_color(), alpha),
                column![
                    text(i18n::t("season.title"))
                        .font(FONT_SEMIBOLD)
                        .size(11.5)
                        .color(faded(rgb(0xf5f2ee), alpha))
                        .width(Length::Fill),
                    text(subtitle)
                        .font(FONT_LIGHT)
                        .size(9.5)
                        .color(faded(rgb(0x898d91), alpha))
                        .width(Length::Fill),
                ]
                .spacing(2.0)
                .width(Length::Fill),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center),
            mode_bar,
            seasons_grid,
        ]
        .spacing(8.0)
        .width(Length::Fill),
    )
    .padding(12.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x212428), rgba(0xffffff16), 12.0, alpha))
    .into()
}

fn theme_selector_card<'a>(mode: ThemeMode, alpha: f32) -> Element<'a, Message> {
    let light_now = is_light();
    let subtitle = match mode {
        ThemeMode::Dark => i18n::t("settings.dark").to_string(),
        ThemeMode::Light => i18n::t("settings.light").to_string(),
        ThemeMode::System => format!(
            "{} {} ({})",
            i18n::t("settings.system"),
            os_label(),
            if light_now {
                i18n::t("common.light")
            } else {
                i18n::t("common.dark")
            }
        ),
    };

    let glyph = if light_now {
        MenuGlyphKind::ThemeLight
    } else {
        MenuGlyphKind::ThemeDark
    };

    let segments = container(
        row![
            theme_segment(
                i18n::t("settings.dark"),
                ThemeMode::Dark,
                mode == ThemeMode::Dark,
                alpha
            ),
            theme_segment(
                i18n::t("settings.light"),
                ThemeMode::Light,
                mode == ThemeMode::Light,
                alpha
            ),
            theme_segment(
                i18n::t("settings.auto"),
                ThemeMode::System,
                mode == ThemeMode::System,
                alpha
            ),
        ]
        .spacing(4.0)
        .width(Length::Fill),
    )
    .padding(3.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x1a1d20), rgba(0xffffff14), 9.0, alpha));

    container(
        column![
            row![
                glyph_badge(glyph, rgb(0xd97757), alpha),
                column![
                    text(i18n::t("settings.appearance"))
                        .font(FONT_SEMIBOLD)
                        .size(11.5)
                        .color(faded(rgb(0xf5f2ee), alpha))
                        .width(Length::Fill),
                    text(subtitle)
                        .font(FONT_LIGHT)
                        .size(9.5)
                        .color(faded(rgb(0x898d91), alpha))
                        .width(Length::Fill),
                ]
                .spacing(2.0)
                .width(Length::Fill),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
            segments,
        ]
        .spacing(10.0)
        .width(Length::Fill),
    )
    .padding(12.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x212428), rgba(0xffffff14), 12.0, alpha))
    .into()
}

fn segmented_toggle_button(
    caption: &str,
    active: bool,
    on_press: Message,
    alpha: f32,
) -> Element<'_, Message> {
    let text_color = if active { rgb(0x211815) } else { rgb(0xb8b3ae) };
    button(
        text(caption)
            .font(if active { FONT_BOLD } else { FONT_MEDIUM })
            .size(10.0)
            .color(faded(text_color, alpha))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(28.0)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 6.0,
        right: 6.0,
    })
    .on_press(on_press)
    .style(segment_button_style(active, alpha))
    .into()
}

fn language_segment(
    caption: &str,
    lang: Language,
    active: bool,
    alpha: f32,
) -> Element<'_, Message> {
    segmented_toggle_button(caption, active, Message::SettingsSetLanguage(lang), alpha)
}

fn language_selector_card<'a>(current: Language, alpha: f32) -> Element<'a, Message> {
    let segments = container(
        row![
            language_segment(Language::Ru.native_name(), Language::Ru, current == Language::Ru, alpha),
            language_segment(Language::Be.native_name(), Language::Be, current == Language::Be, alpha),
            language_segment("English", Language::En, current == Language::En, alpha),
        ]
        .spacing(4.0)
        .width(Length::Fill),
    )
    .padding(3.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x1a1d20), rgba(0xffffff14), 9.0, alpha));

    container(
        column![
            row![
                glyph_badge(MenuGlyphKind::Language, rgb(0xd97757), alpha),
                column![
                    text(i18n::t("settings.interface_language"))
                        .font(FONT_SEMIBOLD)
                        .size(11.5)
                        .color(faded(rgb(0xf5f2ee), alpha))
                        .width(Length::Fill),
                    text(current.native_name())
                        .font(FONT_LIGHT)
                        .size(9.5)
                        .color(faded(rgb(0x898d91), alpha))
                        .width(Length::Fill),
                ]
                .spacing(2.0)
                .width(Length::Fill),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
            segments,
        ]
        .spacing(10.0)
        .width(Length::Fill),
    )
    .padding(12.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x212428), rgba(0xffffff14), 12.0, alpha))
    .into()
}

fn help_hints_selector_card<'a>(enabled: bool, alpha: f32) -> Element<'a, Message> {
    let seg = |caption: &'static str, value: bool, active: bool| -> Element<'a, Message> {
        segmented_toggle_button(caption, active, Message::SettingsSetHelpHints(value), alpha)
    };

    let segments = container(
        row![
            seg(i18n::t("settings.help_hints_on"), true, enabled),
            seg(i18n::t("settings.help_hints_off"), false, !enabled),
        ]
        .spacing(4.0)
        .width(Length::Fill),
    )
    .padding(3.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x1a1d20), rgba(0xffffff14), 9.0, alpha));

    let status_label = if enabled {
        i18n::t("settings.help_hints_on")
    } else {
        i18n::t("settings.help_hints_off")
    };

    container(
        column![
            row![
                glyph_badge(MenuGlyphKind::About, rgb(0xd97757), alpha),
                column![
                    text(i18n::t("settings.help_hints"))
                        .font(FONT_SEMIBOLD)
                        .size(11.5)
                        .color(faded(rgb(0xf5f2ee), alpha))
                        .width(Length::Fill),
                    text(status_label)
                        .font(FONT_LIGHT)
                        .size(9.5)
                        .color(faded(rgb(0x898d91), alpha))
                        .width(Length::Fill),
                ]
                .spacing(2.0)
                .width(Length::Fill),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
            segments,
        ]
        .spacing(10.0)
        .width(Length::Fill),
    )
    .padding(12.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x212428), rgba(0xffffff14), 12.0, alpha))
    .into()
}

fn back_button_with_msg<'a>(msg: Message, alpha: f32) -> Element<'a, Message> {
    button(
        text("←")
            .font(FONT)
            .size(13.0)
            .color(faded(rgb(0xd8d4cf), alpha))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
    )
    .width(28.0)
    .height(28.0)
    .padding(0.0)
    .on_press(msg)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(faded(
                if hovered {
                    rgb(0x282b30)
                } else {
                    rgb(0x1f2226)
                },
                alpha,
            ))),
            border: Border {
                color: faded(
                    if hovered {
                        rgba(0xd9775766)
                    } else {
                        rgba(0xffffff14)
                    },
                    alpha,
                ),
                width: 1.0,
                radius: 8.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

fn reset_page_selector_card<'a>(enabled: bool, alpha: f32) -> Element<'a, Message> {
    let seg = |caption: &'static str, value: bool, active: bool| -> Element<'a, Message> {
        segmented_toggle_button(
            caption,
            active,
            Message::SettingsSetResetPageOnSwitch(value),
            alpha,
        )
    };

    let segments = container(
        row![
            seg(i18n::t("settings.help_hints_on"), true, enabled),
            seg(i18n::t("settings.help_hints_off"), false, !enabled),
        ]
        .spacing(4.0)
        .width(Length::Fill),
    )
    .padding(3.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x1a1d20), rgba(0xffffff14), 9.0, alpha));

    container(
        column![
            row![
                glyph_badge(MenuGlyphKind::Gear, rgb(0xd97757), alpha),
                column![
                    text(i18n::t("settings.reset_page_on_switch"))
                        .font(FONT_SEMIBOLD)
                        .size(11.5)
                        .color(faded(rgb(0xf5f2ee), alpha))
                        .width(Length::Fill),
                    text(i18n::t("settings.reset_page_on_switch_desc"))
                        .font(FONT_LIGHT)
                        .size(9.5)
                        .color(faded(rgb(0x898d91), alpha))
                        .width(Length::Fill),
                ]
                .spacing(2.0)
                .width(Length::Fill),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
            segments,
        ]
        .spacing(10.0)
        .width(Length::Fill),
    )
    .padding(12.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x212428), rgba(0xffffff14), 12.0, alpha))
    .into()
}

fn density_selector_card<'a>(compact: bool, alpha: f32) -> Element<'a, Message> {
    let seg = |caption: &'static str, value: bool, active: bool| -> Element<'a, Message> {
        segmented_toggle_button(caption, active, Message::SettingsSetCompactMode(value), alpha)
    };

    let segments = container(
        row![
            seg(i18n::t("settings.density_comfortable"), false, !compact),
            seg(i18n::t("settings.density_compact"), true, compact),
        ]
        .spacing(4.0)
        .width(Length::Fill),
    )
    .padding(3.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x1a1d20), rgba(0xffffff14), 9.0, alpha));

    container(
        column![
            row![
                glyph_badge(MenuGlyphKind::Gear, rgb(0x7fa8d1), alpha),
                column![
                    text(i18n::t("settings.density"))
                        .font(FONT_SEMIBOLD)
                        .size(11.5)
                        .color(faded(rgb(0xf5f2ee), alpha))
                        .width(Length::Fill),
                    text(i18n::t("settings.density_desc"))
                        .font(FONT_LIGHT)
                        .size(9.5)
                        .color(faded(rgb(0x898d91), alpha))
                        .width(Length::Fill),
                ]
                .spacing(2.0)
                .width(Length::Fill),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
            segments,
        ]
        .spacing(10.0)
        .width(Length::Fill),
    )
    .padding(12.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x212428), rgba(0xffffff14), 12.0, alpha))
    .into()
}

fn idle_lock_selector_card<'a>(minutes: u32, alpha: f32) -> Element<'a, Message> {
    let seg = |caption: &'static str, value: u32, active: bool| -> Element<'a, Message> {
        segmented_toggle_button(caption, active, Message::SettingsSetIdleLock(value), alpha)
    };

    let segments = container(
        row![
            seg(i18n::t("settings.idle_lock_off"), 0, minutes == 0),
            seg(i18n::t("settings.idle_lock_5m"), 5, minutes == 5),
            seg(i18n::t("settings.idle_lock_15m"), 15, minutes == 15),
            seg(i18n::t("settings.idle_lock_30m"), 30, minutes == 30),
        ]
        .spacing(4.0)
        .width(Length::Fill),
    )
    .padding(3.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x1a1d20), rgba(0xffffff14), 9.0, alpha));

    container(
        column![
            row![
                glyph_badge(MenuGlyphKind::Logout, rgb(0xd9a857), alpha),
                text(i18n::t("settings.idle_lock"))
                    .font(FONT_SEMIBOLD)
                    .size(11.5)
                    .color(faded(rgb(0xf5f2ee), alpha))
                    .width(Length::Fill),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
            segments,
        ]
        .spacing(10.0)
        .width(Length::Fill),
    )
    .padding(12.0)
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x212428), rgba(0xffffff14), 12.0, alpha))
    .into()
}

/// Renders the unified full-page Settings workspace (`Page::Appearance`) inside `Shell`
/// with top section tabs for Appearance, Notifications & Sound, Updates, AI Assistant,
/// Mail & Portal, and About.
#[allow(clippy::too_many_arguments)]
pub fn appearance_page_view<'a>(
    s: &'a Settings,
    base_url: &'a str,
    can_manage_ai: bool,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let page_padding = (ww * 0.035).clamp(16.0, 34.0);
    let content_w = (ww - page_padding * 2.0).max(240.0);
    let title_size = crate::theme::page_title_size(ww);

    let (hdr_a, hdr_y) = crate::components::animation::stagger_slot(0, alpha);
    let (tabs_a, tabs_y) = crate::components::animation::stagger_slot(1, alpha);

    let header = crate::components::animation::stagger_slide(
        column![
            crate::theme::seasonal_gradient_text(
                i18n::t("common.settings"),
                FONT_BOLD,
                title_size,
                hdr_a,
            ),
            text(i18n::t("settings.client_preferences_and_application_info"))
                .font(FONT_LIGHT)
                .size(11.0)
                .color(faded(rgb(0x898d91), hdr_a)),
        ]
        .spacing(4.0)
        .width(Length::Fill),
        hdr_y,
        Length::Fill,
    );

    let tab_btn = |tab: SettingsTab, label_key: &'static str, badge: Option<Element<'a, Message>>| -> Element<'a, Message> {
        let active = s.active_tab == tab;
        let mut items: Vec<Element<'a, Message>> = vec![text(i18n::t(label_key))
            .font(if active { FONT_SEMIBOLD } else { FONT_MEDIUM })
            .size(11.0)
            .color(faded(
                if active { rgb(0x211815) } else { rgb(0xc8c4bf) },
                tabs_a,
            ))
            .into()];
        if let Some(b) = badge {
            items.push(b);
        }
        button(row(items).spacing(6.0).align_y(Vertical::Center))
            .padding(Padding {
                top: 7.0,
                bottom: 7.0,
                left: 13.0,
                right: 13.0,
            })
            .on_press(Message::SettingsSelectTab(tab))
            .style(move |_, status| {
                let hovered =
                    matches!(status, button::Status::Hovered | button::Status::Pressed);
                let bg = if active {
                    if hovered {
                        rgb(0xe48768)
                    } else {
                        rgb(0xd97757)
                    }
                } else if hovered {
                    rgba(0xffffff16)
                } else {
                    rgb(0x1f2226)
                };
                button::Style {
                    background: Some(Background::Color(faded(bg, tabs_a))),
                    border: Border {
                        color: faded(
                            if active {
                                rgb(0xd97757)
                            } else {
                                rgba(0xffffff16)
                            },
                            tabs_a,
                        ),
                        width: 1.0,
                        radius: 9.0.into(),
                    },
                    ..button::Style::default()
                }
            })
            .into()
    };

    let update_chip = match &s.update_state {
        UpdateState::Available(info) | UpdateState::Downloading(info) => Some(
            container(
                text(info.version.as_str())
                    .font(FONT_BOLD)
                    .size(9.0)
                    .color(faded(
                        if s.active_tab == SettingsTab::Updates {
                            rgb(0xd97757)
                        } else {
                            rgb(0x211815)
                        },
                        tabs_a,
                    )),
            )
            .padding([1.0, 5.0])
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(
                    if s.active_tab == SettingsTab::Updates {
                        rgb(0x211815)
                    } else {
                        rgb(0xd97757)
                    },
                    tabs_a,
                ))),
                border: Border {
                    radius: 999.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into(),
        ),
        _ => None,
    };

    let mut tab_items: Vec<Element<'a, Message>> = vec![
        tab_btn(SettingsTab::Appearance, "settings.appearance_menu", None),
        tab_btn(SettingsTab::Notifications, "settings.notifications_sound", None),
        tab_btn(SettingsTab::Updates, "settings.updates", update_chip),
    ];
    if can_manage_ai {
        tab_items.push(tab_btn(SettingsTab::Ai, "common.ai_assistant", None));
        tab_items.push(tab_btn(SettingsTab::Mail, "mail.smtp_and_portal", None));
    }
    tab_items.push(tab_btn(SettingsTab::About, "settings.about", None));

    let tabs_bar = crate::components::animation::stagger_slide(
        row(tab_items)
            .spacing(8.0)
            .align_y(Vertical::Center)
            .wrap(),
        tabs_y,
        Length::Fill,
    );

    let section_content: Element<'a, Message> = match s.active_tab {
        SettingsTab::Appearance => {
            let (c1_a, c1_y) = crate::components::animation::stagger_slot(2, alpha);
            let (c2_a, c2_y) = crate::components::animation::stagger_slot(3, alpha);
            let (c3_a, c3_y) = crate::components::animation::stagger_slot(4, alpha);
            let (c4_a, c4_y) = crate::components::animation::stagger_slot(5, alpha);
            let (c5_a, c5_y) = crate::components::animation::stagger_slot(6, alpha);
            let (c6_a, c6_y) = crate::components::animation::stagger_slot(7, alpha);

            let left_col = column![
                crate::components::animation::stagger_slide(
                    theme_selector_card(s.theme_mode, c1_a),
                    c1_y,
                    Length::Fill,
                ),
                crate::components::animation::stagger_slide(
                    seasonal_selector_card(s.season_mode, c2_a),
                    c2_y,
                    Length::Fill,
                ),
            ]
            .spacing(14.0)
            .width(Length::Fill);

            let right_col = column![
                crate::components::animation::stagger_slide(
                    language_selector_card(s.language, c2_a),
                    c2_y,
                    Length::Fill,
                ),
                crate::components::animation::stagger_slide(
                    density_selector_card(s.compact_mode, c3_a),
                    c3_y,
                    Length::Fill,
                ),
                crate::components::animation::stagger_slide(
                    help_hints_selector_card(s.help_hints_enabled, c4_a),
                    c4_y,
                    Length::Fill,
                ),
                crate::components::animation::stagger_slide(
                    reset_page_selector_card(s.reset_page_on_switch, c5_a),
                    c5_y,
                    Length::Fill,
                ),
                crate::components::animation::stagger_slide(
                    idle_lock_selector_card(s.idle_lock_minutes, c6_a),
                    c6_y,
                    Length::Fill,
                ),
            ]
            .spacing(14.0)
            .width(Length::Fill);

            if content_w >= 720.0 {
                row![left_col, right_col]
                    .spacing(16.0)
                    .width(Length::Fill)
                    .into()
            } else {
                column![left_col, right_col]
                    .spacing(14.0)
                    .width(Length::Fill)
                    .into()
            }
        }
        SettingsTab::Notifications => notifications_page_body(s, alpha),
        SettingsTab::Updates => updates_page_body(s, alpha, now),
        SettingsTab::Ai => ai_page_body(s, alpha),
        SettingsTab::Mail => mail_page_body(s, alpha),
        SettingsTab::About => about_page_body(s, base_url, alpha, now),
    };

    let body = column![
        header,
        tabs_bar,
        divider(rgba(0xffffff14), alpha),
        section_content,
    ]
    .spacing(16.0)
    .width(Length::Fill);

    crate::theme::at(
        wx,
        wy,
        ww,
        ph,
        crate::components::controls::page_scroll(
            crate::views::shell::Page::Appearance,
            container(body).padding(Padding {
                top: 24.0,
                bottom: page_padding + 20.0,
                left: page_padding,
                right: page_padding,
            }),
            4.0,
            6.0,
            12.0,
            alpha,
        ),
    )
}

#[inline(never)]
fn notifications_page_body<'a>(s: &'a Settings, alpha: f32) -> Element<'a, Message> {
    let (a1, y1) = crate::components::animation::stagger_slot(2, alpha);
    let seg = |caption: &'static str, value: bool, active: bool| -> Element<'a, Message> {
        segmented_toggle_button(caption, active, Message::SettingsSetSoundEnabled(value), a1)
    };
    let segments = container(
        row![
            seg(i18n::t("settings.help_hints_on"), true, s.sound_enabled),
            seg(i18n::t("settings.help_hints_off"), false, !s.sound_enabled),
        ]
        .spacing(4.0)
        .width(Length::Fill),
    )
    .padding(3.0)
    .width(Length::Fill)
    .style(bordered_surface_style(
        rgb(0x1a1d20),
        rgba(0xffffff14),
        9.0,
        a1,
    ));

    let sound_card = container(
        column![
            row![
                glyph_badge(MenuGlyphKind::Notifications, rgb(0xd97757), a1),
                column![
                    text(i18n::t("settings.sound_alerts"))
                        .font(FONT_SEMIBOLD)
                        .size(12.0)
                        .color(faded(rgb(0xf5f2ee), a1))
                        .width(Length::Fill),
                    text(i18n::t("settings.sound_alerts_and_desktop_popups"))
                        .font(FONT_LIGHT)
                        .size(10.0)
                        .color(faded(rgb(0x898d91), a1))
                        .width(Length::Fill),
                ]
                .spacing(2.0)
                .width(Length::Fill),
                container(action_button(
                    "settings.test_sound",
                    ButtonKind::Default,
                    34.0,
                    !s.sound_enabled,
                    Message::SettingsTestSound,
                    a1,
                ))
                .width(150.0),
            ]
            .spacing(12.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
            segments,
        ]
        .spacing(12.0)
        .width(Length::Fill),
    )
    .padding(16.0)
    .max_width(680.0)
    .width(Length::Fill)
    .style(bordered_surface_style(
        rgb(0x212428),
        rgba(0xffffff14),
        12.0,
        a1,
    ));

    crate::components::animation::stagger_slide(sound_card, y1, Length::Fill)
}

#[inline(never)]
fn updates_page_body<'a>(s: &'a Settings, alpha: f32, now: Instant) -> Element<'a, Message> {
    let (a1, y1) = crate::components::animation::stagger_slot(2, alpha);
    let current_ver = format!("v{}", env!("CARGO_PKG_VERSION"));
    let (latest_ver, latest_color, status_ok, status_text, notes, can_install, has_url) =
        match &s.update_state {
            UpdateState::Idle => (
                "—".to_string(),
                rgb(0x898d91),
                None,
                i18n::t("settings.check_for_new_application_releases").to_string(),
                None,
                false,
                false,
            ),
            UpdateState::Checking => (
                i18n::t("common.loading").to_string(),
                rgb(0x898d91),
                None,
                i18n::t("settings.updates_checking").to_string(),
                None,
                false,
                false,
            ),
            UpdateState::UpToDate => (
                current_ver.clone(),
                rgb(0x8faf9a),
                Some(true),
                i18n::t("settings.updates_up_to_date").to_string(),
                None,
                false,
                false,
            ),
            UpdateState::Available(info) => (
                info.version.clone(),
                rgb(0xd97757),
                None,
                i18n::tf("settings.updates_available", &[&info.version]),
                (!info.notes.is_empty()).then_some(info.notes.as_str()),
                info.asset_url.is_some(),
                !info.html_url.is_empty(),
            ),
            UpdateState::Downloading(info) => (
                info.version.clone(),
                rgb(0xd97757),
                None,
                i18n::tf("settings.updates_downloading", &[&info.version]),
                (!info.notes.is_empty()).then_some(info.notes.as_str()),
                false,
                !info.html_url.is_empty(),
            ),
            UpdateState::Installing(ver) => (
                ver.clone(),
                rgb(0x8faf9a),
                Some(true),
                i18n::tf("settings.updates_installing", &[ver]),
                None,
                false,
                false,
            ),
            UpdateState::Failed(err) => (
                i18n::t("settings.unavailable").to_string(),
                rgb(0xe18b79),
                Some(false),
                err.clone(),
                None,
                false,
                false,
            ),
        };

    let busy = matches!(
        s.update_state,
        UpdateState::Checking | UpdateState::Downloading(_) | UpdateState::Installing(_)
    );

    let mut actions: Vec<Element<'a, Message>> = vec![
        container(crate::components::controls::refresh_button_labeled(
            "settings.updates_check_btn",
            38.0,
            busy,
            Message::SettingsCheckUpdates,
            a1,
            now,
        ))
        .width(150.0)
        .into(),
    ];
    if has_url {
        actions.push(
            container(action_button(
                "settings.updates_open_github",
                ButtonKind::Default,
                38.0,
                busy,
                Message::SettingsOpenReleaseUrl,
                a1,
            ))
            .width(114.0)
            .into(),
        );
    }
    if can_install {
        actions.push(space().width(Length::Fill).into());
        actions.push(
            container(action_button(
                "settings.updates_install_btn",
                ButtonKind::Primary,
                38.0,
                busy,
                Message::SettingsInstallUpdate,
                a1,
            ))
            .width(146.0)
            .into(),
        );
    }

    let mut card_items: Vec<Element<'a, Message>> = vec![
        info_row(
            i18n::t("settings.updates_current_version"),
            current_ver,
            rgb(0xf0ece8),
            a1,
        ),
        divider(rgba(0xffffff10), a1),
        info_row(
            i18n::t("settings.updates_latest_version"),
            latest_ver,
            latest_color,
            a1,
        ),
        status_banner(status_text, status_ok, 12.0, a1),
        row(actions)
            .spacing(10.0)
            .align_y(Vertical::Center)
            .width(Length::Fill)
            .into(),
    ];

    if let Some(release_notes) = notes {
        let preview: String = release_notes.chars().take(2400).collect();
        card_items.push(
            container(
                column![
                    text(i18n::t("settings.updates_release_notes"))
                        .font(FONT_SEMIBOLD)
                        .size(11.5)
                        .color(faded(rgb(0xf0ece8), a1)),
                    text(preview)
                        .font(FONT_LIGHT)
                        .size(10.5)
                        .color(faded(rgb(0xc8c4bf), a1))
                        .width(Length::Fill),
                ]
                .spacing(6.0)
                .width(Length::Fill),
            )
            .padding(14.0)
            .width(Length::Fill)
            .style(bordered_surface_style(
                rgb(0x1b1e21),
                rgba(0xffffff12),
                10.0,
                a1,
            ))
            .into(),
        );
    }

    let card = container(column(card_items).spacing(12.0).width(Length::Fill))
        .padding(16.0)
        .max_width(720.0)
        .width(Length::Fill)
        .style(bordered_surface_style(
            rgb(0x212428),
            rgba(0xffffff14),
            12.0,
            a1,
        ));

    crate::components::animation::stagger_slide(card, y1, Length::Fill)
}

#[inline(never)]
fn about_page_body<'a>(
    s: &'a Settings,
    base_url: &'a str,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let (a1, y1) = crate::components::animation::stagger_slot(2, alpha);
    let (server_text, server_color) = match &s.server_version {
        ServerVersionState::Idle | ServerVersionState::Loading => (
            i18n::t("common.loading").to_string(),
            rgb(0x898d91),
        ),
        ServerVersionState::Loaded(version) => {
            let formatted = if version.starts_with('v') || version.starts_with('V') {
                version.clone()
            } else {
                format!("v{version}")
            };
            (formatted, rgb(0x8faf9a))
        }
        ServerVersionState::Failed(_) => (
            i18n::t("settings.unavailable").to_string(),
            rgb(0xe18b79),
        ),
    };

    let loading = matches!(s.server_version, ServerVersionState::Loading);

    let brand_card = container(
        row![
            container(
                image(title_bar::current_logo().clone())
                    .width(44)
                    .height(44)
                    .content_fit(ContentFit::Contain),
            )
            .padding(8.0)
            .style(bordered_surface_style(
                rgb(0x1a1d21),
                rgba(0xffffff14),
                12.0,
                a1,
            )),
            column![
                row![
                    text("Corevia")
                        .font(FONT_BOLD)
                        .size(18.0)
                        .color(faded(rgb(0xf5f2ee), a1)),
                    chip(
                        format!("v{}", env!("CARGO_PKG_VERSION")),
                        rgb(0xd97757),
                        a1,
                    ),
                ]
                .spacing(8.0)
                .align_y(Vertical::Center),
                text(i18n::t("settings.desktop_client_crm"))
                    .font(FONT_LIGHT)
                    .size(11.0)
                    .color(faded(rgb(0x898d91), a1)),
            ]
            .spacing(3.0)
            .width(Length::Fill),
        ]
        .spacing(14.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
    )
    .padding(16.0)
    .width(Length::Fill)
    .style(bordered_surface_style(
        rgb(0x212428),
        rgba(0xffffff14),
        12.0,
        a1,
    ));

    let details_card = container(
        column![
            info_row(
                i18n::t("settings.server_version"),
                server_text,
                server_color,
                a1,
            ),
            divider(rgba(0xffffff10), a1),
            info_row(
                i18n::t("settings.server_address"),
                base_url.to_string(),
                rgb(0xc8c4bf),
                a1,
            ),
            divider(rgba(0xffffff10), a1),
            info_row(
                i18n::t("settings.author"),
                app_authors_display(),
                rgb(0xf0ece8),
                a1,
            ),
            divider(rgba(0xffffff10), a1),
            info_row(
                i18n::t("settings.license"),
                app_license_display(),
                rgb(0xc8c4bf),
                a1,
            ),
            divider(rgba(0xffffff10), a1),
            info_row(
                i18n::t("settings.platform"),
                platform_display(),
                rgb(0xc8c4bf),
                a1,
            ),
            divider(rgba(0xffffff10), a1),
            row![
                container(crate::components::controls::refresh_button_labeled(
                    "settings.check_server",
                    38.0,
                    loading,
                    Message::SettingsRefreshServerVersion,
                    a1,
                    now,
                ))
                .width(168.0),
                container(action_button(
                    "settings.export_diagnostics",
                    ButtonKind::Default,
                    38.0,
                    false,
                    Message::ExportDiagnostics,
                    a1,
                ))
                .width(146.0),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center),
        ]
        .spacing(10.0)
        .width(Length::Fill),
    )
    .padding(16.0)
    .width(Length::Fill)
    .style(bordered_surface_style(
        rgb(0x212428),
        rgba(0xffffff14),
        12.0,
        a1,
    ));

    let wrap = container(column![brand_card, details_card].spacing(14.0).width(Length::Fill))
        .max_width(720.0)
        .width(Length::Fill);

    crate::components::animation::stagger_slide(wrap, y1, Length::Fill)
}

#[inline(never)]
fn ai_page_body<'a>(s: &'a Settings, alpha: f32) -> Element<'a, Message> {
    let (a1, y1) = crate::components::animation::stagger_slot(2, alpha);
    let badge = if s.ai_loading {
        chip("common.loading", rgb(0xa5a19d), a1)
    } else if s.ai_configured {
        chip("settings.configured", rgb(0x8faf9a), a1)
    } else {
        chip("common.not_configured", rgb(0xe18b79), a1)
    };
    let key_placeholder = if !s.ai_provider.requires_api_key() {
        "ai.optional_for_ollama"
    } else if s.ai_has_key {
        "settings.key_saved_leave_blank_to_keep_current"
    } else {
        s.ai_provider.api_key_placeholder()
    };
    let busy = s.ai_loading || s.ai_saving || s.ai_checking;

    let provider_buttons: Vec<Element<'a, Message>> = AiProvider::ALL
        .iter()
        .copied()
        .map(|prov| {
            let active = s.ai_provider == prov;
            let btn = button(
                text(prov.label())
                    .font(if active { FONT_SEMIBOLD } else { FONT })
                    .size(10.5)
                    .color(faded(
                        if active { rgb(0xf5f2ee) } else { rgb(0xa5a19d) },
                        a1,
                    )),
            )
            .padding([6.0, 10.0])
            .style(toggle_chip_style(active, a1));
            if busy {
                btn.into()
            } else {
                btn.on_press(Message::SettingsAiProviderSelected(prov)).into()
            }
        })
        .collect();

    let api_url_label = if s.ai_provider == AiProvider::OpenAiCompatible {
        "settings.api_url_openai_compatible"
    } else {
        "settings.api_url"
    };

    let mut form_items: Vec<Element<'a, Message>> = vec![
        row![
            text(i18n::t("settings.ai_assistant_setup"))
                .font(FONT_SEMIBOLD)
                .size(13.0)
                .color(faded(rgb(0xf5f2ee), a1))
                .width(Length::Fill),
            badge,
        ]
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into(),
        column![
            text(i18n::t("ai.provider"))
                .font(FONT_MEDIUM)
                .size(11.0)
                .color(faded(rgb(0xc8c4bf), a1)),
            row(provider_buttons).spacing(6.0).wrap(),
        ]
        .spacing(6.0)
        .width(Length::Fill)
        .into(),
        form_field(
            api_url_label,
            s.ai_provider.default_base_url(),
            &s.ai_base_url,
            false,
            |v| Message::SettingsAiFieldChanged(AiSettingsField::BaseUrl, v),
            a1,
        ),
        form_field(
            "settings.api_key",
            key_placeholder,
            &s.ai_api_key,
            true,
            |v| Message::SettingsAiFieldChanged(AiSettingsField::ApiKey, v),
            a1,
        ),
    ];

    if s.ai_has_key && !s.ai_masked_key.is_empty() {
        form_items.push(
            text(format!("{}: {}", i18n::t("settings.current_key"), s.ai_masked_key))
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), a1))
                .into(),
        );
    }

    form_items.push(form_field(
        "settings.model",
        s.ai_provider.model_placeholder(),
        &s.ai_model,
        false,
        |v| Message::SettingsAiFieldChanged(AiSettingsField::Model, v),
        a1,
    ));

    if !s.ai_status_text.is_empty() {
        form_items.push(status_banner(
            s.ai_status_text.as_str(),
            s.ai_status_ok,
            12.0,
            a1,
        ));
    }

    form_items.push(
        row![
            container(action_button(
                if s.ai_checking {
                    "common.checking"
                } else {
                    "settings.test_connection"
                },
                ButtonKind::Default,
                38.0,
                busy,
                Message::SettingsAiCheck,
                a1,
            ))
            .width(164.0),
            space().width(Length::Fill),
            container(action_button(
                if s.ai_saving {
                    "common.saving"
                } else {
                    "common.save"
                },
                ButtonKind::Primary,
                38.0,
                busy,
                Message::SettingsAiSave,
                a1,
            ))
            .width(140.0),
        ]
        .spacing(10.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into(),
    );

    let card = container(column(form_items).spacing(12.0).width(Length::Fill))
        .padding(16.0)
        .max_width(720.0)
        .width(Length::Fill)
        .style(bordered_surface_style(
            rgb(0x212428),
            rgba(0xffffff14),
            12.0,
            a1,
        ));

    crate::components::animation::stagger_slide(card, y1, Length::Fill)
}

#[inline(never)]
fn mail_page_body<'a>(s: &'a Settings, alpha: f32) -> Element<'a, Message> {
    let (a1, y1) = crate::components::animation::stagger_slot(2, alpha);
    let badge = if s.mail_loading {
        chip("common.loading", rgb(0xa5a19d), a1)
    } else if s.mail_enabled && s.mail_configured {
        chip("settings.configured", rgb(0x8faf9a), a1)
    } else {
        chip("common.not_configured", rgb(0xe18b79), a1)
    };
    let busy = s.mail_loading || s.mail_saving || s.mail_testing;
    let pwd_placeholder = if s.mail_has_password {
        "mail.password_saved_placeholder"
    } else {
        "••••••••"
    };

    let mut form_items: Vec<Element<'a, Message>> = vec![
        row![
            text(i18n::t("mail.smtp_and_portal"))
                .font(FONT_SEMIBOLD)
                .size(13.0)
                .color(faded(rgb(0xf5f2ee), a1))
                .width(Length::Fill),
            badge,
        ]
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into(),
        row![
            mail_toggle_pill("mail.enabled", s.mail_enabled, busy, MailSettingsToggle::Enabled, a1),
            mail_toggle_pill("mail.starttls", s.mail_starttls, busy, MailSettingsToggle::StartTls, a1),
            mail_toggle_pill("mail.ssl", s.mail_ssl_enabled, busy, MailSettingsToggle::SslEnabled, a1),
        ]
        .spacing(8.0)
        .width(Length::Fill)
        .into(),
        row![
            container(form_field(
                "mail.smtp_host",
                "smtp.example.com",
                &s.mail_host,
                false,
                |v| Message::SettingsMailFieldChanged(MailSettingsField::Host, v),
                a1,
            ))
            .width(Length::FillPortion(3)),
            container(form_field(
                "mail.smtp_port",
                "587",
                &s.mail_port,
                false,
                |v| Message::SettingsMailFieldChanged(MailSettingsField::Port, v),
                a1,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into(),
        row![
            container(form_field(
                "mail.smtp_username",
                "noreply@company.com",
                &s.mail_username,
                false,
                |v| Message::SettingsMailFieldChanged(MailSettingsField::Username, v),
                a1,
            ))
            .width(Length::Fill),
            container(form_field(
                "mail.smtp_password",
                pwd_placeholder,
                &s.mail_password,
                true,
                |v| Message::SettingsMailFieldChanged(MailSettingsField::Password, v),
                a1,
            ))
            .width(Length::Fill),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into(),
        row![
            container(form_field(
                "mail.from_address",
                "noreply@company.com",
                &s.mail_from_address,
                false,
                |v| Message::SettingsMailFieldChanged(MailSettingsField::FromAddress, v),
                a1,
            ))
            .width(Length::Fill),
            container(form_field(
                "mail.from_name",
                "Corevia CRM",
                &s.mail_from_name,
                false,
                |v| Message::SettingsMailFieldChanged(MailSettingsField::FromName, v),
                a1,
            ))
            .width(Length::Fill),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into(),
        form_field(
            "mail.public_base_url",
            "https://crm.company.com",
            &s.mail_public_base_url,
            false,
            |v| Message::SettingsMailFieldChanged(MailSettingsField::PublicBaseUrl, v),
            a1,
        ),
        divider(rgba(0xffffff14), a1),
        row![
            container(form_field(
                "mail.test_recipient",
                "admin@company.com",
                &s.mail_test_recipient,
                false,
                |v| Message::SettingsMailFieldChanged(MailSettingsField::TestRecipient, v),
                a1,
            ))
            .width(Length::Fill),
            container(action_button(
                if s.mail_testing {
                    "common.sending"
                } else {
                    "mail.send_test"
                },
                ButtonKind::Default,
                38.0,
                busy || s.mail_test_recipient.trim().is_empty(),
                Message::SettingsMailSendTest,
                a1,
            ))
            .padding(Padding {
                top: 18.0,
                ..Padding::ZERO
            })
            .width(150.0),
        ]
        .spacing(10.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into(),
    ];

    if !s.mail_status_text.is_empty() {
        form_items.push(status_banner(
            s.mail_status_text.as_str(),
            s.mail_status_ok,
            10.0,
            a1,
        ));
    }

    if !s.mail_logs.is_empty() {
        let mut log_rows: Vec<Element<'a, Message>> = vec![text(i18n::t("mail.recent_logs"))
            .font(FONT_SEMIBOLD)
            .size(11.0)
            .color(faded(rgb(0xc8c4bf), a1))
            .into()];
        for entry in s.mail_logs.iter().take(8) {
            let status_color = if entry.status == "SENT" {
                rgb(0x8faf9a)
            } else {
                rgb(0xe18b79)
            };
            log_rows.push(
                row![
                    text(entry.status.as_str())
                        .font(FONT_BOLD)
                        .size(9.5)
                        .color(faded(status_color, a1))
                        .width(56.0),
                    text(entry.recipient_email.as_str())
                        .font(FONT_MEDIUM)
                        .size(10.0)
                        .color(faded(rgb(0xf0ece8), a1))
                        .width(Length::FillPortion(2)),
                    text(entry.subject.as_str())
                        .font(FONT_LIGHT)
                        .size(10.0)
                        .color(faded(rgb(0xa5a19d), a1))
                        .width(Length::FillPortion(3)),
                ]
                .spacing(8.0)
                .align_y(Vertical::Center)
                .width(Length::Fill)
                .into(),
            );
        }
        form_items.push(
            container(column(log_rows).spacing(6.0).width(Length::Fill))
                .padding(12.0)
                .width(Length::Fill)
                .style(bordered_surface_style(
                    rgb(0x1b1e21),
                    rgba(0xffffff12),
                    10.0,
                    a1,
                ))
                .into(),
        );
    }

    form_items.push(
        row![
            space().width(Length::Fill),
            container(action_button(
                if s.mail_saving {
                    "common.saving"
                } else {
                    "common.save"
                },
                ButtonKind::Primary,
                38.0,
                busy,
                Message::SettingsMailSave,
                a1,
            ))
            .width(140.0),
        ]
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into(),
    );

    let card = container(column(form_items).spacing(12.0).width(Length::Fill))
        .padding(16.0)
        .max_width(760.0)
        .width(Length::Fill)
        .style(bordered_surface_style(
            rgb(0x212428),
            rgba(0xffffff14),
            12.0,
            a1,
        ));

    crate::components::animation::stagger_slide(card, y1, Length::Fill)
}

/// Renders the spacious centered 2-column Appearance modal (used on the Login screen before auth).
pub fn appearance_modal_view<'a>(
    s: &'a Settings,
    size: Size,
    now: Instant,
) -> Element<'a, Message> {
    let progress = s.appearance_anim.interpolate(0.0, 1.0, now);
    if progress <= 0.005 {
        return space().into();
    }

    let left_col = column![
        theme_selector_card(s.theme_mode, progress),
        seasonal_selector_card(s.season_mode, progress),
    ]
    .spacing(12.0)
    .width(Length::Fill);

    let right_col = column![
        language_selector_card(s.language, progress),
        density_selector_card(s.compact_mode, progress),
        help_hints_selector_card(s.help_hints_enabled, progress),
        reset_page_selector_card(s.reset_page_on_switch, progress),
        idle_lock_selector_card(s.idle_lock_minutes, progress),
    ]
    .spacing(12.0)
    .width(Length::Fill);

    let grid: Element<'a, Message> = if size.width >= 680.0 {
        row![left_col, right_col]
            .spacing(12.0)
            .width(Length::Fill)
            .into()
    } else {
        column![left_col, right_col]
            .spacing(12.0)
            .width(Length::Fill)
            .into()
    };

    let body = crate::components::controls::app_scroll(grid, 4.0, 10.0, 4.0, progress);

    let footer = row![
        space().width(Length::Fill),
        container(action_button(
            "common.close",
            ButtonKind::Primary,
            38.0,
            false,
            Message::SettingsBackFromAppearance,
            progress,
        ))
        .width(120.0),
    ]
    .align_y(Vertical::Center)
    .width(Length::Fill)
    .into();

    modal_dialog(
        size,
        740.0,
        640.0,
        progress,
        1.0,
        "settings.appearance_menu",
        Some(i18n::t("settings.appearance_desc").to_string()),
        None,
        body,
        None,
        footer,
        Message::SettingsBackFromAppearance,
        Message::Noop,
    )
}

fn settings_card_body(
    _s: &Settings,
    show_back: bool,
    can_configure_ai: bool,
    alpha: f32,
    _now: Instant,
) -> Element<'_, Message> {
    settings_main_body(show_back, can_configure_ai, alpha)
}

fn settings_main_body<'a>(
    show_back: bool,
    can_configure_ai: bool,
    alpha: f32,
) -> Element<'a, Message> {

    let title_block = column![
        text(i18n::t("settings.settings"))
            .font(FONT_BOLD)
            .size(14.5)
            .color(faded(rgb(0xf5f2ee), alpha))
            .width(Length::Fill),
        text(i18n::t("settings.client_preferences_and_application_info"))
            .font(FONT_LIGHT)
            .size(10.0)
            .color(faded(rgb(0x898d91), alpha)),
    ]
    .spacing(3.0)
    .width(Length::Fill);

    let header: Element<'a, Message> = if show_back {
        row![
            back_button_with_msg(Message::SettingsBackToAccount, alpha),
            title_block,
        ]
        .spacing(10.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into()
    } else {
        title_block.into()
    };

    let coming_soon = Some((i18n::t("settings.soon"), rgb(0x898d91)));

    let appearance_glyph = if is_light() {
        MenuGlyphKind::ThemeLight
    } else {
        MenuGlyphKind::ThemeDark
    };
    let mut item_list: Vec<Element<'a, Message>> = vec![settings_menu_item(
        appearance_glyph,
        rgb(0xd97757),
        i18n::t("settings.appearance_menu"),
        i18n::t("settings.appearance_desc").to_string(),
        None,
        Some(Message::SettingsOpenAppearance),
        alpha,
    )];

    if can_configure_ai {
        item_list.push(settings_menu_item(
            MenuGlyphKind::Ai,
            rgb(0xd97757),
            i18n::t("common.ai_assistant"),
            i18n::t("settings.api_url_key_model_and_connection_check")
            .to_string(),
            None,
            Some(Message::SettingsOpenAi),
            alpha,
        ));
        item_list.push(settings_menu_item(
            MenuGlyphKind::Mail,
            rgb(0xd97757),
            i18n::t("mail.smtp_and_portal"),
            i18n::t("mail.smtp_and_portal_desc").to_string(),
            None,
            Some(Message::SettingsOpenMail),
            alpha,
        ));
    }

    item_list.push(settings_menu_item(
        MenuGlyphKind::Notifications,
        rgb(0xd97757),
        i18n::t("settings.notifications_sound"),
        i18n::t("settings.sound_alerts_and_desktop_popups")
        .to_string(),
        coming_soon,
        None,
        alpha,
    ));
    item_list.push(settings_menu_item(
        MenuGlyphKind::Update,
        rgb(0xd97757),
        i18n::t("settings.updates"),
        i18n::t("settings.check_for_new_application_releases")
        .to_string(),
        None,
        Some(Message::SettingsOpenUpdates),
        alpha,
    ));

    let items = column(item_list).spacing(8.0).width(Length::Fill);

    let about_item = settings_menu_item(
        MenuGlyphKind::About,
        rgb(0xd97757),
        i18n::t("settings.about"),
        i18n::t("settings.client_version_server_and_author")
        .to_string(),
        None,
        Some(Message::SettingsOpenAbout),
        alpha,
    );

    column![
        header,
        divider(rgba(0xffffff16), alpha),
        items,
        divider(rgba(0xffffff16), alpha),
        about_item,
    ]
    .spacing(12.0)
    .width(Length::Fill)
    .into()
}

/// Renders the standalone pre-login settings popover anchored beneath the top title bar.
pub fn panel_view(
    s: &Settings,
    size: Size,
    now: Instant,
) -> Element<'_, Message> {
    let progress = s.panel_anim.interpolate(0.0, 1.0, now);
    let alpha = progress;
    if alpha <= 0.001 {
        return space().into();
    }

    let panel_w = (size.width - 24.0).clamp(260.0, 348.0);
    let panel_x = (size.width - panel_w - 14.0).max(12.0);
    let panel_y = title_bar::HEIGHT + 8.0 - (1.0 - progress) * 10.0;

    popover_overlay(
        settings_card_body(s, false, false, alpha, now),
        panel_w,
        panel_x,
        panel_y,
        progress,
        alpha,
        Message::Noop,
        Message::SettingsClosePanel,
    )
}

/// Derives up to two uppercase avatar initials from `display_name`, falling back
/// to `username` or `"?"` if both are empty.
pub fn user_initials(display_name: &str, username: &str) -> String {
    let mut chars: Vec<char> = display_name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect();

    if chars.is_empty() {
        chars = username.trim().chars().take(2).collect();
    }

    let out: String = chars.into_iter().flat_map(char::to_uppercase).collect();
    if out.is_empty() {
        "?".to_string()
    } else {
        out
    }
}

fn role_label(session: &Session) -> (&'static str, Color) {
    if session.can_administer {
        (i18n::t("common.administrator"), rgb(0xd97757))
    } else if session.can_view_finance {
        (i18n::t("common.manager_2"), rgb(0x7fa8d1))
    } else {
        (i18n::t("settings.user"), rgb(0x8faf9a))
    }
}

fn account_card_body<'a>(
    session: &'a Session,
    avatar: Option<&'a image::Handle>,
    logout_busy: bool,
    alpha: f32,
) -> Element<'a, Message> {
    let initials = user_initials(&session.display_name, &session.username);
    let (role_text, role_tint) = role_label(session);

    let mut sub_row: Vec<Element<'a, Message>> = Vec::new();
    if !session.username.is_empty() {
        sub_row.push(
            text(format!("@{}", session.username))
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), alpha))
                .into(),
        );
    }
    sub_row.push(chip(role_text, role_tint, alpha));

    let account_header = row![
        person_avatar(42.0, avatar, &initials, alpha),
        column![
            text(session.display_name.as_str())
                .font(FONT_BOLD)
                .size(13.5)
                .color(faded(rgb(0xf5f2ee), alpha))
                .width(Length::Fill),
            row(sub_row)
                .spacing(6.0)
                .align_y(Vertical::Center)
                .width(Length::Fill),
        ]
        .spacing(4.0)
        .width(Length::Fill),
    ]
    .spacing(12.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let nav_items = column![
        settings_menu_item(
            MenuGlyphKind::Profile,
            rgb(0xd97757),
            i18n::t("common.profile"),
            i18n::t("settings.avatar_password_and_account_info")
            .to_string(),
            None,
            Some(Message::SettingsOpenProfile),
            alpha,
        ),
        settings_menu_item(
            MenuGlyphKind::Gear,
            rgb(0xd97757),
            i18n::t("settings.settings"),
            i18n::t("settings.theme_language_notifications_and_about")
            .to_string(),
            None,
            Some(Message::SettingsOpenSubview),
            alpha,
        ),
        settings_menu_item(
            MenuGlyphKind::About,
            rgb(0x8faf9a),
            i18n::t("command_palette.act_shortcuts"),
            "Ctrl + /".to_string(),
            None,
            Some(Message::ShortcutsToggle),
            alpha,
        ),
        settings_menu_item(
            MenuGlyphKind::Logout,
            rgb(0xd9a857),
            i18n::t("command_palette.act_lock"),
            "Ctrl + L".to_string(),
            None,
            Some(Message::ScreenLock),
            alpha,
        ),
    ]
    .spacing(8.0)
    .width(Length::Fill);

    let logout_item = settings_menu_item(
        MenuGlyphKind::Logout,
        rgb(0xe18b79),
        if logout_busy {
            i18n::t("settings.signing_out")
        } else {
            i18n::t("settings.sign_out")
        },
        i18n::t("settings.end_the_current_session")
        .to_string(),
        None,
        (!logout_busy).then_some(Message::LogoutRequested),
        alpha,
    );

    column![
        account_header,
        divider(rgba(0xffffff16), alpha),
        nav_items,
        divider(rgba(0xffffff16), alpha),
        logout_item,
    ]
    .spacing(12.0)
    .width(Length::Fill)
    .into()
}

/// Renders the authenticated account popover, cross-fading smoothly between the
/// account summary card and the nested settings card during `subview_anim`.
pub fn account_panel_view<'a>(
    s: &'a Settings,
    session: &'a Session,
    avatar: Option<&'a image::Handle>,
    logout_busy: bool,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let progress = s.panel_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let sub_t = s.subview_anim.interpolate(0.0, 1.0, now);
    let target_w = 332.0 + (348.0 - 332.0) * sub_t;
    let panel_w = (size.width - 24.0).min(target_w).max(260.0);
    let panel_x = (size.width - panel_w - 14.0).max(12.0);
    let panel_y = title_bar::HEIGHT + 8.0 - (1.0 - progress) * 10.0;

    let body: Element<'a, Message> = if sub_t <= 0.01 {
        account_card_body(session, avatar, logout_busy, alpha)
    } else if sub_t >= 0.99 {
        settings_card_body(s, true, session.can_manage_ai(), alpha, now)
    } else {
        let acc_alpha = alpha * (1.0 - sub_t);
        let set_alpha = alpha * sub_t;

        let acc_layer = container(account_card_body(session, avatar, logout_busy, acc_alpha))
            .width(Length::Fill)
            .padding(Padding {
                top: sub_t * 6.0,
                ..Padding::ZERO
            });

        let set_layer = container(settings_card_body(
            s,
            true,
            session.can_manage_ai(),
            set_alpha,
            now,
        ))
            .width(Length::Fill)
            .padding(Padding {
                top: (1.0 - sub_t) * 6.0,
                ..Padding::ZERO
            });

        if s.in_settings_subview {
            stack![acc_layer, set_layer].width(Length::Fill).into()
        } else {
            stack![set_layer, acc_layer].width(Length::Fill).into()
        }
    };

    popover_overlay(
        body,
        panel_w,
        panel_x,
        panel_y,
        progress,
        alpha,
        Message::Noop,
        Message::SettingsClosePanel,
    )
}

fn info_row(
    label_text: &str,
    value: String,
    value_color: Color,
    alpha: f32,
) -> Element<'_, Message> {
    row![
        text(label_text)
            .font(FONT_LIGHT)
            .size(10.5)
            .color(faded(rgb(0x898d91), alpha))
            .width(Length::FillPortion(5)),
        text(value)
            .font(FONT_MEDIUM)
            .size(10.5)
            .color(faded(value_color, alpha))
            .align_x(Horizontal::Right)
            .width(Length::FillPortion(6)),
    ]
    .spacing(12.0)
    .align_y(Vertical::Center)
    .width(Length::Fill)
    .into()
}

/// Renders the About dialog showing app version, live server version status,
/// server URL, authors, license, and host platform.
pub fn about_modal_view<'a>(
    s: &'a Settings,
    base_url: &str,
    size: Size,
    now: Instant,
) -> Element<'a, Message> {
    let progress = s.about_anim.interpolate(0.0, 1.0, now);
    if progress <= 0.001 {
        return space().into();
    }

    let (server_text, server_color) = match &s.server_version {
        ServerVersionState::Idle | ServerVersionState::Loading => (
            i18n::t("common.loading").to_string(),
            rgb(0x898d91),
        ),
        ServerVersionState::Loaded(version) => {
            let formatted = if version.starts_with('v') || version.starts_with('V') {
                version.clone()
            } else {
                format!("v{version}")
            };
            (formatted, rgb(0x8faf9a))
        }
        ServerVersionState::Failed(_) => (
            i18n::t("settings.unavailable").to_string(),
            rgb(0xe18b79),
        ),
    };

    let brand_card = container(
        row![
            container(
                image(title_bar::current_logo().clone())
                    .width(44)
                    .height(44)
                    .content_fit(ContentFit::Contain),
            )
            .width(56.0)
            .height(56.0)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(rgba(0xd977571a), progress))),
                border: Border {
                    color: faded(rgba(0xd9775755), progress),
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..container::Style::default()
            }),
            column![
                text(app_display_name())
                    .font(FONT_BOLD)
                    .size(18.5)
                    .color(faded(rgb(0xf5f2ee), progress)),
                text(app_description())
                    .font(FONT_LIGHT)
                    .size(10.0)
                    .color(faded(rgb(0xa39f9a), progress))
                    .width(Length::Fill),
            ]
            .spacing(5.0)
            .width(Length::Fill),
        ]
        .spacing(14.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
    )
    .padding(14.0)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgb(0x212429), progress))),
        border: Border {
            color: faded(rgba(0xffffff18), progress),
            width: 1.0,
            radius: 12.0.into(),
        },
        ..container::Style::default()
    });

    let details_card = container(
        column![
            info_row(
                i18n::t("settings.app_version"),
                app_version_display(),
                rgb(0xf0ece8),
                progress,
            ),
            divider(rgba(0xffffff10), progress),
            info_row(
                i18n::t("settings.server_version"),
                server_text,
                server_color,
                progress,
            ),
            divider(rgba(0xffffff10), progress),
            info_row(
                i18n::t("settings.server_url"),
                base_url.to_string(),
                rgb(0xc8c4bf),
                progress,
            ),
            divider(rgba(0xffffff10), progress),
            info_row(
                i18n::t("settings.author"),
                app_authors_display(),
                rgb(0xf0ece8),
                progress,
            ),
            divider(rgba(0xffffff10), progress),
            info_row(
                i18n::t("settings.license"),
                app_license_display(),
                rgb(0xc8c4bf),
                progress,
            ),
            divider(rgba(0xffffff10), progress),
            info_row(
                i18n::t("settings.platform"),
                platform_display(),
                rgb(0xc8c4bf),
                progress,
            ),
        ]
        .spacing(10.0)
        .width(Length::Fill),
    )
    .padding(14.0)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgb(0x202327), progress))),
        border: Border {
            color: faded(rgba(0xffffff14), progress),
            width: 1.0,
            radius: 12.0.into(),
        },
        ..container::Style::default()
    });

    let body = column![brand_card, details_card]
        .spacing(12.0)
        .width(Length::Fill)
        .into();

    let loading = matches!(s.server_version, ServerVersionState::Loading);

    let footer = row![
        container(crate::components::controls::refresh_button_labeled(
            "settings.check_server",
            40.0,
            loading,
            Message::SettingsRefreshServerVersion,
            progress,
            now,
        ))
        .width(168.0),
        container(action_button(
            "settings.export_diagnostics",
            ButtonKind::Default,
            40.0,
            false,
            Message::ExportDiagnostics,
            progress,
        ))
        .width(142.0),
        space().width(Length::Fill),
        container(action_button(
            "common.close",
            ButtonKind::Primary,
            40.0,
            false,
            Message::SettingsCloseAbout,
            progress,
        ))
        .width(120.0),
    ]
    .spacing(10.0)
    .align_y(Vertical::Center)
    .width(Length::Fill)
    .into();

    modal_dialog(
        size,
        480.0,
        540.0,
        progress,
        1.0,
        "settings.about",
        Some(i18n::t("settings.application_details_and_connected_server").to_string()),
        None,
        body,
        None,
        footer,
        Message::SettingsCloseAbout,
        Message::Noop,
    )
}

/// Renders the GitHub Releases Updates modal with automatic version check,
/// release notes preview, and one-click SHA-256 verified self-update installation.
pub fn updates_modal_view<'a>(
    s: &'a Settings,
    size: Size,
    now: Instant,
) -> Element<'a, Message> {
    let progress = s.updates_anim.interpolate(0.0, 1.0, now);
    if progress <= 0.001 {
        return space().into();
    }

    let current_ver = format!("v{}", env!("CARGO_PKG_VERSION"));
    let (latest_ver, latest_color, status_ok, status_text, notes, can_install, has_url) =
        match &s.update_state {
            UpdateState::Idle => (
                "—".to_string(),
                rgb(0x898d91),
                None,
                i18n::t("settings.check_for_new_application_releases").to_string(),
                None,
                false,
                false,
            ),
            UpdateState::Checking => (
                i18n::t("common.loading").to_string(),
                rgb(0x898d91),
                None,
                i18n::t("settings.updates_checking").to_string(),
                None,
                false,
                false,
            ),
            UpdateState::UpToDate => (
                current_ver.clone(),
                rgb(0x8faf9a),
                Some(true),
                i18n::t("settings.updates_up_to_date").to_string(),
                None,
                false,
                false,
            ),
            UpdateState::Available(info) => (
                info.version.clone(),
                rgb(0xd97757),
                None,
                i18n::tf("settings.updates_available", &[&info.version]),
                (!info.notes.is_empty()).then_some(info.notes.as_str()),
                info.asset_url.is_some(),
                !info.html_url.is_empty(),
            ),
            UpdateState::Downloading(info) => (
                info.version.clone(),
                rgb(0xd97757),
                None,
                i18n::tf("settings.updates_downloading", &[&info.version]),
                (!info.notes.is_empty()).then_some(info.notes.as_str()),
                false,
                !info.html_url.is_empty(),
            ),
            UpdateState::Installing(ver) => (
                ver.clone(),
                rgb(0x8faf9a),
                Some(true),
                i18n::tf("settings.updates_installing", &[ver]),
                None,
                false,
                false,
            ),
            UpdateState::Failed(err) => (
                i18n::t("settings.unavailable").to_string(),
                rgb(0xe18b79),
                Some(false),
                err.clone(),
                None,
                false,
                false,
            ),
        };

    let versions_card = container(
        column![
            info_row(
                i18n::t("settings.updates_current_version"),
                current_ver,
                rgb(0xf0ece8),
                progress,
            ),
            divider(rgba(0xffffff10), progress),
            info_row(
                i18n::t("settings.updates_latest_version"),
                latest_ver,
                latest_color,
                progress,
            ),
        ]
        .spacing(10.0)
        .width(Length::Fill),
    )
    .padding(14.0)
    .width(Length::Fill)
    .style(bordered_surface_style(
        rgb(0x202327),
        rgba(0xffffff14),
        12.0,
        progress,
    ));

    let mut body_items: Vec<Element<'a, Message>> = vec![
        versions_card.into(),
        status_banner(status_text, status_ok, 12.0, progress),
    ];

    if let Some(release_notes) = notes {
        let preview: String = release_notes.chars().take(1200).collect();
        body_items.push(
            container(
                column![
                    text(i18n::t("settings.updates_release_notes"))
                        .font(FONT_SEMIBOLD)
                        .size(11.0)
                        .color(faded(rgb(0xf0ece8), progress)),
                    text(preview)
                        .font(FONT_LIGHT)
                        .size(10.5)
                        .color(faded(rgb(0xc8c4bf), progress))
                        .width(Length::Fill),
                ]
                .spacing(6.0)
                .width(Length::Fill),
            )
            .padding(12.0)
            .width(Length::Fill)
            .style(bordered_surface_style(
                rgb(0x1b1e21),
                rgba(0xffffff12),
                10.0,
                progress,
            ))
            .into(),
        );
    }

    let body = column(body_items)
        .spacing(12.0)
        .width(Length::Fill)
        .into();

    let busy = matches!(
        s.update_state,
        UpdateState::Checking | UpdateState::Downloading(_) | UpdateState::Installing(_)
    );

    let mut footer_items: Vec<Element<'a, Message>> = vec![
        container(crate::components::controls::refresh_button_labeled(
            "settings.updates_check_btn",
            40.0,
            busy,
            Message::SettingsCheckUpdates,
            progress,
            now,
        ))
        .width(140.0)
        .into(),
    ];

    if has_url {
        footer_items.push(
            container(action_button(
                "settings.updates_open_github",
                ButtonKind::Default,
                40.0,
                busy,
                Message::SettingsOpenReleaseUrl,
                progress,
            ))
            .width(104.0)
            .into(),
        );
    }

    footer_items.push(space().width(Length::Fill).into());

    if can_install {
        footer_items.push(
            container(action_button(
                "settings.updates_install_btn",
                ButtonKind::Primary,
                40.0,
                busy,
                Message::SettingsInstallUpdate,
                progress,
            ))
            .width(134.0)
            .into(),
        );
    } else {
        footer_items.push(
            container(action_button(
                "common.close",
                ButtonKind::Primary,
                40.0,
                false,
                Message::SettingsCloseUpdates,
                progress,
            ))
            .width(120.0)
            .into(),
        );
    }

    let footer = row(footer_items)
        .spacing(10.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into();

    modal_dialog(
        size,
        540.0,
        520.0,
        progress,
        1.0,
        "settings.updates",
        Some(i18n::t("settings.check_for_new_application_releases").to_string()),
        None,
        body,
        None,
        footer,
        Message::SettingsCloseUpdates,
        Message::Noop,
    )
}

/// Renders the administrator modal for configuring the OpenAI-compatible AI
/// assistant endpoint, masked/new API key, model name, and connectivity test.
pub fn ai_modal_view<'a>(
    s: &'a Settings,
    size: Size,
    now: Instant,
) -> Element<'a, Message> {
    let progress = s.ai_modal_anim.interpolate(0.0, 1.0, now);
    if progress <= 0.001 {
        return space().into();
    }

    let badge = if s.ai_loading {
        chip("common.loading", rgb(0xa5a19d), progress)
    } else if s.ai_configured {
        chip("settings.configured", rgb(0x8faf9a), progress)
    } else {
        chip("common.not_configured", rgb(0xe18b79), progress)
    };

    let key_placeholder = if !s.ai_provider.requires_api_key() {
        "ai.optional_for_ollama"
    } else if s.ai_has_key {
        "settings.key_saved_leave_blank_to_keep_current"
    } else {
        s.ai_provider.api_key_placeholder()
    };

    let busy = s.ai_loading || s.ai_saving || s.ai_checking;

    let provider_buttons: Vec<Element<'a, Message>> = AiProvider::ALL
        .iter()
        .copied()
        .map(|prov| {
            let active = s.ai_provider == prov;
            let btn = button(
                text(prov.label())
                    .font(if active { FONT_SEMIBOLD } else { FONT })
                    .size(10.5)
                    .color(faded(
                        if active { rgb(0xf5f2ee) } else { rgb(0xa5a19d) },
                        progress,
                    )),
            )
            .padding([6.0, 10.0])
            .style(toggle_chip_style(active, progress));
            if busy {
                btn.into()
            } else {
                btn.on_press(Message::SettingsAiProviderSelected(prov)).into()
            }
        })
        .collect();

    let provider_selector: Element<'a, Message> = column![
        text(i18n::t("ai.provider"))
            .font(FONT_MEDIUM)
            .size(11.0)
            .color(faded(rgb(0xc8c4bf), progress)),
        row(provider_buttons).spacing(6.0).width(Length::Fill),
    ]
    .spacing(6.0)
    .width(Length::Fill)
    .into();

    let api_url_label = if s.ai_provider == AiProvider::OpenAiCompatible {
        "settings.api_url_openai_compatible"
    } else {
        "settings.api_url"
    };

    let mut form_items: Vec<Element<'a, Message>> = vec![
        provider_selector,
        form_field(
            api_url_label,
            s.ai_provider.default_base_url(),
            &s.ai_base_url,
            false,
            |v| Message::SettingsAiFieldChanged(AiSettingsField::BaseUrl, v),
            progress,
        ),
        form_field(
            "settings.api_key",
            key_placeholder,
            &s.ai_api_key,
            true,
            |v| Message::SettingsAiFieldChanged(AiSettingsField::ApiKey, v),
            progress,
        ),
    ];

    if s.ai_has_key && !s.ai_masked_key.is_empty() {
        form_items.push(
            text(format!("{}: {}", i18n::t("settings.current_key"), s.ai_masked_key))
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), progress))
                .into(),
        );
    }

    form_items.push(form_field(
        "settings.model",
        s.ai_provider.model_placeholder(),
        &s.ai_model,
        false,
        |v| Message::SettingsAiFieldChanged(AiSettingsField::Model, v),
        progress,
    ));

    if !s.ai_status_text.is_empty() {
        form_items.push(status_banner(
            s.ai_status_text.as_str(),
            s.ai_status_ok,
            12.0,
            progress,
        ));
    }

    let body = column(form_items)
        .spacing(12.0)
        .width(Length::Fill)
        .into();

    let footer = row![
        container(action_button(
            if s.ai_checking {
                "common.checking"
            } else {
                "settings.test_connection"
            },
            ButtonKind::Default,
            40.0,
            busy,
            Message::SettingsAiCheck,
            progress,
        ))
        .width(156.0),
        space().width(Length::Fill),
        container(action_button(
            "common.close",
            ButtonKind::Default,
            40.0,
            s.ai_saving,
            Message::SettingsCloseAi,
            progress,
        ))
        .width(106.0),
        container(action_button(
            if s.ai_saving {
                "common.saving"
            } else {
                "common.save"
            },
            ButtonKind::Primary,
            40.0,
            busy,
            Message::SettingsAiSave,
            progress,
        ))
        .width(134.0),
    ]
    .spacing(10.0)
    .align_y(Vertical::Center)
    .width(Length::Fill)
    .into();

    modal_dialog(
        size,
        560.0,
        620.0,
        progress,
        1.0,
        "settings.ai_assistant_setup",
        Some(i18n::t("settings.connect_ai_provider_administrators").to_string()),
        Some(badge),
        body,
        None,
        footer,
        Message::SettingsCloseAi,
        Message::Noop,
    )
}

fn mail_toggle_pill<'a>(
    label_key: &'static str,
    active: bool,
    disabled: bool,
    toggle: MailSettingsToggle,
    progress: f32,
) -> Element<'a, Message> {
    let btn = button(
        text(format!(
            "{}: {}",
            i18n::t(label_key),
            if active {
                i18n::t("common.yes")
            } else {
                i18n::t("common.no")
            }
        ))
        .font(if active { FONT_SEMIBOLD } else { FONT })
        .size(10.5)
        .color(faded(
            if active { rgb(0x8faf9a) } else { rgb(0xa5a19d) },
            progress,
        )),
    )
    .padding([6.0, 10.0])
    .style(toggle_chip_style(active, progress));
    if disabled {
        btn.into()
    } else {
        btn.on_press(Message::SettingsMailToggle(toggle)).into()
    }
}

/// Renders the administrator modal for configuring SMTP mail delivery, public client portal base
/// URL, sending test HTML emails, and viewing recent delivery logs.
pub fn mail_modal_view<'a>(
    s: &'a Settings,
    size: Size,
    now: Instant,
) -> Element<'a, Message> {
    let progress = s.mail_modal_anim.interpolate(0.0, 1.0, now);
    if progress <= 0.001 {
        return space().into();
    }

    let badge = if s.mail_loading {
        chip("common.loading", rgb(0xa5a19d), progress)
    } else if s.mail_enabled && s.mail_configured {
        chip("settings.configured", rgb(0x8faf9a), progress)
    } else {
        chip("common.not_configured", rgb(0xe18b79), progress)
    };

    let busy = s.mail_loading || s.mail_saving || s.mail_testing;

    let toggles = row![
        mail_toggle_pill(
            "mail.enabled",
            s.mail_enabled,
            busy,
            MailSettingsToggle::Enabled,
            progress,
        ),
        mail_toggle_pill(
            "mail.starttls",
            s.mail_starttls,
            busy,
            MailSettingsToggle::StartTls,
            progress,
        ),
        mail_toggle_pill(
            "mail.ssl",
            s.mail_ssl_enabled,
            busy,
            MailSettingsToggle::SslEnabled,
            progress,
        ),
    ]
    .spacing(8.0)
    .width(Length::Fill);

    let host_port = row![
        container(form_field(
            "mail.smtp_host",
            "smtp.example.com",
            &s.mail_host,
            false,
            |v| Message::SettingsMailFieldChanged(MailSettingsField::Host, v),
            progress,
        ))
        .width(Length::FillPortion(3)),
        container(form_field(
            "mail.smtp_port",
            "587",
            &s.mail_port,
            false,
            |v| Message::SettingsMailFieldChanged(MailSettingsField::Port, v),
            progress,
        ))
        .width(Length::FillPortion(1)),
    ]
    .spacing(10.0)
    .width(Length::Fill);

    let pwd_placeholder = if s.mail_has_password {
        "mail.password_saved_placeholder"
    } else {
        "••••••••"
    };

    let auth_row = row![
        container(form_field(
            "mail.smtp_username",
            "noreply@company.com",
            &s.mail_username,
            false,
            |v| Message::SettingsMailFieldChanged(MailSettingsField::Username, v),
            progress,
        ))
        .width(Length::Fill),
        container(form_field(
            "mail.smtp_password",
            pwd_placeholder,
            &s.mail_password,
            true,
            |v| Message::SettingsMailFieldChanged(MailSettingsField::Password, v),
            progress,
        ))
        .width(Length::Fill),
    ]
    .spacing(10.0)
    .width(Length::Fill);

    let from_row = row![
        container(form_field(
            "mail.from_address",
            "noreply@company.com",
            &s.mail_from_address,
            false,
            |v| Message::SettingsMailFieldChanged(MailSettingsField::FromAddress, v),
            progress,
        ))
        .width(Length::Fill),
        container(form_field(
            "mail.from_name",
            "Corevia CRM",
            &s.mail_from_name,
            false,
            |v| Message::SettingsMailFieldChanged(MailSettingsField::FromName, v),
            progress,
        ))
        .width(Length::Fill),
    ]
    .spacing(10.0)
    .width(Length::Fill);

    let portal_url_field = form_field(
        "mail.public_base_url",
        "https://crm.company.com",
        &s.mail_public_base_url,
        false,
        |v| Message::SettingsMailFieldChanged(MailSettingsField::PublicBaseUrl, v),
        progress,
    );

    let test_row = row![
        container(form_field(
            "mail.test_recipient",
            "admin@company.com",
            &s.mail_test_recipient,
            false,
            |v| Message::SettingsMailFieldChanged(MailSettingsField::TestRecipient, v),
            progress,
        ))
        .width(Length::Fill),
        container(action_button(
            if s.mail_testing {
                "common.sending"
            } else {
                "mail.send_test"
            },
            ButtonKind::Default,
            38.0,
            busy || s.mail_test_recipient.trim().is_empty(),
            Message::SettingsMailSendTest,
            progress,
        ))
        .padding(Padding {
            top: 18.0,
            ..Padding::ZERO
        })
        .width(150.0),
    ]
    .spacing(10.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let mut form_items: Vec<Element<'a, Message>> = vec![
        toggles.into(),
        host_port.into(),
        auth_row.into(),
        from_row.into(),
        portal_url_field,
        divider(rgba(0xffffff14), progress),
        test_row.into(),
    ];

    if !s.mail_status_text.is_empty() {
        form_items.push(status_banner(
            s.mail_status_text.as_str(),
            s.mail_status_ok,
            10.0,
            progress,
        ));
    }

    if !s.mail_logs.is_empty() {
        let mut log_rows: Vec<Element<'a, Message>> = vec![text(i18n::t("mail.recent_logs"))
            .font(FONT_SEMIBOLD)
            .size(11.0)
            .color(faded(rgb(0xc8c4bf), progress))
            .into()];
        for entry in s.mail_logs.iter().take(8) {
            let status_color = if entry.status == "SENT" {
                rgb(0x8faf9a)
            } else {
                rgb(0xe18b79)
            };
            let line = row![
                text(entry.status.as_str())
                    .font(FONT_BOLD)
                    .size(9.5)
                    .color(faded(status_color, progress)),
                text(entry.recipient_email.as_str())
                    .font(FONT_MEDIUM)
                    .size(10.0)
                    .color(faded(rgb(0xf5f2ee), progress)),
                space().width(Length::Fill),
                text(entry.template_name.as_str())
                    .font(FONT_LIGHT)
                    .size(9.5)
                    .color(faded(rgb(0x898d91), progress)),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center)
            .width(Length::Fill);
            log_rows.push(line.into());
        }
        form_items.push(
            container(column(log_rows).spacing(5.0).width(Length::Fill))
                .padding(10.0)
                .width(Length::Fill)
                .style(bordered_surface_style(
                    rgb(0x181b20),
                    rgba(0xffffff12),
                    10.0,
                    progress,
                ))
                .into(),
        );
    }

    let body = crate::components::controls::app_scroll(
        column(form_items).spacing(10.0).width(Length::Fill),
        4.0,
        10.0,
        4.0,
        progress,
    );

    let footer = row![
        space().width(Length::Fill),
        container(action_button(
            "common.close",
            ButtonKind::Default,
            40.0,
            s.mail_saving,
            Message::SettingsCloseMail,
            progress,
        ))
        .width(106.0),
        container(action_button(
            if s.mail_saving {
                "common.saving"
            } else {
                "common.save"
            },
            ButtonKind::Primary,
            40.0,
            busy,
            Message::SettingsMailSave,
            progress,
        ))
        .width(134.0),
    ]
    .spacing(10.0)
    .align_y(Vertical::Center)
    .width(Length::Fill)
    .into();

    modal_dialog(
        size,
        620.0,
        660.0,
        progress,
        1.0,
        "mail.smtp_and_portal",
        Some(i18n::t("mail.smtp_and_portal_desc").to_string()),
        Some(badge),
        body,
        None,
        footer,
        Message::SettingsCloseMail,
        Message::Noop,
    )
}
