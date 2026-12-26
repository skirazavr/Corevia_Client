//! Authenticated application shell, sidebar navigation, dashboard, and modal host.
//!
//! Coordinates all 18 workspace and administration `Page` views inside `Shell`,
//! manages cross-page transitions, per-page scroll position tracking and smooth
//! scroll-to-top / scroll-to-bottom glides, real-time online user presence, toast
//! notifications, and unified modal layering (`modals_view`).
//!
//! # Invariants
//! - `PAGE_COUNT` must stay synchronized with the number of `Page` variants and
//!   with `PAGE_SCROLL_Y` in `crates/gui/src/components/controls.rs`.
//! - The floating back-to-top overlay is explicitly suppressed on `Page::Assistant`.
//! - Role-based page visibility is enforced by `Page::is_visible` and checked
//!   on both sidebar rendering and `Shell::navigate`.

use crate::components::controls::{
    app_scroll, chip, divider, get_page_scroll_draw_gen, get_page_scroll_overflow,
    get_page_scroll_y, page_scroll, reset_all_page_scrolls, set_page_scroll_y, unread_badge,
};
use crate::theme::{
    at, card_shadow, faded, is_light, mix, rgb, rgba, FONT_BOLD, FONT_ITALIC, FONT_LIGHT,
    FONT_MEDIUM, FONT_SEMIBOLD,
};
use crate::views::ai_chat::{self, AiChat};
use crate::views::audit::{self, Audit};
use crate::views::chats::{self, Chats};
use crate::views::clients::{self, Clients};
use crate::views::command_palette::{self, CommandPalette};
use crate::views::companies::{self, Companies};
use crate::views::customization::{self, Customization};
use crate::views::documents::{self, Documents};
use crate::views::leads::{self, Leads};
use crate::views::notifications::{self, Notifications};
use crate::views::orders::{self, Orders};
use crate::views::payments::{self, Payments};
use crate::views::products::{self, Products};
use crate::views::profile::{self, Profile};
use crate::views::quotes::{self, Quotes};
use crate::views::reports::{self, Reports};
use crate::views::scheduler::{self, Scheduler};
use crate::views::tasks::{self, Tasks};
use crate::views::users::{self, Users};
use crate::views::webhooks::{self, Webhooks};
use crate::Message;
use corevia_core::payments::format_price;
use corevia_core::notifications::{localize_presence_page, OnlineUserPresence};
use corevia_core::session::Session;
use iced::alignment::{Horizontal, Vertical};
use iced::animation::Easing;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use crate::i18n::text;
use iced::widget::{button, column, container, mouse_area, row, scrollable, space, stack};
use iced::{
    Animation, Background, Border, Color, Element, Length, Padding, Point, Rectangle, Renderer,
    Shadow, Size, Theme, Vector,
};
use std::time::{Duration, Instant};

/// Total number of `Page` variants tracked in fixed-size scroll and animation arrays.
const PAGE_COUNT: usize = 20;

/// Top-level application route inside the authenticated `Shell`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    /// Executive summary dashboard with KPIs, urgent tasks, open deals, and alerts.
    Dashboard,
    /// AI Assistant chat workspace.
    Assistant,
    /// Team messaging and channels view.
    Chats,
    /// Client directory and account details.
    Clients,
    /// Company entities management.
    Companies,
    /// Product and service catalog.
    Products,
    /// Sales leads pipeline.
    Leads,
    /// Commercial quotes and deal conversion.
    Quotes,
    /// Deals/orders pipeline.
    Deals,
    /// Receivables and invoice payment tracking (finance role).
    Payments,
    /// Generated and uploaded documents repository.
    Documents,
    /// Kanban / scheduled / overdue task board.
    Tasks,
    /// Annual analytics and financial reports (finance role).
    Reports,
    /// User account and permission management (admin role).
    Users,
    /// Background job schedule settings (admin role).
    Scheduler,
    /// System audit log viewer (admin role).
    Audit,
    /// API keys and outgoing webhook subscriptions (admin role).
    Webhooks,
    /// Colored tags, dynamic custom fields, and 30-day recycle bin (admin role).
    Customization,
    /// Current user profile, avatar, password, and active sessions.
    Profile,
    /// Full-page workspace Appearance & Seasonal Themes settings.
    Appearance,
}

impl Page {
    /// Primary workspace group (`Main`).
    pub const GROUP_MAIN: &'static [Page] = &[
        Page::Dashboard,
        Page::Assistant,
        Page::Chats,
        Page::Tasks,
    ];

    /// CRM & Sales group (`Sales & CRM`).
    pub const GROUP_CRM: &'static [Page] = &[
        Page::Leads,
        Page::Quotes,
        Page::Clients,
        Page::Companies,
        Page::Products,
        Page::Deals,
    ];

    /// Finance & Reporting group (`Finance`).
    pub const GROUP_FINANCE: &'static [Page] = &[
        Page::Payments,
        Page::Documents,
        Page::Reports,
    ];

    /// Ordered list of workspace pages displayed in the primary sidebar section.
    pub const WORKSPACE: &'static [Page] = &[
        Page::Dashboard,
        Page::Assistant,
        Page::Chats,
        Page::Leads,
        Page::Quotes,
        Page::Clients,
        Page::Companies,
        Page::Products,
        Page::Deals,
        Page::Payments,
        Page::Documents,
        Page::Tasks,
        Page::Reports,
    ];

    /// Ordered list of administration pages shown only when `can_administer` is `true`.
    pub const ADMIN: &'static [Page] = &[
        Page::Users,
        Page::Scheduler,
        Page::Audit,
        Page::Webhooks,
        Page::Customization,
    ];

    /// Maps each `Page` to its unique `0..PAGE_COUNT` slot in shell state arrays.
    pub fn index(self) -> usize {
        match self {
            Page::Dashboard => 0,
            Page::Clients => 1,
            Page::Companies => 2,
            Page::Products => 3,
            Page::Deals => 4,
            Page::Payments => 5,
            Page::Documents => 6,
            Page::Tasks => 7,
            Page::Reports => 8,
            Page::Users => 9,
            Page::Scheduler => 10,
            Page::Profile => 11,
            Page::Assistant => 12,
            Page::Audit => 13,
            Page::Chats => 14,
            Page::Leads => 15,
            Page::Quotes => 16,
            Page::Webhooks => 17,
            Page::Customization => 18,
            Page::Appearance => 19,
        }
    }

    /// Returns the wire presence identifier broadcast over WebSocket for this page.
    pub fn presence_key(self) -> &'static str {
        match self {
            Page::Dashboard => "dashboard",
            Page::Assistant => "ai",
            Page::Chats => "chats",
            Page::Leads => "leads",
            Page::Quotes => "quotes",
            Page::Clients => "clients",
            Page::Companies => "companies",
            Page::Products => "products",
            Page::Deals => "orders",
            Page::Payments => "payments",
            Page::Documents => "documents",
            Page::Tasks => "tasks",
            Page::Reports => "reports",
            Page::Users => "users",
            Page::Scheduler => "scheduler",
            Page::Audit => "audit",
            Page::Webhooks => "webhooks",
            Page::Customization => "customization",
            Page::Profile => "dashboard",
            Page::Appearance => "appearance",
        }
    }

    /// Returns the localized sidebar/navigation title for this page.
    pub fn label(self) -> &'static str {
        match self {
            Page::Dashboard => crate::i18n::t("shell.dashboard"),
            Page::Assistant => crate::i18n::t("common.ai_assistant"),
            Page::Chats => crate::i18n::t("common.chats"),
            Page::Leads => crate::i18n::t("shell.leads"),
            Page::Quotes => crate::i18n::t("shell.quotes"),
            Page::Clients => crate::i18n::t("common.clients"),
            Page::Companies => crate::i18n::t("common.companies"),
            Page::Products => crate::i18n::t("common.products"),
            Page::Deals => crate::i18n::t("common.deals"),
            Page::Payments => crate::i18n::t("common.payments"),
            Page::Documents => crate::i18n::t("common.documents"),
            Page::Tasks => crate::i18n::t("common.tasks"),
            Page::Reports => crate::i18n::t("common.reports"),
            Page::Users => crate::i18n::t("common.users"),
            Page::Scheduler => crate::i18n::t("shell.scheduler"),
            Page::Audit => crate::i18n::t("shell.audit"),
            Page::Webhooks => crate::i18n::t("shell.webhooks"),
            Page::Customization => crate::i18n::t("shell.customization"),
            Page::Profile => crate::i18n::t("common.profile"),
            Page::Appearance => crate::i18n::t("settings.appearance_menu"),
        }
    }

    /// Returns the stable Iced `scrollable` widget identifier for this page.
    pub fn scroll_id(self) -> &'static str {
        match self {
            Page::Dashboard => "scroll-dashboard",
            Page::Assistant => "scroll-assistant",
            Page::Chats => "scroll-chats",
            Page::Leads => "scroll-leads",
            Page::Quotes => "scroll-quotes",
            Page::Clients => "scroll-clients",
            Page::Companies => "scroll-companies",
            Page::Products => "scroll-products",
            Page::Deals => "scroll-deals",
            Page::Payments => "scroll-payments",
            Page::Documents => "scroll-documents",
            Page::Tasks => "scroll-tasks",
            Page::Reports => "scroll-reports",
            Page::Users => "scroll-users",
            Page::Scheduler => "scroll-scheduler",
            Page::Audit => "scroll-audit",
            Page::Webhooks => "scroll-webhooks",
            Page::Customization => "scroll-customization",
            Page::Profile => "scroll-profile",
            Page::Appearance => "scroll-appearance",
        }
    }

    /// Returns the optional runtime feature flag key governing this page, if any.
    pub fn feature_key(self) -> Option<&'static str> {
        match self {
            Page::Assistant => Some("ai"),
            Page::Chats => Some("chats"),
            Page::Leads => Some("leads"),
            Page::Quotes => Some("quotes"),
            Page::Reports => Some("reports"),
            Page::Webhooks => Some("webhooks"),
            _ => None,
        }
    }

    /// Returns `true` if the user's permissions allow accessing this page.
    pub fn is_visible(self, can_view_finance: bool, can_administer: bool) -> bool {
        match self {
            Page::Payments | Page::Reports => can_view_finance,
            Page::Users | Page::Scheduler | Page::Audit | Page::Webhooks | Page::Customization => {
                can_administer
            }
            _ => true,
        }
    }

    /// Returns `true` when the page renders the shell's built-in Dashboard view.
    fn shows_home(self) -> bool {
        matches!(self, Page::Dashboard)
    }
}

/// Semantic severity level for transient toast notices routed through `Shell::show_notice`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    /// Failure or error toast.
    Error,
    /// Non-fatal warning toast.
    Warning,
    /// Success confirmation toast.
    Success,
}

use crate::components::animation::{anim_out, smooth_ease_in_out, MacSpring};

/// Creates an `EaseOutCubic` hover/selection animation with `ms` duration.
fn anim_hover(initial: bool, ms: u64) -> Animation<bool> {
    Animation::new(initial)
        .easing(Easing::EaseOutCubic)
        .duration(Duration::from_millis(ms))
}

/// Active eased scroll-to-top animation state for a single `Page`.
struct ScrollGlide {
    page: Page,
    start_y: f32,
    started_at: Instant,
    duration: Duration,
}

/// Active eased scroll-to-bottom animation state (used by chat/assistant views).
struct BottomGlide {
    page: Page,
    start_rel: f32,
    started_at: Instant,
    duration: Duration,
}

/// Active inertial smooth mouse-wheel scroll glide state.
struct WheelGlide {
    page: Page,
    current_y: f32,
    target_y: f32,
    last_tick: Instant,
}

/// Scroll command produced by `Shell::tick_scroll_glide` for Iced's `scrollable` runtime.
pub enum ScrollStep {
    /// Scroll `Page` to an absolute vertical pixel offset (`0.0` at top).
    Absolute(Page, f32),
    /// Scroll `Page` to a normalized vertical offset in `0.0..=1.0`.
    Relative(Page, f32),
}

/// Root state container for the authenticated CRM workspace shell.
///
/// Owns the active `Session`, all page sub-states, cross-page transition and
/// sidebar hover/selection animations, scroll-glide state, WebSocket presence,
/// and global command palette / notification centers.
pub struct Shell {
    pub session: Session,
    pub profile: Profile,
    pub users: Users,
    pub tasks: Tasks,
    pub reports: Reports,
    pub scheduler: Scheduler,
    pub documents: Documents,
    pub payments: Payments,
    pub products: Products,
    pub companies: Companies,
    pub clients: Clients,
    pub orders: Orders,
    pub ai: AiChat,
    pub chats: Chats,
    pub leads: Leads,
    pub quotes: Quotes,
    pub webhooks: Webhooks,
    pub customization: Customization,
    pub drop_hovered: bool,
    pub offline_queue_count: usize,
    pub offline_syncing: bool,
    pub palette: CommandPalette,
    pub audit: Audit,
    pub notifications: Notifications,
    pub current_page: Page,
    prev_page: Option<Page>,
    pub nav_back: Vec<Page>,
    pub nav_forward: Vec<Page>,
    page_transition: MacSpring,
    nav_selected: [Animation<bool>; PAGE_COUNT],
    nav_hovered: [Animation<bool>; PAGE_COUNT],
    page_scroll_y: [f32; PAGE_COUNT],
    page_scroll_rel_y: [f32; PAGE_COUNT],
    scroll_top_anim: Animation<bool>,
    scroll_glide: Option<ScrollGlide>,
    bottom_glide: Option<BottomGlide>,
    wheel_glide: Option<WheelGlide>,
    search_scroll_check: Option<(Page, u32)>,
    pub logout_busy: bool,
    pub ws_connected: bool,
    pub online_users: Vec<OnlineUserPresence>,
    pub presence_expanded: bool,
    pub sidebar_groups: [bool; 4],
    sidebar_group_anims: [Animation<bool>; 4],
    pub sidebar_collapsed: bool,
    pub(crate) sidebar_collapse_anim: Animation<bool>,
    pub enabled_features: std::collections::HashMap<String, bool>,
    /// User-ordered dashboard widgets persisted in native OS storage.
    pub dashboard_order: Vec<corevia_core::dashboard_layout::DashboardWidget>,
    page_opened_at: Instant,
}

impl Shell {
    /// Creates a new `Shell` with default sub-page states and `Page::Dashboard` selected.
    pub fn new() -> Self {
        let mut nav_selected = std::array::from_fn(|_| anim_hover(false, 260));
        nav_selected[Page::Dashboard.index()] = anim_hover(true, 260);
        let sidebar_collapsed =
            corevia_core::settings::AppSettings::load_or_create().sidebar_collapsed;

        Self {
            session: Session::default(),
            profile: Profile::new(),
            users: Users::new(),
            tasks: Tasks::new(),
            reports: Reports::new(),
            scheduler: Scheduler::new(),
            documents: Documents::new(),
            payments: Payments::new(),
            products: Products::new(),
            companies: Companies::new(),
            clients: Clients::new(),
            orders: Orders::new(),
            ai: AiChat::new(),
            chats: Chats::new(),
            leads: Leads::new(),
            quotes: Quotes::new(),
            webhooks: Webhooks::new(),
            customization: Customization::new(),
            drop_hovered: false,
            offline_queue_count: corevia_core::offline_queue::OfflineQueue::load().pending_count(),
            offline_syncing: false,
            palette: CommandPalette::new(),
            audit: Audit::new(),
            notifications: Notifications::new(),
            current_page: Page::Dashboard,
            prev_page: None,
            nav_back: Vec::new(),
            nav_forward: Vec::new(),
            page_transition: MacSpring::new(300),
            nav_selected,
            nav_hovered: std::array::from_fn(|_| anim_hover(false, 220)),
            page_scroll_y: [0.0; PAGE_COUNT],
            page_scroll_rel_y: [0.0; PAGE_COUNT],
            scroll_top_anim: anim_out(false, 340),
            scroll_glide: None,
            bottom_glide: None,
            wheel_glide: None,
            search_scroll_check: None,
            logout_busy: false,
            ws_connected: false,
            online_users: Vec::new(),
            presence_expanded: false,
            sidebar_groups: [true, true, true, false],
            sidebar_group_anims: [
                anim_out(true, 220),
                anim_out(true, 220),
                anim_out(true, 220),
                anim_out(false, 220),
            ],
            sidebar_collapsed,
            sidebar_collapse_anim: crate::components::animation::anim_in_out(sidebar_collapsed, 280),
            enabled_features: std::collections::HashMap::new(),
            dashboard_order: corevia_core::dashboard_layout::load_dashboard_layout(),
            page_opened_at: Instant::now(),
        }
    }

