//! Notification popover panel and floating auto-dismiss toast stack.
//!
//! Coordinates two complementary overlays:
//! - `toasts_view`: Up to `MAX_TOASTS` (4) stacked bottom-right toast banners
//!   with hover-pausing countdown progress bars and click-through deep-links.
//! - `panel_view`: An anchored bell popover displaying persistent server
//!   notifications (`NotificationEntry`), animated row reveal/collapse via the
//!   custom `RevealRow` widget, and multi-tab WebSocket sync (`Notifications::apply_sync`).

use crate::components::controls::{chip, divider, popover_overlay};
use crate::components::title_bar;
use crate::theme::{faded, rgb, rgba, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD};
use crate::views::shell::NoticeKind;
use crate::Message;
use corevia_core::notifications::{badge_text, unread_subtitle, NotificationEntry};
use corevia_core::pagination::PageResult;
use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Shell, Widget};
use iced::alignment::{Horizontal, Vertical};
use iced::animation::Easing;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use crate::i18n::text;
use iced::widget::{button, column, container, mouse_area, row, space};
use iced::{
    Animation, Background, Border, Color, Element, Event, Length, Padding, Point, Rectangle,
    Renderer, Shadow, Size, Theme, Vector,
};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const MAX_TOASTS: usize = 4;
const REALTIME_TOAST_MS: u64 = 10_000;

/// Visual severity and icon tone for toast banners and notification rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastTone {
    Success,
    Warning,
    Error,
    Info,
    Loading,
}

impl From<NoticeKind> for ToastTone {
    fn from(kind: NoticeKind) -> Self {
        match kind {
            NoticeKind::Success => ToastTone::Success,
            NoticeKind::Warning => ToastTone::Warning,
            NoticeKind::Error => ToastTone::Error,
        }
    }
}

impl ToastTone {
    /// Returns the theme accent color associated with this tone.
    fn accent(self) -> Color {
        match self {
            ToastTone::Success => rgb(0x8faf9a),
            ToastTone::Warning => rgb(0xd9a857),
            ToastTone::Error => rgb(0xe18b79),
            ToastTone::Info | ToastTone::Loading => rgb(0xd97757),
        }
    }

    /// Returns the fallback i18n title key when no explicit title was supplied.
    fn default_title(self) -> &'static str {
        match self {
            ToastTone::Success => "common.ready",
            ToastTone::Warning => "notifications.attention",
            ToastTone::Error => "notifications.error",
            ToastTone::Info => "notifications.notification",
            ToastTone::Loading => "common.loading",
        }
    }
}

/// Active floating toast banner with countdown state and hover pause support.
pub struct ToastItem {
    /// Locally unique monotonic toast identifier.
    pub id: u64,
    /// Optional server notification ID so opening the toast marks it read.
    pub notification_id: Option<String>,
    /// Toast heading text (or i18n key).
    pub title: String,
    /// Optional body text.
    pub message: String,
    /// Optional navigation deep-link target triggered by the "Open" button.
    pub link: String,
    /// Visual tone controlling accent color and glyph.
    pub tone: ToastTone,
    /// Previous tone when seamlessly morphing a live activity toast in-place.
    prev_tone: Option<ToastTone>,
    /// Morph progress (`0.0 -> 1.0`) for in-place Dynamic Island state transitions.
    morph_anim: Animation<f32>,
    /// Total auto-dismiss duration in milliseconds (`None` for sticky toasts).
    pub total_ms: Option<u64>,
    /// Remaining auto-dismiss duration in milliseconds.
    pub remaining_ms: u64,
    /// Timestamp of the last countdown tick or hover transition.
    pub last_tick: Instant,
    /// Whether the pointer is currently hovering over the toast (pauses countdown).
    pub hovered: bool,
    /// Whether the toast is currently playing its exit animation.
    pub closing: bool,
    anim: Animation<bool>,
}

/// State for the persistent notification panel and transient toast stack.
pub struct Notifications {
    /// Active (non-dismissed) persistent notification entries.
    pub items: Vec<NotificationEntry>,
    pub page: usize,
    pub total_elements: usize,
    pub total_pages: usize,
    /// Count of unread items excluding rows currently animating out.
    pub unread_count: usize,
    /// Whether the notification popover panel is open.
    pub panel_open: bool,
    /// When `true`, suppresses incoming notification sounds and floating toasts.
    pub dnd_enabled: bool,
    panel_anim: Animation<bool>,
    item_anims: HashMap<String, Animation<bool>>,
    dismissing_ids: HashSet<String>,
    empty_anim: Animation<bool>,
    has_loaded: bool,
    /// Currently visible or exiting floating toast banners.
    pub toasts: Vec<ToastItem>,
    next_toast_id: u64,
}

