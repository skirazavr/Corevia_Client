//! Shared `iced::Animation<bool>` and `iced_anim::Spring<f32>` constructors & helpers.
//!
//! Centralizes standard Apple macOS / SwiftUI spring presets and easing curves
//! used across Corevia Client views for modal sheets, page transitions, sidebar
//! disclosure groups, and in-page tab switches.

use iced::animation::Easing;
use iced::Animation;
pub use iced_anim::spring::Motion;
use iced_anim::{Event as AnimEvent, Spring};
use std::time::{Duration, Instant};

/// Critically-damped macOS smooth spring (`280 ms`, `damping: 1.0`, zero bounce) for pages and tabs.
pub const MACOS_SMOOTH: Motion = Motion {
    response: Duration::from_millis(280),
    damping: 1.0,
};

/// Crisp macOS snappy spring (`220 ms`, `damping: 0.90`) for sidebar disclosure groups & highlights.
pub const MACOS_SNAPPY: Motion = Motion {
    response: Duration::from_millis(220),
    damping: 0.90,
};

/// Apple `NSWindow.beginSheet` / SwiftUI `.sheet` spring (`320 ms`, `damping: 0.92`).
#[allow(dead_code)]
pub const MACOS_SHEET: Motion = Motion {
    response: Duration::from_millis(320),
    damping: 0.92,
};

/// Apple `NSPopover` spring (`200 ms`, `damping: 0.92`).
#[allow(dead_code)]
pub const MACOS_POPOVER: Motion = Motion {
    response: Duration::from_millis(200),
    damping: 0.92,
};

/// Physics-driven scalar spring powered by `iced_anim::Spring<f32>`.
#[derive(Debug, Clone)]
pub struct MacSpring {
    inner: Spring<f32>,
}

impl MacSpring {
    /// Creates a resting spring at `initial` using `motion`.
    pub fn new(initial: f32, motion: Motion) -> Self {
        Self {
            inner: Spring::new(initial).with_motion(motion),
        }
    }

    /// Resets the spring immediately to `value` and animates toward `target`.
    pub fn reset_to(&mut self, value: f32, target: f32) {
        self.inner.update(AnimEvent::SettleAt(value));
        self.inner.update(AnimEvent::Target(target));
    }

    /// Advances the spring physics simulation to `now`.
    pub fn tick(&mut self, now: Instant) {
        self.inner.tick(now);
    }

    /// Returns the current interpolated spring value.
    pub fn value(&self) -> f32 {
        *self.inner.value()
    }

    /// Returns `true` while the spring still has kinetic energy or has not settled at its target.
    pub fn is_animating(&self) -> bool {
        self.inner.has_energy()
    }
}

/// Creates a boolean animation using `EaseOutQuart` over `ms` milliseconds,
/// typically used for modal entrances and content reveals.
pub fn anim_out(initial: bool, ms: u64) -> Animation<bool> {
    Animation::new(initial)
        .easing(Easing::EaseOutQuart)
        .duration(Duration::from_millis(ms))
}

/// Creates a boolean animation using `EaseInOutCubic` over `ms` milliseconds
/// for symmetric transitions such as theme blends or panel slides.
pub fn anim_in_out(initial: bool, ms: u64) -> Animation<bool> {
    Animation::new(initial)
        .easing(Easing::EaseInOutCubic)
        .duration(Duration::from_millis(ms))
}

/// Returns the standard macOS-style sheet modal transition (`false` initial, `240 ms`, `EaseOutQuart`).
pub fn modal_anim() -> Animation<bool> {
    anim_out(false, 240)
}

/// Returns the standard in-page tab/mode/filter transition (`true` initial, `140 ms`, `EaseOutQuart`).
pub fn subtab_anim() -> Animation<bool> {
    anim_out(true, 140)
}

/// Starts a crisp zero-reflow fade settle for an in-page tab, mode, or filter switch.
pub fn trigger_subtab_anim(anim: &mut Animation<bool>, now: Instant) {
    *anim = anim_out(false, 140);
    anim.go_mut(true, now);
}

/// Computes the smooth `0.50..1.0` opacity multiplier for an active `subtab_anim`.
pub fn subtab_alpha(base_alpha: f32, anim: &Animation<bool>, now: Instant) -> f32 {
    let t = anim.interpolate(0.0, 1.0, now);
    base_alpha * (0.50 + 0.50 * t)
}

/// Returns the standard page content fade-in transition (`true` initial, `260 ms`, `EaseOutQuart`).
pub fn content_anim() -> Animation<bool> {
    anim_out(true, 260)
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