    /// Returns `true` when `page` is allowed by both user role and runtime module flags.
    pub fn is_page_visible(&self, page: Page) -> bool {
        if !page.is_visible(self.session.can_view_finance, self.session.can_administer) {
            return false;
        }
        if let Some(key) = page.feature_key() {
            return self.enabled_features.get(key).copied().unwrap_or(true);
        }
        true
    }

    /// Enters an authenticated `session`, clearing every page's cached data and
    /// scroll offsets and resetting navigation to `Page::Dashboard`.
    pub fn enter(&mut self, session: Session) {
        self.profile
            .enter(session.username.clone(), session.has_avatar);
        self.users.clear();
        self.tasks.clear();
        self.reports.clear();
        self.scheduler.clear();
        self.documents.clear();
        self.payments.clear();
        self.products.clear();
        self.companies.clear();
        self.clients.clear();
        self.orders.clear();
        self.ai.clear();
        self.chats.clear();
        self.palette.clear();
        self.audit.clear();
        self.notifications.clear();
        self.session = session;
        self.current_page = Page::Dashboard;
        self.prev_page = None;
        self.page_transition = MacSpring::new(300);
        self.nav_selected = std::array::from_fn(|i| anim_hover(i == Page::Dashboard.index(), 260));
        self.nav_hovered = std::array::from_fn(|_| anim_hover(false, 220));
        self.page_scroll_y = [0.0; PAGE_COUNT];
        self.page_scroll_rel_y = [0.0; PAGE_COUNT];
        reset_all_page_scrolls();
        self.scroll_top_anim = anim_out(false, 340);
        self.scroll_glide = None;
        self.bottom_glide = None;
        self.wheel_glide = None;
        self.search_scroll_check = None;
        self.logout_busy = false;
        self.enabled_features.clear();
        self.page_opened_at = Instant::now();
    }

    /// Records the latest scroll offset for `page` and shows or hides the
    /// floating back-to-top button when scrolled past `200.0` px (except on
    /// `Page::Assistant`).
    pub fn on_page_scroll(&mut self, page: Page, viewport: scrollable::Viewport, now: Instant) {
        let y = viewport.absolute_offset().y.max(0.0);
        let rel_y = viewport.relative_offset().y.clamp(0.0, 1.0);
        let idx = page.index();
        self.page_scroll_y[idx] = y;
        self.page_scroll_rel_y[idx] = rel_y;
        set_page_scroll_y(idx, y);
        if page == self.current_page {
            self.scroll_top_anim
                .go_mut(page != Page::Assistant && y > 200.0, now);
        }
    }

    /// Resets the tracked scroll position and immediately hides the floating back-to-top button
    /// for the currently active page (e.g., when a filter or page number changes).
    pub fn reset_current_page_scroll(&mut self, now: Instant) {
        let idx = self.current_page.index();
        self.scroll_glide = None;
        self.wheel_glide = None;
        self.page_scroll_y[idx] = 0.0;
        self.page_scroll_rel_y[idx] = 0.0;
        set_page_scroll_y(idx, 0.0);
        self.scroll_top_anim.go_mut(false, now);
    }

    /// Arms a one-shot post-layout check for the active page after a search query
    /// changes or search results finish loading.
    pub fn arm_search_scroll_check(&mut self) {
        let page = self.current_page;
        let draw_gen = get_page_scroll_draw_gen(page.index());
        self.search_scroll_check = Some((page, draw_gen));
    }

    /// Polls the armed post-search scroll check once the page has redrawn with
    /// updated results.
    ///
    /// Returns `Some(page)` only when all search items fit on screen with nothing
    /// below (`overflow <= 1.0`), resetting scroll to the top. When content still
    /// overflows below the viewport, preserves the scroll position (clamped to
    /// the new overflow) without snapping to top.
    pub fn poll_search_scroll_check(&mut self, now: Instant) -> Option<Page> {
        let (page, armed_gen) = self.search_scroll_check?;
        if page != self.current_page {
            self.search_scroll_check = None;
            return None;
        }
        let idx = page.index();
        if get_page_scroll_draw_gen(idx) == armed_gen {
            return None;
        }
        self.search_scroll_check = None;

        let overflow = get_page_scroll_overflow(idx);
        if overflow <= 1.0 {
            self.reset_current_page_scroll(now);
            return Some(page);
        }

        let clamped_y = get_page_scroll_y(idx).clamp(0.0, overflow);
        self.page_scroll_y[idx] = clamped_y;
        self.page_scroll_rel_y[idx] = (clamped_y / overflow).clamp(0.0, 1.0);
        self.scroll_top_anim.go_mut(
            page != Page::Assistant && overflow > 200.0 && clamped_y > 200.0,
            now,
        );
        None
    }

    /// Initiates a smooth quartic scroll-to-top glide for `current_page` if it
    /// is scrolled past `1.0` px.
    pub fn start_scroll_top(&mut self, now: Instant) {
        let page = self.current_page;
        let start_y = self.page_scroll_y[page.index()];
        if start_y <= 1.0 {
            return;
        }
        self.bottom_glide = None;
        self.wheel_glide = None;
        let ms = (240.0 + (start_y / 1400.0).clamp(0.0, 1.0) * 180.0) as u64;
        self.scroll_glide = Some(ScrollGlide {
            page,
            start_y,
            started_at: now,
            duration: Duration::from_millis(ms),
        });
    }

    /// Initiates a smooth scroll-to-bottom glide for `page` (skipping auto-scroll
    /// when the user has scrolled up unless `force` is `true` or already gliding).
    pub fn start_scroll_bottom(&mut self, page: Page, force: bool, now: Instant) {
        let idx = page.index();
        let cur_rel = self.page_scroll_rel_y[idx];
        let already_gliding = self
            .bottom_glide
            .as_ref()
            .is_some_and(|g| g.page == page);
        if !force && !already_gliding && self.page_scroll_y[idx] > 40.0 && cur_rel < 0.88 {
            return;
        }
        self.scroll_glide = None;
        self.wheel_glide = None;
        let start_rel = if force {
            cur_rel.clamp(0.0, 0.96)
        } else {
            cur_rel.clamp(0.75, 0.98)
        };
        self.bottom_glide = Some(BottomGlide {
            page,
            start_rel,
            started_at: now,
            duration: Duration::from_millis(if force { 240 } else { 150 }),
        });
    }

    /// Advances any active `ScrollGlide` or `BottomGlide` at `now` and
    /// returns the resulting `ScrollStep` command, clearing the glide when done.
    pub fn tick_scroll_glide(&mut self, now: Instant) -> Option<ScrollStep> {
        if let Some((page_idx, delta_y)) = crate::components::controls::take_pending_wheel()
            && (page_idx == self.current_page.index() || page_idx == Page::Appearance.index())
        {
            let overflow = get_page_scroll_overflow(page_idx);
            if overflow > 1.0 {
                self.scroll_glide = None;
                self.bottom_glide = None;
                let page = if page_idx == Page::Appearance.index() {
                    Page::Appearance
                } else {
                    self.current_page
                };
                match self.wheel_glide.as_mut() {
                    Some(g) if g.page == page => {
                        g.target_y = (g.target_y + delta_y).clamp(0.0, overflow);
                    }
                    _ => {
                        let start_y = get_page_scroll_y(page_idx).clamp(0.0, overflow);
                        self.wheel_glide = Some(WheelGlide {
                            page,
                            current_y: start_y,
                            target_y: (start_y + delta_y).clamp(0.0, overflow),
                            last_tick: now,
                        });
                    }
                }
            }
        }

        if let Some(g) = self.wheel_glide.as_mut() {
            let page = g.page;
            let idx = page.index();
            let overflow = get_page_scroll_overflow(idx);
            g.target_y = g.target_y.clamp(0.0, overflow);
            let dt = now
                .saturating_duration_since(g.last_tick)
                .as_secs_f32()
                .clamp(0.001, 0.05);
            g.last_tick = now;
            let k = 1.0 - (-15.0 * dt).exp();
            g.current_y += (g.target_y - g.current_y) * k;
            let y = if (g.target_y - g.current_y).abs() < 0.35 {
                let final_y = g.target_y;
                self.wheel_glide = None;
                final_y
            } else {
                g.current_y
            };
            self.page_scroll_y[idx] = y;
            self.page_scroll_rel_y[idx] = if overflow > 0.0 {
                (y / overflow).clamp(0.0, 1.0)
            } else {
                0.0
            };
            set_page_scroll_y(idx, y);
            self.scroll_top_anim
                .go_mut(page != Page::Assistant && y > 200.0, now);
            return Some(ScrollStep::Absolute(page, y));
        }

        if let Some(glide) = self.scroll_glide.as_ref() {
            let elapsed = now.saturating_duration_since(glide.started_at);
            let raw = (elapsed.as_secs_f32() / glide.duration.as_secs_f32()).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - raw).powi(4);
            let y = glide.start_y * (1.0 - eased);
            let page = glide.page;

            if raw >= 1.0 || y <= 0.5 {
                self.scroll_glide = None;
                self.page_scroll_y[page.index()] = 0.0;
                self.page_scroll_rel_y[page.index()] = 0.0;
                set_page_scroll_y(page.index(), 0.0);
                self.scroll_top_anim.go_mut(false, now);
                return Some(ScrollStep::Absolute(page, 0.0));
            }

            return Some(ScrollStep::Absolute(page, y));
        }

        let bglide = self.bottom_glide.as_ref()?;
        let elapsed = now.saturating_duration_since(bglide.started_at);
        let raw = (elapsed.as_secs_f32() / bglide.duration.as_secs_f32()).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - raw).powi(3);
        let rel_y = bglide.start_rel + (1.0 - bglide.start_rel) * eased;
        let page = bglide.page;

        if raw >= 1.0 || rel_y >= 0.999 {
            self.bottom_glide = None;
            self.page_scroll_rel_y[page.index()] = 1.0;
            return Some(ScrollStep::Relative(page, 1.0));
        }

        self.page_scroll_rel_y[page.index()] = rel_y;
        Some(ScrollStep::Relative(page, rel_y))
    }

    /// Transitions to `page` if permitted by the user's session capabilities,
    /// recording navigation history and cross-fading from the previous page.
    pub fn navigate(&mut self, page: Page, now: Instant) {
        self.navigate_internal(page, now, true);
    }

    /// Jumps back one step in page navigation history (`Alt+Left` / Mouse Back).
    pub fn navigate_back(&mut self, now: Instant) -> Option<Page> {
        while let Some(target) = self.nav_back.pop() {
            if target != self.current_page && self.is_page_visible(target) {
                let curr = self.current_page;
                self.nav_forward.push(curr);
                if self.nav_forward.len() > 32 {
                    self.nav_forward.remove(0);
                }
                self.navigate_internal(target, now, false);
                return Some(target);
            }
        }
        None
    }

    /// Jumps forward one step in page navigation history (`Alt+Right` / Mouse Forward).
    pub fn navigate_forward(&mut self, now: Instant) -> Option<Page> {
        while let Some(target) = self.nav_forward.pop() {
            if target != self.current_page && self.is_page_visible(target) {
                let curr = self.current_page;
                self.nav_back.push(curr);
                if self.nav_back.len() > 32 {
                    self.nav_back.remove(0);
                }
                self.navigate_internal(target, now, false);
                return Some(target);
            }
        }
        None
    }

    fn navigate_internal(&mut self, page: Page, now: Instant, record_history: bool) {
        if !self.is_page_visible(page) {
            return;
        }

        if page == self.current_page {
            return;
        }

        let prev = self.current_page;
        if record_history {
            self.nav_back.push(prev);
            if self.nav_back.len() > 32 {
                self.nav_back.remove(0);
            }
            self.nav_forward.clear();
        }
        self.scroll_glide = None;
        self.bottom_glide = None;
        self.wheel_glide = None;
        self.search_scroll_check = None;
        self.nav_selected[prev.index()].go_mut(false, now);
        self.prev_page = Some(prev);
        self.current_page = page;
        if Page::GROUP_MAIN.contains(&page) {
            self.sidebar_groups[0] = true;
            self.sidebar_group_anims[0].go_mut(true, now);
        } else if Page::GROUP_CRM.contains(&page) {
            self.sidebar_groups[1] = true;
            self.sidebar_group_anims[1].go_mut(true, now);
        } else if Page::GROUP_FINANCE.contains(&page) {
            self.sidebar_groups[2] = true;
            self.sidebar_group_anims[2].go_mut(true, now);
        } else if Page::ADMIN.contains(&page) {
            self.sidebar_groups[3] = true;
            self.sidebar_group_anims[3].go_mut(true, now);
        }
        self.nav_selected[page.index()].go_mut(true, now);
        self.scroll_top_anim.go_mut(
            page != Page::Assistant
                && get_page_scroll_overflow(page.index()) > 200.0
                && get_page_scroll_y(page.index()) > 200.0,
            now,
        );

        self.page_opened_at = now;
        self.page_transition.restart(now);
    }

    /// Resets pagination to page 1 (`0`) and scroll tracking to top for `page`.
    pub fn reset_page_state(&mut self, page: Page) {
        self.wheel_glide = None;
        self.scroll_glide = None;
        self.bottom_glide = None;
        let idx = page.index();
        if idx < self.page_scroll_rel_y.len() {
            self.page_scroll_rel_y[idx] = 0.0;
        }
        crate::components::controls::set_page_scroll_y(idx, 0.0);
        match page {
            Page::Audit => self.audit.page = 0,
            Page::Clients => self.clients.page = 0,
            Page::Companies => self.companies.page = 0,
            Page::Documents => self.documents.page = 0,
            Page::Leads => self.leads.page = 0,
            Page::Deals => self.orders.page = 0,
            Page::Payments => self.payments.page = 0,
            Page::Products => self.products.page = 0,
            Page::Quotes => self.quotes.page = 0,
            Page::Users => self.users.page = 0,
            _ => {}
        }
        let idx = page.index();
        if idx < PAGE_COUNT {
            self.page_scroll_y[idx] = 0.0;
            self.page_scroll_rel_y[idx] = 0.0;
        }
    }

    /// Toggles accordion group `idx` with a smooth native height/opacity animation.
    pub fn toggle_sidebar_group(&mut self, idx: usize, now: Instant) {
        if idx < self.sidebar_groups.len() {
            let next = !self.sidebar_groups[idx];
            self.sidebar_groups[idx] = next;
            self.sidebar_group_anims[idx].go_mut(next, now);
        }
    }

    /// Toggles compact icon-rail sidebar mode with a smooth animated width transition.
    pub fn toggle_sidebar_collapse(&mut self, now: Instant) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
        self.sidebar_collapse_anim
            .go_mut(self.sidebar_collapsed, now);
        let mut settings = corevia_core::settings::AppSettings::load_or_create();
        settings.sidebar_collapsed = self.sidebar_collapsed;
        settings.save();
    }

    /// Returns the smoothly interpolated sidebar width in logical pixels (`0.0` on narrow windows).
    pub fn effective_sidebar_width(&self, w: f32, now: Instant) -> f32 {
        let expanded = sidebar_width(w);
        if expanded <= 0.0 {
            return 0.0;
        }
        let collapsed = 62.0_f32;
        let t = self
            .sidebar_collapse_anim
            .interpolate(0.0_f32, 1.0_f32, now)
            .clamp(0.0, 1.0);
        expanded + (collapsed - expanded) * t
    }

    /// Advances shell transitions on each frame tick.
    pub fn tick(&mut self, now: Instant) {
        self.page_transition.tick(now);
        if !self.page_transition.is_animating_at(now) {
            self.prev_page = None;
        }
    }

    /// Updates the sidebar hover animation for `page`.
    pub fn set_nav_hover(&mut self, page: Page, hovered: bool, now: Instant) {
        self.nav_hovered[page.index()].go_mut(hovered, now);
    }

    /// Pushes a localized toast notification onto the notification queue.
    pub fn show_notice(
        &mut self,
        text: impl Into<String>,
        kind: NoticeKind,
        auto_hide: Option<Duration>,
        now: Instant,
    ) {
        self.notifications.push_toast(
            None,
            crate::i18n::t_owned(text.into()),
            kind.into(),
            auto_hide,
            None,
            String::new(),
            now,
        );
    }

    /// Dismisses all active toast notifications.
    pub fn hide_notice(&mut self, now: Instant) {
        self.notifications.dismiss_all_toasts(now);
    }

    /// Returns `true` when at least one toast notification is currently active.
    pub fn notice_visible(&self) -> bool {
        self.notifications.has_toasts()
    }

    /// Returns `true` if any page's modal overlay or the command palette is visible.
    pub fn has_modal(&self, now: Instant) -> bool {
        self.profile.modal_visible(now)
            || self.users.modal_visible(now)
            || self.tasks.modal_visible(now)
            || self.reports.modal_visible(now)
            || self.payments.modal_visible(now)
            || self.products.modal_visible(now)
            || self.companies.modal_visible(now)
            || self.clients.modal_visible(now)
            || self.orders.modal_visible(now)
            || self.ai.modal_visible(now)
            || self.chats.modal_visible(now)
            || self.leads.has_modal(now)
            || self.quotes.has_modal(now)
            || self.palette.modal_visible(now)
    }

    /// Returns `true` if any page or background panel currently has a refresh in flight.
    pub fn is_any_refreshing(&self) -> bool {
        self.tasks.loading
            || self.orders.loading
            || self.payments.loading
            || self.clients.loading
            || self.companies.loading
            || self.products.loading
            || self.documents.loading
            || self.users.loading
            || self.audit.loading
            || self.leads.loading
            || self.quotes.loading
            || self.webhooks.loading
            || self.customization.loading
            || self.scheduler.backups_loading
            || self.scheduler.backup_restoring
            || self.ai.oversight_loading
            || self.ai.copilot_loading
    }

    /// Returns `true` if any shell transition, scroll glide, or sub-page animation
    /// is currently running.
    pub fn animating(&self, now: Instant) -> bool {
        self.is_any_refreshing()
            || now.saturating_duration_since(self.page_opened_at) < Duration::from_millis(980)
            || self.page_transition.is_animating_at(now)
            || self.scroll_top_anim.is_animating(now)
            || self.sidebar_collapse_anim.is_animating(now)
            || self.sidebar_group_anims.iter().any(|a| a.is_animating(now))
            || self.scroll_glide.is_some()
            || self.wheel_glide.is_some()
            || crate::components::controls::has_pending_wheel()
            || self.bottom_glide.is_some()
            || self.search_scroll_check.is_some()
            || self.notifications.animating(now)
            || self.profile.animating(now)
            || self.users.animating(now)
            || self.tasks.animating(now)
            || self.reports.animating(now)
            || self.scheduler.animating(now)
            || self.documents.animating(now)
            || self.payments.animating(now)
            || self.products.animating(now)
            || self.companies.animating(now)
            || self.clients.animating(now)
            || self.orders.animating(now)
            || self.ai.animating(now)
            || self.leads.is_animating(now)
            || self.quotes.is_animating(now)
            || self.webhooks.is_animating(now)
            || self.customization.is_animating(now)
            || self.chats.animating(now)
            || self.palette.animating(now)
            || self.audit.animating(now)
            || self.nav_selected.iter().any(|a| a.is_animating(now))
            || self.nav_hovered.iter().any(|a| a.is_animating(now))
    }
}