impl Notifications {
    /// Creates an empty `Notifications` state with the popover panel closed.
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            page: 0,
            total_elements: 0,
            total_pages: 1,
            unread_count: 0,
            panel_open: false,
            dnd_enabled: false,
            panel_anim: Animation::new(false)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(200)),
            item_anims: HashMap::new(),
            dismissing_ids: HashSet::new(),
            empty_anim: Animation::new(true)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(240)),
            has_loaded: false,
            toasts: Vec::new(),
            next_toast_id: 1,
        }
    }

    /// Applies a cross-session WebSocket notification sync event (`READ`,
    /// `READ_ALL`, `DISMISS`, or `DISMISS_ALL`) and updates unread counts.
    pub fn apply_sync(
        &mut self,
        sync: &corevia_core::notifications::NotificationSyncEvent,
        now: Instant,
    ) {
        match sync.action.as_str() {
            "READ" => {
                if let Some(id) = sync.notification_id.as_deref() {
                    self.mark_read_local(id);
                }
            }
            "READ_ALL" => {
                self.mark_all_read_local();
            }
            "DISMISS" => {
                if let Some(id) = sync.notification_id.as_deref() {
                    let was_unread = self
                        .items
                        .iter()
                        .find(|n| n.id == id)
                        .is_some_and(|n| !n.read);
                    let prev_len = self.items.len();
                    self.items.retain(|n| n.id != id);
                    self.item_anims.remove(id);
                    self.dismissing_ids.remove(id);
                    if self.items.len() < prev_len {
                        self.total_elements = self.total_elements.saturating_sub(1);
                        self.total_pages = self.total_elements.div_ceil(15).max(1);
                        if was_unread {
                            self.unread_count = self.unread_count.saturating_sub(1);
                        }
                    }
                    self.sync_empty_anim(now, false);
                }
            }
            "DISMISS_ALL" => {
                self.items.clear();
                self.item_anims.clear();
                self.dismissing_ids.clear();
                self.page = 0;
                self.total_elements = 0;
                self.total_pages = 1;
                self.unread_count = 0;
                self.sync_empty_anim(now, false);
            }
            _ => {}
        }
    }

    /// Applies a server-paginated notification page and updates pagination metadata & global unread count.
    pub fn apply_page(
        &mut self,
        page_res: PageResult<NotificationEntry>,
        total_unread: usize,
        now: Instant,
    ) {
        self.page = page_res.zero_based_page();
        self.total_elements = page_res.total_elements;
        self.total_pages = page_res.total_pages.max(1);
        self.apply_loaded(page_res.content, now);
        self.unread_count = total_unread;
    }

    /// Clears persistent notification items and resets the popover state on logout.
    pub fn clear(&mut self) {
        self.items.clear();
        self.page = 0;
        self.total_elements = 0;
        self.total_pages = 1;
        self.unread_count = 0;
        self.panel_open = false;
        self.panel_anim = Animation::new(false)
            .easing(Easing::EaseOutQuart)
            .duration(Duration::from_millis(200));
        self.item_anims.clear();
        self.dismissing_ids.clear();
        self.empty_anim = Animation::new(true)
            .easing(Easing::EaseOutQuart)
            .duration(Duration::from_millis(240));
        self.has_loaded = false;
    }

    /// Returns `true` if at least one notification is not currently dismissing.
    pub fn has_active_items(&self) -> bool {
        self.items
            .iter()
            .any(|n| !self.dismissing_ids.contains(&n.id))
    }

    /// Updates `empty_anim` to reflect whether any active notifications remain.
    fn sync_empty_anim(&mut self, now: Instant, animate: bool) {
        let is_empty = !self.has_active_items();
        if animate {
            self.empty_anim.go_mut(is_empty, now);
        } else {
            self.empty_anim = Animation::new(is_empty)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(240));
        }
    }

    /// Merges a freshly fetched notification list while preserving in-flight
    /// dismiss animations when the panel is open and animating newly arrived rows.
    pub fn apply_loaded(&mut self, list: Vec<NotificationEntry>, now: Instant) {
        let prev_ids: HashSet<String> = self.items.iter().map(|n| n.id.clone()).collect();
        let panel_vis = self.panel_visible(now);
        let animate_changes = self.has_loaded && panel_vis;

        let mut next_items: Vec<NotificationEntry> = list
            .into_iter()
            .filter(|n| !n.dismissed && !self.dismissing_ids.contains(&n.id))
            .collect();

        if panel_vis && !self.dismissing_ids.is_empty() {
            let next_ids: HashSet<String> = next_items.iter().map(|n| n.id.clone()).collect();
            for item in &self.items {
                if self.dismissing_ids.contains(&item.id) && !next_ids.contains(&item.id) {
                    next_items.push(item.clone());
                }
            }
        } else {
            self.dismissing_ids.clear();
        }

        self.items = next_items;
        if animate_changes {
            for item in &self.items {
                if !prev_ids.contains(&item.id) && !self.dismissing_ids.contains(&item.id) {
                    let mut anim = Animation::new(false)
                        .easing(Easing::EaseOutQuart)
                        .duration(Duration::from_millis(300));
                    anim.go_mut(true, now);
                    self.item_anims.insert(item.id.clone(), anim);
                }
            }
        }
        let valid_ids: HashSet<&str> = self.items.iter().map(|n| n.id.as_str()).collect();
        self.item_anims.retain(|id, _| valid_ids.contains(id.as_str()));
        self.dismissing_ids
            .retain(|id| valid_ids.contains(id.as_str()));
        self.has_loaded = true;
        self.recount_unread();
        self.sync_empty_anim(now, animate_changes);
    }

    /// Recomputes `Self::unread_count` excluding rows currently dismissing.
    pub fn recount_unread(&mut self) {
        self.unread_count = self
            .items
            .iter()
            .filter(|n| !n.read && !self.dismissing_ids.contains(&n.id))
            .count();
    }

    /// Inserts or updates a real-time WebSocket notification at the top of the list.
    ///
    /// Returns `false` if `entry.dismissed` is `true` and the entry was ignored.
    pub fn upsert_realtime(&mut self, entry: NotificationEntry, now: Instant) -> bool {
        if entry.dismissed {
            return false;
        }
        let panel_vis = self.panel_visible(now);
        self.dismissing_ids.remove(&entry.id);
        let is_unread = !entry.read;
        if let Some(existing) = self.items.iter_mut().find(|n| n.id == entry.id) {
            *existing = entry;
        } else {
            if panel_vis {
                let mut anim = Animation::new(false)
                    .easing(Easing::EaseOutQuart)
                    .duration(Duration::from_millis(300));
                anim.go_mut(true, now);
                self.item_anims.insert(entry.id.clone(), anim);
            }
            self.items.insert(0, entry);
            self.total_elements = self.total_elements.saturating_add(1);
            self.total_pages = self.total_elements.div_ceil(15).max(1);
            if is_unread {
                self.unread_count = self.unread_count.saturating_add(1);
            }
        }
        self.sync_empty_anim(now, panel_vis);
        true
    }

    /// Optimistically marks a single notification `id` as read locally.
    pub fn mark_read_local(&mut self, id: &str) {
        if let Some(item) = self.items.iter_mut().find(|n| n.id == id)
            && !item.read
        {
            item.read = true;
            self.unread_count = self.unread_count.saturating_sub(1);
        }
    }

    /// Optimistically marks all loaded notifications as read locally.
    pub fn mark_all_read_local(&mut self) {
        for item in &mut self.items {
            item.read = true;
        }
        self.unread_count = 0;
    }

    /// Starts a collapse animation if the panel is visible, or immediately removes `id`.
    pub fn dismiss_local(&mut self, id: &str, now: Instant) {
        let Some(pos) = self.items.iter().position(|n| n.id == id) else {
            return;
        };
        let was_unread = !self.items[pos].read && !self.dismissing_ids.contains(id);
        let already_dismissing = self.dismissing_ids.contains(id);
        if self.panel_visible(now) {
            if self.dismissing_ids.insert(id.to_string()) {
                let anim = self.item_anims.entry(id.to_string()).or_insert_with(|| {
                    Animation::new(true)
                        .easing(Easing::EaseOutQuart)
                        .duration(Duration::from_millis(240))
                });
                anim.go_mut(false, now);
            }
            if !already_dismissing {
                self.total_elements = self.total_elements.saturating_sub(1);
                self.total_pages = self.total_elements.div_ceil(15).max(1);
                if was_unread {
                    self.unread_count = self.unread_count.saturating_sub(1);
                }
            }
            self.sync_empty_anim(now, true);
        } else {
            self.items.retain(|n| n.id != id);
            self.item_anims.remove(id);
            self.dismissing_ids.remove(id);
            self.total_elements = self.total_elements.saturating_sub(1);
            self.total_pages = self.total_elements.div_ceil(15).max(1);
            if was_unread {
                self.unread_count = self.unread_count.saturating_sub(1);
            }
            self.sync_empty_anim(now, false);
        }
    }

    /// Dismisses all active notifications, animating them out if the panel is open.
    pub fn dismiss_all_local(&mut self, now: Instant) {
        self.page = 0;
        self.total_elements = 0;
        self.total_pages = 1;
        self.unread_count = 0;
        if self.panel_visible(now) && !self.items.is_empty() {
            for item in &self.items {
                if self.dismissing_ids.insert(item.id.clone()) {
                    let anim = self
                        .item_anims
                        .entry(item.id.clone())
                        .or_insert_with(|| {
                            Animation::new(true)
                                .easing(Easing::EaseOutQuart)
                                .duration(Duration::from_millis(240))
                        });
                    anim.go_mut(false, now);
                }
            }
            self.sync_empty_anim(now, true);
        } else {
            self.items.clear();
            self.item_anims.clear();
            self.dismissing_ids.clear();
            self.unread_count = 0;
            self.sync_empty_anim(now, false);
        }
    }

    /// Toggles the notification popover panel open or closed.
    pub fn toggle_panel(&mut self, now: Instant) {
        self.panel_open = !self.panel_open;
        self.panel_anim.go_mut(self.panel_open, now);
    }

    /// Closes the notification popover panel if it is currently open.
    pub fn close_panel(&mut self, now: Instant) {
        if self.panel_open {
            self.panel_open = false;
            self.panel_anim.go_mut(false, now);
        }
    }

    /// Enqueues a new toast banner and closes the oldest active toasts when
    /// exceeding `MAX_TOASTS` (4).
    #[allow(clippy::too_many_arguments)]
    pub fn push_toast(
        &mut self,
        title: Option<String>,
        message: impl Into<String>,
        tone: ToastTone,
        duration: Option<Duration>,
        notification_id: Option<String>,
        link: String,
        now: Instant,
    ) {
        let mut anim = Animation::new(false)
            .easing(Easing::EaseOutQuart)
            .duration(Duration::from_millis(230));
        anim.go_mut(true, now);

        let total_ms = duration.map(|d| d.as_millis() as u64);
        let id = self.next_toast_id;
        self.next_toast_id = self.next_toast_id.wrapping_add(1);

        let msg = message.into().trim().trim_end_matches('.').to_string();
        let resolved_title = title
            .map(|t| t.trim().trim_end_matches('.').to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| tone.default_title().to_string());

        self.toasts.push(ToastItem {
            id,
            notification_id,
            title: resolved_title,
            message: msg,
            link,
            tone,
            prev_tone: None,
            morph_anim: Animation::new(1.0_f32)
                .easing(Easing::EaseOutCubic)
                .duration(Duration::from_millis(340)),
            total_ms,
            remaining_ms: total_ms.unwrap_or(0),
            last_tick: now,
            hovered: false,
            closing: false,
            anim,
        });

        let active_count = self.toasts.iter().filter(|t| !t.closing).count();
        if active_count > MAX_TOASTS {
            let to_close = active_count - MAX_TOASTS;
            let mut closed = 0;
            for toast in &mut self.toasts {
                if !toast.closing {
                    toast.closing = true;
                    toast.anim.go_mut(false, now);
                    closed += 1;
                    if closed >= to_close {
                        break;
                    }
                }
            }
        }
    }

    /// Pushes a 10-second floating toast derived from a real-time WebSocket `NotificationEntry`.
    pub fn push_realtime_toast(&mut self, entry: &NotificationEntry, now: Instant) {
        let tone = match entry.kind.as_str() {
            "PAYMENT_OVERDUE" | "PAYMENT_OVERDUE_ESCALATION" => ToastTone::Error,
            "PAYMENT_DUE_SOON" | "PAYMENT_DUE_TODAY" => ToastTone::Warning,
            _ => ToastTone::Info,
        };
        self.push_toast(
            Some(entry.title.clone()),
            entry.message.clone(),
            tone,
            Some(Duration::from_millis(REALTIME_TOAST_MS)),
            Some(entry.id.clone()),
            entry.link.clone(),
            now,
        );
    }

    /// Starts or updates a persistent Dynamic Island live activity toast with a
    /// spinning progress ring (identified by `key` for seamless in-place morphing).
    pub fn start_live_toast(
        &mut self,
        key: &str,
        title: impl Into<String>,
        message: impl Into<String>,
        now: Instant,
    ) {
        let tag = format!("live:{key}");
        let resolved_title = title.into().trim().trim_end_matches('.').to_string();
        let resolved_msg = message.into().trim().to_string();

        if let Some(existing) = self
            .toasts
            .iter_mut()
            .find(|t| t.notification_id.as_deref() == Some(tag.as_str()))
        {
            existing.title = if resolved_title.is_empty() {
                ToastTone::Loading.default_title().to_string()
            } else {
                resolved_title
            };
            existing.message = resolved_msg;
            existing.prev_tone = None;
            existing.tone = ToastTone::Loading;
            existing.morph_anim = Animation::new(1.0_f32)
                .easing(Easing::EaseOutCubic)
                .duration(Duration::from_millis(340));
            existing.total_ms = None;
            existing.remaining_ms = 0;
            existing.last_tick = now;
            if existing.closing {
                existing.closing = false;
                existing.anim.go_mut(true, now);
            }
            return;
        }

        self.push_toast(
            Some(resolved_title),
            resolved_msg,
            ToastTone::Loading,
            None,
            Some(tag),
            String::new(),
            now,
        );
    }

    /// Seamlessly morphs an active live activity toast in-place from its spinning
    /// state to a final `tone` (e.g., `ToastTone::Success` or `ToastTone::Error`)
    /// and starts its auto-dismiss countdown. If the live toast was already closed,
    /// pushes a normal toast so the completion status is never lost.
    pub fn finish_live_toast(
        &mut self,
        key: &str,
        title: impl Into<String>,
        message: impl Into<String>,
        tone: ToastTone,
        duration: Duration,
        now: Instant,
    ) {
        let tag = format!("live:{key}");
        let resolved_title = title.into().trim().trim_end_matches('.').to_string();
        let resolved_msg = message.into().trim().trim_end_matches('.').to_string();
        let total_ms = duration.as_millis() as u64;

        if let Some(existing) = self
            .toasts
            .iter_mut()
            .find(|t| t.notification_id.as_deref() == Some(tag.as_str()) && !t.closing)
        {
            existing.prev_tone = Some(existing.tone);
            existing.tone = tone;
            existing.morph_anim = Animation::new(0.0_f32)
                .easing(Easing::EaseOutCubic)
                .duration(Duration::from_millis(360));
            existing.morph_anim.go_mut(1.0, now);
            existing.title = if resolved_title.is_empty() {
                tone.default_title().to_string()
            } else {
                resolved_title
            };
            existing.message = resolved_msg;
            existing.total_ms = Some(total_ms);
            existing.remaining_ms = total_ms;
            existing.last_tick = now;
            return;
        }

        self.push_toast(
            Some(resolved_title),
            resolved_msg,
            tone,
            Some(duration),
            None,
            String::new(),
            now,
        );
    }

    /// Smoothly dismisses an active live activity toast identified by `key`.
    pub fn dismiss_live_toast(&mut self, key: &str, now: Instant) {
        let tag = format!("live:{key}");
        if let Some(existing) = self
            .toasts
            .iter_mut()
            .find(|t| t.notification_id.as_deref() == Some(tag.as_str()) && !t.closing)
        {
            existing.closing = true;
            existing.anim.go_mut(false, now);
        }
    }

    /// Starts the exit animation for a single toast by `toast_id`.
    pub fn dismiss_toast(&mut self, toast_id: u64, now: Instant) {
        if let Some(toast) = self.toasts.iter_mut().find(|t| t.id == toast_id)
            && !toast.closing {
                toast.closing = true;
                toast.anim.go_mut(false, now);
            }
    }

    /// Starts the exit animation for every currently open toast.
    pub fn dismiss_all_toasts(&mut self, now: Instant) {
        for toast in &mut self.toasts {
            if !toast.closing {
                toast.closing = true;
                toast.anim.go_mut(false, now);
            }
        }
    }

    /// Updates hover state for `toast_id`, freezing or resuming its auto-dismiss countdown.
    pub fn set_toast_hover(&mut self, toast_id: u64, hovered: bool, now: Instant) {
        if let Some(toast) = self.toasts.iter_mut().find(|t| t.id == toast_id) {
            if hovered && !toast.hovered && toast.total_ms.is_some() && !toast.closing {
                let elapsed = now.saturating_duration_since(toast.last_tick).as_millis() as u64;
                toast.remaining_ms = toast.remaining_ms.saturating_sub(elapsed);
            }
            toast.hovered = hovered;
            toast.last_tick = now;
        }
    }

    /// Advances toast auto-dismiss timers and prunes finished toast and row-dismiss animations.
    pub fn tick(&mut self, now: Instant) {
        for toast in &mut self.toasts {
            if !toast.closing && !toast.hovered
                && toast.total_ms.is_some() {
                    let elapsed = now.saturating_duration_since(toast.last_tick).as_millis() as u64;
                    toast.remaining_ms = toast.remaining_ms.saturating_sub(elapsed);
                    if toast.remaining_ms == 0 {
                        toast.closing = true;
                        toast.anim.go_mut(false, now);
                    }
                }
            toast.last_tick = now;
        }

        self.toasts
            .retain(|t| !(t.closing && t.anim.interpolate(0.0, 1.0, now) <= 0.001));

        let panel_hidden = !self.panel_open && !self.panel_anim.is_animating(now);
        if !self.dismissing_ids.is_empty() {
            let finished: Vec<String> = self
                .dismissing_ids
                .iter()
                .filter(|id| {
                    panel_hidden
                        || self
                            .item_anims
                            .get(*id)
                            .is_none_or(|a| a.interpolate(0.0, 1.0, now) <= 0.001)
                })
                .cloned()
                .collect();
            for id in finished {
                self.dismissing_ids.remove(&id);
                self.item_anims.remove(&id);
                self.items.retain(|n| n.id != id);
            }
        }
        self.item_anims
            .retain(|id, a| self.dismissing_ids.contains(id) || a.is_animating(now));
    }

    /// Returns `true` if the notification popover panel is open or still fading out.
    pub fn panel_visible(&self, now: Instant) -> bool {
        self.panel_open || self.panel_anim.interpolate(0.0, 1.0, now) > 0.001
    }

    /// Returns `true` if there is at least one toast currently in `Self::toasts`.
    pub fn has_toasts(&self) -> bool {
        !self.toasts.is_empty()
    }

    /// Returns `true` while the panel, row transitions, or active toast timers need animation ticks.
    pub fn animating(&self, now: Instant) -> bool {
        self.panel_anim.is_animating(now)
            || self.empty_anim.is_animating(now)
            || !self.dismissing_ids.is_empty()
            || self.item_anims.values().any(|a| a.is_animating(now))
            || self.toasts.iter().any(|t| {
                t.anim.is_animating(now)
                    || t.morph_anim.is_animating(now)
                    || (!t.closing && t.tone == ToastTone::Loading)
                    || (!t.closing && !t.hovered && t.total_ms.is_some())
            })
    }

    /// Closes the notification popover panel on `Escape`, returning `true` if it was open.
    pub fn handle_escape(&mut self, now: Instant) -> bool {
        if self.panel_open {
            self.close_panel(now);
            return true;
        }
        false
    }
}

