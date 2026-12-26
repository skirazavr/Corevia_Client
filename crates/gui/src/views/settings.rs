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
use iced::widget::{button, column, container, image, row, space, stack, text_input};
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
    pub tab_opened_at: Instant,
    pub search_query: String,
    pub sound_enabled: bool,
    pub about_open: bool,
    pub updates_open: bool,
    pub update_state: UpdateState,
    pub update_state_since: Instant,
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
    pub ui_scale: f32,
    pub reduced_motion: bool,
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
            tab_opened_at: Instant::now(),
            search_query: String::new(),
            sound_enabled: corevia_core::settings::AppSettings::load_or_create().sound_enabled,
            about_open: false,
            updates_open: false,
            update_state: UpdateState::Idle,
            update_state_since: Instant::now(),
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
            ui_scale: corevia_core::settings::AppSettings::load_or_create()
                .ui_scale
                .clamp(0.85, 1.25),
            reduced_motion: corevia_core::settings::AppSettings::load_or_create().reduced_motion,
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

    /// Returns the animated `0.0..=1.0` visibility progress of the settings panel/page.
    pub fn panel_progress(&self, now: Instant) -> f32 {
        self.panel_anim.interpolate(0.0, 1.0, now)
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
            || now.saturating_duration_since(self.tab_opened_at) < Duration::from_millis(620)
            || now.saturating_duration_since(self.update_state_since) < Duration::from_millis(900)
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

/// Returns the package license from `CARGO_PKG_LICENSE` or `"Source-Available"` when using
/// a custom `LICENSE` file.
pub fn app_license_display() -> String {
    let raw = env!("CARGO_PKG_LICENSE").trim();
    if raw.is_empty() {
        "Source-Available".to_string()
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
                // Fluent / Windows 11 style continuous 6-tooth rounded gear outline.
                let cx = 12.0_f32;
                let cy = 12.0_f32;
                let r_in = 6.9_f32;
                let r_out = 9.5_f32;
                let polar = |deg: f32, r: f32| {
                    let rad = deg.to_radians();
                    let (sin_a, cos_a) = rad.sin_cos();
                    p(cx + cos_a * r, cy + sin_a * r)
                };

                let contour = Path::new(|b| {
                    let start = polar(-90.0 - 16.5, r_in);
                    b.move_to(start);
                    for k in 0..6 {
                        let base = (k as f32) * 60.0 - 90.0;
                        // Smoothly rise into the rounded tooth crown
                        b.quadratic_curve_to(
                            polar(base - 13.0, r_in + 0.5),
                            polar(base - 9.5, r_out - 0.6),
                        );
                        b.quadratic_curve_to(
                            polar(base - 7.5, r_out + 0.25),
                            polar(base, r_out + 0.15),
                        );
                        b.quadratic_curve_to(
                            polar(base + 7.5, r_out + 0.25),
                            polar(base + 9.5, r_out - 0.6),
                        );
                        // Smoothly descend into the valley
                        b.quadratic_curve_to(
                            polar(base + 13.0, r_in + 0.5),
                            polar(base + 16.5, r_in),
                        );
                        // Smooth concave valley arc to the next tooth
                        b.quadratic_curve_to(
                            polar(base + 30.0, r_in - 0.25),
                            polar(base + 60.0 - 16.5, r_in),
                        );
                    }
                    b.close();
                });

                frame.stroke(&contour, stroke);
                frame.stroke(&Path::circle(p(cx, cy), 3.15 * s), stroke);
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
            pair_row(Season::WomensDay, Season::Spring),
            pair_row(Season::Easter, Season::Summer),
            pair_row(Season::KnowledgeDay, Season::Autumn),
            row![
                seasonal_chip(
                    i18n::t(Season::Halloween.i18n_key()),
                    SeasonMode::Fixed(Season::Halloween),
                    mode == SeasonMode::Fixed(Season::Halloween),
                    alpha
                ),
                space().width(Length::Fill),
            ]
            .spacing(4.0)
            .width(Length::Fill),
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
            "{} ({})",
            i18n::t("settings.system"),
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

/// Draws a miniature window preview thumbnail for Dark, Light, or Auto (split) theme mode.
struct ThemePreviewCanvas {
    mode: ThemeMode,
    selected: bool,
    accent: Color,
    alpha: f32,
}

impl canvas::Program<Message> for ThemePreviewCanvas {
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
        let h = bounds.height;
        let r = 9.0_f32;

        let draw_mini_ui = |frame: &mut Frame, dark: bool, clip_right_half: bool| {
            let bg = if dark {
                Color::from_rgb8(0x18, 0x1a, 0x1f)
            } else {
                Color::from_rgb8(0xf2, 0xf4, 0xf3)
            };
            let sidebar = if dark {
                Color::from_rgb8(0x21, 0x24, 0x2a)
            } else {
                Color::from_rgb8(0xe5, 0xe9, 0xe7)
            };
            let card = if dark {
                Color::from_rgb8(0x2a, 0x2e, 0x36)
            } else {
                Color::from_rgb8(0xff, 0xff, 0xff)
            };
            let line = if dark {
                Color::from_rgba8(0xff, 0xff, 0xff, 0.14)
            } else {
                Color::from_rgba8(0x1b, 0x24, 0x21, 0.14)
            };

            if clip_right_half {
                // Diagonal split inset inside the rounded card border with matching rounded right corners
                let inset = 1.0_f32;
                let rw = w - inset;
                let rh = h - inset;
                let cr = (r - inset).max(2.0);
                let k = cr * 0.552_284_8;
                let x_top = w * 0.60;
                let x_bot = w * 0.36;
                let diag_x = |y: f32| -> f32 {
                    let t = ((y - inset) / (rh - inset).max(1.0)).clamp(0.0, 1.0);
                    x_top + (x_bot - x_top) * t
                };

                let split = Path::new(|b| {
                    b.move_to(Point::new(x_top, inset));
                    b.line_to(Point::new(rw - cr, inset));
                    b.bezier_curve_to(
                        Point::new(rw - cr + k, inset),
                        Point::new(rw, inset + cr - k),
                        Point::new(rw, inset + cr),
                    );
                    b.line_to(Point::new(rw, rh - cr));
                    b.bezier_curve_to(
                        Point::new(rw, rh - cr + k),
                        Point::new(rw - cr + k, rh),
                        Point::new(rw - cr, rh),
                    );
                    b.line_to(Point::new(x_bot, rh));
                    b.close();
                });
                frame.fill(&split, faded(bg, self.alpha));

                // Helper drawing the exact right-of-diagonal continuation of any rounded rect
                // so the light side flows seamlessly from the dark side's cards and lines.
                let fill_right_of_diag =
                    |frame: &mut Frame, rx: f32, ry: f32, r_w: f32, r_h: f32, rr: f32, col: Color| {
                        let x1 = rx + r_w;
                        let y1 = ry + r_h;
                        let lx0 = diag_x(ry).max(rx);
                        let lx1 = diag_x(y1).max(rx);
                        if lx0 >= x1 && lx1 >= x1 {
                            return;
                        }
                        let rad = rr.min(r_h * 0.5).min((x1 - lx0.min(lx1)).max(0.0) * 0.5);
                        let rk = rad * 0.552_284_8;
                        let lx0c = lx0.min(x1 - rad);
                        let lx1c = lx1.min(x1 - rad);
                        let poly = Path::new(|b| {
                            b.move_to(Point::new(lx0c, ry));
                            b.line_to(Point::new(x1 - rad, ry));
                            if rad > 0.2 {
                                b.bezier_curve_to(
                                    Point::new(x1 - rad + rk, ry),
                                    Point::new(x1, ry + rad - rk),
                                    Point::new(x1, ry + rad),
                                );
                            }
                            b.line_to(Point::new(x1, y1 - rad));
                            if rad > 0.2 {
                                b.bezier_curve_to(
                                    Point::new(x1, y1 - rad + rk),
                                    Point::new(x1 - rad + rk, y1),
                                    Point::new(x1 - rad, y1),
                                );
                            }
                            b.line_to(Point::new(lx1c, y1));
                            b.close();
                        });
                        frame.fill(&poly, faded(col, self.alpha));
                    };

                // Exact same card & line coordinates as the dark side, seamlessly continued
                let sb_w = (w * 0.26).max(24.0);
                let cx = sb_w + 11.0;
                let cw = (w - cx - 8.0).max(16.0);
                let top_h = (h * 0.30).max(14.0);
                let bot_y = 18.0 + top_h + 6.0;
                let bot_h = (h - bot_y - 7.0).max(12.0);

                fill_right_of_diag(frame, cx, 18.0, cw, top_h, 4.5, card);
                fill_right_of_diag(frame, cx + 6.0, 24.0, cw * 0.52, 4.0, 2.0, line);
                fill_right_of_diag(frame, cx, bot_y, cw, bot_h, 4.5, card);
                fill_right_of_diag(frame, cx + 6.0, bot_y + 6.0, cw * 0.68, 4.0, 2.0, line);
                return;
            }

            let outer = Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), r.into());
            frame.fill(&outer, faded(bg, self.alpha));

            // Mini left sidebar
            let sb_w = (w * 0.26).max(24.0);
            let sb = Path::rounded_rectangle(
                Point::new(5.0, 18.0),
                Size::new(sb_w, (h - 24.0).max(8.0)),
                4.0.into(),
            );
            frame.fill(&sb, faded(sidebar, self.alpha));

            // Tiny sidebar nav lines
            for i in 0..3 {
                let ly = 25.0 + (i as f32) * 11.0;
                if ly + 4.0 < h - 8.0 {
                    let bar = Path::rounded_rectangle(
                        Point::new(9.0, ly),
                        Size::new((sb_w - 10.0).max(8.0), 4.0),
                        2.0.into(),
                    );
                    let col = if i == 0 {
                        faded(self.accent, self.alpha * 0.85)
                    } else {
                        faded(line, self.alpha)
                    };
                    frame.fill(&bar, col);
                }
            }

            // Mini top window dots
            let dot_colors = [
                Color::from_rgb8(0xe0, 0x6c, 0x65),
                Color::from_rgb8(0xe5, 0xb5, 0x67),
                Color::from_rgb8(0x6e, 0xb8, 0x7c),
            ];
            for (idx, dc) in dot_colors.iter().enumerate() {
                frame.fill(
                    &Path::circle(Point::new(11.0 + (idx as f32) * 8.0, 9.5), 2.3),
                    faded(*dc, self.alpha * 0.9),
                );
            }

            // Mini workspace cards
            let cx = sb_w + 11.0;
            let cw = (w - cx - 8.0).max(16.0);
            let top_card = Path::rounded_rectangle(
                Point::new(cx, 18.0),
                Size::new(cw, (h * 0.30).max(14.0)),
                4.5.into(),
            );
            frame.fill(&top_card, faded(card, self.alpha));

            let bot_y = 18.0 + (h * 0.30).max(14.0) + 6.0;
            let bot_h = (h - bot_y - 7.0).max(12.0);
            let bot_card = Path::rounded_rectangle(
                Point::new(cx, bot_y),
                Size::new(cw, bot_h),
                4.5.into(),
            );
            frame.fill(&bot_card, faded(card, self.alpha));

            // Subtle placeholder lines inside cards
            let l1 = Path::rounded_rectangle(
                Point::new(cx + 6.0, 24.0),
                Size::new(cw * 0.52, 4.0),
                2.0.into(),
            );
            frame.fill(&l1, faded(line, self.alpha));
            let l2 = Path::rounded_rectangle(
                Point::new(cx + 6.0, bot_y + 6.0),
                Size::new(cw * 0.68, 4.0),
                2.0.into(),
            );
            frame.fill(&l2, faded(line, self.alpha));
        };

        match self.mode {
            ThemeMode::Dark => draw_mini_ui(&mut frame, true, false),
            ThemeMode::Light => draw_mini_ui(&mut frame, false, false),
            ThemeMode::System => {
                draw_mini_ui(&mut frame, true, false);
                draw_mini_ui(&mut frame, false, true);
            }
        }

        // Crisp border & selected checkmark badge
        let border_path = Path::rounded_rectangle(
            Point::new(1.0, 1.0),
            Size::new((w - 2.0).max(2.0), (h - 2.0).max(2.0)),
            r.into(),
        );
        let border_color = if self.selected {
            faded(self.accent, self.alpha)
        } else {
            faded(rgba(0xffffff22), self.alpha)
        };
        frame.stroke(
            &border_path,
            Stroke::default()
                .with_width(if self.selected { 2.0 } else { 1.0 })
                .with_color(border_color),
        );

        if self.selected {
            let cx = w - 13.0;
            let cy = 13.0;
            frame.fill(&Path::circle(Point::new(cx, cy), 7.5), faded(self.accent, self.alpha));
            let check = Path::new(|b| {
                b.move_to(Point::new(cx - 3.2, cy + 0.2));
                b.line_to(Point::new(cx - 0.8, cy + 2.6));
                b.line_to(Point::new(cx + 3.4, cy - 2.4));
            });
            frame.stroke(
                &check,
                Stroke::default()
                    .with_width(1.7)
                    .with_color(faded(Color::from_rgb8(0x1d, 0x16, 0x14), self.alpha))
                    .with_line_cap(LineCap::Round)
                    .with_line_join(LineJoin::Round),
            );
        }

        vec![frame.into_geometry()]
    }
}

/// Draws a visual seasonal theme card with a horizontal gradient and subtle vector motif.
struct SeasonSwatchCanvas {
    season: corevia_core::season::Season,
    selected: bool,
    accent: Color,
    alpha: f32,
}