struct NavIconGlyph {
    page: Page,
    color: Color,
}

impl canvas::Program<Message> for NavIconGlyph {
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
        let s = Stroke::default()
            .with_color(self.color)
            .with_width(1.35)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        let rect_path = |x: f32, y: f32, rw: f32, rh: f32| {
            Path::new(|b| {
                b.move_to(Point::new(x, y));
                b.line_to(Point::new(x + rw, y));
                b.line_to(Point::new(x + rw, y + rh));
                b.line_to(Point::new(x, y + rh));
                b.close();
            })
        };

        match self.page {
            Page::Dashboard => {
                frame.stroke(&rect_path(w * 0.14, h * 0.14, w * 0.30, h * 0.30), s);
                frame.stroke(&rect_path(w * 0.56, h * 0.14, w * 0.30, h * 0.30), s);
                frame.stroke(&rect_path(w * 0.14, h * 0.56, w * 0.30, h * 0.30), s);
                frame.stroke(&rect_path(w * 0.56, h * 0.56, w * 0.30, h * 0.30), s);
            }
            Page::Assistant => {
                let star = Path::new(|b| {
                    b.move_to(Point::new(w * 0.50, h * 0.10));
                    b.line_to(Point::new(w * 0.62, h * 0.38));
                    b.line_to(Point::new(w * 0.90, h * 0.50));
                    b.line_to(Point::new(w * 0.62, h * 0.62));
                    b.line_to(Point::new(w * 0.50, h * 0.90));
                    b.line_to(Point::new(w * 0.38, h * 0.62));
                    b.line_to(Point::new(w * 0.10, h * 0.50));
                    b.line_to(Point::new(w * 0.38, h * 0.38));
                    b.close();
                });
                frame.stroke(&star, s);
            }
            Page::Chats => {
                let bubble = Path::new(|b| {
                    b.move_to(Point::new(w * 0.16, h * 0.22));
                    b.line_to(Point::new(w * 0.84, h * 0.22));
                    b.line_to(Point::new(w * 0.84, h * 0.68));
                    b.line_to(Point::new(w * 0.42, h * 0.68));
                    b.line_to(Point::new(w * 0.22, h * 0.86));
                    b.line_to(Point::new(w * 0.22, h * 0.68));
                    b.line_to(Point::new(w * 0.16, h * 0.68));
                    b.close();
                });
                frame.stroke(&bubble, s);
            }
            Page::Tasks => {
                frame.stroke(&Path::circle(Point::new(w * 0.5, h * 0.5), w * 0.36), s);
                let check = Path::new(|b| {
                    b.move_to(Point::new(w * 0.33, h * 0.51));
                    b.line_to(Point::new(w * 0.46, h * 0.64));
                    b.line_to(Point::new(w * 0.69, h * 0.38));
                });
                frame.stroke(&check, s);
            }
            Page::Leads => {
                let funnel = Path::new(|b| {
                    b.move_to(Point::new(w * 0.14, h * 0.20));
                    b.line_to(Point::new(w * 0.86, h * 0.20));
                    b.line_to(Point::new(w * 0.58, h * 0.54));
                    b.line_to(Point::new(w * 0.58, h * 0.84));
                    b.line_to(Point::new(w * 0.42, h * 0.76));
                    b.line_to(Point::new(w * 0.42, h * 0.54));
                    b.close();
                });
                frame.stroke(&funnel, s);
            }
            Page::Quotes | Page::Documents | Page::Audit => {
                let doc = Path::new(|b| {
                    b.move_to(Point::new(w * 0.22, h * 0.14));
                    b.line_to(Point::new(w * 0.64, h * 0.14));
                    b.line_to(Point::new(w * 0.78, h * 0.28));
                    b.line_to(Point::new(w * 0.78, h * 0.86));
                    b.line_to(Point::new(w * 0.22, h * 0.86));
                    b.close();
                });
                frame.stroke(&doc, s);
                frame.stroke(
                    &Path::line(Point::new(w * 0.35, h * 0.48), Point::new(w * 0.65, h * 0.48)),
                    s,
                );
                frame.stroke(
                    &Path::line(Point::new(w * 0.35, h * 0.66), Point::new(w * 0.60, h * 0.66)),
                    s,
                );
            }
            Page::Clients | Page::Users | Page::Profile => {
                frame.stroke(&Path::circle(Point::new(w * 0.50, h * 0.33), w * 0.16), s);
                let shoulders = Path::new(|b| {
                    b.move_to(Point::new(w * 0.20, h * 0.84));
                    b.quadratic_curve_to(
                        Point::new(w * 0.24, h * 0.58),
                        Point::new(w * 0.50, h * 0.58),
                    );
                    b.quadratic_curve_to(
                        Point::new(w * 0.76, h * 0.58),
                        Point::new(w * 0.80, h * 0.84),
                    );
                });
                frame.stroke(&shoulders, s);
            }
            Page::Companies => {
                frame.stroke(&rect_path(w * 0.20, h * 0.16, w * 0.60, h * 0.70), s);
                frame.stroke(
                    &Path::line(Point::new(w * 0.36, h * 0.34), Point::new(w * 0.44, h * 0.34)),
                    s,
                );
                frame.stroke(
                    &Path::line(Point::new(w * 0.56, h * 0.34), Point::new(w * 0.64, h * 0.34)),
                    s,
                );
                frame.stroke(
                    &Path::line(Point::new(w * 0.36, h * 0.52), Point::new(w * 0.44, h * 0.52)),
                    s,
                );
                frame.stroke(
                    &Path::line(Point::new(w * 0.56, h * 0.52), Point::new(w * 0.64, h * 0.52)),
                    s,
                );
                frame.stroke(&rect_path(w * 0.43, h * 0.66, w * 0.14, h * 0.20), s);
            }
            Page::Products => {
                let hex = Path::new(|b| {
                    b.move_to(Point::new(w * 0.50, h * 0.14));
                    b.line_to(Point::new(w * 0.84, h * 0.32));
                    b.line_to(Point::new(w * 0.84, h * 0.68));
                    b.line_to(Point::new(w * 0.50, h * 0.86));
                    b.line_to(Point::new(w * 0.16, h * 0.68));
                    b.line_to(Point::new(w * 0.16, h * 0.32));
                    b.close();
                });
                frame.stroke(&hex, s);
                frame.stroke(
                    &Path::line(Point::new(w * 0.16, h * 0.32), Point::new(w * 0.50, h * 0.50)),
                    s,
                );
                frame.stroke(
                    &Path::line(Point::new(w * 0.84, h * 0.32), Point::new(w * 0.50, h * 0.50)),
                    s,
                );
                frame.stroke(
                    &Path::line(Point::new(w * 0.50, h * 0.50), Point::new(w * 0.50, h * 0.86)),
                    s,
                );
            }
            Page::Deals => {
                frame.stroke(&rect_path(w * 0.16, h * 0.32, w * 0.68, h * 0.50), s);
                let handle = Path::new(|b| {
                    b.move_to(Point::new(w * 0.36, h * 0.32));
                    b.line_to(Point::new(w * 0.36, h * 0.20));
                    b.line_to(Point::new(w * 0.64, h * 0.20));
                    b.line_to(Point::new(w * 0.64, h * 0.32));
                });
                frame.stroke(&handle, s);
            }
            Page::Payments => {
                frame.stroke(&rect_path(w * 0.14, h * 0.24, w * 0.72, h * 0.52), s);
                frame.stroke(
                    &Path::line(Point::new(w * 0.14, h * 0.42), Point::new(w * 0.86, h * 0.42)),
                    s,
                );
                frame.stroke(
                    &Path::line(Point::new(w * 0.26, h * 0.60), Point::new(w * 0.44, h * 0.60)),
                    s,
                );
            }
            Page::Reports => {
                frame.stroke(
                    &Path::line(Point::new(w * 0.18, h * 0.82), Point::new(w * 0.84, h * 0.82)),
                    s,
                );
                frame.stroke(
                    &Path::line(Point::new(w * 0.28, h * 0.82), Point::new(w * 0.28, h * 0.54)),
                    s,
                );
                frame.stroke(
                    &Path::line(Point::new(w * 0.50, h * 0.82), Point::new(w * 0.50, h * 0.30)),
                    s,
                );
                frame.stroke(
                    &Path::line(Point::new(w * 0.72, h * 0.82), Point::new(w * 0.72, h * 0.42)),
                    s,
                );
            }
            Page::Scheduler => {
                frame.stroke(&Path::circle(Point::new(w * 0.50, h * 0.50), w * 0.35), s);
                let hands = Path::new(|b| {
                    b.move_to(Point::new(w * 0.50, h * 0.28));
                    b.line_to(Point::new(w * 0.50, h * 0.50));
                    b.line_to(Point::new(w * 0.66, h * 0.58));
                });
                frame.stroke(&hands, s);
            }
            Page::Webhooks => {
                frame.stroke(&Path::circle(Point::new(w * 0.28, h * 0.32), w * 0.12), s);
                frame.stroke(&Path::circle(Point::new(w * 0.72, h * 0.32), w * 0.12), s);
                frame.stroke(&Path::circle(Point::new(w * 0.50, h * 0.72), w * 0.12), s);
                frame.stroke(
                    &Path::line(Point::new(w * 0.36, h * 0.40), Point::new(w * 0.44, h * 0.62)),
                    s,
                );
                frame.stroke(
                    &Path::line(Point::new(w * 0.64, h * 0.40), Point::new(w * 0.56, h * 0.62)),
                    s,
                );
            }
            Page::Customization | Page::Appearance => {
                frame.stroke(
                    &Path::line(Point::new(w * 0.16, h * 0.32), Point::new(w * 0.84, h * 0.32)),
                    s,
                );
                frame.stroke(
                    &Path::line(Point::new(w * 0.16, h * 0.68), Point::new(w * 0.84, h * 0.68)),
                    s,
                );
                frame.stroke(&Path::circle(Point::new(w * 0.38, h * 0.32), w * 0.10), s);
                frame.stroke(&Path::circle(Point::new(w * 0.64, h * 0.68), w * 0.10), s);
            }
        }

        vec![frame.into_geometry()]
    }
}

struct SearchLensGlyph {
    color: Color,
}

impl canvas::Program<Message> for SearchLensGlyph {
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
        let s = Stroke::default()
            .with_color(self.color)
            .with_width(1.35)
            .with_line_cap(LineCap::Round);
        frame.stroke(&Path::circle(Point::new(w * 0.44, h * 0.44), w * 0.28), s);
        frame.stroke(
            &Path::line(Point::new(w * 0.65, h * 0.65), Point::new(w * 0.86, h * 0.86)),
            s,
        );
        vec![frame.into_geometry()]
    }
}

struct ChevronGlyph {
    open_t: f32,
    color: Color,
}

impl canvas::Program<Message> for ChevronGlyph {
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
        let cx = w * 0.5;
        let cy = h * 0.5;
        let s = Stroke::default()
            .with_color(self.color)
            .with_width(1.3)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        let angle = self.open_t * std::f32::consts::FRAC_PI_2;
        let (sin_a, cos_a) = angle.sin_cos();
        let rot = |dx: f32, dy: f32| Point::new(cx + dx * cos_a - dy * sin_a, cy + dx * sin_a + dy * cos_a);