/// Canvas program drawing crisp vector glyphs for each `ToastTone` (checkmark,
/// exclamation, cross, or notification bell).
struct ToneGlyph {
    tone: ToastTone,
    color: Color,
}

impl canvas::Program<Message> for ToneGlyph {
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

        let stroke_w = (1.9 * s).max(1.35);
        let stroke = Stroke::default()
            .with_width(stroke_w)
            .with_color(self.color)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        match self.tone {
            ToastTone::Success => {
                let path = Path::new(|b| {
                    b.move_to(p(5.0, 12.5));
                    b.line_to(p(10.0, 17.5));
                    b.line_to(p(19.0, 7.5));
                });
                frame.stroke(&path, stroke);
            }
            ToastTone::Warning => {
                let stem = Path::line(p(12.0, 6.0), p(12.0, 13.5));
                frame.stroke(&stem, stroke);
                frame.fill(&Path::circle(p(12.0, 17.8), (1.4 * s).max(1.1)), self.color);
            }
            ToastTone::Error => {
                let a = Path::line(p(6.5, 6.5), p(17.5, 17.5));
                let b = Path::line(p(17.5, 6.5), p(6.5, 17.5));
                frame.stroke(&a, stroke);
                frame.stroke(&b, stroke);
            }
            ToastTone::Info => {
                let cap = Path::line(p(12.0, 2.8), p(12.0, 4.4));
                frame.stroke(&cap, stroke);

                let bell = Path::new(|b| {
                    b.move_to(p(12.0, 4.4));
                    b.bezier_curve_to(p(15.6, 4.4), p(18.0, 7.0), p(18.0, 10.6));
                    b.bezier_curve_to(p(18.0, 13.8), p(19.0, 15.6), p(20.1, 16.6));
                    b.bezier_curve_to(p(20.5, 17.0), p(20.2, 17.6), p(19.6, 17.6));
                    b.line_to(p(4.4, 17.6));
                    b.bezier_curve_to(p(3.8, 17.6), p(3.5, 17.0), p(3.9, 16.6));
                    b.bezier_curve_to(p(5.0, 15.6), p(6.0, 13.8), p(6.0, 10.6));
                    b.bezier_curve_to(p(6.0, 7.0), p(8.4, 4.4), p(12.0, 4.4));
                    b.close();
                });
                frame.stroke(&bell, stroke);

                let clapper = Path::new(|b| {
                    b.move_to(p(9.6, 20.1));
                    b.bezier_curve_to(p(10.3, 21.5), p(13.7, 21.5), p(14.4, 20.1));
                });
                frame.stroke(&clapper, stroke);
            }
            ToastTone::Loading => {
                let center = p(12.0, 12.0);
                let radius = 7.2 * s;
                frame.stroke(
                    &Path::circle(center, radius),
                    Stroke::default()
                        .with_width(stroke_w)
                        .with_color(Color {
                            a: self.color.a * 0.24,
                            ..self.color
                        }),
                );
                let start = crate::theme::frame_time_s() * 4.6;
                let sweep = std::f32::consts::TAU * 0.68;
                let segs = 20;
                let arc = Path::new(|b| {
                    for i in 0..=segs {
                        let a = start + sweep * (i as f32 / segs as f32);
                        let pt = Point::new(center.x + a.cos() * radius, center.y + a.sin() * radius);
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

/// Wraps `ToneGlyph` in a tinted circular badge matching `tone`.
fn tone_badge<'a>(tone: ToastTone, alpha: f32) -> Element<'a, Message> {
    let accent = tone.accent();
    container(
        Canvas::new(ToneGlyph {
            tone,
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
        background: Some(Background::Color(faded(accent, 0.15 * alpha))),
        border: Border {
            color: faded(accent, 0.36 * alpha),
            width: 1.0,
            radius: 15.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// Renders the vector notification bell glyph used in the shell header button.
pub fn bell_icon<'a>(color: Color, size: f32) -> Element<'a, Message> {
    Canvas::new(ToneGlyph {
        tone: ToastTone::Info,
        color,
    })
    .width(size)
    .height(size)
    .into()
}

/// Renders an individual floating toast card with slide-in animation, hover pause,
/// optional "Open" deep-link action, and countdown progress bar.
/// Crisp vector glyph drawn inside the toast status circle (`34×34 px`),
/// supporting live spinning progress rings and seamless Dynamic Island morphs.
struct ToastStatusGlyph {
    tone: ToastTone,
    prev_tone: Option<ToastTone>,
    morph_t: f32,
    color: Color,
}

impl canvas::Program<Message> for ToastStatusGlyph {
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

        let draw_spinner = |frame: &mut Frame, alpha_scale: f32, color: Color| {
            if alpha_scale <= 0.001 {
                return;
            }
            let r = 6.2;
            let track_color = Color {
                a: color.a * 0.22 * alpha_scale,
                ..color
            };
            frame.stroke(
                &Path::circle(center, r),
                Stroke::default().with_color(track_color).with_width(2.0),
            );
            let start = crate::theme::frame_time_s() * 4.8;
            let sweep = std::f32::consts::TAU * 0.68;
            let segs = 24;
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
            frame.stroke(
                &arc,
                Stroke::default()
                    .with_color(Color {
                        a: color.a * alpha_scale,
                        ..color
                    })
                    .with_width(2.15)
                    .with_line_cap(LineCap::Round)
                    .with_line_join(LineJoin::Round),
            );
        };

        // Seamless fade-out of the previous spinner while morphing into the final glyph.
        let is_morphing_from_loading =
            self.prev_tone == Some(ToastTone::Loading) && self.morph_t < 0.999;
        if is_morphing_from_loading {
            draw_spinner(&mut frame, (1.0 - self.morph_t).clamp(0.0, 1.0), self.color);
        }

        let icon_t = if is_morphing_from_loading {
            ((self.morph_t - 0.14) / 0.86).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let icon_color = Color {
            a: self.color.a * icon_t,
            ..self.color
        };
        let stroke = Stroke::default()
            .with_color(icon_color)
            .with_width(2.1)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        match self.tone {
            ToastTone::Loading => {
                draw_spinner(&mut frame, 1.0, self.color);
            }
            ToastTone::Success => {
                if icon_t > 0.001 {
                    let p0 = Point::new(cx - 5.2, cy + 0.3);
                    let p1 = Point::new(cx - 1.4, cy + 4.2);
                    let p2 = Point::new(cx + 5.6, cy - 3.8);
                    // Progressive stroke draw so the checkmark smoothly traces in after the spinner.
                    let leg1_len = 5.4;
                    let leg2_len = 10.6;
                    let total_len = leg1_len + leg2_len;
                    let drawn = icon_t * total_len;
                    let p = Path::new(|b| {
                        b.move_to(p0);
                        if drawn <= leg1_len {
                            let u = (drawn / leg1_len).clamp(0.0, 1.0);
                            b.line_to(Point::new(
                                p0.x + (p1.x - p0.x) * u,
                                p0.y + (p1.y - p0.y) * u,
                            ));
                        } else {
                            b.line_to(p1);
                            let u = ((drawn - leg1_len) / leg2_len).clamp(0.0, 1.0);
                            b.line_to(Point::new(
                                p1.x + (p2.x - p1.x) * u,
                                p1.y + (p2.y - p1.y) * u,
                            ));
                        }
                    });
                    frame.stroke(&p, stroke);
                }
            }
            ToastTone::Error => {
                if icon_t > 0.001 {
                    let r = 4.4 * (0.72 + 0.28 * icon_t);
                    frame.stroke(
                        &Path::line(Point::new(cx - r, cy - r), Point::new(cx + r, cy + r)),
                        stroke,
                    );
                    frame.stroke(
                        &Path::line(Point::new(cx + r, cy - r), Point::new(cx - r, cy + r)),
                        stroke,
                    );
                }
            }
            ToastTone::Warning => {
                if icon_t > 0.001 {
                    frame.stroke(
                        &Path::line(Point::new(cx, cy - 5.2), Point::new(cx, cy + 1.2)),
                        stroke,
                    );
                    frame.fill(&Path::circle(Point::new(cx, cy + 4.8), 1.35), icon_color);
                }
            }
            ToastTone::Info => {
                if icon_t > 0.001 {
                    frame.fill(&Path::circle(Point::new(cx, cy - 4.6), 1.35), icon_color);
                    frame.stroke(
                        &Path::line(Point::new(cx, cy - 1.0), Point::new(cx, cy + 5.2)),
                        stroke,
                    );
                }
            }
        }
        vec![frame.into_geometry()]
    }
}

/// Crisp vector close (`×`) or open-arrow (`→`) glyph for toast action buttons.
struct ToastActionGlyph {
    is_arrow: bool,
    color: Color,
}

impl canvas::Program<Message> for ToastActionGlyph {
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
        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width(1.5)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        if self.is_arrow {
            frame.stroke(
                &Path::line(Point::new(cx - 4.0, cy), Point::new(cx + 3.6, cy)),
                stroke,
            );
            let head = Path::new(|b| {
                b.move_to(Point::new(cx + 0.6, cy - 3.2));
                b.line_to(Point::new(cx + 3.8, cy));
                b.line_to(Point::new(cx + 0.6, cy + 3.2));
            });
            frame.stroke(&head, stroke);
        } else {
            frame.stroke(
                &Path::line(Point::new(cx - 3.6, cy - 3.6), Point::new(cx + 3.6, cy + 3.6)),
                stroke,
            );
            frame.stroke(
                &Path::line(Point::new(cx + 3.6, cy - 3.6), Point::new(cx - 3.6, cy + 3.6)),
                stroke,
            );
        }
        vec![frame.into_geometry()]
    }
}

fn toast_card<'a>(toast: &'a ToastItem, now: Instant) -> Element<'a, Message> {
    let progress = toast.anim.interpolate(0.0, 1.0, now);
    if progress <= 0.001 {
        return space().height(0.0).into();
    }

    let morph_t = toast.morph_anim.interpolate_with(|v| v, now).clamp(0.0, 1.0);
    let accent = if let Some(prev) = toast.prev_tone {
        crate::theme::mix(prev.accent(), toast.tone.accent(), morph_t)
    } else {
        toast.tone.accent()
    };
    let tid = toast.id;

    let status_emblem = container(
        Canvas::new(ToastStatusGlyph {
            tone: toast.tone,
            prev_tone: toast.prev_tone,
            morph_t,
            color: faded(accent, progress),
        })
        .width(18.0)
        .height(18.0),
    )
    .width(34.0)
    .height(34.0)
    .align_x(Horizontal::Center)
    .align_y(Vertical::Center)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(accent, 0.16 * progress))),
        border: Border {
            color: faded(accent, 0.36 * progress),
            width: 1.0,
            radius: 999.0.into(),
        },
        ..container::Style::default()
    });

    let close_btn = button(
        container(
            Canvas::new(ToastActionGlyph {
                is_arrow: false,
                color: faded(rgb(0xd4cfc9), progress),
            })
            .width(13.0)
            .height(13.0),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center),
    )
    .width(26.0)
    .height(26.0)
    .padding(0.0)
    .on_press(Message::NotificationToastDismiss(tid))
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                faded(rgba(0xffffff1a), progress)
            } else {
                Color::TRANSPARENT
            })),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 999.0.into(),
            },
            ..button::Style::default()
        }
    });

    let mut text_col: Vec<Element<'a, Message>> = vec![text(toast.title.as_str())
        .font(FONT_BOLD)
        .size(12.0)
        .color(faded(rgb(0xf5f2ee), progress))
        .width(Length::Fill)
        .into()];

    if !toast.message.is_empty() {
        text_col.push(
            text(toast.message.as_str())
                .font(FONT_LIGHT)
                .size(10.8)
                .color(faded(rgb(0xd4cfc9), progress))
                .width(Length::Fill)
                .into(),
        );
    }

    let mut actions: Vec<Element<'a, Message>> = Vec::new();
    if !toast.link.is_empty() {
        let nid = toast.notification_id.clone().unwrap_or_default();
        let link = toast.link.clone();
        actions.push(
            button(
                container(
                    Canvas::new(ToastActionGlyph {
                        is_arrow: true,
                        color: faded(accent, progress),
                    })
                    .width(14.0)
                    .height(14.0),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center),
            )
            .width(28.0)
            .height(28.0)
            .padding(0.0)
            .on_press(Message::NotificationToastOpen {
                toast_id: tid,
                notification_id: nid,
                link,
            })
            .style(move |_, status| {
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(faded(
                        accent,
                        (if hovered { 0.28 } else { 0.16 }) * progress,
                    ))),
                    border: Border {
                        color: faded(accent, 0.55 * progress),
                        width: 1.0,
                        radius: 9.0.into(),
                    },
                    ..button::Style::default()
                }
            })
            .into(),
        );
    }
    actions.push(close_btn.into());

    let border_tint = crate::theme::mix(rgba(0xffffff28), faded(accent, 0.55), 0.42);

    let inner_card = container(
        row![
            status_emblem,
            column(text_col).spacing(2.5).width(Length::Fill),
            row(actions).spacing(6.0).align_y(Vertical::Center),
        ]
        .spacing(12.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
    )
    .padding(Padding {
        top: 10.0,
        bottom: 10.0,
        left: 11.0,
        right: 11.0,
    })
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(
            rgb(0x16181c),
            (if crate::theme::is_light() { 0.72 } else { 0.62 }) * progress,
        ))),
        border: Border {
            color: faded(border_tint, progress),
            width: 1.15,
            radius: 18.0.into(),
        },
        shadow: Shadow {
            color: faded(rgba(0x000000b8), progress),
            offset: Vector::new(0.0, 14.0 * progress),
            blur_radius: 34.0 * progress,
        },
        ..container::Style::default()
    });

    let card = crate::components::kawase_blur::frosted_glass(inner_card, progress, 18.0);

    let drop_y = (1.0 - progress) * 10.0;
    container(iced::widget::opaque(
        mouse_area(card)
            .on_enter(Message::NotificationToastHover(tid, true))
            .on_exit(Message::NotificationToastHover(tid, false)),
    ))
    .padding(Padding {
        top: drop_y,
        bottom: 0.0,
        left: 0.0,
        right: 0.0,
    })
    .width(Length::Fill)
    .into()
}

