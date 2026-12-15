//! Shared `iced::Animation<bool>` and transition helpers.
//!
//! Centralizes smooth `EaseInOutCubic` curves and spring presets used across
//! Corevia Client views for modal sheets, page transitions, sidebar
//! disclosure groups, and in-page card/tab switches.

use iced::animation::Easing;
use iced::Animation;
pub use iced_anim::spring::Motion;
use std::time::{Duration, Instant};

/// Smooth macOS spring (`360 ms`, `damping: 1.0`) for sidebar disclosure groups.
pub const MACOS_SNAPPY: Motion = Motion {
    response: Duration::from_millis(360),
    damping: 1.0,
};

/// Evaluates a smooth cubic S-curve (`EaseInOutCubic`) with zero velocity at both ends.
pub fn smooth_ease_in_out(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) * 0.5
    }
}

/// Deterministic timestamp-driven transition timer.
#[derive(Debug, Clone)]
pub struct MacSpring {
    started_at: Instant,
    duration: Duration,
    active: bool,
}

impl MacSpring {
    /// Creates a settled transition timer with `duration_ms`.
    pub fn new(duration_ms: u64) -> Self {
        Self {
            started_at: Instant::now(),
            duration: Duration::from_millis(duration_ms.max(1)),
            active: false,
        }
    }

    /// Starts the transition anchored at `now`.
    pub fn restart(&mut self, now: Instant) {
        self.started_at = now;
        self.active = true;
    }

    /// Advances completion state at `now`.
    pub fn tick(&mut self, now: Instant) {
        if self.active && now.saturating_duration_since(self.started_at) >= self.duration {
            self.active = false;
        }
    }

    /// Returns normalized linear progress in `0.0..=1.0` at `now`.
    pub fn progress(&self, now: Instant) -> f32 {
        if !self.active {
            return 1.0;
        }
        (now.saturating_duration_since(self.started_at).as_secs_f32()
            / self.duration.as_secs_f32())
        .clamp(0.0, 1.0)
    }

    /// Returns `true` while the transition is still actively running at `now`.
    pub fn is_animating_at(&self, now: Instant) -> bool {
        self.active && now.saturating_duration_since(self.started_at) < self.duration
    }
}

/// Creates a boolean animation using `EaseInOutCubic` over `ms` milliseconds,
/// providing zero initial jerk for modal entrances, subtabs, and content reveals.
pub fn anim_out(initial: bool, ms: u64) -> Animation<bool> {
    Animation::new(initial)
        .easing(Easing::EaseInOutCubic)
        .duration(Duration::from_millis(ms))
}

/// Creates a boolean animation using `EaseInOutCubic` over `ms` milliseconds
/// for symmetric transitions such as theme blends or panel slides.
pub fn anim_in_out(initial: bool, ms: u64) -> Animation<bool> {
    Animation::new(initial)
        .easing(Easing::EaseInOutCubic)
        .duration(Duration::from_millis(ms))
}

/// Returns the standard smooth modal sheet transition (`false` initial, `300 ms`, `EaseInOutCubic`).
pub fn modal_anim() -> Animation<bool> {
    anim_out(false, 300)
}

/// Returns the standard in-page card/tab/mode transition (`true` initial, `240 ms`, `EaseInOutCubic`).
pub fn subtab_anim() -> Animation<bool> {
    anim_out(true, 240)
}

/// Starts a gentle `240 ms` `EaseInOutCubic` settle for an in-page card, tab, or mode switch.
pub fn trigger_subtab_anim(anim: &mut Animation<bool>, now: Instant) {
    *anim = anim_out(false, 240);
    anim.go_mut(true, now);
}

/// Computes the gentle `0.72..1.0` opacity multiplier for an active `subtab_anim` without blanking content.
pub fn subtab_alpha(base_alpha: f32, anim: &Animation<bool>, now: Instant) -> f32 {
    let t = anim.interpolate(0.0, 1.0, now);
    base_alpha * (0.72 + 0.28 * t)
}

/// Returns the standard page content fade-in transition (`true` initial, `400 ms`, `EaseInOutCubic`).
pub fn content_anim() -> Animation<bool> {
    anim_out(true, 400)
}

/// Ensures `anim` transitions toward `true` at `now` without resetting opacity to `0.0`.
pub fn restart_content_anim(anim: &mut Animation<bool>, _ms: u64, now: Instant) {
    anim.go_mut(true, now);
}

/// Returns `true` if any `(is_open, anim)` pair is logically open or still visibly non-zero (`> 0.001`).
pub fn any_modal_visible(modals: &[(bool, &Animation<bool>)], now: Instant) -> bool {
    modals
        .iter()
        .any(|&(open, anim)| open || anim.interpolate(0.0, 1.0, now) > 0.001)
}

/// Returns `true` if at least one animation in `anims` is actively interpolating at `now`.
pub fn any_animating(anims: &[&Animation<bool>], now: Instant) -> bool {
    anims.iter().any(|anim| anim.is_animating(now))
}

/// Opens a delete-confirmation modal only when an item is currently selected (`has_selected`),
/// clearing `delete_busy` and starting `delete_anim` toward `true`.
pub fn open_delete_state(
    has_selected: bool,
    delete_open: &mut bool,
    delete_busy: &mut bool,
    delete_anim: &mut Animation<bool>,
    now: Instant,
) {
    if !has_selected {
        return;
    }
    *delete_busy = false;
    *delete_open = true;
    delete_anim.go_mut(true, now);
}

/// Closes a delete-confirmation modal and starts `delete_anim` fading back to `false`.
pub fn close_delete_state(
    delete_open: &mut bool,
    delete_anim: &mut Animation<bool>,
    now: Instant,
) {
    *delete_open = false;
    delete_anim.go_mut(false, now);
}