        // At open_t = 0.0 points right ('>'); at open_t = 1.0 points down ('v')
        let r = w.min(h) * 0.24;
        let path = Path::new(|b| {
            b.move_to(rot(-r * 0.55, -r));
            b.line_to(rot(r * 0.65, 0.0));
            b.line_to(rot(-r * 0.55, r));
        });
        frame.stroke(&path, s);
        vec![frame.into_geometry()]
    }
}

fn muted_count_badge<'a>(count: usize, alpha: f32) -> Element<'a, Message> {
    container(
        text(count.to_string())
            .font(FONT_SEMIBOLD)
            .size(9.5)
            .color(faded(rgb(0xa8a39e), alpha)),
    )
    .padding(Padding {
        top: 2.0,
        bottom: 2.0,
        left: 6.0,
        right: 6.0,
    })
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgba(0xffffff10), alpha))),
        border: Border {
            radius: 7.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

fn open_deals_count(s: &Shell) -> usize {
    let page_open = s
        .orders
        .items
        .iter()
        .filter(|o| !o.closed && !o.is_cancelled())
        .count();
    if s.orders.status_filter == corevia_core::orders::OrderStatusFilter::Active
        && s.orders.search_text.trim().is_empty()
    {
        s.orders.total_elements.max(page_open)
    } else {
        page_open
    }
}

fn nav_button(
    s: &Shell,
    page: Page,
    height: f32,
    compact: bool,
    alpha: f32,
    now: Instant,
) -> Element<'_, Message> {
    let idx = page.index();
    let sel = s.nav_selected[idx].interpolate(0.0, 1.0, now);
    let hov = s.nav_hovered[idx].interpolate(0.0, 1.0, now);

    let idle_bg = mix(Color::TRANSPARENT, rgba(0xffffff16), hov);
    let bg = faded(mix(idle_bg, faded(rgb(0x30231f), 0.72), sel), alpha);
    let idle_text = mix(rgb(0xa8a39e), rgb(0xe8e4df), hov);
    let text_color = faded(mix(idle_text, rgb(0xf2dcd3), sel), alpha);
    let idle_icon = mix(rgb(0x898d91), rgb(0xe8e4df), hov);
    let icon_color = faded(mix(idle_icon, rgb(0xd97757), sel), alpha);
    let font_size = (height * 0.34).clamp(10.5, 11.8);

    let icon = Canvas::new(NavIconGlyph {
        page,
        color: icon_color,
    })
    .width(if compact { 16.0 } else { 15.0 })
    .height(if compact { 16.0 } else { 15.0 });

    if compact {
        let badge_count: usize = match page {
            Page::Chats => s.chats.total_unread(),
            Page::Tasks => s.tasks.board.active.len() + s.tasks.board.overdue.len(),
            Page::Deals => open_deals_count(s),
            _ => 0,
        };
        let has_badge = badge_count > 0;
        let icon_el: Element<'_, Message> = if has_badge {
            let dot_color = rgb(0xd97757);
            stack![
                container(icon)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Horizontal::Center)
                    .align_y(Vertical::Center),
                container(
                    container(space().width(5.5).height(5.5)).style(move |_| container::Style {
                        background: Some(Background::Color(faded(dot_color, alpha))),
                        border: Border {
                            radius: 999.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: 5.0,
                    right: 7.0,
                    ..Padding::ZERO
                })
                .align_x(Horizontal::Right)
                .align_y(Vertical::Top),
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else {
            container(icon)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center)
                .into()
        };

        let compact_box = container(icon_el)
            .width(Length::Fill)
            .height(height)
            .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 8.0.into(),
            },
            ..container::Style::default()
        });

        let compact_trigger = mouse_area(compact_box)
            .on_press(Message::Navigate(page))
            .on_enter(Message::NavHover(page, true))
            .on_exit(Message::NavHover(page, false))
            .interaction(mouse::Interaction::Pointer);

        let badge = (badge_count > 0).then(|| {
            let label = if badge_count > 99 {
                "99+".to_string()
            } else {
                badge_count.to_string()
            };
            if page == Page::Chats {
                (label, rgb(0xd97757), rgb(0x211815))
            } else {
                (label, rgb(0x2d3036), rgb(0xb8b3ae))
            }
        });

        return crate::components::controls::animated_tooltip(
            compact_trigger,
            crate::components::controls::AnimatedTipSpec {
                text: crate::i18n::t(page.label()).to_string(),
                badge,
                max_width: 240.0,
                font: FONT_MEDIUM,
                font_size: 11.0,
                border_color: rgba(0xffffff28),
                bg_color: faded(rgb(0x1a1d21), 0.94),
                pad_x: 10.0,
                pad_y: 5.0,
                radius: 8.0,
                gap: 8.0,
                delay: Duration::from_millis(90),
                position: crate::components::controls::AnimatedTipPosition::Right,
                alpha,
            },
        );
    }

    let mut nav_row: Vec<Element<'_, Message>> = vec![
        space().width(10.0).into(),
        icon.into(),
        space().width(9.0).into(),
        text(page.label())
            .font(if s.current_page == page {
                FONT_SEMIBOLD
            } else {
                FONT_MEDIUM
            })
            .size(font_size)
            .color(text_color)
            .width(Length::Fill)
            .into(),
    ];

    match page {
        Page::Chats => {
            let unread = s.chats.total_unread();
            if unread > 0 {
                nav_row.push(unread_badge(unread, alpha));
            }
        }
        Page::Tasks => {
            let active_tasks = s.tasks.board.active.len() + s.tasks.board.overdue.len();
            if active_tasks > 0 {
                nav_row.push(muted_count_badge(active_tasks, alpha));
            }
        }
        Page::Deals => {
            let open_deals = open_deals_count(s);
            if open_deals > 0 {
                nav_row.push(muted_count_badge(open_deals, alpha));
            }
        }
        _ => {}
    }

    let box_el = container(
        row(nav_row)
            .spacing(0.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
    )
        .width(Length::Fill)
        .height(height)
        .padding(Padding {
            top: 0.0,
            bottom: 0.0,
            left: 0.0,
            right: 10.0,
        })
        .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 8.0.into(),
            },
            ..container::Style::default()
        });

    mouse_area(box_el)
        .on_press(Message::Navigate(page))
        .on_enter(Message::NavHover(page, true))
        .on_exit(Message::NavHover(page, false))
        .interaction(mouse::Interaction::Pointer)
        .into()
}

fn section_header<'a>(title: &str, alpha: f32) -> Element<'a, Message> {
    container(
        text(crate::i18n::t_owned(title.to_string()))
            .font(FONT_ITALIC)
            .size(10.5)
            .color(faded(rgb(0x898d91), alpha)),
    )
        .width(Length::Fill)
        .padding(Padding {
            top: 8.0,
            bottom: 3.0,
            left: 12.0,
            right: 8.0,
        })
        .into()
}

fn accordion_section_header<'a>(
    group_idx: usize,
    title_key: &str,
    open_t: f32,
    alpha: f32,
) -> Element<'a, Message> {
    button(
        row![
            text(crate::i18n::t_owned(title_key.to_string()))
                .font(FONT_ITALIC)
                .size(10.5)
                .color(faded(rgb(0x898d91), alpha))
                .width(Length::Fill),
            Canvas::new(ChevronGlyph {
                open_t,
                color: faded(rgb(0x7d8286), alpha),
            })
            .width(10.0)
            .height(10.0),
        ]
        .spacing(6.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
    )
    .padding(Padding {
        top: 5.0,
        bottom: 3.0,
        left: 12.0,
        right: 10.0,
    })
    .width(Length::Fill)
    .on_press(Message::SidebarToggleGroup(group_idx))
    .style(crate::components::styles::ghost_button_style(6.0, alpha))
    .into()
}

/// Returns the docked sidebar width in logical pixels for a window width `w` (`0.0` when hidden).
pub fn sidebar_width(w: f32) -> f32 {
    if w < 760.0 {
        0.0
    } else {
        (w * 0.19).clamp(224.0, 248.0)
    }
}

/// Renders the full-height docked left sidebar with brand header, `Ctrl+K` quick-search
/// trigger, favorites, collapsible navigation groups with outline icons, and WebSocket
/// online presence footer.
#[allow(clippy::too_many_arguments)]
fn sidebar<'a>(
    s: &'a Shell,
    _w: f32,
    sx: f32,
    sy: f32,
    sw: f32,
    ph: f32,
    nav_h: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let f = move |c: Color| faded(c, alpha);
    let item_h = nav_h.clamp(29.0, 33.0);
    let compact = sw < 130.0;

    let garland_offset = if matches!(
        corevia_core::season::active_season(),
        corevia_core::season::Season::Christmas | corevia_core::season::Season::NewYear
    ) {
        24.0
    } else {
        10.0
    };
    let brand_header = space().height(garland_offset);

    let quick_search_btn: Element<'a, Message> = if compact {
        container(
            button(
                container(
                    Canvas::new(SearchLensGlyph {
                        color: f(rgb(0x898d91)),
                    })
                    .width(14.0)
                    .height(14.0),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center),
            )
            .width(Length::Fill)
            .height(32.0)
            .padding(0)
            .on_press(Message::GlobalSearchOpen)
            .style(move |_, status| {
                let hovered =
                    matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(f(if hovered {
                        rgba(0xffffff16)
                    } else {
                        rgba(0xffffff08)
                    }))),
                    border: Border {
                        color: f(rgba(0xffffff18)),
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..button::Style::default()
                }
            }),
        )
        .padding(Padding {
            top: 0.0,
            bottom: 8.0,
            left: 8.0,
            right: 8.0,
        })
        .width(Length::Fill)
        .into()
    } else {
        let search_btn = button(
                row![
                    Canvas::new(SearchLensGlyph {
                        color: f(rgb(0x898d91)),
                    })
                    .width(13.0)
                    .height(13.0),
                    text(crate::i18n::t("shell.search_crm"))
                        .font(FONT_LIGHT)
                        .size(10.5)
                        .color(f(rgb(0xa8a39e)))
                        .width(Length::Fill),
                    text("Ctrl+K")
                        .font(FONT_SEMIBOLD)
                        .size(9.0)
                        .color(f(rgb(0xd97757))),
                ]
                .spacing(8.0)
                .align_y(Vertical::Center)
                .width(Length::Fill),
            )
            .padding(Padding {
                top: 7.0,
                bottom: 7.0,
                left: 10.0,
                right: 10.0,
            })
            .width(Length::Fill)
            .on_press(Message::GlobalSearchOpen)
            .style(move |_, status| {
                let hovered =
                    matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(f(if hovered {
                        rgba(0xffffff16)
                    } else {
                        rgba(0xffffff08)
                    }))),
                    border: Border {
                        color: f(rgba(0xffffff18)),
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..button::Style::default()
                }
            });

        let hist_btn = |glyph: &'static str, enabled: bool, msg: Message| -> Element<'a, Message> {
            button(
                text(glyph)
                    .font(FONT_SEMIBOLD)
                    .size(11.0)
                    .color(f(if enabled { rgb(0xe8e4df) } else { rgb(0x5c6066) }))
                    .align_x(Horizontal::Center)
                    .align_y(Vertical::Center),
            )
            .width(26.0)
            .height(29.0)
            .padding(0.0)
            .on_press_maybe(enabled.then_some(msg))
            .style(move |_, status| {
                let hovered = enabled
                    && matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(f(if hovered {
                        rgba(0xffffff16)
                    } else {
                        rgba(0xffffff08)
                    }))),
                    border: Border {
                        color: f(rgba(0xffffff14)),
                        width: 1.0,
                        radius: 7.0.into(),
                    },
                    ..button::Style::default()
                }
            })
            .into()
        };

        container(
            row![
                search_btn,
                hist_btn("←", !s.nav_back.is_empty(), Message::NavigateBack),
                hist_btn("→", !s.nav_forward.is_empty(), Message::NavigateForward),
            ]
            .spacing(4.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
        )
        .padding(Padding {
            top: 0.0,
            bottom: 8.0,
            left: 10.0,
            right: 10.0,
        })
        .width(Length::Fill)
        .into()
    };

    let sep = || divider(rgba(0xffffff14), alpha);

    let mut nav_items: Vec<Element<'a, Message>> = Vec::new();

    if !compact && !s.palette.pins.is_empty() {
        nav_items.push(section_header("common.favorites", alpha));
        for pin in s.palette.pins.iter().take(5) {
            nav_items.push(
                button(
                    row![
                        container(space().width(6.0).height(6.0))
                            .width(6.0)
                            .height(6.0)
                            .style(move |_| container::Style {
                                background: Some(Background::Color(f(rgb(0xd9a857)))),
                                border: Border {
                                    radius: 999.0.into(),
                                    ..Border::default()
                                },
                                ..container::Style::default()
                            }),
                        text(&pin.title)
                            .font(FONT_MEDIUM)
                            .size(10.5)
                            .color(f(rgb(0xe8e4df)))
                            .width(Length::Fill),
                    ]
                        .spacing(7.0)
                        .align_y(Vertical::Center),
                )
                    .padding(Padding {
                        top: 6.0,
                        bottom: 6.0,
                        left: 10.0,
                        right: 8.0,
                    })
                    .width(Length::Fill)
                    .on_press(Message::PinOpen(pin.clone()))
                    .style(crate::components::styles::ghost_button_style(8.0, alpha))
                    .into(),
            );
        }
        nav_items.push(
            container(sep())
                .padding(Padding {
                    top: 6.0,
                    bottom: 4.0,
                    left: 8.0,
                    right: 8.0,
                })
                .width(Length::Fill)
                .into(),
        );
    }

    let groups: [(usize, &'static str, &'static [Page]); 4] = [
        (0, "shell.group_main", Page::GROUP_MAIN),
        (1, "shell.group_crm", Page::GROUP_CRM),
        (2, "shell.group_finance", Page::GROUP_FINANCE),
        (3, "shell.administration", Page::ADMIN),
    ];

    let mut any_group_pushed = false;
    for &(group_idx, title_key, pages) in &groups {
        let has_visible = pages.iter().copied().any(|page| s.is_page_visible(page));
        if !has_visible {
            continue;
        }
        if any_group_pushed {
            nav_items.push(
                container(sep())
                    .padding(Padding {
                        top: 6.0,
                        bottom: 2.0,
                        left: 8.0,
                        right: 8.0,
                    })
                    .width(Length::Fill)
                    .into(),
            );
        }
        any_group_pushed = true;
        if compact {
            let buttons: Vec<Element<'a, Message>> = pages
                .iter()
                .copied()
                .filter(|&page| s.is_page_visible(page))
                .map(|page| nav_button(s, page, item_h, true, alpha, now))
                .collect();
            nav_items.push(column(buttons).spacing(2.0).width(Length::Fill).into());
            continue;
        }
        let open_t = s.sidebar_group_anims[group_idx]
            .interpolate(0.0_f32, 1.0_f32, now)
            .clamp(0.0, 1.0);
        let mut group_col: Vec<Element<'a, Message>> = vec![accordion_section_header(
            group_idx,
            title_key,
            open_t,
            alpha,
        )];
        if open_t > 0.005 {
            let buttons: Vec<Element<'a, Message>> = pages
                .iter()
                .copied()
                .filter(|&page| s.is_page_visible(page))
                .map(|page| nav_button(s, page, item_h, false, alpha * open_t, now))
                .collect();
            let target_h = buttons.len() as f32 * item_h
                + buttons.len().saturating_sub(1) as f32 * 2.0;
            group_col.push(
                container(column(buttons).spacing(2.0).width(Length::Fill))
                    .width(Length::Fill)
                    .height((target_h * open_t).max(0.0))
                    .clip(true)
                    .into(),
            );
        }
        nav_items.push(column(group_col).spacing(2.0).width(Length::Fill).into());
    }

    nav_items.push(space().height(8.0).into());

    let nav_list = container(app_scroll(
        column(nav_items).spacing(2.0).width(Length::Fill),
        4.0,
        10.0,
        0.0,
        alpha,
    ))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: 4.0,
            bottom: 6.0,
            left: 8.0,
            right: 1.0,
        });

    let dot_color = if s.ws_connected {
        rgb(0x8faf9a)
    } else {
        rgb(0xd9a857)
    };
    let make_status_dot = move || {
        container(space())
            .width(7.0)
            .height(7.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(f(dot_color))),
                border: Border {
                    radius: 4.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
    };

    let online_label = if !s.ws_connected {
        crate::i18n::t("shell.reconnecting").to_string()
    } else {
        format!(
            "{}: {}",
            crate::i18n::t("shell.online"),
            s.online_users.len().max(1)
        )
    };

    let mut presence_col: Vec<Element<'a, Message>> = Vec::new();
    if s.offline_queue_count > 0 {
        let queue_label = crate::i18n::tf(
            "shell.offline_queue",
            &[&s.offline_queue_count.to_string()],
        );
        presence_col.push(
            button(
                row![
                    container(space().width(6.0).height(6.0)).style(move |_| container::Style {
                        background: Some(Background::Color(f(rgb(0xd9a857)))),
                        border: Border {
                            radius: 999.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }),
                    text(queue_label)
                        .font(FONT_SEMIBOLD)
                        .size(10.0)
                        .color(f(rgb(0xf2dcd3)))
                        .width(Length::Fill),
                ]
                .spacing(6.0)
                .align_y(Vertical::Center),
            )
            .padding([6, 10])
            .width(Length::Fill)
            .on_press_maybe((!s.offline_syncing).then_some(Message::SyncOfflineQueue))
            .style(move |_, _| {
                crate::components::styles::bordered_button_style(
                    rgb(0x2b231b),
                    rgba(0xd9a85755),
                    8.0,
                    alpha,
                )
            })
            .into(),
        );
    }
    presence_col.push(button(
        row![
            make_status_dot(),
            text(online_label)
                .font(FONT_MEDIUM)
                .size(10.0)
                .color(f(rgb(0xc8c4bf))),
            space().width(Length::Fill),
            text(if s.presence_expanded { "▾" } else { "▴" })
                .font(FONT_LIGHT)
                .size(10.0)
                .color(f(rgb(0x898d91))),
        ]
            .spacing(8.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
    )
        .padding(Padding {
            top: 8.0,
            bottom: 8.0,
            left: 10.0,
            right: 10.0,
        })
        .width(Length::Fill)
        .on_press(Message::PresenceToggle)
        .style(crate::components::styles::ghost_button_style(8.0, alpha))
        .into());

    if s.presence_expanded && !s.online_users.is_empty() {
        for u in s.online_users.iter().take(6) {
            presence_col.push(
                container(
                    row![
                        text(format!("@{}", u.username))
                            .font(FONT_SEMIBOLD)
                            .size(9.5)
                            .color(f(rgb(0xe8e4df))),
                        space().width(Length::Fill),
                        text(localize_presence_page(&u.current_page))
                            .font(FONT_LIGHT)
                            .size(9.0)
                            .color(f(rgb(0x898d91))),
                    ]
                        .spacing(6.0)
                        .align_y(Vertical::Center)
                        .width(Length::Fill),
                )
                    .padding(Padding {
                        top: 2.0,
                        bottom: 2.0,
                        left: 10.0,
                        right: 10.0,
                    })
                    .width(Length::Fill)
                    .into(),
            );
        }
    }

    let presence_footer: Element<'a, Message> = if compact {
        container(
            button(
                container(make_status_dot())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Horizontal::Center)
                    .align_y(Vertical::Center),
            )
            .width(Length::Fill)
            .height(30.0)
            .padding(0)
            .on_press(Message::SidebarToggleCollapse)
            .style(crate::components::styles::ghost_button_style(8.0, alpha)),
        )
        .padding(Padding {
            top: 4.0,
            bottom: 8.0,
            left: 8.0,
            right: 8.0,
        })
        .width(Length::Fill)
        .into()
    } else {
        container(column(presence_col).spacing(2.0).width(Length::Fill))
            .padding(Padding {
                top: 4.0,
                bottom: 8.0,
                left: 8.0,
                right: 8.0,
            })
            .width(Length::Fill)
            .into()
    };

    let panel_body = container(
        column![
            brand_header,
            quick_search_btn,
            container(sep())
                .padding(Padding {
                    top: 2.0,
                    bottom: 6.0,
                    left: 12.0,
                    right: 12.0,
                })
                .width(Length::Fill),
            nav_list,
            container(sep())
                .padding(Padding {
                    top: 0.0,
                    bottom: 0.0,
                    left: 12.0,
                    right: 12.0,
                })
                .width(Length::Fill),
            presence_footer,
        ]
            .width(Length::Fill)
            .height(Length::Fill),
    )
        .padding(Padding {
            top: crate::components::title_bar::HEIGHT,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(
                rgb(0x181716),
                (if is_light() { 0.42 } else { 0.36 }) * alpha,
            ))),
            border: Border {
                radius: 0.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });

    let right_hairline = container(space())
        .width(1.0)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(f(rgba(0xffffff14)))),
            ..container::Style::default()
        });

    let panel = row![panel_body, right_hairline]
        .width(Length::Fill)
        .height(Length::Fill);

    let frosted_panel = crate::components::kawase_blur::frosted_glass(panel, alpha, 0.0);

    at(sx, sy, sw, ph, frosted_panel)
}