impl canvas::Program<Message> for SeasonSwatchCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        use corevia_core::season::Season;

        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let r = 10.0_f32;

        let (c_left, c_mid, c_right, glow_col, motif_col) = match self.season {
            Season::Christmas => (
                Color::from_rgb8(0x11, 0x2b, 0x20),
                Color::from_rgb8(0x1f, 0x3b, 0x28),
                Color::from_rgb8(0x5e, 0x1a, 0x22),
                Color::from_rgba8(0xf4, 0xc9, 0x6b, 0.24),
                Color::from_rgba8(0xf7, 0xd8, 0x86, 0.88),
            ),
            Season::NewYear => (
                Color::from_rgb8(0x12, 0x16, 0x29),
                Color::from_rgb8(0x21, 0x22, 0x3e),
                Color::from_rgb8(0x63, 0x49, 0x20),
                Color::from_rgba8(0xff, 0xe2, 0x8a, 0.28),
                Color::from_rgba8(0xff, 0xe8, 0xa3, 0.92),
            ),
            Season::Winter => (
                Color::from_rgb8(0x10, 0x24, 0x38),
                Color::from_rgb8(0x1d, 0x3f, 0x5c),
                Color::from_rgb8(0x46, 0x7b, 0xa1),
                Color::from_rgba8(0xc8, 0xea, 0xff, 0.26),
                Color::from_rgba8(0xe6, 0xf6, 0xff, 0.88),
            ),
            Season::Valentine => (
                Color::from_rgb8(0x3a, 0x16, 0x28),
                Color::from_rgb8(0x61, 0x22, 0x3c),
                Color::from_rgb8(0xa6, 0x3c, 0x60),
                Color::from_rgba8(0xff, 0x9e, 0xbf, 0.28),
                Color::from_rgba8(0xff, 0xc8, 0xda, 0.90),
            ),
            Season::Spring => (
                Color::from_rgb8(0x1d, 0x42, 0x38),
                Color::from_rgb8(0x38, 0x66, 0x58),
                Color::from_rgb8(0x9e, 0x5c, 0x74),
                Color::from_rgba8(0xff, 0xc4, 0xd8, 0.28),
                Color::from_rgba8(0xff, 0xd9, 0xe6, 0.92),
            ),
            Season::Summer => (
                Color::from_rgb8(0x4f, 0x34, 0x14),
                Color::from_rgb8(0x82, 0x53, 0x1a),
                Color::from_rgb8(0xc7, 0x82, 0x28),
                Color::from_rgba8(0xff, 0xe8, 0x8c, 0.30),
                Color::from_rgba8(0xff, 0xf0, 0xb0, 0.92),
            ),
            Season::Autumn => (
                Color::from_rgb8(0x38, 0x1c, 0x14),
                Color::from_rgb8(0x63, 0x2e, 0x18),
                Color::from_rgb8(0xa8, 0x56, 0x24),
                Color::from_rgba8(0xf7, 0xb2, 0x5c, 0.26),
                Color::from_rgba8(0xff, 0xc7, 0x78, 0.90),
            ),
            Season::Halloween => (
                Color::from_rgb8(0x19, 0x11, 0x29),
                Color::from_rgb8(0x2e, 0x1c, 0x48),
                Color::from_rgb8(0x7a, 0x3a, 0x18),
                Color::from_rgba8(0xff, 0x9b, 0x3d, 0.28),
                Color::from_rgba8(0xff, 0xba, 0x66, 0.92),
            ),
            Season::Easter => (
                Color::from_rgb8(0x25, 0x1e, 0x3e),
                Color::from_rgb8(0x3f, 0x33, 0x66),
                Color::from_rgb8(0x2f, 0x6b, 0x56),
                Color::from_rgba8(0xfd, 0xe6, 0x8a, 0.28),
                Color::from_rgba8(0xf5, 0xe1, 0xff, 0.92),
            ),
            Season::WomensDay => (
                Color::from_rgb8(0x2e, 0x18, 0x2a),
                Color::from_rgb8(0x63, 0x26, 0x48),
                Color::from_rgb8(0x9e, 0x6b, 0x24),
                Color::from_rgba8(0xfd, 0xe0, 0x47, 0.28),
                Color::from_rgba8(0xff, 0xd6, 0xe6, 0.92),
            ),
            Season::KnowledgeDay => (
                Color::from_rgb8(0x13, 0x20, 0x3b),
                Color::from_rgb8(0x21, 0x39, 0x5e),
                Color::from_rgb8(0x94, 0x52, 0x1c),
                Color::from_rgba8(0xfb, 0xbf, 0x24, 0.26),
                Color::from_rgba8(0xfe, 0xf3, 0xc7, 0.92),
            ),
            Season::None => (
                Color::from_rgb8(0x20, 0x24, 0x2a),
                Color::from_rgb8(0x27, 0x2b, 0x32),
                Color::from_rgb8(0x34, 0x39, 0x42),
                Color::from_rgba8(0xd9, 0x77, 0x57, 0.18),
                Color::from_rgba8(0xd9, 0x77, 0x57, 0.65),
            ),
        };

        let bg_grad = canvas::gradient::Linear::new(Point::new(0.0, 0.0), Point::new(w, h))
            .add_stop(0.0, faded(c_left, self.alpha))
            .add_stop(0.55, faded(c_mid, self.alpha))
            .add_stop(1.0, faded(c_right, self.alpha));
        let card = Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), r.into());
        frame.fill(&card, bg_grad);

        // Ambient flowing silk ribbon + soft radial glow on the right
        let mx = w - 28.0;
        let my = h * 0.5;
        for step in 0..8 {
            let t = (step as f32 + 1.0) / 8.0;
            let rad = 10.0 + t * 34.0;
            let a = (1.0 - t).powi(2) * glow_col.a * self.alpha;
            frame.fill(
                &Path::circle(Point::new(mx, my), rad),
                Color { a, ..glow_col },
            );
        }
        let ribbon = Path::new(|b| {
            b.move_to(Point::new(w * 0.22, h + 4.0));
            b.bezier_curve_to(
                Point::new(w * 0.48, h * 0.18),
                Point::new(w * 0.72, h * 0.85),
                Point::new(w + 6.0, h * 0.18),
            );
            b.line_to(Point::new(w + 6.0, h + 6.0));
            b.close();
        });
        frame.fill(
            &ribbon,
            faded(Color::from_rgba8(0xff, 0xff, 0xff, 0.045), self.alpha),
        );

        let stroke = Stroke::default()
            .with_width(1.5)
            .with_color(faded(motif_col, self.alpha))
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);
        let thin_stroke = Stroke::default()
            .with_width(1.1)
            .with_color(faded(motif_col, 0.55 * self.alpha))
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        let draw_4pt_star = |frame: &mut Frame, cx: f32, cy: f32, rad: f32, col: Color| {
            let p = Path::new(|b| {
                b.move_to(Point::new(cx, cy - rad));
                b.bezier_curve_to(
                    Point::new(cx + rad * 0.18, cy - rad * 0.18),
                    Point::new(cx + rad * 0.18, cy - rad * 0.18),
                    Point::new(cx + rad, cy),
                );
                b.bezier_curve_to(
                    Point::new(cx + rad * 0.18, cy + rad * 0.18),
                    Point::new(cx + rad * 0.18, cy + rad * 0.18),
                    Point::new(cx, cy + rad),
                );
                b.bezier_curve_to(
                    Point::new(cx - rad * 0.18, cy + rad * 0.18),
                    Point::new(cx - rad * 0.18, cy + rad * 0.18),
                    Point::new(cx - rad, cy),
                );
                b.bezier_curve_to(
                    Point::new(cx - rad * 0.18, cy - rad * 0.18),
                    Point::new(cx - rad * 0.18, cy - rad * 0.18),
                    Point::new(cx, cy - rad),
                );
                b.close();
            });
            frame.fill(&p, col);
        };

        match self.season {
            Season::Christmas => {
                // Layered evergreen pine tiers
                let pine = Color::from_rgba8(0x52, 0xb7, 0x88, 0.32 * self.alpha);
                for (y_off, half_w, tier_h) in [(-12.0, 8.0, 10.0), (-5.0, 12.0, 11.0), (2.0, 15.0, 12.0)] {
                    let tier = Path::new(|b| {
                        b.move_to(Point::new(mx, my + y_off));
                        b.line_to(Point::new(mx + half_w, my + y_off + tier_h));
                        b.line_to(Point::new(mx - half_w, my + y_off + tier_h));
                        b.close();
                    });
                    frame.fill(&tier, pine);
                    frame.stroke(&tier, thin_stroke);
                }
                // Star topper + ruby holly berries
                draw_4pt_star(&mut frame, mx, my - 15.0, 5.5, faded(motif_col, self.alpha));
                let berry = Color::from_rgba8(0xe6, 0x48, 0x52, 0.9 * self.alpha);
                frame.fill(&Path::circle(Point::new(mx - 4.5, my + 2.0), 2.1), berry);
                frame.fill(&Path::circle(Point::new(mx + 5.0, my + 8.0), 2.1), berry);
                frame.fill(&Path::circle(Point::new(mx - 1.5, my + 10.5), 1.9), faded(motif_col, self.alpha));
            }
            Season::NewYear => {
                // Firework starburst rays + 4-point diamond stars + bokeh rings
                for i in 0..12 {
                    let a = (i as f32) * (PI / 6.0);
                    let (sa, ca) = a.sin_cos();
                    let r_in = if i % 2 == 0 { 6.0 } else { 9.0 };
                    let r_out = if i % 2 == 0 { 19.0 } else { 14.0 };
                    frame.stroke(
                        &Path::line(
                            Point::new(mx + ca * r_in, my + sa * r_in),
                            Point::new(mx + ca * r_out, my + sa * r_out),
                        ),
                        if i % 2 == 0 { stroke } else { thin_stroke },
                    );
                }
                draw_4pt_star(&mut frame, mx, my, 7.5, faded(motif_col, self.alpha));
                draw_4pt_star(&mut frame, mx - 20.0, my - 10.0, 4.2, faded(motif_col, 0.72 * self.alpha));
                draw_4pt_star(&mut frame, mx - 14.0, my + 12.0, 3.2, faded(motif_col, 0.55 * self.alpha));
                frame.stroke(&Path::circle(Point::new(mx - 26.0, my + 4.0), 4.0), thin_stroke);
            }
            Season::Winter => {
                // Detailed 6-branch geometric snowflake + companion crystal
                for i in 0..6 {
                    let a = (i as f32) * (PI / 3.0);
                    let (sa, ca) = a.sin_cos();
                    let tip = Point::new(mx + ca * 15.0, my + sa * 15.0);
                    frame.stroke(&Path::line(Point::new(mx, my), tip), stroke);
                    let mid = Point::new(mx + ca * 9.5, my + sa * 9.5);
                    for side in [-1.0_f32, 1.0_f32] {
                        let ba = a + side * 0.65;
                        let (bsa, bca) = ba.sin_cos();
                        frame.stroke(
                            &Path::line(mid, Point::new(mid.x + bca * 4.5, mid.y + bsa * 4.5)),
                            thin_stroke,
                        );
                    }
                }
                frame.fill(&Path::circle(Point::new(mx, my), 2.6), faded(motif_col, self.alpha));
                // Small secondary snowflake
                let sx = mx - 22.0;
                let sy = my - 10.0;
                for i in 0..3 {
                    let a = (i as f32) * (PI / 3.0);
                    let (sa, ca) = a.sin_cos();
                    frame.stroke(
                        &Path::line(
                            Point::new(sx - ca * 5.5, sy - sa * 5.5),
                            Point::new(sx + ca * 5.5, sy + sa * 5.5),
                        ),
                        thin_stroke,
                    );
                }
            }
            Season::Valentine => {
                // Two layered cubic-Bezier hearts
                let draw_heart = |frame: &mut Frame, cx: f32, cy: f32, sc: f32, fill: Color, st: Option<Stroke>| {
                    let p = Path::new(|b| {
                        b.move_to(Point::new(cx, cy + 9.5 * sc));
                        b.bezier_curve_to(
                            Point::new(cx - 13.0 * sc, cy + 1.5 * sc),
                            Point::new(cx - 12.0 * sc, cy - 10.5 * sc),
                            Point::new(cx, cy - 3.2 * sc),
                        );
                        b.bezier_curve_to(
                            Point::new(cx + 12.0 * sc, cy - 10.5 * sc),
                            Point::new(cx + 13.0 * sc, cy + 1.5 * sc),
                            Point::new(cx, cy + 9.5 * sc),
                        );
                        b.close();
                    });
                    frame.fill(&p, fill);
                    if let Some(s) = st {
                        frame.stroke(&p, s);
                    }
                };
                draw_heart(&mut frame, mx - 13.0, my + 7.0, 0.65, faded(motif_col, 0.30 * self.alpha), Some(thin_stroke));
                draw_heart(&mut frame, mx + 2.0, my - 1.0, 1.15, faded(motif_col, 0.42 * self.alpha), Some(stroke));
                frame.fill(
                    &Path::circle(Point::new(mx - 20.0, my - 11.0), 2.0),
                    faded(motif_col, 0.65 * self.alpha),
                );
            }
            Season::Spring => {
                // Graceful branch + two 5-petal sakura blossoms + drifting petals
                let branch = Path::new(|b| {
                    b.move_to(Point::new(w + 2.0, my - 8.0));
                    b.bezier_curve_to(
                        Point::new(mx + 6.0, my - 2.0),
                        Point::new(mx - 10.0, my + 8.0),
                        Point::new(mx - 28.0, my + 12.0),
                    );
                });
                frame.stroke(&branch, thin_stroke);
                let draw_blossom = |frame: &mut Frame, cx: f32, cy: f32, rad: f32, a_mul: f32| {
                    for i in 0..5 {
                        let a = (i as f32) * (2.0 * PI / 5.0) - PI * 0.5;
                        let (sa, ca) = a.sin_cos();
                        frame.fill(
                            &Path::circle(Point::new(cx + ca * rad, cy + sa * rad), rad * 0.62),
                            faded(motif_col, a_mul * self.alpha),
                        );
                    }
                    frame.fill(
                        &Path::circle(Point::new(cx, cy), rad * 0.42),
                        faded(Color::from_rgba8(0xff, 0xee, 0x9c, 0.92), a_mul * self.alpha),
                    );
                };
                draw_blossom(&mut frame, mx + 2.0, my - 2.0, 6.2, 0.85);
                draw_blossom(&mut frame, mx - 15.0, my + 7.0, 4.4, 0.68);
                frame.fill(&Path::circle(Point::new(mx - 24.0, my - 9.0), 2.2), faded(motif_col, 0.55 * self.alpha));
            }
            Season::Summer => {
                // Radiant vector sun with halo + alternating sunbeams + warm wave
                frame.fill(&Path::circle(Point::new(mx, my), 11.0), faded(motif_col, 0.22 * self.alpha));
                frame.fill(&Path::circle(Point::new(mx, my), 6.5), faded(motif_col, 0.88 * self.alpha));
                for i in 0..12 {
                    let a = (i as f32) * (PI / 6.0);
                    let (sa, ca) = a.sin_cos();
                    let r_out = if i % 2 == 0 { 16.5 } else { 12.5 };
                    frame.stroke(
                        &Path::line(
                            Point::new(mx + ca * 9.0, my + sa * 9.0),
                            Point::new(mx + ca * r_out, my + sa * r_out),
                        ),
                        if i % 2 == 0 { stroke } else { thin_stroke },
                    );
                }
                let wave = Path::new(|b| {
                    b.move_to(Point::new(mx - 32.0, h - 7.0));
                    b.bezier_curve_to(
                        Point::new(mx - 18.0, h - 13.0),
                        Point::new(mx - 4.0, h - 3.0),
                        Point::new(w + 2.0, h - 9.0),
                    );
                });
                frame.stroke(&wave, thin_stroke);
            }
            Season::Autumn => {
                // Stylized maple leaf + veins + sweeping breeze curve
                let breeze = Path::new(|b| {
                    b.move_to(Point::new(mx - 30.0, my + 10.0));
                    b.bezier_curve_to(
                        Point::new(mx - 16.0, my - 6.0),
                        Point::new(mx - 4.0, my + 12.0),
                        Point::new(w + 2.0, my - 10.0),
                    );
                });
                frame.stroke(&breeze, thin_stroke);
                let leaf = Path::new(|b| {
                    b.move_to(Point::new(mx, my - 14.0));
                    b.line_to(Point::new(mx + 4.5, my - 5.0));
                    b.line_to(Point::new(mx + 13.0, my - 6.0));
                    b.line_to(Point::new(mx + 7.0, my + 2.0));
                    b.line_to(Point::new(mx + 10.0, my + 8.0));
                    b.line_to(Point::new(mx, my + 6.0));
                    b.line_to(Point::new(mx - 10.0, my + 8.0));
                    b.line_to(Point::new(mx - 7.0, my + 2.0));
                    b.line_to(Point::new(mx - 13.0, my - 6.0));
                    b.line_to(Point::new(mx - 4.5, my - 5.0));
                    b.close();
                });
                frame.fill(&leaf, faded(motif_col, 0.36 * self.alpha));
                frame.stroke(&leaf, stroke);
                frame.stroke(
                    &Path::line(Point::new(mx, my - 8.0), Point::new(mx, my + 13.0)),
                    stroke,
                );
            }
            Season::Halloween => {
                // Glowing crescent moon + two flying bat silhouettes
                let moon = Path::new(|b| {
                    b.move_to(Point::new(mx + 4.0, my - 13.0));
                    b.bezier_curve_to(
                        Point::new(mx - 12.0, my - 11.0),
                        Point::new(mx - 12.0, my + 11.0),
                        Point::new(mx + 4.0, my + 13.0),
                    );
                    b.bezier_curve_to(
                        Point::new(mx - 4.0, my + 8.0),
                        Point::new(mx - 4.0, my - 8.0),
                        Point::new(mx + 4.0, my - 13.0),
                    );
                    b.close();
                });
                frame.fill(&moon, faded(motif_col, 0.88 * self.alpha));
                let draw_bat = |frame: &mut Frame, bx: f32, by: f32, sc: f32| {
                    let bat = Path::new(|b| {
                        b.move_to(Point::new(bx - 9.0 * sc, by + 1.0 * sc));
                        b.bezier_curve_to(
                            Point::new(bx - 5.0 * sc, by - 5.0 * sc),
                            Point::new(bx - 2.0 * sc, by - 2.0 * sc),
                            Point::new(bx, by),
                        );
                        b.bezier_curve_to(
                            Point::new(bx + 2.0 * sc, by - 2.0 * sc),
                            Point::new(bx + 5.0 * sc, by - 5.0 * sc),
                            Point::new(bx + 9.0 * sc, by + 1.0 * sc),
                        );
                        b.bezier_curve_to(
                            Point::new(bx + 4.0 * sc, by + 0.5 * sc),
                            Point::new(bx + 2.0 * sc, by + 3.0 * sc),
                            Point::new(bx, by + 2.2 * sc),
                        );
                        b.bezier_curve_to(
                            Point::new(bx - 2.0 * sc, by + 3.0 * sc),
                            Point::new(bx - 4.0 * sc, by + 0.5 * sc),
                            Point::new(bx - 9.0 * sc, by + 1.0 * sc),
                        );
                        b.close();
                    });
                    frame.fill(&bat, faded(Color::from_rgba8(0x16, 0x0e, 0x24, 0.85), self.alpha));
                };
                draw_bat(&mut frame, mx - 18.0, my - 8.0, 0.95);
                draw_bat(&mut frame, mx - 8.0, my + 7.0, 0.72);
            }
            Season::Easter => {
                // Ornate painted Easter egg with chevron ribbon & willow buds
                let egg = Path::new(|b| {
                    b.move_to(Point::new(mx, my - 14.0));
                    b.bezier_curve_to(
                        Point::new(mx + 10.5, my - 11.0),
                        Point::new(mx + 12.0, my + 12.0),
                        Point::new(mx, my + 13.5),
                    );
                    b.bezier_curve_to(
                        Point::new(mx - 12.0, my + 12.0),
                        Point::new(mx - 10.5, my - 11.0),
                        Point::new(mx, my - 14.0),
                    );
                    b.close();
                });
                frame.fill(&egg, faded(motif_col, 0.28 * self.alpha));
                frame.stroke(&egg, stroke);
                let zig = Path::new(|b| {
                    b.move_to(Point::new(mx - 8.5, my - 1.0));
                    b.line_to(Point::new(mx - 4.0, my - 5.0));
                    b.line_to(Point::new(mx, my - 1.0));
                    b.line_to(Point::new(mx + 4.0, my - 5.0));
                    b.line_to(Point::new(mx + 8.5, my - 1.0));
                });
                frame.stroke(&zig, stroke);
                let gold_dot = Color::from_rgba8(0xfd, 0xe6, 0x8a, 0.92 * self.alpha);
                frame.fill(&Path::circle(Point::new(mx - 4.5, my + 5.0), 1.8), gold_dot);
                frame.fill(&Path::circle(Point::new(mx, my + 5.0), 1.8), gold_dot);
                frame.fill(&Path::circle(Point::new(mx + 4.5, my + 5.0), 1.8), gold_dot);
                // Companion willow sprig
                let sprig = Path::new(|b| {
                    b.move_to(Point::new(mx - 22.0, my + 12.0));
                    b.bezier_curve_to(
                        Point::new(mx - 18.0, my + 2.0),
                        Point::new(mx - 16.0, my - 6.0),
                        Point::new(mx - 13.0, my - 12.0),
                    );
                });
                frame.stroke(&sprig, thin_stroke);
                frame.fill(&Path::circle(Point::new(mx - 17.0, my - 3.0), 2.3), faded(motif_col, 0.78 * self.alpha));
                frame.fill(&Path::circle(Point::new(mx - 14.0, my - 10.0), 2.0), faded(motif_col, 0.78 * self.alpha));
            }
            Season::WomensDay => {
                // Vector tulip blossom + golden mimosa branch
                let stem = Path::new(|b| {
                    b.move_to(Point::new(mx + 2.0, my + 14.0));
                    b.bezier_curve_to(
                        Point::new(mx + 2.0, my + 6.0),
                        Point::new(mx + 1.0, my + 2.0),
                        Point::new(mx + 1.0, my - 2.0),
                    );
                });
                frame.stroke(&stem, stroke);
                let tulip = Path::new(|b| {
                    b.move_to(Point::new(mx + 1.0, my + 1.0));
                    b.bezier_curve_to(
                        Point::new(mx - 9.0, my - 2.0),
                        Point::new(mx - 8.0, my - 13.0),
                        Point::new(mx - 3.0, my - 12.0),
                    );
                    b.line_to(Point::new(mx + 1.0, my - 15.0));
                    b.line_to(Point::new(mx + 5.0, my - 12.0));
                    b.bezier_curve_to(
                        Point::new(mx + 10.0, my - 13.0),
                        Point::new(mx + 11.0, my - 2.0),
                        Point::new(mx + 1.0, my + 1.0),
                    );
                    b.close();
                });
                frame.fill(&tulip, faded(motif_col, 0.42 * self.alpha));
                frame.stroke(&tulip, stroke);
                // Golden mimosa puffs
                let mimosa = Color::from_rgba8(0xfd, 0xe0, 0x47, 0.90 * self.alpha);
                for (dx, dy, r) in [(-15.0, -7.0, 2.6), (-19.0, -2.0, 2.4), (-14.0, 2.0, 2.5), (-18.0, 7.0, 2.2)] {
                    frame.fill(&Path::circle(Point::new(mx + dx, my + dy), r), mimosa);
                }
            }
            Season::KnowledgeDay => {
                // School bell silhouette + autumn maple accent
                let bell = Path::new(|b| {
                    b.move_to(Point::new(mx, my - 12.0));
                    b.bezier_curve_to(
                        Point::new(mx + 8.0, my - 11.0),
                        Point::new(mx + 9.0, my + 2.0),
                        Point::new(mx + 12.0, my + 7.0),
                    );
                    b.line_to(Point::new(mx - 12.0, my + 7.0));
                    b.bezier_curve_to(
                        Point::new(mx - 9.0, my + 2.0),
                        Point::new(mx - 8.0, my - 11.0),
                        Point::new(mx, my - 12.0),
                    );
                    b.close();
                });
                frame.fill(&bell, faded(motif_col, 0.34 * self.alpha));
                frame.stroke(&bell, stroke);
                frame.fill(&Path::circle(Point::new(mx, my + 10.0), 2.8), faded(motif_col, 0.9 * self.alpha));
                frame.stroke(&Path::circle(Point::new(mx, my - 14.0), 2.2), thin_stroke);
            }
            Season::None => {}
        }

        // Subtle left legibility wash so white text always reads cleanly
        let wash = canvas::gradient::Linear::new(Point::new(0.0, 0.0), Point::new(w * 0.68, 0.0))
            .add_stop(0.0, faded(Color::from_rgba8(0x0a, 0x0b, 0x0e, 0.34), self.alpha))
            .add_stop(1.0, Color::TRANSPARENT);
        frame.fill(&card, wash);

        // Border highlight
        let border_rect = Path::rounded_rectangle(
            Point::new(1.0, 1.0),
            Size::new((w - 2.0).max(2.0), (h - 2.0).max(2.0)),
            r.into(),
        );
        frame.stroke(
            &border_rect,
            Stroke::default()
                .with_width(if self.selected { 2.0 } else { 1.0 })
                .with_color(if self.selected {
                    faded(self.accent, self.alpha)
                } else {
                    faded(Color::from_rgba8(0xff, 0xff, 0xff, 0.16), self.alpha)
                }),
        );

        vec![frame.into_geometry()]
    }
}