/// Renders the top-center Dynamic Island stack of floating frosted-glass toast notifications.
pub fn toasts_view<'a>(n: &'a Notifications, size: Size, now: Instant) -> Element<'a, Message> {
    if n.toasts.is_empty() {
        return space().into();
    }

    let toast_w = (size.width - 40.0).clamp(280.0, 420.0);
    let cards: Vec<Element<'a, Message>> = n
        .toasts
        .iter()
        .map(|toast| toast_card(toast, now))
        .collect();

    let top_gap = if matches!(
        corevia_core::season::active_season(),
        corevia_core::season::Season::Christmas | corevia_core::season::Season::NewYear
    ) {
        28.0
    } else {
        12.0
    };

    container(container(column(cards).spacing(8.0).width(toast_w)).width(toast_w))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: title_bar::HEIGHT + top_gap,
            bottom: 20.0,
            left: 16.0,
            right: 16.0,
        })
        .align_x(Horizontal::Center)
        .align_y(Vertical::Top)
        .into()
}

/// Maps a backend notification kind string to its `ToastTone`.
fn category_tone(kind: &str) -> ToastTone {
    match kind {
        "PAYMENT_OVERDUE" | "PAYMENT_OVERDUE_ESCALATION" => ToastTone::Error,
        "PAYMENT_DUE_SOON" | "PAYMENT_DUE_TODAY" => ToastTone::Warning,
        "ORDER_ASSIGNED" | "REPEAT_SALE" => ToastTone::Success,
        _ => ToastTone::Info,
    }
}