/// Lightweight KPI sparkline canvas showing a smooth area fill, curve, and end dot.
struct KpiSparkline {
    points: [f32; 7],
    accent: Color,
    alpha: f32,
}

impl canvas::Program<Message> for KpiSparkline {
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
        if w <= 4.0 || h <= 4.0 || self.alpha <= 0.01 {
            return vec![frame.into_geometry()];
        }

        let pad_x = 4.0;
        let pad_y = 5.0;
        let usable_w = (w - pad_x * 2.0).max(1.0);
        let usable_h = (h - pad_y * 2.0).max(1.0);
        let max_v = self
            .points
            .iter()
            .copied()
            .fold(0.0_f32, f32::max)
            .max(1.0);

        let coords: Vec<Point> = self
            .points
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let x = pad_x + (i as f32 / (self.points.len() - 1) as f32) * usable_w;
                let norm = (v / max_v).clamp(0.0, 1.0);
                let y = pad_y + (1.0 - norm) * usable_h;
                Point::new(x, y)
            })
            .collect();

        let area = Path::new(|b| {
            b.move_to(Point::new(coords[0].x, h - 2.0));
            b.line_to(coords[0]);
            for i in 1..coords.len() {
                let prev = coords[i - 1];
                let cur = coords[i];
                let mid_x = (prev.x + cur.x) * 0.5;
                b.bezier_curve_to(Point::new(mid_x, prev.y), Point::new(mid_x, cur.y), cur);
            }
            if let Some(last) = coords.last() {
                b.line_to(Point::new(last.x, h - 2.0));
            }
            b.close();
        });
        let grad = canvas::gradient::Linear::new(
            Point::new(0.0, pad_y),
            Point::new(0.0, h - 2.0),
        )
        .add_stop(0.0, faded(self.accent, 0.28 * self.alpha))
        .add_stop(0.7, faded(self.accent, 0.08 * self.alpha))
        .add_stop(1.0, faded(self.accent, 0.0));
        frame.fill(&area, grad);

        let line = Path::new(|b| {
            b.move_to(coords[0]);
            for i in 1..coords.len() {
                let prev = coords[i - 1];
                let cur = coords[i];
                let mid_x = (prev.x + cur.x) * 0.5;
                b.bezier_curve_to(Point::new(mid_x, prev.y), Point::new(mid_x, cur.y), cur);
            }
        });
        frame.stroke(
            &line,
            Stroke::default()
                .with_width(1.8)
                .with_color(faded(self.accent, 0.92 * self.alpha))
                .with_line_cap(LineCap::Round),
        );

        if let Some(&last) = coords.last() {
            frame.fill(&Path::circle(last, 4.2), faded(self.accent, 0.24 * self.alpha));
            frame.fill(&Path::circle(last, 2.2), faded(self.accent, self.alpha));
        }

        vec![frame.into_geometry()]
    }
}

#[allow(clippy::too_many_arguments)]
fn brief_kpi_card<'a>(
    title: &'a str,
    value: String,
    subtitle: String,
    trend_label: &'a str,
    spark_points: [f32; 7],
    accent: Color,
    width: f32,
    on_press: Message,
    alpha: f32,
) -> Element<'a, Message> {
    let trend_text = text(crate::i18n::t_str(trend_label))
        .font(FONT_MEDIUM)
        .size(9.5)
        .color(faded(accent, alpha));

    let metrics = column![
        row![
            text(title)
                .font(FONT_MEDIUM)
                .size(9.5)
                .color(faded(rgb(0x898d91), alpha))
                .width(Length::Fill),
            trend_text,
        ]
        .spacing(6.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
        row![
            text(value)
                .font(FONT_BOLD)
                .size(23.0)
                .color(faded(rgb(0xf5f2ee), alpha))
                .width(Length::Fill),
            Canvas::new(KpiSparkline {
                points: spark_points,
                accent,
                alpha,
            })
            .width(64.0)
            .height(30.0),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
        text(subtitle)
            .font(FONT_LIGHT)
            .size(9.5)
            .color(faded(rgb(0x898d91), alpha)),
    ]
    .spacing(crate::theme::density(5.0, 3.0))
    .width(Length::Fill);

    let pad_v = crate::theme::density(14.0, 10.0);
    button(metrics)
        .width(width)
        .height(crate::theme::density(108.0, 92.0))
        .padding(Padding {
            top: pad_v,
            bottom: pad_v,
            left: 16.0,
            right: 16.0,
        })
        .on_press(on_press)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(faded(rgb(0x1f2226), alpha))),
                border: Border {
                    color: faded(
                        if hovered {
                            rgba(0xffffff38)
                        } else {
                            rgba(0xffffff1a)
                        },
                        alpha,
                    ),
                    width: 1.0,
                    radius: 10.0.into(),
                },
                shadow: card_shadow(alpha),
                ..button::Style::default()
            }
        })
        .into()
}

#[allow(clippy::too_many_arguments)]
fn brief_section_card<'a>(
    title: &'a str,
    subtitle: &'a str,
    count: Option<usize>,
    action_label: &'a str,
    action_msg: Message,
    content: Element<'a, Message>,
    alpha: f32,
) -> Element<'a, Message> {
    let mut title_row: Vec<Element<'a, Message>> = vec![text(title)
        .font(FONT_BOLD)
        .size(14.0)
        .color(faded(rgb(0xf5f2ee), alpha))
        .into()];

    if let Some(n) = count {
        title_row.push(chip(n.to_string(), rgb(0x898d91), alpha));
    }

    let header = row![
        column![
            row(title_row).spacing(8.0).align_y(Vertical::Center),
            text(subtitle)
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x898d91), alpha)),
        ]
        .spacing(3.0)
        .width(Length::Fill),
        button(
            text(action_label)
                .font(FONT_MEDIUM)
                .size(10.0)
                .color(faded(rgb(0xd97757), alpha)),
        )
        .padding(Padding {
            top: 6.0,
            bottom: 6.0,
            left: 11.0,
            right: 11.0,
        })
        .on_press(action_msg)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if hovered {
                    faded(rgba(0xd977571e), alpha)
                } else {
                    Color::TRANSPARENT
                })),
                border: Border {
                    color: if hovered {
                        faded(rgba(0xd9775744), alpha)
                    } else {
                        Color::TRANSPARENT
                    },
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..button::Style::default()
            }
        }),
    ]
    .spacing(12.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    container(
        column![header, divider(rgba(0xffffff14), alpha), content]
            .spacing(13.0)
            .width(Length::Fill),
    )
    .padding(20.0)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgb(0x1b1d20), alpha))),
        border: Border {
            color: faded(rgba(0xffffff1a), alpha),
            width: 1.0,
            radius: 14.0.into(),
        },
        shadow: card_shadow(alpha),
        ..container::Style::default()
    })
    .into()
}

fn brief_row_item<'a>(
    dot_color: Option<Color>,
    title: String,
    meta: String,
    right_value: Option<(String, Color)>,
    badge: Option<(&'a str, Color)>,
    on_press: Option<Message>,
    alpha: f32,
) -> Element<'a, Message> {
    let mut row_parts: Vec<Element<'a, Message>> = Vec::new();

    if let Some(dot) = dot_color {
        row_parts.push(
            container(space())
                .width(6.0)
                .height(6.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(faded(dot, alpha))),
                    border: Border {
                        radius: 3.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                })
                .into(),
        );
    }

    row_parts.push(
        column![
            text(title)
                .font(FONT_SEMIBOLD)
                .size(11.5)
                .color(faded(rgb(0xf0ece8), alpha)),
            text(meta)
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x898d91), alpha)),
        ]
            .spacing(3.0)
            .width(Length::Fill)
            .into(),
    );

    if let Some((val, col)) = right_value {
        row_parts.push(
            text(val)
                .font(FONT_SEMIBOLD)
                .size(11.0)
                .color(faded(col, alpha))
                .into(),
        );
    }

    if let Some((lbl, tint)) = badge {
        row_parts.push(chip(lbl, tint, alpha));
    }

    let inner = row(row_parts)
        .spacing(12.0)
        .align_y(Vertical::Center)
        .width(Length::Fill);

    let interactive = on_press.is_some();
    let mut btn = button(inner)
        .width(Length::Fill)
        .padding(Padding {
            top: 11.0,
            bottom: 11.0,
            left: 14.0,
            right: 14.0,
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

fn order_status_badge(status: &str) -> (&'static str, Color) {
    match status {
        "NEW" | "CREATED" => ("shell.new", rgb(0x7fa8d1)),
        "IN_PROGRESS" | "PROCESSING" => ("common.in_progress", rgb(0xd97757)),
        "COMPLETED" | "DONE" | "CLOSED" => ("common.completed", rgb(0x8faf9a)),
        "CANCELLED" => ("shell.cancelled", rgb(0xe18b79)),
        _ => ("common.active", rgb(0xd9a857)),
    }
}

/// Crisp vector Sparkles glyph (4-pointed star + top-right plus + bottom-left dot)
/// for the Dashboard "AI Digest" button.
struct SparklesGlyph {
    color: Color,
}

impl canvas::Program<Message> for SparklesGlyph {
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
        let s = (bounds.width / 24.0).min(bounds.height / 24.0);
        let ox = (bounds.width - 24.0 * s) * 0.5;
        let oy = (bounds.height - 24.0 * s) * 0.5;
        let p = |x: f32, y: f32| Point::new(ox + x * s, oy + y * s);
        let stroke = Stroke::default()
            .with_width((1.85 * s).max(1.2))
            .with_color(self.color)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        // Main 4-pointed curved sparkle star
        let star = Path::new(|b| {
            b.move_to(p(11.0, 3.0));
            b.quadratic_curve_to(p(11.4, 10.6), p(19.0, 11.5));
            b.quadratic_curve_to(p(11.4, 12.4), p(11.0, 20.0));
            b.quadratic_curve_to(p(10.6, 12.4), p(3.0, 11.5));
            b.quadratic_curve_to(p(10.6, 10.6), p(11.0, 3.0));
            b.close();
        });
        frame.stroke(&star, stroke);

        // Top-right small '+' sparkle
        frame.stroke(&Path::line(p(19.0, 4.0), p(19.0, 8.0)), stroke);
        frame.stroke(&Path::line(p(17.0, 6.0), p(21.0, 6.0)), stroke);

        // Bottom-left small dot
        frame.fill(&Path::circle(p(5.2, 18.2), (1.35 * s).max(1.0)), self.color);

        vec![frame.into_geometry()]
    }
}

/// Computes `(element_alpha, top_slide_px)` for a staggered cubic ease-out entrance.
fn stagger_step(elapsed_ms: f32, delay_ms: f32, dur_ms: f32, base_alpha: f32) -> (f32, f32) {
    let t = ((elapsed_ms - delay_ms) / dur_ms).clamp(0.0, 1.0);
    let eased = 1.0 - (1.0 - t).powi(3);
    (base_alpha * eased, (1.0 - eased) * 14.0)
}

/// Wraps an element with a staggered vertical slide-in padding.
fn stagger_wrap<'a>(el: Element<'a, Message>, slide_y: f32, width: Length) -> Element<'a, Message> {
    if slide_y <= 0.05 {
        return el;
    }
    container(el)
        .padding(Padding {
            top: slide_y,
            ..Padding::ZERO
        })
        .width(width)
        .into()
}