/// Renders a sleek animated pill toggle switch (`42x22 px`).
fn pill_toggle_switch<'a>(enabled: bool, on_press: Message, alpha: f32) -> Element<'a, Message> {
    crate::components::controls::animated_toggle(enabled, on_press, alpha)
}

/// Renders a compact right-aligned segmented pill button (used in macOS-style Settings rows).
fn compact_segment_btn<'a>(
    caption: &'a str,
    active: bool,
    on_press: Message,
    alpha: f32,
) -> Element<'a, Message> {
    let txt_col = if active { rgb(0x211815) } else { rgb(0xc8c4bf) };
    button(
        text(caption)
            .font(if active { FONT_SEMIBOLD } else { FONT_MEDIUM })
            .size(10.5)
            .color(faded(txt_col, alpha)),
    )
    .padding(Padding {
        top: 5.0,
        bottom: 5.0,
        left: 11.0,
        right: 11.0,
    })
    .on_press(on_press)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if active {
            if hovered {
                rgb(0xe48768)
            } else {
                rgb(0xd97757)
            }
        } else if hovered {
            rgba(0xffffff16)
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: Some(Background::Color(faded(bg, alpha))),
            border: Border {
                radius: 7.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    })
    .into()
}

/// Wraps compact segment buttons in a subtle recessed pill tray.
fn compact_segment_tray<'a>(
    items: Vec<Element<'a, Message>>,
    alpha: f32,
) -> Element<'a, Message> {
    container(row(items).spacing(2.0).align_y(Vertical::Center))
        .padding(3.0)
        .style(bordered_surface_style(
            rgb(0x1a1d20),
            rgba(0xffffff14),
            9.0,
            alpha,
        ))
        .into()
}

/// Draws a crisp top-layer border and checkmark badge over seasonal artwork cards so the
/// active selection ring is always clearly visible above the card image.
struct SeasonSelectionOverlay {
    selected: bool,
    accent: Color,
    alpha: f32,
}