/// Custom Iced widget that smoothly clips and slides a row vertically during
/// notification insert/dismiss animations based on `progress` in `[0.0, 1.0]`.
struct RevealRow<'a, M> {
    child: Element<'a, M>,
    progress: f32,
    bottom_gap: f32,
}

impl<'a, M> Widget<M, Theme, Renderer> for RevealRow<'a, M> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let p = self.progress.clamp(0.0, 1.0);
        let child_node = self
            .child
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let child_size = child_node.size();
        let total_h = (child_size.height + self.bottom_gap) * p;
        let slide_y = -(1.0 - p) * (child_size.height * 0.35).min(24.0);
        layout::Node::with_children(
            Size::new(child_size.width, total_h),
            vec![child_node.move_to(Point::new(0.0, slide_y))],
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(child_layout) = layout.children().next() else {
            return;
        };
        if self.progress >= 0.999 {
            self.child.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child_layout,
                cursor,
                viewport,
            );
            return;
        }
        let bounds = layout.bounds();
        if bounds.height <= 0.5 || bounds.width <= 0.5 {
            return;
        }
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        if clip.width <= 0.0 || clip.height <= 0.0 {
            return;
        }
        iced::advanced::Renderer::with_layer(renderer, clip, |renderer| {
            self.child.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child_layout,
                cursor,
                &clip,
            );
        });
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.child));
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(child_layout) = layout.children().next() {
            self.child.as_widget_mut().operate(
                &mut tree.children[0],
                child_layout,
                renderer,
                operation,
            );
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if let Some(child_layout) = layout.children().next() {
            self.child.as_widget_mut().update(
                &mut tree.children[0],
                event,
                child_layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        layout
            .children()
            .next()
            .map(|child_layout| {
                self.child.as_widget().mouse_interaction(
                    &tree.children[0],
                    child_layout,
                    cursor,
                    viewport,
                    renderer,
                )
            })
            .unwrap_or_default()
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        layout.children().next().and_then(|child_layout| {
            self.child.as_widget_mut().overlay(
                &mut tree.children[0],
                child_layout,
                renderer,
                viewport,
                translation,
            )
        })
    }
}

impl<'a, M: 'a> From<RevealRow<'a, M>> for Element<'a, M> {
    fn from(w: RevealRow<'a, M>) -> Self {
        Element::new(w)
    }
}

/// Renders a single persistent notification row inside the popover panel with
/// unread indicator dot, tone badge, open trigger, and dismiss button.
fn notification_row<'a>(
    item: &'a NotificationEntry,
    alpha: f32,
    reveal: f32,
    dismissing: bool,
) -> Element<'a, Message> {
    let reveal = reveal.clamp(0.0, 1.0);
    let eff_alpha = alpha * reveal;
    let fresh = if dismissing { 0.0 } else { 1.0 - reveal };
    let tone = category_tone(&item.kind);
    let accent = match tone {
        ToastTone::Error | ToastTone::Warning => tone.accent(),
        _ => crate::theme::seasonal_accent_color(),
    };
    let unread = !item.read;
    let id_open = item.id.clone();
    let id_dismiss = item.id.clone();
    let link = item.link.clone();

    let mut dismiss_btn = button(
        text("×")
            .font(FONT_LIGHT)
            .size(13.0)
            .color(faded(rgb(0x898d91), eff_alpha))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
    )
    .width(24.0)
    .height(24.0)
    .padding(0.0)
    .style(move |_, status| {
        let hovered =
            !dismissing && matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                faded(rgba(0xffffff18), eff_alpha)
            } else {
                Color::TRANSPARENT
            })),
            border: Border {
                radius: 6.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    });
    if !dismissing {
        dismiss_btn = dismiss_btn.on_press(Message::NotificationDismiss(id_dismiss));
    }

    let mut head_parts: Vec<Element<'a, Message>> = Vec::new();
    if unread {
        head_parts.push(
            container(space())
                .width(7.0)
                .height(7.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(faded(rgb(0xd97757), eff_alpha))),
                    border: Border {
                        radius: 3.5.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                })
                .into(),
        );
    }
    head_parts.push(
        text(item.title.as_str())
            .font(FONT_SEMIBOLD)
            .size(11.0)
            .color(faded(
                if unread { rgb(0xf5f2ee) } else { rgb(0xc2beb9) },
                eff_alpha,
            ))
            .width(Length::Fill)
            .into(),
    );
    if !item.date_display.is_empty() {
        head_parts.push(
            text(item.date_display.as_str())
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x7d8286), eff_alpha))
                .into(),
        );
    }

    let badge_el = container(
        Canvas::new(ToneGlyph {
            tone,
            color: faded(accent, eff_alpha),
        })
        .width(16.0)
        .height(16.0),
    )
    .width(30.0)
    .height(30.0)
    .align_x(Horizontal::Center)
    .align_y(Vertical::Center)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(accent, 0.16 * eff_alpha))),
        border: Border {
            color: faded(accent, 0.42 * eff_alpha),
            width: 1.0,
            radius: 15.0.into(),
        },
        ..container::Style::default()
    });

    let mut content_btn = button(
        row![
            badge_el,
            column![
                row(head_parts)
                    .spacing(6.0)
                    .align_y(Vertical::Center)
                    .width(Length::Fill),
                text(item.message.as_str())
                    .font(FONT_LIGHT)
                    .size(10.0)
                    .color(faded(
                        if unread { rgb(0xb8b4af) } else { rgb(0x898d91) },
                        eff_alpha,
                    ))
                    .width(Length::Fill),
            ]
            .spacing(4.0)
            .width(Length::Fill),
        ]
        .spacing(10.0)
        .align_y(Vertical::Top)
        .width(Length::Fill),
    )
    .width(Length::Fill)
    .padding(Padding {
        top: 10.0,
        bottom: 10.0,
        left: 10.0,
        right: 6.0,
    })
    .style(move |_, _| button::Style {
        background: None,
        ..button::Style::default()
    });
    if !dismissing {
        content_btn = content_btn.on_press(Message::NotificationOpen {
            id: id_open,
            link,
        });
    }

    let base_bg = if unread {
        crate::theme::mix(rgb(0x1f2226), accent, 0.08)
    } else {
        rgb(0x1f2226)
    };
    let border_col = if unread {
        faded(accent, (0.36 + 0.40 * fresh).min(1.0) * eff_alpha)
    } else if fresh > 0.001 {
        faded(accent, 0.45 * fresh * eff_alpha)
    } else {
        faded(crate::theme::mix(rgba(0xffffff16), accent, 0.22), eff_alpha)
    };

    container(
        row![
            container(content_btn).width(Length::Fill),
            container(dismiss_btn).padding(Padding {
                top: 8.0,
                right: 8.0,
                bottom: 0.0,
                left: 0.0,
            }),
        ]
        .align_y(Vertical::Top)
        .width(Length::Fill),
    )
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(base_bg, eff_alpha))),
        border: Border {
            color: border_col,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// Renders a compact header action link (`Mark all read` or `Clear all`) inside the panel.
fn panel_action_link(
    caption: &str,
    disabled: bool,
    on_press: Message,
    alpha: f32,
) -> Element<'_, Message> {
    let text_color = if disabled {
        rgb(0x5e6266)
    } else {
        rgb(0xb8b4af)
    };
    let mut b = button(
        text(caption)
            .font(FONT_MEDIUM)
            .size(9.5)
            .color(faded(text_color, alpha)),
    )
    .padding(Padding {
        top: 5.0,
        bottom: 5.0,
        left: 9.0,
        right: 9.0,
    })
    .style(move |_, status| {
        let hovered =
            !disabled && matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                faded(rgba(0xffffff14), alpha)
            } else {
                faded(rgba(0xffffff08), alpha)
            })),
            border: Border {
                color: faded(rgba(0xffffff14), alpha),
                width: 1.0,
                radius: 7.0.into(),
            },
            ..button::Style::default()
        }
    });
    if !disabled {
        b = b.on_press(on_press);
    }
    b.into()
}