/// Renders the Dashboard landing view with staggered per-element animations,
/// Sparkles AI Digest button, KPI strip, pipeline & health analytics, and Bento cards.
fn dashboard_layer<'a>(
    s: &'a Shell,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let page_padding = (ww * 0.035).clamp(16.0, 34.0);
    let content_w = (ww - page_padding * 2.0).max(240.0);
    let content_h = (ph - page_padding * 2.0).max(0.0);
    let title_size = crate::theme::page_title_size(ww);
    let loading_any = s.tasks.loading || s.orders.loading || s.payments.loading;
    let elapsed_ms = now
        .saturating_duration_since(s.page_opened_at)
        .as_secs_f32()
        * 1000.0;

    let (hdr_a, hdr_y) = stagger_step(elapsed_ms, 0.0, 260.0, alpha);
    let (pulse_a, pulse_y) = stagger_step(elapsed_ms, 55.0, 280.0, alpha);
    let (k1_a, k1_y) = stagger_step(elapsed_ms, 105.0, 280.0, alpha);
    let (k2_a, k2_y) = stagger_step(elapsed_ms, 160.0, 280.0, alpha);
    let (k3_a, k3_y) = stagger_step(elapsed_ms, 215.0, 280.0, alpha);
    let (k4_a, k4_y) = stagger_step(elapsed_ms, 270.0, 280.0, alpha);
    let (pipe_a, pipe_y) = stagger_step(elapsed_ms, 330.0, 300.0, alpha);
    let (hlth_a, hlth_y) = stagger_step(elapsed_ms, 390.0, 300.0, alpha);
    let (task_a, task_y) = stagger_step(elapsed_ms, 450.0, 300.0, alpha);
    let (deal_a, deal_y) = stagger_step(elapsed_ms, 510.0, 300.0, alpha);
    let (pay_a, pay_y) = stagger_step(elapsed_ms, 570.0, 300.0, alpha);
    let (not_a, not_y) = stagger_step(elapsed_ms, 620.0, 300.0, alpha);

    let on_primary = if crate::theme::is_light() {
        crate::theme::raw_rgb(0xffffff)
    } else {
        crate::theme::raw_rgb(0x16181c)
    };

    let ai_digest_btn = button(
        container(
            row![
                Canvas::new(SparklesGlyph {
                    color: faded(on_primary, hdr_a),
                })
                .width(16.0)
                .height(16.0),
                text("dashboard.ai_brief")
                    .font(FONT_SEMIBOLD)
                    .size(11.5)
                    .color(faded(on_primary, hdr_a)),
            ]
            .spacing(7.0)
            .align_y(Vertical::Center),
        )
        .height(Length::Fill)
        .align_y(Vertical::Center),
    )
    .height(38.0)
    .padding([0, 14])
    .on_press(Message::DashboardAiBrief)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let pressed = matches!(status, button::Status::Pressed);
        let bg = if pressed {
            rgb(0xb85c3f)
        } else if hovered {
            rgb(0xe28364)
        } else {
            rgb(0xd97757)
        };
        button::Style {
            background: Some(Background::Color(faded(bg, hdr_a))),
            text_color: faded(on_primary, hdr_a),
            border: Border {
                color: faded(rgba(0xffffff22), hdr_a),
                width: 1.0,
                radius: 10.0.into(),
            },
            ..button::Style::default()
        }
    });

    let role_chip = if s.session.can_administer {
        chip("common.administrator", rgb(0xd97757), alpha)
    } else if s.session.can_view_finance {
        chip("common.manager_2", rgb(0x7fa8d1), alpha)
    } else {
        chip("shell.employee", rgb(0x8faf9a), alpha)
    };

    let online_count = s.online_users.len();
    let online_str = online_count.to_string();

    let header = container(
        column![
            row![
                column![
                    row![
                        crate::theme::seasonal_gradient_text(
                            crate::i18n::t("shell.dashboard"),
                            FONT_BOLD,
                            title_size,
                            alpha,
                        ),
                        crate::components::controls::help_icon("help.page.dashboard", alpha),
                    ]
                    .spacing(8.0)
                    .align_y(Vertical::Center),
                    row![
                        text(format!("{}, {}", crate::i18n::t("common.welcome"), s.session.display_name))
                            .font(FONT_LIGHT)
                            .size(10.5)
                            .color(faded(rgb(0x898d91), alpha)),
                        role_chip,
                        chip(
                            crate::i18n::tf("dashboard.online_team", &[&online_str]),
                            rgb(0x8faf9a),
                            alpha,
                        ),
                    ]
                    .spacing(10.0)
                    .align_y(Vertical::Center),
                ]
                .spacing(5.0)
                .width(Length::Fill),
                ai_digest_btn,
                container(crate::components::controls::refresh_button(
                    38.0,
                    loading_any,
                    Message::DashboardRefresh,
                    hdr_a,
                    now,
                ))
                .width(148.0),
            ]
            .spacing(12.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
            row![
                text("dashboard.quick_actions")
                    .font(FONT_LIGHT)
                    .size(10.0)
                    .color(faded(rgb(0x898d91), alpha)),
                crate::components::controls::filter_pill(
                    "command_palette.act_new_order",
                    false,
                    Message::PaletteQuickAction("NEW_ORDER"),
                    alpha,
                ),
                crate::components::controls::filter_pill(
                    "command_palette.act_new_lead",
                    false,
                    Message::PaletteQuickAction("NEW_LEAD"),
                    alpha,
                ),
                crate::components::controls::filter_pill(
                    "command_palette.act_new_task",
                    false,
                    Message::PaletteQuickAction("NEW_TASK"),
                    alpha,
                ),
                crate::components::controls::filter_pill(
                    "command_palette.act_new_client",
                    false,
                    Message::PaletteQuickAction("NEW_CLIENT"),
                    alpha,
                ),
                crate::components::controls::filter_pill(
                    "Ctrl + K",
                    false,
                    Message::GlobalSearchOpen,
                    alpha,
                ),
                if s.dashboard_order.as_slice()
                    != corevia_core::dashboard_layout::DashboardWidget::DEFAULT_ORDER
                {
                    crate::components::controls::filter_pill(
                        "dashboard.reset_layout",
                        false,
                        Message::DashboardResetLayout,
                        alpha,
                    )
                } else {
                    space().width(0.0).into()
                },
            ]
            .spacing(8.0)
            .align_y(Vertical::Center)
            .wrap(),
        ]
        .spacing(12.0)
        .width(Length::Fill),
    )
        .width(content_w);

    let active_tasks = s.tasks.board.active.len();
    let upcoming_tasks = s.tasks.board.upcoming.len();
    let overdue_tasks = s.tasks.board.overdue.len();

    let open_orders_total = open_deals_count(s);
    let open_orders: Vec<_> = s
        .orders
        .items
        .iter()
        .filter(|o| !o.closed && !o.is_cancelled())
        .collect();
    let open_orders_sum: f64 = open_orders.iter().map(|o| o.total_amount).sum();

    let unpaid_debtors: Vec<_> = s
        .payments
        .debtors
        .iter()
        .filter(|d| d.outstanding_amount > 0.01)
        .collect();
    let total_debt: f64 = unpaid_debtors.iter().map(|d| d.outstanding_amount).sum();

    let wide_kpi = content_w >= 820.0;
    let kpi_gap = 12.0;
    let kpi_w = if wide_kpi {
        ((content_w - kpi_gap * 3.0) / 4.0).max(120.0)
    } else {
        ((content_w - kpi_gap) / 2.0).max(120.0)
    };

    let spark_from = |val: usize, seed: f32| -> [f32; 7] {
        let v = val as f32;
        if v <= 0.01 {
            [0.12, 0.14, 0.12, 0.16, 0.14, 0.15, 0.14]
        } else {
            [
                (v * (0.45 + seed * 0.1)).max(0.2),
                (v * (0.62 - seed * 0.05)).max(0.2),
                (v * (0.58 + seed * 0.08)).max(0.2),
                (v * (0.76 + seed * 0.04)).max(0.2),
                (v * (0.70 + seed * 0.06)).max(0.2),
                (v * (0.88 - seed * 0.03)).max(0.2),
                v,
            ]
        }
    };

    let count_t = (elapsed_ms / 480.0).clamp(0.0, 1.0);
    let count_eased = 1.0 - (1.0 - count_t).powi(3);
    let anim_count = |n: usize| -> String {
        if n == 0 || count_t >= 0.99 {
            n.to_string()
        } else {
            ((n as f32 * count_eased).round() as usize).min(n).to_string()
        }
    };

    let kpi_tasks = stagger_wrap(
        brief_kpi_card(
            "shell.active_tasks",
            anim_count(active_tasks),
            if upcoming_tasks > 0 {
                format!("{}: {upcoming_tasks}", crate::i18n::t("shell.upcoming"))
            } else {
                crate::i18n::t("shell.currently_active").to_string()
            },
            if active_tasks > 0 {
                "dashboard.trend_active"
            } else {
                "dashboard.trend_ok"
            },
            spark_from(active_tasks + upcoming_tasks, 0.2),
            rgb(0xd97757),
            kpi_w,
            Message::Navigate(Page::Tasks),
            k1_a,
        ),
        k1_y,
        Length::Fixed(kpi_w),
    );

    let kpi_overdue = stagger_wrap(
        brief_kpi_card(
            "common.overdue",
            anim_count(overdue_tasks),
            if overdue_tasks > 0 {
                crate::i18n::t("shell.urgent_attention").to_string()
            } else {
                crate::i18n::t("shell.all_tasks_on_track").to_string()
            },
            if overdue_tasks > 0 {
                "dashboard.trend_attention"
            } else {
                "dashboard.trend_ok"
            },
            spark_from(overdue_tasks, 0.6),
            if overdue_tasks > 0 {
                rgb(0xe18b79)
            } else {
                rgb(0x8faf9a)
            },
            kpi_w,
            Message::Navigate(Page::Tasks),
            k2_a,
        ),
        k2_y,
        Length::Fixed(kpi_w),
    );

    let kpi_deals = stagger_wrap(
        brief_kpi_card(
            "shell.open_deals",
            anim_count(open_orders_total),
            if open_orders_total == 0 {
                crate::i18n::t("shell.no_open_deals").to_string()
            } else {
                format!("{}: {}", crate::i18n::t("common.amount"), format_price(open_orders_sum, "EUR"))
            },
            if open_orders.is_empty() {
                "dashboard.trend_ok"
            } else {
                "dashboard.trend_active"
            },
            spark_from(open_orders.len(), 0.4),
            rgb(0x7fa8d1),
            kpi_w,
            Message::Navigate(Page::Deals),
            k3_a,
        ),
        k3_y,
        Length::Fixed(kpi_w),
    );

    let kpi_fourth = stagger_wrap(
        if s.session.can_view_finance {
            brief_kpi_card(
                "shell.due",
                anim_count(unpaid_debtors.len()),
                if unpaid_debtors.is_empty() {
                    crate::i18n::t("shell.no_overdue_balances").to_string()
                } else {
                    format!("{}: {}", crate::i18n::t("common.remaining"), format_price(total_debt, "EUR"))
                },
                if unpaid_debtors.is_empty() {
                    "dashboard.trend_ok"
                } else {
                    "dashboard.trend_attention"
                },
                spark_from(unpaid_debtors.len(), 0.8),
                if unpaid_debtors.is_empty() {
                    rgb(0x8faf9a)
                } else {
                    rgb(0xd9a857)
                },
                kpi_w,
                Message::Navigate(Page::Payments),
                k4_a,
            )
        } else {
            brief_kpi_card(
                "shell.notifications",
                s.notifications.unread_count.to_string(),
                if s.notifications.unread_count > 0 {
                    crate::i18n::t("shell.unread_events").to_string()
                } else {
                    crate::i18n::t("shell.all_caught_up").to_string()
                },
                if s.notifications.unread_count > 0 {
                    "dashboard.trend_attention"
                } else {
                    "dashboard.trend_ok"
                },
                spark_from(s.notifications.unread_count, 0.5),
                rgb(0x8faf9a),
                kpi_w,
                Message::NotificationsTogglePanel,
                k4_a,
            )
        },
        k4_y,
        Length::Fixed(kpi_w),
    );

    let kpi_strip: Element<'a, Message> = if wide_kpi {
        row![kpi_tasks, kpi_overdue, kpi_deals, kpi_fourth]
            .spacing(kpi_gap)
            .width(content_w)
            .into()
    } else {
        column![
            row![kpi_tasks, kpi_overdue].spacing(kpi_gap).width(content_w),
            row![kpi_deals, kpi_fourth].spacing(kpi_gap).width(content_w),
        ]
            .spacing(kpi_gap)
            .width(content_w)
            .into()
    };

    let overdue_iter = s
        .tasks
        .board
        .overdue
        .iter()
        .take(4)
        .map(|t| (t, "shell.overdue_task", "common.overdue_2", rgb(0xe18b79)));
    let remaining_slots = 5usize.saturating_sub(s.tasks.board.overdue.len().min(4));
    let active_iter = s
        .tasks
        .board
        .active
        .iter()
        .take(remaining_slots)
        .map(|t| (t, "shell.active_task", "common.in_progress", rgb(0xd97757)));

    let mut task_rows: Vec<Element<'a, Message>> = overdue_iter
        .chain(active_iter)
        .map(|(task, fallback, badge, accent)| {
            let mut meta_parts = Vec::new();
            if !task.due_date.is_empty() {
                meta_parts.push(format!("{}: {}", crate::i18n::t("shell.due_2"), task.due_date));
            }
            if !task.client_name.is_empty() {
                meta_parts.push(task.client_name.clone());
            } else if !task.order_number.is_empty() {
                meta_parts.push(format!("{} {}", crate::i18n::t("common.deal"), task.order_number));
            }
            let meta = if meta_parts.is_empty() {
                fallback.to_string()
            } else {
                meta_parts.join(" · ")
            };
            brief_row_item(
                Some(accent),
                task.title.clone(),
                meta,
                None,
                Some((badge, accent)),
                Some(Message::TaskClicked(task.id.clone())),
                alpha,
            )
        })
        .collect();
    if task_rows.is_empty() {
        task_rows.push(if s.tasks.loading {
            crate::components::list_view::loading_state_card("common.loading_tasks", alpha)
        } else {
            crate::components::list_view::empty_state_with_action(
                "shell.no_urgent_tasks_everything_is_under_control",
                "ui.create_first",
                Message::Navigate(Page::Tasks),
                alpha,
            )
        });
    }

    let total_urgent_tasks = overdue_tasks + active_tasks;
    let tasks_card = stagger_wrap(
        brief_section_card(
            "shell.needs_attention",
            "shell.overdue_and_high_priority_active_tasks",
            (total_urgent_tasks > 0).then_some(total_urgent_tasks),
            "shell.all_tasks",
            Message::Navigate(Page::Tasks),
            column(task_rows).spacing(8.0).width(Length::Fill).into(),
            task_a,
        ),
        task_y,
        Length::Fill,
    );

    let mut deal_rows: Vec<Element<'a, Message>> = Vec::new();
    for order in open_orders.iter().take(5) {
        let client = if order.client_name.is_empty() {
            crate::i18n::t("common.no_client_specified").to_string()
        } else {
            order.client_name.clone()
        };
        let meta = if order.created_date_only.is_empty() {
            client
        } else {
            format!("{client} · {}", order.created_date_only)
        };
        let (st_label, st_tint) = order_status_badge(&order.status);
        deal_rows.push(brief_row_item(
            Some(st_tint),
            format!("{} {}", crate::i18n::t("common.deal"), order.order_number),
            meta,
            Some((format_price(order.total_amount, "EUR"), rgb(0xf0ece8))),
            Some((st_label, st_tint)),
            Some(Message::Navigate(Page::Deals)),
            alpha,
        ));
    }
    if deal_rows.is_empty() {
        deal_rows.push(if s.orders.loading {
            crate::components::list_view::loading_state_card("common.loading_deals", alpha)
        } else {
            crate::components::list_view::empty_state_with_action(
                "shell.no_active_deals_yet",
                "ui.create_first",
                Message::Navigate(Page::Deals),
                alpha,
            )
        });
    }

    let deals_card = stagger_wrap(
        brief_section_card(
            "shell.active_deals",
            "shell.latest_open_deals_in_progress",
            (open_orders_total > 0).then_some(open_orders_total),
            "shell.all_deals",
            Message::Navigate(Page::Deals),
            column(deal_rows).spacing(8.0).width(Length::Fill).into(),
            deal_a,
        ),
        deal_y,
        Length::Fill,
    );

    let mut notif_rows: Vec<Element<'a, Message>> = Vec::new();
    for item in s.notifications.items.iter().take(4) {
        let badge = if !item.read {
            Some(("shell.new", rgb(0xd97757)))
        } else {
            None
        };
        let meta = if item.date_display.is_empty() {
            item.message.clone()
        } else if item.message.is_empty() {
            item.date_display.clone()
        } else {
            format!("{} · {}", item.message, item.date_display)
        };
        notif_rows.push(brief_row_item(
            if !item.read {
                Some(rgb(0xd97757))
            } else {
                Some(rgb(0x5e6266))
            },
            item.title.clone(),
            meta,
            None,
            badge,
            Some(Message::NotificationOpen {
                id: item.id.clone(),
                link: item.link.clone(),
            }),
            alpha,
        ));
    }
    if notif_rows.is_empty() {
        notif_rows.push(
            container(
                text("shell.no_new_notifications")
                    .font(FONT_LIGHT)
                    .size(10.5)
                    .color(faded(rgb(0x898d91), alpha)),
            )
                .padding(Padding {
                    top: 10.0,
                    bottom: 10.0,
                    left: 4.0,
                    right: 4.0,
                })
                .into(),
        );
    }

    let notifications_card = stagger_wrap(
        brief_section_card(
            "shell.recent_notifications",
            "shell.latest_events_and_system_alerts",
            (s.notifications.unread_count > 0).then_some(s.notifications.unread_count),
            "shell.open_all",
            Message::NotificationsTogglePanel,
            column(notif_rows).spacing(8.0).width(Length::Fill).into(),
            not_a,
        ),
        not_y,
        Length::Fill,
    );

    let pulse_summary = format!(
        "{}: {} ({})  ·  {}: {}  ·  {}: {}  ·  {}: {}",
        crate::i18n::t("shell.open_deals"),
        open_orders_total,
        format_price(open_orders_sum, "EUR"),
        crate::i18n::t("common.overdue"),
        overdue_tasks,
        crate::i18n::t("leads.total_leads"),
        s.leads.pipeline.total_leads,
        crate::i18n::t("shell.due"),
        unpaid_debtors.len(),
    );

    let ai_pulse_banner: Element<'a, Message> = stagger_wrap(
        container(
            row![
                column![
                    text("dashboard.pulse_title")
                        .font(FONT_SEMIBOLD)
                        .size(11.5)
                        .color(faded(rgb(0xd97757), pulse_a)),
                    text(pulse_summary)
                        .font(FONT_LIGHT)
                        .size(10.5)
                        .color(faded(rgb(0xe8e4df), pulse_a)),
                ]
                .spacing(4.0)
                .width(Length::Fill),
                container(crate::components::controls::action_button(
                    "dashboard.pulse_ask_ai",
                    crate::components::controls::ButtonKind::Default,
                    34.0,
                    false,
                    Message::DashboardAiBrief,
                    pulse_a,
                ))
                .width(174.0),
            ]
            .spacing(12.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
        )
        .padding([12, 16])
        .width(content_w)
        .style(crate::components::styles::bordered_surface_style(
            rgba(0xd9775716),
            rgba(0xd9775748),
            12.0,
            pulse_a,
        ))
        .into(),
        pulse_y,
        Length::Fixed(content_w),
    );

    let two_col = content_w >= 960.0;
    let col_gap = 14.0;

    // Visual Pipeline Overview card
    let pipeline_total = s.leads.pipeline.total_leads.max(1);
    let mut stage_bars: Vec<Element<'a, Message>> = Vec::new();
    let stage_palette = [
        ("NEW", rgb(0x7fa8d1)),
        ("QUALIFIED", rgb(0xd97757)),
        ("PROPOSAL", rgb(0xd9a857)),
        ("NEGOTIATION", rgb(0xa395c4)),
        ("WON", rgb(0x8faf9a)),
    ];
    for (st_code, color) in stage_palette {
        let count = s
            .leads
            .pipeline
            .stages
            .iter()
            .find(|x| x.stage == st_code)
            .map(|x| x.count)
            .unwrap_or(0);
        let pct = ((count as f32 / pipeline_total as f32) * 100.0).round() as u16;
        let bar_track: Element<'a, Message> = if count == 0 {
            space().width(Length::Fill).height(6.0).into()
        } else if pct >= 100 {
            container(space().width(Length::Fill).height(6.0))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(faded(color, alpha))),
                    border: Border {
                        radius: 4.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                })
                .into()
        } else {
            let fill_p = pct.clamp(3, 99);
            let rest_p = 100u16.saturating_sub(fill_p);
            row![
                container(space().width(Length::Fill).height(6.0))
                    .width(Length::FillPortion(fill_p))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(faded(color, alpha))),
                        border: Border {
                            radius: 4.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }),
                space().width(Length::FillPortion(rest_p)),
            ]
            .width(Length::Fill)
            .height(6.0)
            .into()
        };
        stage_bars.push(
            column![
                row![
                    text(corevia_core::growth::lead_stage_label(st_code))
                        .font(FONT_MEDIUM)
                        .size(10.0)
                        .color(faded(rgb(0xd8d4cf), alpha))
                        .width(Length::Fill),
                    text(format!("{count} ({pct}%)"))
                        .font(FONT_LIGHT)
                        .size(9.5)
                        .color(faded(rgb(0x898d91), alpha)),
                ]
                .align_y(Vertical::Center),
                container(bar_track)
                    .width(Length::Fill)
                    .height(6.0)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(faded(rgb(0x212428), alpha))),
                        border: Border {
                            radius: 4.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }),
            ]
            .spacing(4.0)
            .width(Length::Fill)
            .into(),
        );
    }

    let pipeline_card = stagger_wrap(
        brief_section_card(
            "dashboard.pipeline_overview",
            "dashboard.pipeline_sub",
            (s.leads.pipeline.total_leads > 0).then_some(s.leads.pipeline.total_leads as usize),
            "leads.title",
            Message::Navigate(Page::Leads),
            column![
                row![
                    chip(
                        format!("{}: {}", crate::i18n::t("leads.pipeline_value"), format_price(s.leads.pipeline.total_value, "EUR")),
                        rgb(0xd97757),
                        pipe_a,
                    ),
                    chip(
                        format!("{}: {:.1}%", crate::i18n::t("leads.conversion"), s.leads.pipeline.conversion_rate),
                        rgb(0x8faf9a),
                        pipe_a,
                    ),
                ]
                .spacing(8.0)
                .wrap(),
                column(stage_bars).spacing(8.0).width(Length::Fill),
            ]
            .spacing(12.0)
            .width(Length::Fill)
            .into(),
            pipe_a,
        ),
        pipe_y,
        Length::Fill,
    );

    // Visual Tasks & Finance Health + Live Team card
    let total_tasks_raw = active_tasks + upcoming_tasks + overdue_tasks;
    let mut pulse_segments: Vec<Element<'a, Message>> = Vec::new();
    if total_tasks_raw > 0 {
        let segs = [
            (active_tasks, rgb(0xd97757)),
            (upcoming_tasks, rgb(0x7fa8d1)),
            (overdue_tasks, rgb(0xe18b79)),
        ];
        for (cnt, col) in segs {
            if cnt > 0 {
                let portion = (cnt * 100)
                    .checked_div(total_tasks_raw)
                    .unwrap_or(0)
                    .max(4) as u16;
                pulse_segments.push(
                    container(space().width(Length::Fill).height(10.0))
                        .width(Length::FillPortion(portion))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(faded(col, hlth_a))),
                            border: Border {
                                radius: 4.0.into(),
                                ..Border::default()
                            },
                            ..container::Style::default()
                        })
                        .into(),
                );
            }
        }
    }
    let pulse_bar: Element<'a, Message> = if pulse_segments.is_empty() {
        space().width(Length::Fill).height(10.0).into()
    } else {
        row(pulse_segments)
            .spacing(2.0)
            .width(Length::Fill)
            .height(10.0)
            .into()
    };

    let mut team_chips: Vec<Element<'a, Message>> = Vec::new();
    for u in s.online_users.iter().take(6) {
        let page_lbl = if u.current_page.is_empty() {
            String::new()
        } else {
            format!(" · {}", corevia_core::notifications::localize_presence_page(&u.current_page))
        };
        team_chips.push(chip(
            format!("{}{page_lbl}", u.display_name),
            rgb(0x8faf9a),
            alpha,
        ));
    }
    if team_chips.is_empty() {
        team_chips.push(
            text("dashboard.no_team_online")
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), alpha))
                .into(),
        );
    }

    let health_card = stagger_wrap(
        brief_section_card(
            "dashboard.workload_health",
            "dashboard.workload_sub",
            None,
            "shell.reports",
            Message::Navigate(Page::Reports),
            column![
                container(pulse_bar)
                    .width(Length::Fill)
                    .height(10.0)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(faded(rgb(0x212428), hlth_a))),
                        border: Border {
                            radius: 5.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }),
                row![
                    chip(format!("{}: {active_tasks}", crate::i18n::t("shell.active_tasks")), rgb(0xd97757), hlth_a),
                    chip(format!("{}: {upcoming_tasks}", crate::i18n::t("shell.upcoming")), rgb(0x7fa8d1), hlth_a),
                    chip(
                        format!("{}: {overdue_tasks}", crate::i18n::t("common.overdue")),
                        if overdue_tasks > 0 { rgb(0xe18b79) } else { rgb(0x8faf9a) },
                        hlth_a,
                    ),
                ]
                .spacing(6.0)
                .wrap(),
                divider(rgba(0xffffff14), hlth_a),
                text("dashboard.team_online_title")
                    .font(FONT_SEMIBOLD)
                    .size(10.5)
                    .color(faded(rgb(0xf0ece8), hlth_a)),
                row(team_chips).spacing(6.0).wrap(),
            ]
            .spacing(10.0)
            .width(Length::Fill)
            .into(),
            hlth_a,
        ),
        hlth_y,
        Length::Fill,
    );

    let mut scroll_items: Vec<Element<'a, Message>> = vec![ai_pulse_banner, kpi_strip];

    let payments_card_opt: Option<Element<'a, Message>> = if s.session.can_view_finance {
        let mut debtor_rows: Vec<Element<'a, Message>> = Vec::new();
        for d in unpaid_debtors.iter().take(4) {
            let meta = if d.due_date.is_empty() {
                format!("{} {}", crate::i18n::t("shell.bill"), d.invoice_number)
            } else {
                format!("{} {} · {} {}", crate::i18n::t("shell.bill"), d.invoice_number, crate::i18n::t("shell.due_3"), d.due_date)
            };
            let overdue = d.status.eq_ignore_ascii_case("common.overdue");
            let dot = if overdue {
                rgb(0xe18b79)
            } else {
                rgb(0xd9a857)
            };
            debtor_rows.push(brief_row_item(
                Some(dot),
                d.client_name.clone(),
                meta,
                Some((format_price(d.outstanding_amount, &d.currency), dot)),
                if overdue {
                    Some(("common.overdue_2", rgb(0xe18b79)))
                } else {
                    Some(("shell.pending", rgb(0xd9a857)))
                },
                Some(Message::Navigate(Page::Payments)),
                alpha,
            ));
        }
        if debtor_rows.is_empty() {
            debtor_rows.push(
                container(
                    text(if s.payments.loading {
                        "common.loading_payments"
                    } else {
                        "shell.no_overdue_or_unpaid_invoices"
                    })
                        .font(FONT_LIGHT)
                        .size(10.5)
                        .color(faded(rgb(0x898d91), alpha)),
                )
                    .padding(Padding {
                        top: 10.0,
                        bottom: 10.0,
                        left: 4.0,
                        right: 4.0,
                    })
                    .into(),
            );
        }

        Some(stagger_wrap(
            brief_section_card(
                "shell.payment_control",
                "shell.invoices_awaiting_payment",
                (!unpaid_debtors.is_empty()).then_some(unpaid_debtors.len()),
                "shell.all_payments",
                Message::Navigate(Page::Payments),
                column(debtor_rows).spacing(8.0).width(Length::Fill).into(),
                pay_a,
            ),
            pay_y,
            Length::Fill,
        ))
    } else {
        None
    };

    // Pack all reorderable dashboard widgets into a compact two-column masonry layout.
    let mut widget_slots: Vec<(
        corevia_core::dashboard_layout::DashboardWidget,
        Element<'a, Message>,
    )> = vec![
        (corevia_core::dashboard_layout::DashboardWidget::Pipeline, pipeline_card),
        (corevia_core::dashboard_layout::DashboardWidget::Health, health_card),
        (corevia_core::dashboard_layout::DashboardWidget::Tasks, tasks_card),
        (corevia_core::dashboard_layout::DashboardWidget::Deals, deals_card),
        (
            corevia_core::dashboard_layout::DashboardWidget::Notifications,
            notifications_card,
        ),
    ];
    if let Some(p_card) = payments_card_opt {
        widget_slots.push((corevia_core::dashboard_layout::DashboardWidget::Payments, p_card));
    }

    let mut ordered_items: Vec<(
        corevia_core::dashboard_layout::DashboardWidget,
        Element<'a, Message>,
    )> = Vec::with_capacity(widget_slots.len());
    for &id in &s.dashboard_order {
        if let Some(pos) = widget_slots.iter().position(|(k, _)| *k == id) {
            ordered_items.push(widget_slots.remove(pos));
        }
    }
    ordered_items.extend(widget_slots);

    scroll_items.push(
        crate::components::masonry_drag::MasonryGrid::new(
            ordered_items,
            two_col,
            col_gap,
            14.0,
            Message::DashboardWidgetReorder,
            || Message::DashboardWidgetCommit,
        )
        .into(),
    );

    let scroll_extra = 11.0_f32.min(page_padding);
    let scroll_body = page_scroll(
        Page::Dashboard,
        column(scroll_items).spacing(16.0).width(content_w),
        4.0,
        scroll_extra,
        16.0,
        alpha,
    );

    let body = container(
        column![
            stagger_wrap(header.into(), hdr_y, Length::Fixed(content_w)),
            space().height(18.0),
            container(scroll_body)
                .width(Length::Fill)
                .height(Length::Fill),
        ]
            .width(Length::Fill)
            .height(content_h),
    )
        .padding(Padding {
            top: 24.0,
            left: page_padding,
            right: (page_padding - scroll_extra).max(0.0),
            bottom: page_padding,
        })
        .width(Length::Fill)
        .height(Length::Fill);

    at(wx, wy, ww, ph, body)
}