impl canvas::Program<Message> for SeasonSelectionOverlay {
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
        let h = bounds.height;
        let inset = if self.selected { 1.25 } else { 0.75 };
        let r = 10.0_f32;

        let border_rect = Path::rounded_rectangle(
            Point::new(inset, inset),
            Size::new((w - inset * 2.0).max(2.0), (h - inset * 2.0).max(2.0)),
            r.into(),
        );
        frame.stroke(
            &border_rect,
            Stroke::default()
                .with_width(if self.selected { 2.4 } else { 1.0 })
                .with_color(if self.selected {
                    faded(self.accent, self.alpha)
                } else {
                    faded(Color::from_rgba8(0xff, 0xff, 0xff, 0.20), self.alpha)
                }),
        );

        if self.selected {
            let cx = w - 13.0;
            let cy = 13.0;
            frame.fill(
                &Path::circle(Point::new(cx, cy), 7.5),
                faded(self.accent, self.alpha),
            );
            let check = Path::new(|b| {
                b.move_to(Point::new(cx - 3.2, cy + 0.2));
                b.line_to(Point::new(cx - 0.8, cy + 2.6));
                b.line_to(Point::new(cx + 3.4, cy - 2.4));
            });
            frame.stroke(
                &check,
                Stroke::default()
                    .with_width(1.7)
                    .with_color(faded(Color::from_rgb8(0x1d, 0x16, 0x14), self.alpha))
                    .with_line_cap(LineCap::Round)
                    .with_line_join(LineJoin::Round),
            );
        }

        vec![frame.into_geometry()]
    }
}

/// Computes the vertical Settings sub-sidebar width for a given workspace width.
/// Returns `0.0` on narrow windows where the split sidebar collapses into top pills.
pub fn settings_sidebar_width(workspace_width: f32) -> f32 {
    if workspace_width >= 720.0 {
        (workspace_width * 0.24).clamp(216.0, 252.0)
    } else {
        0.0
    }
}

/// Renders a 26x26 rounded colored icon badge for the frosted Settings sidebar (macOS style).
fn settings_nav_badge<'a>(kind: MenuGlyphKind, tint: Color, alpha: f32) -> Element<'a, Message> {
    let icon: Element<'a, Message> = Canvas::new(MenuGlyph {
        kind,
        color: faded(Color::from_rgb8(0xfc, 0xfb, 0xf9), alpha),
    })
    .width(14.0)
    .height(14.0)
    .into();

    container(icon)
        .width(26.0)
        .height(26.0)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(tint, alpha * 0.90))),
            border: Border {
                color: faded(Color::from_rgba8(0xff, 0xff, 0xff, 0.18), alpha),
                width: 1.0,
                radius: 7.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// Renders a single Settings list row with title/subtitle on the left and a compact control on the right.
fn settings_option_row<'a>(
    icon: Option<(MenuGlyphKind, Color)>,
    title: &'a str,
    subtitle: Option<&'a str>,
    query_lower: &str,
    control: Element<'a, Message>,
    alpha: f32,
) -> Element<'a, Message> {
    let hl_title = !query_lower.is_empty() && corevia_core::search::contains_fuzzy(title, query_lower);
    let hl_sub = subtitle
        .is_some_and(|sub| !query_lower.is_empty() && corevia_core::search::contains_fuzzy(sub, query_lower));
    let matched = hl_title || hl_sub;

    let title_el = if hl_title {
        crate::components::controls::highlighted_text(
            title,
            query_lower,
            true,
            12.0,
            rgb(0xf5f2ee),
            alpha,
        )
    } else {
        text(title)
            .font(FONT_MEDIUM)
            .size(12.0)
            .color(faded(rgb(0xf5f2ee), alpha))
            .into()
    };

    let text_col: Element<'a, Message> = if let Some(sub) = subtitle {
        let sub_el = if hl_sub {
            crate::components::controls::highlighted_text(
                sub,
                query_lower,
                true,
                10.0,
                rgb(0x898d91),
                alpha,
            )
        } else {
            text(sub)
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), alpha))
                .into()
        };
        column![title_el, sub_el]
            .spacing(2.5)
            .width(Length::Fill)
            .into()
    } else {
        container(title_el).width(Length::Fill).into()
    };

    let mut row_items: Vec<Element<'a, Message>> = Vec::with_capacity(3);
    if let Some((glyph, tint)) = icon {
        row_items.push(settings_nav_badge(glyph, tint, alpha));
    }
    row_items.push(text_col);
    row_items.push(control);

    let accent = crate::theme::seasonal_accent_color();
    container(
        row(row_items)
            .spacing(12.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
    )
    .padding(Padding {
        top: 11.0,
        bottom: 11.0,
        left: 13.0,
        right: 13.0,
    })
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(if matched {
            faded(accent, 0.11 * alpha)
        } else {
            faded(rgba(0xffffff05), alpha)
        })),
        border: Border {
            color: if matched {
                faded(accent, 0.52 * alpha)
            } else {
                faded(rgba(0xffffff0e), alpha)
            },
            width: 1.0,
            radius: 11.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// Returns whether a settings section (`tab`) matches `query` either by its own title
/// or by any individual setting item inside that section (EN/RU layout-agnostic).
pub fn settings_tab_matches(tab: SettingsTab, query: &str) -> bool {
    let q = query.trim();
    if q.is_empty() {
        return true;
    }
    let keys: &[&str] = match tab {
        SettingsTab::Appearance => &[
            "settings.appearance_menu",
            "settings.appearance",
            "settings.dark",
            "settings.light",
            "settings.auto",
            "season.title",
            "season.christmas",
            "season.new_year",
            "season.winter",
            "season.valentine",
            "season.spring",
            "season.summer",
            "season.autumn",
            "season.halloween",
            "season.easter",
            "season.womens_day",
            "season.knowledge_day",
            "settings.additional_options",
            "settings.interface_language",
            "settings.density",
            "settings.density_desc",
            "settings.ui_scale",
            "settings.ui_scale_desc",
            "settings.reduced_motion",
            "settings.reduced_motion_desc",
            "settings.help_hints",
            "settings.reset_page_on_switch",
            "settings.reset_page_on_switch_desc",
            "settings.idle_lock",
        ],
        SettingsTab::Notifications => &[
            "settings.notifications",
            "settings.sound_alerts",
            "settings.sound_alerts_and_desktop_popups",
            "settings.test_sound",
        ],
        SettingsTab::Updates => &[
            "settings.updates",
            "settings.check_updates",
            "settings.up_to_date",
        ],
        SettingsTab::Ai => &[
            "settings.ai_assistant",
            "settings.ai_provider",
            "settings.ai_model",
            "settings.ai_api_key",
        ],
        SettingsTab::Mail => &[
            "settings.mail_settings",
            "settings.mail_smtp",
            "settings.mail_imap",
            "mail.enabled",
            "mail.starttls",
            "mail.ssl",
        ],
        SettingsTab::About => &[
            "settings.about",
            "settings.version",
            "settings.server",
            "settings.platform",
        ],
    };
    keys.iter()
        .any(|k| corevia_core::search::contains_fuzzy(i18n::t(k), q))
}

/// Renders the Appearance tab content in Variant 2 macOS Sequoia style:
/// visual theme preview thumbnails, 4x2 seasonal gradient cards, and grouped options list.
#[inline(never)]
fn appearance_tab_body<'a>(s: &'a Settings, content_w: f32, alpha: f32) -> Element<'a, Message> {
    use corevia_core::season::{current_calendar_season, Season, SeasonMode};

    let (c1_a, c1_y) = crate::components::animation::stagger_slot(1, alpha);
    let (c2_a, c2_y) = crate::components::animation::stagger_slot(2, alpha);
    let (c3_a, c3_y) = crate::components::animation::stagger_slot(3, alpha);

    let query_lower = s.search_query.trim().to_lowercase();
    let accent = crate::theme::seasonal_accent_color();

    // Card 1: Visual Theme Preview Thumbnails (Dark / Light / Auto)
    let theme_thumb = |mode: ThemeMode, label_key: &'static str| -> Element<'a, Message> {
        let selected = s.theme_mode == mode;
        let preview: Element<'a, Message> = Canvas::new(ThemePreviewCanvas {
            mode,
            selected,
            accent,
            alpha: c1_a,
        })
        .width(Length::Fill)
        .height(82.0)
        .into();

        button(
            column![
                preview,
                text(i18n::t(label_key))
                    .font(if selected { FONT_SEMIBOLD } else { FONT_MEDIUM })
                    .size(11.0)
                    .color(faded(
                        if selected { rgb(0xf5f2ee) } else { rgb(0x9a9c9e) },
                        c1_a,
                    ))
                    .width(Length::Fill)
                    .align_x(Horizontal::Center),
            ]
            .spacing(7.0)
            .width(Length::Fill),
        )
        .padding(4.0)
        .width(Length::Fill)
        .on_press(Message::SettingsSetTheme(mode))
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if hovered {
                    faded(rgba(0xffffff08), c1_a)
                } else {
                    Color::TRANSPARENT
                })),
                border: Border {
                    radius: 11.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        })
        .into()
    };

    let theme_card = container(
        column![
            crate::components::controls::highlighted_text(
                i18n::t("settings.appearance"),
                &query_lower,
                !query_lower.is_empty(),
                13.0,
                rgb(0xf5f2ee),
                c1_a,
            ),
            row![
                theme_thumb(ThemeMode::Dark, "settings.dark"),
                theme_thumb(ThemeMode::Light, "settings.light"),
                theme_thumb(ThemeMode::System, "settings.auto"),
            ]
            .spacing(12.0)
            .width(Length::Fill),
        ]
        .spacing(12.0)
        .width(Length::Fill),
    )
    .padding(18.0)
    .width(Length::Fill)
    .style(crate::components::styles::surface_card_style(c1_a));

    // Card 2: Seasonal Theme 4x2 Visual Swatches
    let season_subtitle = match s.season_mode {
        SeasonMode::Auto => format!(
            "{} ({})",
            i18n::t("season.auto"),
            i18n::t(current_calendar_season().i18n_key())
        ),
        SeasonMode::Off => i18n::t("season.off").to_string(),
        SeasonMode::Fixed(season) => i18n::t(season.i18n_key()).to_string(),
    };

    let season_mode_tray = compact_segment_tray(
        vec![
            compact_segment_btn(
                i18n::t("season.auto"),
                s.season_mode == SeasonMode::Auto,
                Message::SettingsSetSeasonMode(SeasonMode::Auto),
                c2_a,
            ),
            compact_segment_btn(
                i18n::t("season.off"),
                s.season_mode == SeasonMode::Off,
                Message::SettingsSetSeasonMode(SeasonMode::Off),
                c2_a,
            ),
        ],
        c2_a,
    );

    let season_tile = |season: Season| -> Element<'a, Message> {
        let selected = s.season_mode == SeasonMode::Fixed(season)
            || (s.season_mode == SeasonMode::Auto && current_calendar_season() == season);
        let tile_h = 62.0_f32;
        let swatch_bg: Element<'a, Message> = Canvas::new(SeasonSwatchCanvas {
            season,
            selected,
            accent,
            alpha: c2_a,
        })
        .width(Length::Fill)
        .height(tile_h)
        .into();

        let season_name = i18n::t(season.i18n_key());
        let label_el: Element<'a, Message> = if !query_lower.is_empty()
            && corevia_core::search::contains_fuzzy(season_name, &query_lower)
        {
            crate::components::controls::highlighted_text(
                season_name,
                &query_lower,
                true,
                11.5,
                Color::from_rgb8(0xfc, 0xfa, 0xf7),
                c2_a,
            )
        } else {
            text(season_name)
                .font(if selected { FONT_BOLD } else { FONT_SEMIBOLD })
                .size(11.5)
                .color(faded(Color::from_rgb8(0xfc, 0xfa, 0xf7), c2_a))
                .into()
        };

        let label_layer = container(label_el)
            .padding(Padding {
                top: 0.0,
                bottom: 0.0,
                left: 13.0,
                right: 42.0,
            })
            .width(Length::Fill)
            .height(tile_h)
            .align_y(Vertical::Center);

        let selection_overlay: Element<'a, Message> = Canvas::new(SeasonSelectionOverlay {
            selected,
            accent,
            alpha: c2_a,
        })
        .width(Length::Fill)
        .height(tile_h)
        .into();

        button(stack![swatch_bg, label_layer, selection_overlay])
            .padding(0.0)
            .width(Length::Fill)
            .on_press(Message::SettingsSetSeasonMode(SeasonMode::Fixed(season)))
            .style(move |_, status| {
                let hovered =
                    matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: if hovered && !selected {
                        Some(Background::Color(faded(rgba(0xffffff14), c2_a)))
                    } else {
                        None
                    },
                    border: Border {
                        radius: 10.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                }
            })
            .into()
    };

    let seasons_grid: Element<'a, Message> = if content_w >= 580.0 {
        column![
            row![
                season_tile(Season::Christmas),
                season_tile(Season::NewYear),
                season_tile(Season::Winter),
                season_tile(Season::Valentine),
            ]
            .spacing(10.0)
            .width(Length::Fill),
            row![
                season_tile(Season::WomensDay),
                season_tile(Season::Spring),
                season_tile(Season::Easter),
                season_tile(Season::Summer),
            ]
            .spacing(10.0)
            .width(Length::Fill),
            row![
                season_tile(Season::KnowledgeDay),
                season_tile(Season::Autumn),
                season_tile(Season::Halloween),
                space().width(Length::Fill),
            ]
            .spacing(10.0)
            .width(Length::Fill),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into()
    } else {
        column![
            row![season_tile(Season::Christmas), season_tile(Season::NewYear)]
                .spacing(8.0)
                .width(Length::Fill),
            row![season_tile(Season::Winter), season_tile(Season::Valentine)]
                .spacing(8.0)
                .width(Length::Fill),
            row![season_tile(Season::WomensDay), season_tile(Season::Spring)]
                .spacing(8.0)
                .width(Length::Fill),
            row![season_tile(Season::Easter), season_tile(Season::Summer)]
                .spacing(8.0)
                .width(Length::Fill),
            row![season_tile(Season::KnowledgeDay), season_tile(Season::Autumn)]
                .spacing(8.0)
                .width(Length::Fill),
            row![season_tile(Season::Halloween), space().width(Length::Fill)]
                .spacing(8.0)
                .width(Length::Fill),
        ]
        .spacing(8.0)
        .width(Length::Fill)
        .into()
    };

    let season_card = container(
        column![
            row![
                column![
                    crate::components::controls::highlighted_text(
                        i18n::t("season.title"),
                        &query_lower,
                        !query_lower.is_empty(),
                        13.0,
                        rgb(0xf5f2ee),
                        c2_a,
                    ),
                    text(season_subtitle)
                        .font(FONT_LIGHT)
                        .size(10.0)
                        .color(faded(rgb(0x898d91), c2_a)),
                ]
                .spacing(2.0)
                .width(Length::Fill),
                season_mode_tray,
            ]
            .spacing(12.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
            seasons_grid,
        ]
        .spacing(14.0)
        .width(Length::Fill),
    )
    .padding(18.0)
    .width(Length::Fill)
    .style(crate::components::styles::surface_card_style(c2_a));

    // Card 3: Additional Options (grouped hairline rows with right-aligned switches & pills)
    let lang_tray = compact_segment_tray(
        vec![
            compact_segment_btn(
                Language::Ru.native_name(),
                s.language == Language::Ru,
                Message::SettingsSetLanguage(Language::Ru),
                c3_a,
            ),
            compact_segment_btn(
                Language::Be.native_name(),
                s.language == Language::Be,
                Message::SettingsSetLanguage(Language::Be),
                c3_a,
            ),
            compact_segment_btn(
                "English",
                s.language == Language::En,
                Message::SettingsSetLanguage(Language::En),
                c3_a,
            ),
        ],
        c3_a,
    );

    let density_tray = compact_segment_tray(
        vec![
            compact_segment_btn(
                i18n::t("settings.density_comfortable"),
                !s.compact_mode,
                Message::SettingsSetCompactMode(false),
                c3_a,
            ),
            compact_segment_btn(
                i18n::t("settings.density_compact"),
                s.compact_mode,
                Message::SettingsSetCompactMode(true),
                c3_a,
            ),
        ],
        c3_a,
    );

    let idle_tray = compact_segment_tray(
        vec![
            compact_segment_btn(
                i18n::t("settings.idle_lock_off"),
                s.idle_lock_minutes == 0,
                Message::SettingsSetIdleLock(0),
                c3_a,
            ),
            compact_segment_btn(
                i18n::t("settings.idle_lock_5m"),
                s.idle_lock_minutes == 5,
                Message::SettingsSetIdleLock(5),
                c3_a,
            ),
            compact_segment_btn(
                i18n::t("settings.idle_lock_15m"),
                s.idle_lock_minutes == 15,
                Message::SettingsSetIdleLock(15),
                c3_a,
            ),
            compact_segment_btn(
                i18n::t("settings.idle_lock_30m"),
                s.idle_lock_minutes == 30,
                Message::SettingsSetIdleLock(30),
                c3_a,
            ),
        ],
        c3_a,
    );

    let scale_tray = compact_segment_tray(
        vec![
            compact_segment_btn(
                "85%",
                (s.ui_scale - 0.85).abs() < 0.03,
                Message::SettingsSetUiScale(0.85),
                c3_a,
            ),
            compact_segment_btn(
                "100%",
                (s.ui_scale - 1.0).abs() < 0.03,
                Message::SettingsSetUiScale(1.0),
                c3_a,
            ),
            compact_segment_btn(
                "115%",
                (s.ui_scale - 1.15).abs() < 0.03,
                Message::SettingsSetUiScale(1.15),
                c3_a,
            ),
            compact_segment_btn(
                "125%",
                (s.ui_scale - 1.25).abs() < 0.03,
                Message::SettingsSetUiScale(1.25),
                c3_a,
            ),
        ],
        c3_a,
    );

    let options_card = container(
        column![
            crate::components::controls::highlighted_text(
                i18n::t("settings.additional_options"),
                &query_lower,
                !query_lower.is_empty(),
                13.0,
                rgb(0xf5f2ee),
                c3_a,
            ),
            column![
                settings_option_row(
                    Some((MenuGlyphKind::Language, Color::from_rgb8(0x52, 0x9b, 0xd8))),
                    i18n::t("settings.interface_language"),
                    None,
                    &query_lower,
                    lang_tray,
                    c3_a,
                ),
                settings_option_row(
                    Some((MenuGlyphKind::Gear, Color::from_rgb8(0xd9, 0x77, 0x57))),
                    i18n::t("settings.density"),
                    Some(i18n::t("settings.density_desc")),
                    &query_lower,
                    density_tray,
                    c3_a,
                ),
                settings_option_row(
                    Some((MenuGlyphKind::ThemeLight, Color::from_rgb8(0x7f, 0xa8, 0xd1))),
                    i18n::t("settings.ui_scale"),
                    Some(i18n::t("settings.ui_scale_desc")),
                    &query_lower,
                    scale_tray,
                    c3_a,
                ),
                settings_option_row(
                    Some((MenuGlyphKind::ThemeDark, Color::from_rgb8(0x8f, 0xaf, 0x9a))),
                    i18n::t("settings.reduced_motion"),
                    Some(i18n::t("settings.reduced_motion_desc")),
                    &query_lower,
                    pill_toggle_switch(
                        s.reduced_motion,
                        Message::SettingsSetReducedMotion(!s.reduced_motion),
                        c3_a,
                    ),
                    c3_a,
                ),
                settings_option_row(
                    Some((MenuGlyphKind::About, Color::from_rgb8(0x6c, 0xaa, 0x90))),
                    i18n::t("settings.help_hints"),
                    None,
                    &query_lower,
                    pill_toggle_switch(
                        s.help_hints_enabled,
                        Message::SettingsSetHelpHints(!s.help_hints_enabled),
                        c3_a,
                    ),
                    c3_a,
                ),
                settings_option_row(
                    Some((MenuGlyphKind::Update, Color::from_rgb8(0x9a, 0x7a, 0xc8))),
                    i18n::t("settings.reset_page_on_switch"),
                    Some(i18n::t("settings.reset_page_on_switch_desc")),
                    &query_lower,
                    pill_toggle_switch(
                        s.reset_page_on_switch,
                        Message::SettingsSetResetPageOnSwitch(!s.reset_page_on_switch),
                        c3_a,
                    ),
                    c3_a,
                ),
                settings_option_row(
                    Some((MenuGlyphKind::Profile, Color::from_rgb8(0xc9, 0x97, 0x4c))),
                    i18n::t("settings.idle_lock"),
                    None,
                    &query_lower,
                    idle_tray,
                    c3_a,
                ),
            ]
            .spacing(8.0)
            .width(Length::Fill),
        ]
        .spacing(12.0)
        .width(Length::Fill),
    )
    .padding(18.0)
    .width(Length::Fill)
    .style(crate::components::styles::surface_card_style(c3_a));

    column![
        crate::components::animation::stagger_slide(
            crate::components::styles::with_spotlight(theme_card, c1_a),
            c1_y,
            Length::Fill,
        ),
        crate::components::animation::stagger_slide(
            crate::components::styles::with_spotlight(season_card, c2_a),
            c2_y,
            Length::Fill,
        ),
        crate::components::animation::stagger_slide(
            crate::components::styles::with_spotlight(options_card, c3_a),
            c3_y,
            Length::Fill,
        ),
    ]
    .spacing(16.0)
    .width(Length::Fill)
    .into()
}

