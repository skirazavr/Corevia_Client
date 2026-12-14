//! Custom 32 px frameless window title bar matching `crates/gui/src/components/title_bar.rs`.
//!
//! Renders platform window controls (macOS traffic lights on the left, Windows caption
//! buttons on the right), the cached Corevia PNG app logo, drag-to-move / double-click-to-zoom
//! region, and right-aligned Settings gear (unauthenticated) or Notification Bell + User Avatar
//! (authenticated).

use crate::components::icons::{bell_icon, gear_icon, window_control_icon, WindowControlKind};
use crate::theme::{logo_image, Palette, FONT_FAMILY};
use corevia_core::notifications::badge_text;
use gpui::{
    div, img, prelude::FluentBuilder, px, rgb, App, FontWeight, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window,
    WindowControlArea,
};

pub const HEIGHT: f32 = 32.0;

pub struct TitleBarProps<'a> {
    pub palette: Palette,
    pub maximized: bool,
    pub authenticated: bool,
    pub unread_count: usize,
    pub notifications_open: bool,
    pub settings_open: bool,
    pub initials: &'a str,
}

pub fn render_title_bar(
    props: TitleBarProps<'_>,
    on_toggle_settings: impl Fn(&mut Window, &mut App) + 'static,
    on_toggle_notifications: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let p = props.palette;

    let logo = div()
        .w(px(48.0))
        .h(px(HEIGHT))
        .pt(px(4.0))
        .pl(px(12.0))
        .flex()
        .items_start()
        .child(
            img(logo_image(p.light))
                .w(px(24.0))
                .h(px(24.0))
                .object_fit(ObjectFit::Contain),
        );

    let drag_area = div()
        .id("titlebar-drag")
        .flex_1()
        .h(px(HEIGHT))
        .window_control_area(WindowControlArea::Drag)
        .on_click(|event, window, _| {
            if event.click_count() == 2 {
                window.zoom_window();
            }
        });

    let hover_bg = p.rgba(0xffffff14);
    let active_bg = p.rgba(0xd9775722);

    let mut bar = div()
        .w_full()
        .h(px(HEIGHT))
        .flex()
        .items_center()
        .font_family(FONT_FAMILY);

    #[cfg(target_os = "macos")]
    {
        let traffic = div()
            .h(px(HEIGHT))
            .pl(px(12.0))
            .pr(px(6.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .id("macos-close")
                    .w(px(12.0))
                    .h(px(12.0))
                    .rounded(px(6.0))
                    .bg(rgb(0xFF5F56))
                    .cursor_pointer()
                    .on_click(|_, window, _| window.remove_window()),
            )
            .child(
                div()
                    .id("macos-minimize")
                    .w(px(12.0))
                    .h(px(12.0))
                    .rounded(px(6.0))
                    .bg(rgb(0xFFBD2E))
                    .cursor_pointer()
                    .on_click(|_, window, _| window.minimize_window()),
            )
            .child(
                div()
                    .id("macos-zoom")
                    .w(px(12.0))
                    .h(px(12.0))
                    .rounded(px(6.0))
                    .bg(rgb(0x27C93F))
                    .cursor_pointer()
                    .on_click(|_, window, _| window.zoom_window()),
            );
        bar = bar.child(traffic);
    }

    bar = bar.child(logo).child(drag_area);

    if props.authenticated {
        let bell_color = if props.notifications_open || props.unread_count > 0 {
            p.accent()
        } else {
            p.c(0xc8c4bf)
        };
        let notif_open = props.notifications_open;
        let bell_btn = div()
            .id("titlebar-bell")
            .relative()
            .w(px(46.0))
            .h(px(HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(notif_open, |el| el.bg(active_bg))
            .hover(move |s| s.bg(if notif_open { active_bg } else { hover_bg }))
            .on_click(move |_, window, cx| on_toggle_notifications(window, cx))
            .child(bell_icon(bell_color, 17.0))
            .when(props.unread_count > 0, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(3.0))
                        .right(px(5.0))
                        .h(px(14.0))
                        .px(px(4.0))
                        .rounded(px(7.0))
                        .bg(p.accent())
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(8.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.c(0x1a1d21))
                        .child(SharedString::from(badge_text(props.unread_count))),
                )
            });

        let settings_open = props.settings_open;
        let initials = props.initials.to_string();
        let avatar_btn = div()
            .id("titlebar-avatar")
            .w(px(46.0))
            .h(px(HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(settings_open, |el| el.bg(active_bg))
            .hover(move |s| s.bg(if settings_open { active_bg } else { hover_bg }))
            .on_click(move |_, window, cx| on_toggle_settings(window, cx))
            .child(
                div()
                    .w(px(24.0))
                    .h(px(24.0))
                    .rounded(px(12.0))
                    .p(px(1.0))
                    .when(settings_open, |el| el.border_1().border_color(p.accent()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .w(px(20.0))
                            .h(px(20.0))
                            .rounded(px(10.0))
                            .bg(p.c(0x30231f))
                            .border_1()
                            .border_color(p.rgba(0xd9775766))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(9.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_nav_active())
                            .child(SharedString::from(initials)),
                    ),
            );

        bar = bar.child(bell_btn).child(avatar_btn);
    } else {
        let settings_open = props.settings_open;
        let gear_color = if settings_open {
            p.accent()
        } else {
            p.c(0xc8c4bf)
        };
        let gear_btn = div()
            .id("titlebar-settings")
            .w(px(46.0))
            .h(px(HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(settings_open, |el| el.bg(active_bg))
            .hover(move |s| s.bg(if settings_open { active_bg } else { hover_bg }))
            .on_click(move |_, window, cx| on_toggle_settings(window, cx))
            .child(gear_icon(gear_color, 16.5));
        bar = bar.child(gear_btn);
    }

    #[cfg(not(target_os = "macos"))]
    {
        let caption_fg = p.c(0xd8d4cf);
        let min_btn = div()
            .id("titlebar-min")
            .w(px(46.0))
            .h(px(HEIGHT))
            .window_control_area(WindowControlArea::Min)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .on_click(|_, window, _| window.minimize_window())
            .child(window_control_icon(WindowControlKind::Minimize, caption_fg));

        let max_kind = if props.maximized {
            WindowControlKind::Restore
        } else {
            WindowControlKind::Maximize
        };
        let max_btn = div()
            .id("titlebar-max")
            .w(px(46.0))
            .h(px(HEIGHT))
            .window_control_area(WindowControlArea::Max)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .on_click(|_, window, _| window.zoom_window())
            .child(window_control_icon(max_kind, caption_fg));

        let close_btn = div()
            .id("titlebar-close")
            .w(px(46.0))
            .h(px(HEIGHT))
            .window_control_area(WindowControlArea::Close)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(0xE81123)))
            .on_click(|_, window, _| window.remove_window())
            .child(window_control_icon(WindowControlKind::Close, caption_fg));

        bar = bar.child(min_btn).child(max_btn).child(close_btn);
    }

    bar
}