/// Canvas drawing the website-matched 48×48 circular scroll-progress ring and crisp up-arrow.
struct ScrollTopArrow {
    progress: f32,
    accent: Color,
    color: Color,
    alpha: f32,
}

impl canvas::Program<Message> for ScrollTopArrow {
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
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let center = Point::new(cx, cy);

        // Perimeter track ring
        let ring_r = (side * 0.5 - 2.2).max(8.0);
        let track_col = if is_light() {
            faded(Color::from_rgb8(0x1f, 0x24, 0x28), 0.14 * self.alpha)
        } else {
            faded(Color::WHITE, 0.14 * self.alpha)
        };
        frame.stroke(
            &Path::circle(center, ring_r),
            Stroke::default().with_width(2.0).with_color(track_col),
        );

        // Live scroll progress arc sweeping clockwise from 12 o'clock
        let frac = self.progress.clamp(0.02, 1.0);
        let start = -std::f32::consts::FRAC_PI_2;
        let sweep = std::f32::consts::TAU * frac;
        let segs = ((frac * 48.0).ceil() as usize).max(8);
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
        frame.stroke(
            &arc,
            Stroke::default()
                .with_width(2.2)
                .with_color(faded(self.accent, self.alpha))
                .with_line_cap(LineCap::Round)
                .with_line_join(LineJoin::Round),
        );