/// Renders the unified full-page Settings workspace (`Page::Appearance`) inside `Shell`
/// in macOS Sequoia frosted-glass split layout: vertical category list immediately to the
/// right of the main navbar + scrollable section content pane on the right.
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
    appearance_page_view_inner(s, base_url, can_manage_ai, false, wx, wy, ww, ph, alpha, now)
}

#[allow(clippy::too_many_arguments)]
fn appearance_page_view_inner<'a>(
    s: &'a Settings,
    base_url: &'a str,
    can_manage_ai: bool,
    back_to_login: bool,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let sub_w = settings_sidebar_width(ww);
    let split_layout = sub_w > 0.0;
    let right_w = (ww - sub_w).max(260.0);
    let page_padding = (right_w * 0.042).clamp(18.0, 36.0);
    let content_w = (right_w - page_padding * 2.0).clamp(240.0, 840.0);
    let title_size = crate::theme::page_title_size(right_w);

    let has_update_badge = matches!(
        s.update_state,
        UpdateState::Available(_) | UpdateState::Downloading(_)
    );

    let mut categories: Vec<(SettingsTab, &'static str, MenuGlyphKind, Color)> = vec![
        (
            SettingsTab::Appearance,
            "settings.appearance_menu",
            MenuGlyphKind::ThemeLight,
            Color::from_rgb8(0xd9, 0x77, 0x57),
        ),
        (
            SettingsTab::Notifications,
            "settings.notifications_sound",
            MenuGlyphKind::Notifications,
            Color::from_rgb8(0x88, 0x74, 0xd9),
        ),
        (
            SettingsTab::Updates,
            "settings.updates",
            MenuGlyphKind::Update,
            Color::from_rgb8(0x46, 0xa8, 0x8e),
        ),
    ];
    if can_manage_ai {
        categories.push((
            SettingsTab::Ai,
            "common.ai_assistant",
            MenuGlyphKind::Ai,
            Color::from_rgb8(0xd9, 0xa2, 0x46),
        ));
        categories.push((
            SettingsTab::Mail,
            "mail.smtp_and_portal",
            MenuGlyphKind::Mail,
            Color::from_rgb8(0x5b, 0x94, 0xd9),
        ));
    }
    categories.push((
        SettingsTab::About,
        "settings.about",
        MenuGlyphKind::About,
        Color::from_rgb8(0x7d, 0x88, 0x96),
    ));

    let query = s.search_query.trim().to_lowercase();
    let active_label_key = categories
        .iter()
        .find(|(tab, _, _, _)| *tab == s.active_tab)
        .map(|(_, key, _, _)| *key)
        .unwrap_or("settings.appearance_menu");

    let tab_elapsed_ms = now
        .saturating_duration_since(s.tab_opened_at)
        .as_secs_f32()
        * 1000.0;
    crate::components::animation::set_page_elapsed_ms(tab_elapsed_ms);

    let (hdr_a, hdr_y) = crate::components::animation::stagger_slot(0, alpha);
    let header = crate::components::animation::stagger_slide(
        crate::theme::seasonal_gradient_text(
            i18n::t(active_label_key),
            FONT_BOLD,
            title_size,
            hdr_a,
        ),
        hdr_y,
        Length::Fill,
    );

    let section_content: Element<'a, Message> = match s.active_tab {
        SettingsTab::Appearance => appearance_tab_body(s, content_w, alpha),
        SettingsTab::Notifications => notifications_page_body(s, alpha),
        SettingsTab::Updates => updates_page_body(s, alpha, now),
        SettingsTab::Ai => ai_page_body(s, alpha),
        SettingsTab::Mail => mail_page_body(s, alpha),
        SettingsTab::About => about_page_body(s, base_url, alpha, now),
    };

    let right_body = container(
        column![header, section_content]
            .spacing(18.0)
            .width(Length::Fill),
    )
    .width(Length::Fill);

    let tb = title_bar::HEIGHT;
    let right_scroll = container(crate::components::controls::page_scroll(
        crate::views::shell::Page::Appearance,
        container(right_body).padding(Padding {
            top: 24.0,
            bottom: page_padding + 20.0,
            left: page_padding,
            right: page_padding,
        }),
        4.0,
        6.0,
        12.0,
        alpha,
    ))
    .padding(Padding {
        top: tb,
        bottom: 0.0,
        left: 0.0,
        right: 4.0,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    if !split_layout {
        let mut mobile_tabs: Vec<Element<'a, Message>> = Vec::with_capacity(categories.len() + 1);
        if back_to_login {
            mobile_tabs.push(
                action_button(
                    "common.back",
                    ButtonKind::Default,
                    30.0,
                    false,
                    Message::SettingsClosePanel,
                    alpha,
                ),
            );
        }
        for (tab, label_key, _, _) in &categories {
            let active = s.active_tab == *tab;
            mobile_tabs.push(compact_segment_btn(
                i18n::t(label_key),
                active,
                Message::SettingsSelectTab(*tab),
                alpha,
            ));
        }
        let compact_body = column![
            container(row(mobile_tabs).spacing(4.0).wrap())
                .padding(Padding {
                    top: tb + 16.0,
                    bottom: 0.0,
                    left: page_padding,
                    right: page_padding,
                })
                .width(Length::Fill),
            right_scroll,
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        return crate::theme::at(wx, wy, ww, ph, compact_body);
    }

    // Build vertical frosted Settings navigation sidebar (right next to main navbar)
    let search_box = text_input(i18n::t("settings.search_placeholder"), &s.search_query)
        .on_input(Message::SettingsSearchChanged)
        .font(FONT)
        .size(11.5)
        .padding(Padding {
            top: 7.0,
            bottom: 7.0,
            left: 11.0,
            right: 11.0,
        })
        .width(Length::Fill)
        .style(move |_, status| {
            let focused = matches!(status, text_input::Status::Focused { .. });
            text_input::Style {
                background: Background::Color(faded(rgba(0xffffff08), alpha)),
                border: Border {
                    color: faded(
                        if focused {
                            rgba(0xd97757aa)
                        } else {
                            rgba(0xffffff14)
                        },
                        alpha,
                    ),
                    width: 1.0,
                    radius: 9.0.into(),
                },
                icon: faded(rgb(0x898d91), alpha),
                placeholder: faded(rgb(0x74787d), alpha),
                value: faded(rgb(0xf5f2ee), alpha),
                selection: faded(rgba(0xd9775755), alpha),
            }
        });

    let mut nav_rows: Vec<Element<'a, Message>> = Vec::new();
    for (tab, label_key, glyph_kind, tint) in categories {
        let label = i18n::t(label_key);
        if !query.is_empty() && !settings_tab_matches(tab, &query) {
            continue;
        }
        let active = s.active_tab == tab;
        let show_dot = tab == SettingsTab::Updates && has_update_badge;
        let label_matches = !query.is_empty() && corevia_core::search::contains_fuzzy(label, &query);
        let inner_only_match = !query.is_empty() && !label_matches;

        let label_el: Element<'a, Message> = if label_matches {
            container(crate::components::controls::highlighted_text(
                label,
                &query,
                true,
                11.5,
                if active { rgb(0xf5f2ee) } else { rgb(0xc8c4bf) },
                alpha,
            ))
            .width(Length::Fill)
            .into()
        } else {
            text(label)
                .font(if active { FONT_SEMIBOLD } else { FONT_MEDIUM })
                .size(11.5)
                .color(faded(
                    if active { rgb(0xf5f2ee) } else { rgb(0xc8c4bf) },
                    alpha,
                ))
                .width(Length::Fill)
                .into()
        };

        let mut row_items: Vec<Element<'a, Message>> = vec![
            settings_nav_badge(glyph_kind, tint, alpha),
            label_el,
        ];
        if inner_only_match {
            let accent = crate::theme::seasonal_accent_color();
            row_items.push(
                container(space().width(6.0).height(6.0))
                    .width(6.0)
                    .height(6.0)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(faded(accent, alpha))),
                        border: Border {
                            radius: 999.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    })
                    .into(),
            );
        }
        if show_dot {
            row_items.push(
                container(space().width(7.0).height(7.0))
                    .width(7.0)
                    .height(7.0)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(faded(
                            Color::from_rgb8(0x52, 0xc4, 0x8a),
                            alpha,
                        ))),
                        border: Border {
                            radius: 999.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    })
                    .into(),
            );
        }

        let nav_btn = button(
            row(row_items)
                .spacing(9.0)
                .align_y(Vertical::Center)
                .width(Length::Fill),
        )
        .padding(Padding {
            top: 7.0,
            bottom: 7.0,
            left: 6.0,
            right: 10.0,
        })
        .width(Length::Fill)
        .on_press(Message::SettingsSelectTab(tab))
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let bg = if active {
                Some(Background::Color(faded(rgba(0xffffff14), alpha)))
            } else if hovered {
                Some(Background::Color(faded(rgba(0xffffff0a), alpha)))
            } else {
                None
            };
            button::Style {
                background: bg,
                border: Border {
                    color: if active {
                        faded(rgba(0xffffff1e), alpha)
                    } else {
                        Color::TRANSPARENT
                    },
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..button::Style::default()
            }
        });
        nav_rows.push(nav_btn.into());
    }

    if nav_rows.is_empty() {
        nav_rows.push(
            container(
                text(i18n::t("settings.no_matching_sections"))
                    .font(FONT_LIGHT)
                    .size(11.0)
                    .color(faded(rgb(0x898d91), alpha)),
            )
            .padding([10.0, 6.0])
            .into(),
        );
    }

    let mut sidebar_col = column![
        text(i18n::t("common.settings"))
            .font(FONT_BOLD)
            .size(19.0)
            .color(faded(rgb(0xf5f2ee), alpha)),
        search_box,
        column(nav_rows).spacing(4.0).width(Length::Fill),
        space().height(Length::Fill),
    ]
    .spacing(12.0)
    .width(Length::Fill)
    .height(Length::Fill);

    if back_to_login {
        sidebar_col = sidebar_col.push(
            container(action_button(
                "common.back",
                ButtonKind::Default,
                34.0,
                false,
                Message::SettingsClosePanel,
                alpha,
            ))
            .width(Length::Fill),
        );
    }

    let sub_sidebar_panel = container(sidebar_col)
    .padding(Padding {
        top: tb + 22.0,
        bottom: 16.0,
        left: 14.0,
        right: 14.0,
    })
    .width(sub_w)
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(
            rgb(0x181716),
            (if is_light() { 0.42 } else { 0.44 }) * alpha,
        ))),
        ..container::Style::default()
    });

    let hairline = container(space().width(1.0).height(Length::Fill))
        .width(1.0)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(rgba(0xffffff12), alpha))),
            ..container::Style::default()
        });

    let split = row![
        sub_sidebar_panel,
        hairline,
        container(right_scroll)
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    crate::theme::at(wx, wy, ww, ph, split)
}

