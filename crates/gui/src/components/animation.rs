//! Shared `iced::Animation<bool>` and `iced_anim::Spring<f32>` constructors & helpers.
//!
//! Centralizes standard Apple macOS / SwiftUI spring presets and easing curves
//! used across Corevia Client views for modal sheets, page transitions, sidebar
//! disclosure groups, and in-page tab switches.

use iced::animation::Easing;
use iced::Animation;
pub use iced_anim::spring::Motion;
use std::time::{Duration, Instant};

/// Evaluates a smooth cubic S-curve (`EaseInOutCubic`) with zero velocity at both ends.
pub fn smooth_ease_in_out(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) * 0.5
    }
}

/// Evaluates Apple's `cubic-bezier(0.22, 1.0, 0.36, 1.0)` curve for `t` in `0.0..=1.0`.
#[allow(dead_code)]
pub fn apple_ease_out(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x <= 0.0 || x >= 1.0 {
        return x;
    }
    // Control points P1 = (0.22, 1.0), P2 = (0.36, 1.0)
    let mut u = x;
    for _ in 0..4 {
        let inv = 1.0 - u;
        let bx = 3.0 * inv * inv * u * 0.22 + 3.0 * inv * u * u * 0.36 + u * u * u;
        let dbx = 3.0 * inv * inv * 0.22
            + 6.0 * inv * u * (0.36 - 0.22)
            + 3.0 * u * u * (1.0 - 0.36);
        if dbx.abs() < 1e-5 {
            break;
        }
        u = (u - (bx - x) / dbx).clamp(0.0, 1.0);
    }
    let inv = 1.0 - u;
    let y = 3.0 * inv * inv * u * 1.0 + 3.0 * inv * u * u * 1.0 + u * u * u;
    y.clamp(0.0, 1.0)
}

/// Smooth critically-damped macOS spring (`440 ms`, `damping: 1.0`, zero bounce) for pages and tabs.
#[allow(dead_code)]
pub const MACOS_SMOOTH: Motion = Motion {
    response: Duration::from_millis(440),
    damping: 1.0,
};

/// Smooth macOS spring (`360 ms`, `damping: 1.0`) for sidebar disclosure groups & highlights.
pub const MACOS_SNAPPY: Motion = Motion {
    response: Duration::from_millis(360),
    damping: 1.0,
};

/// Apple `NSWindow.beginSheet` / SwiftUI `.sheet` spring (`460 ms`, `damping: 0.98`).
#[allow(dead_code)]
pub const MACOS_SHEET: Motion = Motion {
    response: Duration::from_millis(460),
    damping: 0.98,
};

/// Apple `NSPopover` spring (`340 ms`, `damping: 1.0`).
#[allow(dead_code)]
pub const MACOS_POPOVER: Motion = Motion {
    response: Duration::from_millis(340),
    damping: 1.0,
};

/// Deterministic timestamp-driven transition using Apple's `cubic-bezier(0.22, 1.0, 0.36, 1.0)` curve.
#[derive(Debug, Clone)]
pub struct MacSpring {
    from: f32,
    to: f32,
    started_at: Instant,
    duration: Duration,
    active: bool,
}

impl MacSpring {
    /// Creates a settled transition at `initial` with `duration_ms`.
    pub fn new(initial: f32, duration_ms: u64) -> Self {
        Self {
            from: initial,
            to: initial,
            started_at: Instant::now(),
            duration: Duration::from_millis(duration_ms.max(1)),
            active: false,
        }
    }

    /// Starts animating from `from` toward `to` anchored at `now`.
    pub fn reset_to(&mut self, from: f32, to: f32, now: Instant) {
        self.from = from;
        self.to = to;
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

    /// Returns the eased interpolated value at `now`.
    pub fn value_at(&self, now: Instant) -> f32 {
        if !self.active {
            return self.to;
        }
        self.from + (self.to - self.from) * smooth_ease_in_out(self.progress(now))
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

/// Returns the standard macOS-style sheet modal transition (`false` initial, `360 ms`, `EaseOutCubic`).
pub fn modal_anim() -> Animation<bool> {
    anim_out(false, 360)
}

/// Returns the standard in-page tab/mode/filter transition (`true` initial, `280 ms`, `EaseOutCubic`).
pub fn subtab_anim() -> Animation<bool> {
    anim_out(true, 280)
}

/// Starts a smooth zero-reflow fade settle for an in-page tab, mode, or filter switch.
pub fn trigger_subtab_anim(anim: &mut Animation<bool>, now: Instant) {
    *anim = anim_out(false, 280);
    anim.go_mut(true, now);
}

/// Computes the smooth `0.20..1.0` opacity multiplier for an active `subtab_anim`.
pub fn subtab_alpha(base_alpha: f32, anim: &Animation<bool>, now: Instant) -> f32 {
    let t = anim.interpolate(0.0, 1.0, now);
    base_alpha * (0.20 + 0.80 * t)
}

/// Returns the standard page content fade-in transition (`true` initial, `360 ms`, `EaseOutCubic`).
pub fn content_anim() -> Animation<bool> {
    anim_out(true, 360)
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