/// Renders the anchored notification bell popover panel with unread count,
/// bulk actions, animated notification rows, and empty-state transition.
pub fn panel_view<'a>(
    n: &'a Notifications,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let progress = n.panel_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let panel_w = (size.width - 24.0).clamp(280.0, 416.0);
    let max_body_h = (size.height - title_bar::HEIGHT - 160.0).clamp(160.0, 440.0);
    let panel_x = (size.width - panel_w - 14.0).max(12.0);
    let panel_y = title_bar::HEIGHT + 8.0 - (1.0 - progress) * 10.0;

    let mut title_row: Vec<Element<'a, Message>> = vec![text("notifications.notifications")
        .font(FONT_BOLD)
        .size(14.5)
        .color(faded(rgb(0xf5f2ee), alpha))
        .into()];
    if n.unread_count > 0 {
        title_row.push(chip(badge_text(n.unread_count), rgb(0xd97757), alpha));
    }

    let dnd_active = n.dnd_enabled;
    let dnd_btn = button(
        row![
            container(space().width(6.0).height(6.0))
                .width(6.0)
                .height(6.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(faded(
                        if dnd_active { rgb(0xd97757) } else { rgb(0x898d91) },
                        alpha,
                    ))),
                    border: Border {
                        radius: 999.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                }),
            text("notifications.dnd_label")
                .font(FONT_MEDIUM)
                .size(9.5)
                .color(faded(
                    if dnd_active { rgb(0xf5f2ee) } else { rgb(0xa8a39e) },
                    alpha,
                )),
        ]
        .spacing(5.0)
        .align_y(Vertical::Center),
    )
    .padding([4.0, 9.0])
    .on_press(Message::NotificationsToggleDnd)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if dnd_active {
            faded(rgb(0xd97757), if hovered { 0.28 } else { 0.18 } * alpha)
        } else {
            faded(
                if hovered { rgb(0x2d3036) } else { rgb(0x212428) },
                alpha,
            )
        };
        button::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: faded(
                    if dnd_active { rgb(0xd97757) } else { rgba(0xffffff18) },
                    if dnd_active { 0.55 * alpha } else { alpha },
                ),
                width: 1.0,
                radius: 8.0.into(),
            },
            ..button::Style::default()
        }
    });

    let header = column![
        row![
            column![
                row(title_row).spacing(8.0).align_y(Vertical::Center),
                text(unread_subtitle(n.unread_count))
                    .font(FONT_LIGHT)
                    .size(10.0)
                    .color(faded(rgb(0x898d91), alpha)),
            ]
            .spacing(3.0)
            .width(Length::Fill),
            dnd_btn,
        ]
        .spacing(8.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
        row![
            panel_action_link(
                "notifications.mark_all_read",
                n.unread_count == 0,
                Message::NotificationsReadAll,
                alpha,
            ),
            panel_action_link(
                "notifications.clear_all",
                !n.has_active_items(),
                Message::NotificationsClearAll,
                alpha,
            ),
        ]
        .spacing(8.0)
        .width(Length::Fill),
    ]
    .spacing(10.0)
    .width(Length::Fill);

    let empty_reveal = n.empty_anim.interpolate(0.0, 1.0, now).clamp(0.0, 1.0);
    let make_empty = |k: f32| -> Element<'a, Message> {
        let ea = alpha * k;
        RevealRow {
            child: container(
                column![
                    tone_badge(ToastTone::Success, ea),
                    text("notifications.no_notifications_yet")
                        .font(FONT_SEMIBOLD)
                        .size(11.5)
                        .color(faded(rgb(0xd8d4cf), ea)),
                    text("notifications.new_events_will_appear_here_automatically")
                        .font(FONT_SEMIBOLD)
                        .size(9.5)
                        .color(faded(rgb(0x7d8286), ea)),
                ]
                .spacing(6.0)
                .align_x(Horizontal::Center)
                .width(Length::Fill),
            )
            .padding(28.0)
            .width(Length::Fill)
            .into(),
            progress: k,
            bottom_gap: 0.0,
        }
        .into()
    };

    let body: Element<'a, Message> = if n.items.is_empty() {
        make_empty(empty_reveal.max(0.001))
    } else {
        let reveals: Vec<f32> = n
            .items
            .iter()
            .map(|item| {
                n.item_anims
                    .get(&item.id)
                    .map(|a| a.interpolate(0.0, 1.0, now))
                    .unwrap_or_else(|| {
                        if n.dismissing_ids.contains(&item.id) {
                            0.0
                        } else {
                            1.0
                        }
                    })
            })
            .collect();

        let rows: Vec<Element<'a, Message>> = n
            .items
            .iter()
            .enumerate()
            .map(|(idx, item)| {
                let reveal = reveals[idx];
                let dismissing = n.dismissing_ids.contains(&item.id);
                let next_max_reveal = reveals[idx + 1..]
                    .iter()
                    .copied()
                    .fold(0.0_f32, f32::max);
                let bottom_gap = 8.0 * next_max_reveal;
                RevealRow {
                    child: notification_row(item, alpha, reveal, dismissing),
                    progress: reveal,
                    bottom_gap,
                }
                .into()
            })
            .collect();

        let list_max_h = if !n.has_active_items() && empty_reveal > 0.001 {
            (max_body_h * (1.0 - empty_reveal)).max(0.0)
        } else {
            max_body_h
        };
        let list_el = crate::components::controls::modal_scroll(
            container(column(rows).width(Length::Fill))
                .padding(Padding {
                    top: 4.0,
                    bottom: 4.0,
                    left: 0.0,
                    right: 0.0,
                })
                .width(Length::Fill),
            list_max_h,
            alpha,
        );
        if empty_reveal > 0.001 {
            container(
                column![list_el, make_empty(empty_reveal)].width(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Shrink)
            .max_height(max_body_h)
            .into()
        } else {
            list_el
        }
    };

    let mut content_col = column![header, divider(rgba(0xffffff16), alpha), body]
        .spacing(12.0)
        .width(Length::Fill);

    if n.has_active_items() && n.total_pages > 1 {
        let pager_btn = |glyph: &'static str, enabled: bool, target_page: usize| -> Element<'a, Message> {
            button(
                text(glyph)
                    .font(FONT_SEMIBOLD)
                    .size(12.0)
                    .color(faded(
                        if enabled { rgb(0xf0ece8) } else { rgb(0x63676c) },
                        alpha,
                    )),
            )
            .padding([4.0, 10.0])
            .on_press_maybe(enabled.then_some(Message::NotificationsPageSelected(target_page)))
            .style(move |_, _| button::Style {
                background: Some(Background::Color(faded(rgb(0x23272c), alpha))),
                border: Border {
                    color: faded(rgba(0xffffff16), alpha),
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..button::Style::default()
            })
            .into()
        };

        let prev_el = pager_btn("←", n.page > 0, n.page.saturating_sub(1));
        let next_el = pager_btn("→", n.page + 1 < n.total_pages, n.page + 1);

        let pager = row![
            prev_el,
            space().width(Length::Fill),
            text(format!("{} / {}", n.page + 1, n.total_pages))
                .font(FONT_MEDIUM)
                .size(10.5)
                .color(faded(rgb(0xa5a19d), alpha)),
            space().width(Length::Fill),
            next_el,
        ]
        .align_y(Vertical::Center)
        .width(Length::Fill);

        content_col = content_col
            .push(divider(rgba(0xffffff16), alpha))
            .push(pager);
    }

    popover_overlay(
        content_col.into(),
        panel_w,
        panel_x,
        panel_y,
        progress,
        alpha,
        Message::Noop,
        Message::NotificationsClosePanel,
    )
}