#[inline(never)]
fn notifications_page_body<'a>(s: &'a Settings, alpha: f32) -> Element<'a, Message> {
    let (a1, y1) = crate::components::animation::stagger_slot(1, alpha);
    let query_lower = s.search_query.trim().to_lowercase();

    let sound_card = container(
        column![
            settings_option_row(
                Some((MenuGlyphKind::Notifications, Color::from_rgb8(0xd9, 0x77, 0x57))),
                i18n::t("settings.sound_alerts"),
                Some(i18n::t("settings.sound_alerts_and_desktop_popups")),
                &query_lower,
                pill_toggle_switch(
                    s.sound_enabled,
                    Message::SettingsSetSoundEnabled(!s.sound_enabled),
                    a1,
                ),
                a1,
            ),
            settings_option_row(
                Some((MenuGlyphKind::Gear, Color::from_rgb8(0x7f, 0xa8, 0xd1))),
                i18n::t("settings.test_sound"),
                None,
                &query_lower,
                container(action_button(
                    "settings.test_sound",
                    ButtonKind::Default,
                    34.0,
                    !s.sound_enabled,
                    Message::SettingsTestSound,
                    a1,
                ))
                .width(156.0)
                .into(),
                a1,
            ),
        ]
        .spacing(8.0)
        .width(Length::Fill),
    )
    .padding(18.0)
    .width(Length::Fill)
    .style(crate::components::styles::surface_card_style(a1));

    crate::components::animation::stagger_slide(
        crate::components::styles::with_spotlight(sound_card, a1),
        y1,
        Length::Fill,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UpdateVisualMode {
    Idle,
    Busy,
    UpToDate,
    Failed,
}

/// Animated iOS / macOS Software Update hero emblem (`84×84`):
/// - `Busy`: smooth rotating orbital ring around the emblem
/// - `UpToDate`: progressive emerald checkmark draw-in + soft breathing halo
/// - `Failed`: crimson alert circle with exclamation mark
struct UpdateHeroEmblemCanvas {
    mode: UpdateVisualMode,
    progress: f32,
    accent: Color,
    alpha: f32,
}

impl canvas::Program<Message> for UpdateHeroEmblemCanvas {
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
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let center = Point::new(cx, cy);
        let ring_r = (bounds.width.min(bounds.height) * 0.5 - 10.0).max(24.0);

        let col = match self.mode {
            UpdateVisualMode::UpToDate => rgb(0x8faf9a),
            UpdateVisualMode::Failed => rgb(0xe18b79),
            UpdateVisualMode::Busy | UpdateVisualMode::Idle => self.accent,
        };

        // Soft 10-layer quadratic glow
        let max_glow = (bounds.width.min(bounds.height) * 0.5 - 1.0).max(ring_r);
        let glow_k = if self.mode == UpdateVisualMode::UpToDate {
            0.095 * self.progress
        } else {
            0.08
        };
        for i in (1..=10).rev() {
            let f = i as f32 / 10.0;
            let r = ring_r * 0.55 + (max_glow - ring_r * 0.55) * f;
            let falloff = (1.0 - f) * (1.0 - f);
            frame.fill(
                &Path::circle(center, r),
                Color {
                    a: glow_k * falloff * self.alpha,
                    ..col
                },
            );
        }

        // Inner circular plate
        frame.fill(
            &Path::circle(center, ring_r),
            Color {
                a: 0.14 * self.alpha,
                ..col
            },
        );

        let track_col = Color {
            a: 0.24 * self.alpha,
            ..col
        };
        frame.stroke(
            &Path::circle(center, ring_r),
            Stroke::default().with_color(track_col).with_width(2.0),
        );

        let stroke = Stroke::default()
            .with_color(faded(col, self.alpha))
            .with_width(2.6)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        match self.mode {
            UpdateVisualMode::Busy => {
                let start = crate::theme::frame_time_s() * 4.4;
                let sweep = std::f32::consts::TAU * 0.70;
                let segs = 32;
                let arc = Path::new(|b| {
                    for i in 0..=segs {
                        let a = start + sweep * (i as f32 / segs as f32);
                        let pt = Point::new(cx + a.cos() * ring_r, cy + a.sin() * ring_r);
                        if i == 0 {
                            b.move_to(pt);
                        } else {
                            b.line_to(pt);
                        }
                    }
                });
                frame.stroke(&arc, stroke);
                let pulse = 0.65 + 0.35 * (crate::theme::frame_time_s() * 3.0).sin().abs();
                frame.fill(
                    &Path::circle(center, 4.5 * pulse),
                    Color {
                        a: 0.85 * self.alpha,
                        ..col
                    },
                );
            }
            UpdateVisualMode::UpToDate => {
                let ring_t = (self.progress / 0.55).clamp(0.0, 1.0);
                if ring_t > 0.01 {
                    let start = -std::f32::consts::FRAC_PI_2;
                    let sweep = std::f32::consts::TAU * ring_t;
                    let segs = ((ring_t * 48.0).ceil() as usize).max(8);
                    let arc = Path::new(|b| {
                        for i in 0..=segs {
                            let a = start + sweep * (i as f32 / segs as f32);
                            let pt = Point::new(cx + a.cos() * ring_r, cy + a.sin() * ring_r);
                            if i == 0 {
                                b.move_to(pt);
                            } else {
                                b.line_to(pt);
                            }
                        }
                    });
                    frame.stroke(&arc, stroke);
                }
                let chk_t = ((self.progress - 0.30) / 0.70).clamp(0.0, 1.0);
                if chk_t > 0.01 {
                    let p0 = Point::new(cx - 10.5, cy + 0.5);
                    let p1 = Point::new(cx - 2.8, cy + 8.2);
                    let p2 = Point::new(cx + 11.2, cy - 7.6);
                    let leg1 = 10.9;
                    let leg2 = 21.1;
                    let drawn = chk_t * (leg1 + leg2);
                    let p = Path::new(|b| {
                        b.move_to(p0);
                        if drawn <= leg1 {
                            let u = (drawn / leg1).clamp(0.0, 1.0);
                            b.line_to(Point::new(
                                p0.x + (p1.x - p0.x) * u,
                                p0.y + (p1.y - p0.y) * u,
                            ));
                        } else {
                            b.line_to(p1);
                            let u = ((drawn - leg1) / leg2).clamp(0.0, 1.0);
                            b.line_to(Point::new(
                                p1.x + (p2.x - p1.x) * u,
                                p1.y + (p2.y - p1.y) * u,
                            ));
                        }
                    });
                    frame.stroke(&p, stroke);
                }
            }
            UpdateVisualMode::Failed => {
                frame.stroke(&Path::circle(center, ring_r), stroke);
                frame.stroke(
                    &Path::line(Point::new(cx, cy - 9.0), Point::new(cx, cy + 2.5)),
                    stroke,
                );
                frame.fill(
                    &Path::circle(Point::new(cx, cy + 8.2), 2.0),
                    faded(col, self.alpha),
                );
            }
            UpdateVisualMode::Idle => {
                let start = -std::f32::consts::FRAC_PI_4;
                let sweep = std::f32::consts::TAU * 0.78;
                let segs = 28;
                let r = 10.5;
                let arc = Path::new(|b| {
                    for i in 0..=segs {
                        let a = start + sweep * (i as f32 / segs as f32);
                        let pt = Point::new(cx + a.cos() * r, cy + a.sin() * r);
                        if i == 0 {
                            b.move_to(pt);
                        } else {
                            b.line_to(pt);
                        }
                    }
                });
                frame.stroke(&arc, stroke);
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Parses Markdown release notes into structured iOS / Android Software Update changelog blocks.
fn render_ios_changelog<'a>(notes: &str, accent: Color, alpha: f32) -> Element<'a, Message> {
    let mut blocks: Vec<Element<'a, Message>> = Vec::new();
    for raw_line in notes.lines().take(90) {
        let line = raw_line.trim();
        if line.is_empty() || line == "---" || line == "***" {
            continue;
        }
        if let Some(heading) = line
            .strip_prefix("### ")
            .or_else(|| line.strip_prefix("## "))
            .or_else(|| line.strip_prefix("# "))
        {
            let clean = heading.replace("**", "").trim().to_string();
            if !clean.is_empty() {
                if !blocks.is_empty() {
                    blocks.push(space().height(6.0).into());
                }
                blocks.push(
                    text(clean)
                        .font(FONT_SEMIBOLD)
                        .size(12.0)
                        .color(faded(accent, alpha))
                        .into(),
                );
            }
            continue;
        }
        if let Some(bullet) = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("* "))
            .or_else(|| line.strip_prefix("• "))
        {
            let clean = bullet
                .replace("**", "")
                .replace('`', "")
                .trim()
                .to_string();
            if !clean.is_empty() {
                blocks.push(
                    row![
                        container(space().width(5.5).height(5.5))
                            .width(5.5)
                            .height(5.5)
                            .style(move |_| container::Style {
                                background: Some(Background::Color(faded(accent, 0.85 * alpha))),
                                border: Border {
                                    radius: 999.0.into(),
                                    ..Border::default()
                                },
                                ..container::Style::default()
                            }),
                        text(clean)
                            .font(FONT)
                            .size(11.0)
                            .color(faded(rgb(0xe8e4df), alpha))
                            .width(Length::Fill),
                    ]
                    .spacing(10.0)
                    .align_y(Vertical::Center)
                    .width(Length::Fill)
                    .into(),
                );
            }
            continue;
        }
        let clean = line.replace("**", "").replace('`', "");
        blocks.push(
            text(clean)
                .font(FONT_LIGHT)
                .size(10.8)
                .color(faded(rgb(0xc8c4bf), alpha))
                .width(Length::Fill)
                .into(),
        );
    }

    column(blocks).spacing(7.0).width(Length::Fill).into()
}

#[inline(never)]
fn updates_page_body<'a>(s: &'a Settings, alpha: f32, now: Instant) -> Element<'a, Message> {
    let (a1, y1) = crate::components::animation::stagger_slot(1, alpha);
    let (a2, y2) = crate::components::animation::stagger_slot(2, alpha);
    let current_ver = format!("v{}", env!("CARGO_PKG_VERSION"));
    let accent = crate::theme::seasonal_accent_color();

    let state_elapsed = now
        .saturating_duration_since(s.update_state_since)
        .as_secs_f32();
    let emblem_t = {
        let raw = (state_elapsed / 0.56).clamp(0.0, 1.0);
        let inv = 1.0 - raw;
        1.0 - inv * inv * inv
    };
    let caption_t = {
        let raw = ((state_elapsed - 0.14) / 0.42).clamp(0.0, 1.0);
        let inv = 1.0 - raw;
        1.0 - inv * inv * inv
    };

    let busy = matches!(
        s.update_state,
        UpdateState::Checking | UpdateState::Downloading(_) | UpdateState::Installing(_)
    );

    if let UpdateState::Available(info) | UpdateState::Downloading(info) = &s.update_state {
        let can_install =
            matches!(s.update_state, UpdateState::Available(_)) && info.asset_url.is_some();
        let is_downloading = matches!(s.update_state, UpdateState::Downloading(_));
        let ver = info.version.clone();
        let has_url = !info.html_url.is_empty();
        let notes = (!info.notes.trim().is_empty()).then_some(info.notes.as_str());

        let primary_btn: Element<'a, Message> = if can_install {
            container(action_button(
                "settings.updates_install_btn",
                ButtonKind::Primary,
                38.0,
                false,
                Message::SettingsInstallUpdate,
                a1,
            ))
            .width(184.0)
            .into()
        } else if is_downloading {
            container(action_button(
                "common.loading",
                ButtonKind::Primary,
                38.0,
                true,
                Message::Noop,
                a1,
            ))
            .width(184.0)
            .into()
        } else if has_url {
            container(action_button(
                "settings.updates_open_github",
                ButtonKind::Primary,
                38.0,
                false,
                Message::SettingsOpenReleaseUrl,
                a1,
            ))
            .width(164.0)
            .into()
        } else {
            space().width(0.0).into()
        };

        let mut header_actions: Vec<Element<'a, Message>> = vec![primary_btn];
        if has_url && (can_install || is_downloading) {
            header_actions.push(
                container(action_button(
                    "settings.updates_open_github",
                    ButtonKind::Default,
                    38.0,
                    is_downloading,
                    Message::SettingsOpenReleaseUrl,
                    a1,
                ))
                .width(112.0)
                .into(),
            );
        }

        let update_hero = container(
            row![
                iced::widget::image(crate::components::title_bar::current_logo().clone())
                    .width(54)
                    .height(54)
                    .content_fit(iced::ContentFit::Contain)
                    .opacity(a1),
                column![
                    text(format!("Corevia {ver}"))
                        .font(FONT_BOLD)
                        .size(17.5)
                        .color(faded(rgb(0xf5f2ee), a1)),
                    text(if is_downloading {
                        i18n::tf("settings.updates_downloading", &[&ver])
                    } else {
                        i18n::tf("settings.updates_available", &[&ver])
                    })
                    .font(FONT_LIGHT)
                    .size(11.0)
                    .color(faded(accent, a1)),
                ]
                .spacing(3.0)
                .width(Length::Fill),
                row(header_actions).spacing(8.0).align_y(Vertical::Center),
            ]
            .spacing(14.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
        )
        .padding(20.0)
        .width(Length::Fill)
        .style(bordered_surface_style(
            faded(rgb(0x1f2226), 0.86),
            faded(accent, 0.36),
            10.0,
            a1,
        ));

        let mut items: Vec<Element<'a, Message>> = vec![
            crate::components::animation::stagger_slide(
                crate::components::styles::with_spotlight(update_hero, a1),
                y1,
                Length::Fill,
            ),
        ];

        if let Some(release_notes) = notes {
            let changelog_card = container(
                column![
                    row![
                        text(i18n::t("settings.updates_release_notes"))
                            .font(FONT_SEMIBOLD)
                            .size(13.0)
                            .color(faded(rgb(0xf5f2ee), a2)),
                        space().width(Length::Fill),
                        text(format!("{current_ver}  →  {ver}"))
                            .font(FONT_MEDIUM)
                            .size(10.0)
                            .color(faded(rgb(0x898d91), a2)),
                    ]
                    .align_y(Vertical::Center)
                    .width(Length::Fill),
                    divider(rgba(0xffffff12), a2),
                    render_ios_changelog(release_notes, accent, a2),
                ]
                .spacing(12.0)
                .width(Length::Fill),
            )
            .padding(20.0)
            .width(Length::Fill)
            .style(crate::components::styles::surface_card_style(a2));
            items.push(crate::components::animation::stagger_slide(
                crate::components::styles::with_spotlight(changelog_card, a2),
                y2,
                Length::Fill,
            ));
        }

        return column(items).spacing(14.0).width(Length::Fill).into();
    }

    let (visual_mode, headline, sub_caption, sub_color) = match &s.update_state {
        UpdateState::Checking => (
            UpdateVisualMode::Busy,
            i18n::t("settings.updates_checking").to_string(),
            format!("Corevia {current_ver}"),
            rgb(0xa5a19d),
        ),
        UpdateState::Installing(ver) => (
            UpdateVisualMode::Busy,
            i18n::tf("settings.updates_installing", &[ver]),
            format!("Corevia {ver}"),
            rgb(0x8faf9a),
        ),
        UpdateState::UpToDate => (
            UpdateVisualMode::UpToDate,
            format!("Corevia {current_ver}"),
            i18n::t("settings.updates_up_to_date").to_string(),
            rgb(0x8faf9a),
        ),
        UpdateState::Failed(err) => (
            UpdateVisualMode::Failed,
            i18n::t("settings.unavailable").to_string(),
            err.clone(),
            rgb(0xe18b79),
        ),
        _ => (
            UpdateVisualMode::Idle,
            format!("Corevia {current_ver}"),
            i18n::t("settings.check_for_new_application_releases").to_string(),
            rgb(0x898d91),
        ),
    };

    let emblem = Canvas::new(UpdateHeroEmblemCanvas {
        mode: visual_mode,
        progress: emblem_t,
        accent,
        alpha: a1,
    })
    .width(84.0)
    .height(84.0);

    let caption_slide = (1.0 - caption_t) * 10.0;
    let caption_alpha = a1 * caption_t;

    let status_hero = container(
        column![
            emblem,
            space().height(8.0),
            text(headline)
                .font(FONT_BOLD)
                .size(16.0)
                .color(faded(rgb(0xf5f2ee), a1)),
            container(
                text(sub_caption)
                    .font(if visual_mode == UpdateVisualMode::UpToDate {
                        FONT_MEDIUM
                    } else {
                        FONT_LIGHT
                    })
                    .size(11.5)
                    .color(faded(sub_color, caption_alpha)),
            )
            .padding(Padding {
                top: caption_slide,
                bottom: 0.0,
                left: 0.0,
                right: 0.0,
            }),
            space().height(12.0),
            container(crate::components::controls::refresh_button_labeled(
                "settings.updates_check_btn",
                36.0,
                busy,
                Message::SettingsCheckUpdates,
                a1,
                now,
            ))
            .width(176.0),
        ]
        .spacing(4.0)
        .align_x(Horizontal::Center)
        .width(Length::Fill),
    )
    .padding(Padding {
        top: 32.0,
        bottom: 30.0,
        left: 24.0,
        right: 24.0,
    })
    .width(Length::Fill)
    .align_x(Horizontal::Center)
    .style(crate::components::styles::surface_card_style(a1));

    let details_card = container(
        column![
            info_row(
                i18n::t("settings.updates_current_version"),
                current_ver,
                rgb(0xf0ece8),
                a2,
            ),
            divider(rgba(0xffffff10), a2),
            info_row(
                i18n::t("settings.updates_latest_version"),
                match &s.update_state {
                    UpdateState::UpToDate => format!("v{}", env!("CARGO_PKG_VERSION")),
                    UpdateState::Checking => i18n::t("common.loading").to_string(),
                    UpdateState::Failed(_) => i18n::t("settings.unavailable").to_string(),
                    _ => "—".to_string(),
                },
                match &s.update_state {
                    UpdateState::UpToDate => rgb(0x8faf9a),
                    UpdateState::Failed(_) => rgb(0xe18b79),
                    _ => rgb(0x898d91),
                },
                a2,
            ),
        ]
        .spacing(12.0)
        .width(Length::Fill),
    )
    .padding(18.0)
    .width(Length::Fill)
    .style(crate::components::styles::surface_card_style(a2));

    column![
        crate::components::animation::stagger_slide(
            crate::components::styles::with_spotlight(status_hero, a1),
            y1,
            Length::Fill,
        ),
        crate::components::animation::stagger_slide(
            crate::components::styles::with_spotlight(details_card, a2),
            y2,
            Length::Fill,
        ),
    ]
    .spacing(14.0)
    .width(Length::Fill)
    .into()
}