        // Centered crisp up-arrow
        let s = (side * 0.42) / 24.0;
        let ox = cx - 12.0 * s;
        let oy = cy - 12.0 * s;
        let p = |x: f32, y: f32| Point::new(ox + x * s, oy + y * s);

        let stroke = Stroke::default()
            .with_width((2.2 * s).max(1.65))
            .with_color(self.color)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        frame.stroke(&Path::line(p(12.0, 18.2), p(12.0, 6.2)), stroke);
        let head = Path::new(|b| {
            b.move_to(p(6.8, 11.4));
            b.line_to(p(12.0, 6.0));
            b.line_to(p(17.2, 11.4));
        });
        frame.stroke(&head, stroke);

        vec![frame.into_geometry()]
    }
}

fn back_to_top_overlay<'a>(
    wx: f32,
    ww: f32,
    h: f32,
    pad: f32,
    t: f32,
    scroll_rel: f32,
    alpha: f32,
) -> Element<'a, Message> {
    let ba = (alpha * t).clamp(0.0, 1.0);
    let lift = (1.0 - t) * 16.0;
    let accent = crate::theme::seasonal_accent_color();
    let arrow_col = if is_light() {
        faded(rgb(0x1f2428), ba)
    } else {
        faded(rgb(0xf4f0ec), ba)
    };

    let btn_size = 48.0_f32;
    let btn = button(
        Canvas::new(ScrollTopArrow {
            progress: scroll_rel,
            accent,
            color: arrow_col,
            alpha: ba,
        })
        .width(btn_size)
        .height(btn_size),
    )
    .width(btn_size)
    .height(btn_size)
    .padding(0.0)
    .on_press(Message::PageScrollTop)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if is_light() {
            faded(rgb(0xf5f2ee), (if hovered { 0.86 } else { 0.76 }) * ba)
        } else {
            faded(rgb(0x16181c), (if hovered { 0.80 } else { 0.68 }) * ba)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: if hovered {
                    faded(accent, 0.55 * ba)
                } else {
                    faded(rgba(0xffffff22), ba)
                },
                width: 1.0,
                radius: 24.0.into(),
            },
            shadow: Shadow {
                color: faded(
                    if is_light() {
                        rgba(0x00000038)
                    } else {
                        rgba(0x000000b0)
                    },
                    ba,
                ),
                offset: Vector::new(0.0, if hovered { 10.0 } else { 7.0 }),
                blur_radius: if hovered { 26.0 } else { 20.0 },
            },
            ..button::Style::default()
        }
    });

    let frosted = crate::components::kawase_blur::frosted_glass(btn, ba, 24.0);
    let margin_r = (pad + 22.0).max(28.0);
    let margin_b = (pad + 22.0).max(28.0);
    let bx = (wx + ww - btn_size - margin_r).max(wx + 12.0);
    let by = (h - btn_size - margin_b + lift).min(h);

    at(bx, by, btn_size, btn_size, frosted)
}

/// Dispatches rendering of `page` at the given viewport geometry and transition
/// opacity, falling back to `dashboard_layer` when a restricted page is hidden.
#[allow(clippy::too_many_arguments)]
fn page_layer<'a>(
    s: &'a Shell,
    settings: &'a crate::views::settings::Settings,
    base_url: &'a str,
    page: Page,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    page_alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    if page.shows_home() {
        dashboard_layer(s, wx, wy, ww, ph, page_alpha, now)
    } else {
        match page {
            Page::Profile => profile::view(&s.profile, wx, wy, ww, ph, page_alpha, now),
            Page::Appearance => crate::views::settings::appearance_page_view(
                settings,
                base_url,
                s.session.can_manage_ai(),
                wx,
                wy,
                ww,
                ph,
                page_alpha,
                now,
            ),
            Page::Users if s.session.can_administer => {
                users::view(&s.users, wx, wy, ww, ph, page_alpha, now)
            }
            Page::Tasks => tasks::view(&s.tasks, wx, wy, ww, ph, page_alpha, now),
            Page::Reports if s.session.can_view_finance => {
                reports::view(&s.reports, wx, wy, ww, ph, page_alpha, now)
            }
            Page::Scheduler if s.session.can_administer => {
                scheduler::view(&s.scheduler, wx, wy, ww, ph, page_alpha, now)
            }
            Page::Documents => documents::view(&s.documents, wx, wy, ww, ph, page_alpha, now),
            Page::Payments if s.session.can_view_finance => {
                payments::view(&s.payments, wx, wy, ww, ph, page_alpha, now)
            }
            Page::Products => products::view(
                &s.products,
                s.session.can_view_finance,
                wx,
                wy,
                ww,
                ph,
                page_alpha,
                now,
            ),
            Page::Companies => companies::view(
                &s.companies,
                s.session.can_administer,
                wx,
                wy,
                ww,
                ph,
                page_alpha,
                now,
            ),
            Page::Clients => clients::view(
                &s.clients,
                s.session.can_view_finance,
                wx,
                wy,
                ww,
                ph,
                page_alpha,
                now,
            ),
            Page::Deals => orders::view(&s.orders, wx, wy, ww, ph, page_alpha, now),
            Page::Leads => leads::view(&s.leads, wx, wy, ww, ph, page_alpha, now),
            Page::Quotes => quotes::view(&s.quotes, wx, wy, ww, ph, page_alpha, now),
            Page::Assistant => ai_chat::view(
                &s.ai,
                &s.clients.items,
                &s.orders.items,
                wx,
                wy,
                ww,
                ph,
                page_alpha,
                now,
            ),
            Page::Chats => chats::view(
                &s.chats,
                &s.online_users,
                s.session.can_manage_ai(),
                wx,
                wy,
                ww,
                ph,
                page_alpha,
                now,
            ),
            Page::Audit if s.session.can_administer => {
                audit::view(&s.audit, wx, wy, ww, ph, page_alpha, now)
            }
            Page::Webhooks if s.session.can_administer => {
                webhooks::view(&s.webhooks, wx, wy, ww, ph, page_alpha, now)
            }
            Page::Customization if s.session.can_administer => {
                customization::view(&s.customization, wx, wy, ww, ph, page_alpha, now)
            }
            _ => dashboard_layer(s, wx, wy, ww, ph, page_alpha, now),
        }
    }
}

/// Renders the complete authenticated workspace shell (responsive sidebar,
/// outgoing/incoming cross-fading page layers, and optional back-to-top pill).
pub fn view<'a>(
    s: &'a Shell,
    settings: &'a crate::views::settings::Settings,
    base_url: &'a str,
    size: Size,
    now: Instant,
    intro: f32,
    alpha: f32,
) -> Element<'a, Message> {
    let (w, h) = (size.width, size.height);
    let tb = crate::components::title_bar::HEIGHT;
    let body_h = (h - tb).max(0.0);

    let nav_h = (body_h * 0.075).clamp(34.0, 46.0);
    let sw = s.effective_sidebar_width(w, now);
    let sidebar_hidden = sw <= 0.0;
    let pad = (w * 0.018).min(body_h * 0.025);
    let wx = if sidebar_hidden { pad } else { sw + pad };
    let ww = (w - wx - pad).max(0.0);
    let ph = (body_h - pad * 2.0).max(0.0);

    let mut layers: Vec<Element<'a, Message>> = Vec::new();

    let sx = -(1.0 - intro) * 40.0;
    if !sidebar_hidden {
        layers.push(sidebar(s, w, sx, 0.0, sw, h, nav_h, alpha, now));
    }

    let raw = s.page_transition.progress(now);
    let t = smooth_ease_in_out(raw);
    let wy = tb + pad + (1.0 - intro) * 14.0;

    if let Some(prev) = s.prev_page
        && raw < 1.0
    {
        crate::components::animation::set_page_elapsed_ms(1000.0);
        let out_alpha = alpha * (1.0 - t);
        let (px, py, pw, p_h) = if matches!(prev, Page::Appearance | Page::Customization) {
            (sw, 0.0, (w - sw).max(0.0), h)
        } else {
            (wx - t * 4.0, wy, ww, ph)
        };
        layers.push(page_layer(
            s,
            settings,
            base_url,
            prev,
            px,
            py,
            pw,
            p_h,
            out_alpha,
            now,
        ));
    }

    let page_elapsed_ms = now
        .saturating_duration_since(s.page_opened_at)
        .as_secs_f32()
        * 1000.0;
    crate::components::animation::set_page_elapsed_ms(page_elapsed_ms);
    let in_alpha = alpha * t;
    let (px, py, pw, p_h) = if matches!(s.current_page, Page::Appearance | Page::Customization) {
        (sw, 0.0, (w - sw).max(0.0), h)
    } else {
        (wx + (1.0 - t) * 6.0, wy, ww, ph)
    };
    layers.push(page_layer(
        s,
        settings,
        base_url,
        s.current_page,
        px,
        py,
        pw,
        p_h,
        in_alpha,
        now,
    ));

    let top_btn_t = s.scroll_top_anim.interpolate(0.0, 1.0, now);
    let page_idx = s.current_page.index();
    let actually_scrolled = get_page_scroll_overflow(page_idx) > 200.0
        && get_page_scroll_y(page_idx) > 200.0;
    if s.current_page != Page::Assistant && top_btn_t > 0.01 && actually_scrolled {
        layers.push(back_to_top_overlay(
            wx,
            ww,
            h,
            pad,
            top_btn_t,
            s.page_scroll_rel_y[page_idx],
            alpha,
        ));
    }

    if s.drop_hovered {
        let hint_key = match s.current_page {
            Page::Clients => "drop.clients_hint",
            Page::Products => "drop.products_hint",
            Page::Chats => "drop.chat_hint",
            Page::Profile => "drop.profile_hint",
            _ => "drop.unsupported_hint",
        };
        let drop_card = container(
            column![
                text("drop.title")
                    .size(20.0)
                    .font(FONT_BOLD)
                    .color(faded(rgb(0xf5f2ee), alpha)),
                text(hint_key)
                    .size(13.0)
                    .font(FONT_MEDIUM)
                    .color(faded(rgb(0xf2dcd3), alpha)),
            ]
                .spacing(10.0)
                .align_x(Horizontal::Center),
        )
            .padding([28, 40])
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(rgb(0x1b1e21), alpha * 0.96))),
                border: Border {
                    color: faded(rgb(0xd97757), alpha * 0.9),
                    width: 2.0,
                    radius: 16.0.into(),
                },
                shadow: card_shadow(alpha),
                ..container::Style::default()
            });
        let overlay = container(drop_card)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.52 * alpha))),
                ..container::Style::default()
            });
        layers.push(overlay.into());
    }

    stack(layers).width(Length::Fill).height(Length::Fill).into()
}

/// Renders all currently open or animating modals across all workspace sub-pages
/// and the global command palette in a unified modal stack.
pub fn modals_view<'a>(
    s: &'a Shell,
    size: Size,
    now: Instant,
    alpha: f32,
) -> Element<'a, Message> {
    let mut layers: Vec<Element<'a, Message>> = Vec::new();

    if s.profile.modal_visible(now) {
        layers.push(profile::modal_view(&s.profile, size, now, alpha));
    }

    if s.users.modal_visible(now) {
        layers.push(users::modal_view(&s.users, size, now, alpha));
    }

    if s.tasks.modal_visible(now) {
        layers.push(tasks::modal_view(&s.tasks, size, now, alpha));
    }

    if s.reports.modal_visible(now) {
        layers.push(reports::modal_view(&s.reports, size, now, alpha));
    }

    if s.payments.modal_visible(now) {
        layers.push(payments::modal_view(
            &s.payments,
            s.session.can_view_finance,
            size,
            now,
            alpha,
        ));
    }

    if s.products.modal_visible(now) {
        layers.push(products::modal_view(
            &s.products,
            s.session.can_view_finance,
            s.session.can_administer,
            size,
            now,
            alpha,
        ));
    }

    if s.companies.modal_visible(now) {
        layers.push(companies::modal_view(
            &s.companies,
            s.session.can_view_finance,
            s.session.can_administer,
            size,
            now,
            alpha,
        ));
    }

    if s.clients.modal_visible(now) {
        layers.push(clients::modal_view(
            &s.clients,
            s.session.can_view_finance,
            s.session.can_administer,
            size,
            now,
            alpha,
        ));
    }

    if s.orders.modal_visible(now) {
        layers.push(orders::modal_view(
            &s.orders,
            s.session.can_view_finance,
            s.session.can_administer,
            size,
            now,
            alpha,
        ));
    }

    if s.ai.modal_visible(now) {
        layers.push(ai_chat::modal_view(&s.ai, size, now, alpha));
    }
    if s.chats.modal_visible(now) {
        layers.push(chats::modal_view(&s.chats, size, now, alpha));
    }
    if s.leads.has_modal(now) {
        layers.push(leads::modal_view(&s.leads, size, now, alpha));
    }
    if s.quotes.has_modal(now) {
        layers.push(quotes::modal_view(
            &s.quotes,
            &s.companies.items,
            &s.clients.items,
            &s.products.items,
            size,
            now,
            alpha,
        ));
    }
    if s.palette.modal_visible(now) {
        layers.push(command_palette::modal_view(&s.palette, size, now, alpha));
    }

    crate::components::crud_modal::modal_layers(layers)
}

/// Renders active toast notifications above the shell.
pub fn notice_view(s: &Shell, size: Size, now: Instant) -> Element<'_, Message> {
    notifications::toasts_view(&s.notifications, size, now)
}

/// Renders the slide-down notifications drawer panel.
pub fn notifications_panel_view(
    s: &Shell,
    size: Size,
    now: Instant,
    alpha: f32,
) -> Element<'_, Message> {
    notifications::panel_view(&s.notifications, size, now, alpha)
}
