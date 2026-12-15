//! Shared `iced::Animation<bool>` constructors and state-query helpers.
//!
//! Centralizes standard easing curves and durations used across Corevia Client views
//! for modal fade/slide transitions, page content refreshes, and animation frame polling.

use iced::animation::Easing;
use iced::Animation;
use std::time::{Duration, Instant};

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

/// Returns the standard modal scale-pop transition (`false` initial, `220 ms`, `EaseOutQuart`).
pub fn modal_anim() -> Animation<bool> {
    anim_out(false, 220)
}

/// Returns the standard in-page tab/mode/filter transition (`true` initial, `180 ms`, `EaseOutQuart`).
pub fn subtab_anim() -> Animation<bool> {
    anim_out(true, 180)
}

/// Starts a smooth horizontal micro-glide transition for an in-page tab, mode, or filter switch.
pub fn trigger_subtab_anim(anim: &mut Animation<bool>, now: Instant) {
    *anim = anim_out(false, 180);
    anim.go_mut(true, now);
}

/// Computes the smooth `0.28..1.0` opacity multiplier for an active `subtab_anim`.
pub fn subtab_alpha(base_alpha: f32, anim: &Animation<bool>, now: Instant) -> f32 {
    let t = anim.interpolate(0.0, 1.0, now);
    base_alpha * (0.28 + 0.72 * t)
}

/// Computes the smooth `10.0 -> 0.0` horizontal micro-glide offset for an active `subtab_anim`.
pub fn subtab_offset_x(anim: &Animation<bool>, now: Instant) -> f32 {
    let t = anim.interpolate(0.0, 1.0, now);
    (1.0 - t) * 10.0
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