#[inline(never)]
fn about_page_body<'a>(
    s: &'a Settings,
    base_url: &'a str,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let (a1, y1) = crate::components::animation::stagger_slot(1, alpha);
    let (a2, y2) = crate::components::animation::stagger_slot(2, alpha);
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
                    .width(42)
                    .height(42)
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
            row![
                container(crate::components::controls::refresh_button_labeled(
                    "settings.check_server",
                    34.0,
                    loading,
                    Message::SettingsRefreshServerVersion,
                    a1,
                    now,
                ))
                .width(156.0),
                container(action_button(
                    "settings.export_diagnostics",
                    ButtonKind::Default,
                    34.0,
                    false,
                    Message::ExportDiagnostics,
                    a1,
                ))
                .width(136.0),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center),
        ]
        .spacing(14.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
    )
    .padding(18.0)
    .width(Length::Fill)
    .style(crate::components::styles::surface_card_style(a1));

    let details_card = container(
        column![
            info_row(
                i18n::t("settings.server_version"),
                server_text,
                server_color,
                a2,
            ),
            divider(rgba(0xffffff10), a2),
            info_row(
                i18n::t("settings.server_address"),
                base_url.to_string(),
                rgb(0xc8c4bf),
                a2,
            ),
            divider(rgba(0xffffff10), a2),
            info_row(
                i18n::t("settings.author"),
                app_authors_display(),
                rgb(0xf0ece8),
                a2,
            ),
            divider(rgba(0xffffff10), a2),
            info_row(
                i18n::t("settings.license"),
                app_license_display(),
                rgb(0xc8c4bf),
                a2,
            ),
            divider(rgba(0xffffff10), a2),
            info_row(
                i18n::t("settings.platform"),
                platform_display(),
                rgb(0xc8c4bf),
                a2,
            ),
        ]
        .spacing(12.0)
        .width(Length::Fill),
    )
    .padding(18.0)
    .width(Length::Fill)
    .style(crate::components::styles::surface_card_style(a2));

    column![
        crate::components::animation::stagger_slide(
            crate::components::styles::with_spotlight(brand_card, a1),
            y1,
            Length::Fill,
        ),
        crate::components::animation::stagger_slide(
            crate::components::styles::with_spotlight(details_card, a2),
            y2,
            Length::Fill,
        ),
    ]
    .spacing(16.0)
    .width(Length::Fill)
    .into()
}

