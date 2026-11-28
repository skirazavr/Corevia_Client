use iced::animation::Easing;
use iced::Animation;
use std::time::{Duration, Instant};

pub fn anim_out(initial: bool, ms: u64) -> Animation<bool> {
    Animation::new(initial)
        .easing(Easing::EaseOutQuart)
        .duration(Duration::from_millis(ms))
}

pub fn anim_in_out(initial: bool, ms: u64) -> Animation<bool> {
    Animation::new(initial)
        .easing(Easing::EaseInOutCubic)
        .duration(Duration::from_millis(ms))
}

pub fn modal_anim() -> Animation<bool> {
    anim_out(false, 210)
}

pub fn content_anim() -> Animation<bool> {
    anim_out(true, 260)
}

pub fn restart_content_anim(anim: &mut Animation<bool>, ms: u64, now: Instant) {
    *anim = anim_out(false, ms);
    anim.go_mut(true, now);
}

pub fn any_modal_visible(modals: &[(bool, &Animation<bool>)], now: Instant) -> bool {
    modals
        .iter()
        .any(|&(open, anim)| open || anim.interpolate(0.0, 1.0, now) > 0.001)
}

pub fn any_animating(anims: &[&Animation<bool>], now: Instant) -> bool {
    anims.iter().any(|anim| anim.is_animating(now))
}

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

pub fn close_delete_state(
    delete_open: &mut bool,
    delete_anim: &mut Animation<bool>,
    now: Instant,
) {
    *delete_open = false;
    delete_anim.go_mut(false, now);
}