#[inline(never)]
fn ai_page_body<'a>(s: &'a Settings, alpha: f32) -> Element<'a, Message> {
    let (a1, y1) = crate::components::animation::stagger_slot(1, alpha);
    let (a2, y2) = crate::components::animation::stagger_slot(2, alpha);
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
                    .font(if active { FONT_SEMIBOLD } else { FONT_MEDIUM })
                    .size(10.5)
                    .color(faded(
                        if active { rgb(0x211815) } else { rgb(0xc8c4bf) },
                        a1,
                    )),
            )
            .padding([6.0, 12.0])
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
                    rgb(0x1a1d20)
                };
                button::Style {
                    background: Some(Background::Color(faded(bg, a1))),
                    border: Border {
                        color: faded(
                            if active {
                                rgb(0xd97757)
                            } else {
                                rgba(0xffffff14)
                            },
                            a1,
                        ),
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..button::Style::default()
                }
            });
            if busy {
                btn.into()
            } else {
                btn.on_press(Message::SettingsAiProviderSelected(prov)).into()
            }
        })
        .collect();

    let provider_card = container(
        column![
            row![
                column![
                    text(i18n::t("settings.ai_assistant_setup"))
                        .font(FONT_SEMIBOLD)
                        .size(13.0)
                        .color(faded(rgb(0xf5f2ee), a1)),
                    text(i18n::t("ai.provider"))
                        .font(FONT_LIGHT)
                        .size(10.0)
                        .color(faded(rgb(0x898d91), a1)),
                ]
                .spacing(2.0)
                .width(Length::Fill),
                badge,
            ]
            .align_y(Vertical::Center)
            .width(Length::Fill),
            divider(rgba(0xffffff10), a1),
            row(provider_buttons).spacing(8.0).wrap(),
        ]
        .spacing(12.0)
        .width(Length::Fill),
    )
    .padding(18.0)
    .width(Length::Fill)
    .style(crate::components::styles::surface_card_style(a1));

    let api_url_label = if s.ai_provider == AiProvider::OpenAiCompatible {
        "settings.api_url_openai_compatible"
    } else {
        "settings.api_url"
    };

    let mut form_items: Vec<Element<'a, Message>> = vec![
        form_field(
            api_url_label,
            s.ai_provider.default_base_url(),
            &s.ai_base_url,
            false,
            |v| Message::SettingsAiFieldChanged(AiSettingsField::BaseUrl, v),
            a2,
        ),
        form_field(
            "settings.api_key",
            key_placeholder,
            &s.ai_api_key,
            true,
            |v| Message::SettingsAiFieldChanged(AiSettingsField::ApiKey, v),
            a2,
        ),
    ];

    if s.ai_has_key && !s.ai_masked_key.is_empty() {
        form_items.push(
            text(format!("{}: {}", i18n::t("settings.current_key"), s.ai_masked_key))
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), a2))
                .into(),
        );
    }

    form_items.push(form_field(
        "settings.model",
        s.ai_provider.model_placeholder(),
        &s.ai_model,
        false,
        |v| Message::SettingsAiFieldChanged(AiSettingsField::Model, v),
        a2,
    ));

    if !s.ai_status_text.is_empty() {
        form_items.push(status_banner(
            s.ai_status_text.as_str(),
            s.ai_status_ok,
            12.0,
            a2,
        ));
    }

    form_items.push(divider(rgba(0xffffff10), a2));
    form_items.push(
        row![
            container(action_button(
                if s.ai_checking {
                    "common.checking"
                } else {
                    "settings.test_connection"
                },
                ButtonKind::Default,
                36.0,
                busy,
                Message::SettingsAiCheck,
                a2,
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
                36.0,
                busy,
                Message::SettingsAiSave,
                a2,
            ))
            .width(140.0),
        ]
        .spacing(10.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into(),
    );

    let connection_card = container(column(form_items).spacing(12.0).width(Length::Fill))
        .padding(18.0)
        .width(Length::Fill)
        .style(crate::components::styles::surface_card_style(a2));

    column![
        crate::components::animation::stagger_slide(
            crate::components::styles::with_spotlight(provider_card, a1),
            y1,
            Length::Fill,
        ),
        crate::components::animation::stagger_slide(
            crate::components::styles::with_spotlight(connection_card, a2),
            y2,
            Length::Fill,
        ),
    ]
    .spacing(16.0)
    .width(Length::Fill)
    .into()
}

#[inline(never)]
fn mail_page_body<'a>(s: &'a Settings, alpha: f32) -> Element<'a, Message> {
    let (a1, y1) = crate::components::animation::stagger_slot(1, alpha);
    let (a2, y2) = crate::components::animation::stagger_slot(2, alpha);
    let (a3, y3) = crate::components::animation::stagger_slot(3, alpha);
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

    // Card 1: Status & Transport Security toggles (macOS pill switches)
    let toggles_card = container(
        column![
            row![
                text(i18n::t("mail.smtp_and_portal"))
                    .font(FONT_SEMIBOLD)
                    .size(13.0)
                    .color(faded(rgb(0xf5f2ee), a1))
                    .width(Length::Fill),
                badge,
            ]
            .align_y(Vertical::Center)
            .width(Length::Fill),
            column![
                settings_option_row(
                    Some((MenuGlyphKind::Mail, Color::from_rgb8(0x52, 0x9b, 0xd8))),
                    i18n::t("mail.enabled"),
                    None,
                    &s.search_query.trim().to_lowercase(),
                    pill_toggle_switch(
                        s.mail_enabled,
                        Message::SettingsMailToggle(MailSettingsToggle::Enabled),
                        a1,
                    ),
                    a1,
                ),
                settings_option_row(
                    Some((MenuGlyphKind::Gear, Color::from_rgb8(0x6c, 0xaa, 0x90))),
                    i18n::t("mail.starttls"),
                    None,
                    &s.search_query.trim().to_lowercase(),
                    pill_toggle_switch(
                        s.mail_starttls,
                        Message::SettingsMailToggle(MailSettingsToggle::StartTls),
                        a1,
                    ),
                    a1,
                ),
                settings_option_row(
                    Some((MenuGlyphKind::Profile, Color::from_rgb8(0xc9, 0x97, 0x4c))),
                    i18n::t("mail.ssl"),
                    None,
                    &s.search_query.trim().to_lowercase(),
                    pill_toggle_switch(
                        s.mail_ssl_enabled,
                        Message::SettingsMailToggle(MailSettingsToggle::SslEnabled),
                        a1,
                    ),
                    a1,
                ),
            ]
            .spacing(8.0)
            .width(Length::Fill),
        ]
        .spacing(12.0)
        .width(Length::Fill),
    )
    .padding(18.0)
    .width(Length::Fill)
    .style(crate::components::styles::surface_card_style(a1));

    // Card 2: SMTP Server & Sender fields
    let mut smtp_items: Vec<Element<'a, Message>> = vec![
        row![
            container(form_field(
                "mail.smtp_host",
                "smtp.example.com",
                &s.mail_host,
                false,
                |v| Message::SettingsMailFieldChanged(MailSettingsField::Host, v),
                a2,
            ))
            .width(Length::FillPortion(3)),
            container(form_field(
                "mail.smtp_port",
                "587",
                &s.mail_port,
                false,
                |v| Message::SettingsMailFieldChanged(MailSettingsField::Port, v),
                a2,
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
                a2,
            ))
            .width(Length::Fill),
            container(form_field(
                "mail.smtp_password",
                pwd_placeholder,
                &s.mail_password,
                true,
                |v| Message::SettingsMailFieldChanged(MailSettingsField::Password, v),
                a2,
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
                a2,
            ))
            .width(Length::Fill),
            container(form_field(
                "mail.from_name",
                "Corevia CRM",
                &s.mail_from_name,
                false,
                |v| Message::SettingsMailFieldChanged(MailSettingsField::FromName, v),
                a2,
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
            a2,
        ),
    ];

    if !s.mail_status_text.is_empty() {
        smtp_items.push(status_banner(
            s.mail_status_text.as_str(),
            s.mail_status_ok,
            10.0,
            a2,
        ));
    }

    smtp_items.push(divider(rgba(0xffffff10), a2));
    smtp_items.push(
        row![
            space().width(Length::Fill),
            container(action_button(
                if s.mail_saving {
                    "common.saving"
                } else {
                    "common.save"
                },
                ButtonKind::Primary,
                36.0,
                busy,
                Message::SettingsMailSave,
                a2,
            ))
            .width(140.0),
        ]
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into(),
    );

    let smtp_card = container(column(smtp_items).spacing(12.0).width(Length::Fill))
        .padding(18.0)
        .width(Length::Fill)
        .style(crate::components::styles::surface_card_style(a2));

    // Card 3: Test Email & Recent Logs
    let mut test_items: Vec<Element<'a, Message>> = vec![
        row![
            container(form_field(
                "mail.test_recipient",
                "admin@company.com",
                &s.mail_test_recipient,
                false,
                |v| Message::SettingsMailFieldChanged(MailSettingsField::TestRecipient, v),
                a3,
            ))
            .width(Length::Fill),
            container(action_button(
                if s.mail_testing {
                    "common.sending"
                } else {
                    "mail.send_test"
                },
                ButtonKind::Default,
                36.0,
                busy || s.mail_test_recipient.trim().is_empty(),
                Message::SettingsMailSendTest,
                a3,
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

    if !s.mail_logs.is_empty() {
        let mut log_rows: Vec<Element<'a, Message>> = vec![text(i18n::t("mail.recent_logs"))
            .font(FONT_SEMIBOLD)
            .size(11.0)
            .color(faded(rgb(0xc8c4bf), a3))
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
                        .color(faded(status_color, a3))
                        .width(56.0),
                    text(entry.recipient_email.as_str())
                        .font(FONT_MEDIUM)
                        .size(10.0)
                        .color(faded(rgb(0xf0ece8), a3))
                        .width(Length::FillPortion(2)),
                    text(entry.subject.as_str())
                        .font(FONT_LIGHT)
                        .size(10.0)
                        .color(faded(rgb(0xa5a19d), a3))
                        .width(Length::FillPortion(3)),
                ]
                .spacing(8.0)
                .align_y(Vertical::Center)
                .width(Length::Fill)
                .into(),
            );
        }
        test_items.push(divider(rgba(0xffffff10), a3));
        test_items.push(
            container(column(log_rows).spacing(6.0).width(Length::Fill))
                .padding(12.0)
                .width(Length::Fill)
                .style(bordered_surface_style(
                    rgb(0x1b1e21),
                    rgba(0xffffff12),
                    10.0,
                    a3,
                ))
                .into(),
        );
    }

    let test_card = container(column(test_items).spacing(12.0).width(Length::Fill))
        .padding(18.0)
        .width(Length::Fill)
        .style(crate::components::styles::surface_card_style(a3));

    column![
        crate::components::animation::stagger_slide(
            crate::components::styles::with_spotlight(toggles_card, a1),
            y1,
            Length::Fill,
        ),
        crate::components::animation::stagger_slide(
            crate::components::styles::with_spotlight(smtp_card, a2),
            y2,
            Length::Fill,
        ),
        crate::components::animation::stagger_slide(
            crate::components::styles::with_spotlight(test_card, a3),
            y3,
            Length::Fill,
        ),
    ]
    .spacing(16.0)
    .width(Length::Fill)
    .into()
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

/// Renders the full-screen pre-login Settings page (identical to the main client Settings
/// without the left app navigation bar, and excluding server-admin AI / Mail tabs).
pub fn panel_view<'a>(
    s: &'a Settings,
    base_url: &'a str,
    size: Size,
    now: Instant,
) -> Element<'a, Message> {
    let alpha = s.panel_anim.interpolate(0.0, 1.0, now);
    if alpha <= 0.001 {
        return space().into();
    }

    iced::widget::opaque(appearance_page_view_inner(
        s,
        base_url,
        false,
        true,
        0.0,
        0.0,
        size.width,
        size.height,
        alpha,
        now,
    ))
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

/// Renders the 11-season visual artwork swatch grid used in Settings -> Appearance and Setup.
pub fn season_swatch_grid<'a>(
    current_mode: corevia_core::season::SeasonMode,
    wide: bool,
    alpha: f32,
) -> Element<'a, Message> {
    use corevia_core::season::{current_calendar_season, Season, SeasonMode};
    let accent = crate::theme::seasonal_accent_color();
    let tile = |season: Season| -> Element<'a, Message> {
        let selected = current_mode == SeasonMode::Fixed(season)
            || (current_mode == SeasonMode::Auto && current_calendar_season() == season);
        let tile_h = 62.0_f32;
        let swatch_bg: Element<'a, Message> = Canvas::new(SeasonSwatchCanvas {
            season,
            selected,
            accent,
            alpha,
        })
        .width(Length::Fill)
        .height(tile_h)
        .into();

        let season_name = i18n::t(season.i18n_key());
        let label_layer = container(
            text(season_name)
                .font(if selected { FONT_BOLD } else { FONT_SEMIBOLD })
                .size(11.5)
                .color(faded(Color::from_rgb8(0xfc, 0xfa, 0xf7), alpha)),
        )
        .padding(Padding {
            top: 0.0,
            bottom: 0.0,
            left: 13.0,
            right: 42.0,
        })
        .width(Length::Fill)
        .height(tile_h)
        .align_y(Vertical::Center);

        let selection_overlay: Element<'a, Message> = Canvas::new(SeasonSelectionOverlay {
            selected,
            accent,
            alpha,
        })
        .width(Length::Fill)
        .height(tile_h)
        .into();

        button(stack![swatch_bg, label_layer, selection_overlay])
            .padding(0.0)
            .width(Length::Fill)
            .on_press(Message::SettingsSetSeasonMode(SeasonMode::Fixed(season)))
            .style(move |_, status| {
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: if hovered && !selected {
                        Some(Background::Color(faded(rgba(0xffffff14), alpha)))
                    } else {
                        None
                    },
                    border: Border {
                        radius: 10.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                }
            })
            .into()
    };

    if wide {
        column![
            row![
                tile(Season::Christmas),
                tile(Season::NewYear),
                tile(Season::Winter),
                tile(Season::Valentine),
            ]
            .spacing(10.0)
            .width(Length::Fill),
            row![
                tile(Season::WomensDay),
                tile(Season::Spring),
                tile(Season::Easter),
                tile(Season::Summer),
            ]
            .spacing(10.0)
            .width(Length::Fill),
            row![
                tile(Season::KnowledgeDay),
                tile(Season::Autumn),
                tile(Season::Halloween),
                space().width(Length::Fill),
            ]
            .spacing(10.0)
            .width(Length::Fill),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into()
    } else {
        column![
            row![tile(Season::Christmas), tile(Season::NewYear)]
                .spacing(8.0)
                .width(Length::Fill),
            row![tile(Season::Winter), tile(Season::Valentine)]
                .spacing(8.0)
                .width(Length::Fill),
            row![tile(Season::WomensDay), tile(Season::Spring)]
                .spacing(8.0)
                .width(Length::Fill),
            row![tile(Season::Easter), tile(Season::Summer)]
                .spacing(8.0)
                .width(Length::Fill),
            row![tile(Season::KnowledgeDay), tile(Season::Autumn)]
                .spacing(8.0)
                .width(Length::Fill),
            row![tile(Season::Halloween), space().width(Length::Fill)]
                .spacing(8.0)
                .width(Length::Fill),
        ]
        .spacing(8.0)
        .width(Length::Fill)
        .into()
    }
}
