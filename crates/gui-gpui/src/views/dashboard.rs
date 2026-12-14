//! 1-to-1 GPUI Dashboard matching `crates/gui/src/views/shell.rs::dashboard_layer`:
//! header with role chip + Refresh button, 4-column KPI strip with 3 px left accent
//! strips, and full-width section cards (Needs Attention, Active Deals, Payment Control).

use crate::components::icons::help_icon;
use crate::theme::Palette;
use corevia_core::i18n;
use corevia_core::notifications::NotificationEntry;
use corevia_core::orders::{format_eur, OrderEntry};
use corevia_core::payments::DebtorEntry;
use corevia_core::session::Session;
use corevia_core::tasks::{format_due, TaskBoard};
use gpui::{
    div, prelude::FluentBuilder, px, App, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, Window,
};

#[derive(Default)]
pub struct DashboardState {
    pub loading: bool,
    pub error: String,
    pub orders: Vec<OrderEntry>,
    pub tasks: TaskBoard,
    pub clients_count: usize,
    pub debtors: Vec<DebtorEntry>,
    pub notifications: Vec<NotificationEntry>,
    pub unread_notifications: usize,
}

fn chip(label: impl Into<SharedString>, tint: Rgba, p: Palette) -> impl IntoElement {
    div()
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(999.0))
        .bg(p.chip_bg(tint))
        .border_1()
        .border_color(p.chip_border(tint))
        .text_size(px(9.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tint)
        .child(label.into())
}

fn brief_kpi_card(
    id: &'static str,
    title: impl Into<SharedString>,
    value: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    accent: Rgba,
    p: Palette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let mut strip_col = accent;
    strip_col.a = 0.85;
    let hover_bg = p.bg_card_hover();
    let hover_border = p.rgba(0xd9775766);

    div()
        .id(id)
        .flex_1()
        .min_w(px(140.0))
        .h(px(104.0))
        .py(px(15.0))
        .pl(px(14.0))
        .pr(px(16.0))
        .rounded(px(14.0))
        .bg(p.bg_card())
        .border_1()
        .border_color(p.border_card())
        .shadow(p.card_shadow(1.0))
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .on_click(move |_, window, cx| on_click(window, cx))
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .w(px(3.0))
                .h_full()
                .rounded(px(2.0))
                .bg(strip_col),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .text_size(px(9.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_muted())
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_size(px(23.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text_primary())
                        .child(value.into()),
                )
                .child(
                    div()
                        .text_size(px(9.5))
                        .font_weight(FontWeight::LIGHT)
                        .text_color(p.text_muted())
                        .child(subtitle.into()),
                ),
        )
}

fn brief_row_item(
    dot_color: Rgba,
    title: impl Into<SharedString>,
    meta: impl Into<SharedString>,
    right_value: Option<(String, Rgba)>,
    badge: Option<(String, Rgba)>,
    p: Palette,
) -> impl IntoElement {
    let row_bg = p.c(0x1f2226);
    let row_hover_bg = p.c(0x282b30);
    let row_border = p.rgba(0xffffff12);
    let row_hover_border = p.rgba(0xd9775766);

    let mut row = div()
        .w_full()
        .py(px(11.0))
        .px(px(14.0))
        .rounded(px(10.0))
        .bg(row_bg)
        .border_1()
        .border_color(row_border)
        .hover(move |s| s.bg(row_hover_bg).border_color(row_hover_border))
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(div().w(px(6.0)).h(px(6.0)).rounded(px(3.0)).bg(dot_color))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_bright())
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_size(px(9.5))
                        .font_weight(FontWeight::LIGHT)
                        .text_color(p.text_muted())
                        .child(meta.into()),
                ),
        );

    if let Some((val, col)) = right_value {
        row = row.child(
            div()
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(col)
                .child(SharedString::from(val)),
        );
    }

    if let Some((lbl, tint)) = badge {
        row = row.child(chip(lbl, tint, p));
    }

    row
}

fn brief_section_card(
    id: &'static str,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    count: Option<usize>,
    action_label: impl Into<SharedString>,
    rows: Vec<gpui::AnyElement>,
    p: Palette,
    on_action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let mut title_row = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::BOLD)
                .text_color(p.text_primary())
                .child(title.into()),
        );
    if let Some(n) = count {
        title_row = title_row.child(chip(n.to_string(), p.text_muted(), p));
    }

    let action_hover_bg = p.rgba(0xd977571e);
    let action_hover_border = p.rgba(0xd9775744);

    let header = div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(title_row)
                .child(
                    div()
                        .text_size(px(9.5))
                        .font_weight(FontWeight::LIGHT)
                        .text_color(p.text_muted())
                        .child(subtitle.into()),
                ),
        )
        .child(
            div()
                .id(id)
                .py(px(6.0))
                .px(px(11.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(p.rgba(0x00000000))
                .cursor_pointer()
                .hover(move |s| s.bg(action_hover_bg).border_color(action_hover_border))
                .on_click(move |_, window, cx| on_action(window, cx))
                .text_size(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.accent())
                .child(action_label.into()),
        );

    let mut content_col = div().w_full().flex().flex_col().gap(px(8.0));
    for r in rows {
        content_col = content_col.child(r);
    }

    div()
        .w_full()
        .p(px(20.0))
        .rounded(px(14.0))
        .bg(p.bg_card())
        .border_1()
        .border_color(p.border_card())
        .shadow(p.card_shadow(1.0))
        .flex()
        .flex_col()
        .gap(px(13.0))
        .child(header)
        .child(div().w_full().h(px(1.0)).bg(p.border_subtle()))
        .child(content_col)
}

fn order_status_badge(status: &str, p: Palette) -> (&'static str, Rgba) {
    match status {
        "NEW" | "CREATED" => ("shell.new", p.info()),
        "IN_PROGRESS" | "PROCESSING" => ("common.in_progress", p.accent()),
        "COMPLETED" | "DONE" | "CLOSED" => ("common.completed", p.ok()),
        "CANCELLED" => ("shell.cancelled", p.danger()),
        _ => ("common.active", p.warn()),
    }
}

pub fn render_dashboard(
    state: &DashboardState,
    session: &Session,
    p: Palette,
    on_refresh: impl Fn(&mut Window, &mut App) + 'static,
    on_open_section: impl Fn(&'static str, &mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    let active_tasks = state.tasks.active.len();
    let upcoming_tasks = state.tasks.upcoming.len();
    let overdue_tasks = state.tasks.overdue.len();

    let open_orders: Vec<&OrderEntry> = state
        .orders
        .iter()
        .filter(|o| !o.closed && !o.is_cancelled())
        .collect();
    let open_orders_sum: f64 = open_orders.iter().map(|o| o.total_amount).sum();

    let unpaid_debtors: Vec<&DebtorEntry> = state
        .debtors
        .iter()
        .filter(|d| d.outstanding_amount > 0.01)
        .collect();
    let total_debt: f64 = unpaid_debtors.iter().map(|d| d.outstanding_amount).sum();

    let (role_key, role_tint) = if session.can_administer {
        ("common.administrator", p.accent())
    } else if session.can_view_finance {
        ("common.manager_2", p.info())
    } else {
        ("shell.employee", p.ok())
    };

    let refresh_label = if state.loading {
        i18n::t("common.refreshing")
    } else {
        i18n::t("common.refresh")
    };
    let btn_bg = if state.loading {
        p.c(0x292b2e)
    } else {
        p.c(0x222426)
    };
    let btn_hover = p.c(0x343638);
    let btn_border = if state.loading {
        p.rgba(0xffffff14)
    } else {
        p.c(0x49403c)
    };
    let btn_hover_border = p.c(0x6b5d56);

    let header = div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(24.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.text_bright())
                                .child(SharedString::from(i18n::t("shell.dashboard").to_string())),
                        )
                        .child(help_icon(p.text_muted(), p.border_card())),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .font_weight(FontWeight::LIGHT)
                                .text_color(p.text_muted())
                                .child(SharedString::from(format!(
                                    "{}, {}",
                                    i18n::t("common.welcome"),
                                    session.display_name
                                ))),
                        )
                        .child(chip(i18n::t(role_key).to_string(), role_tint, p)),
                ),
        )
        .child(
            div()
                .id("dash-refresh-btn")
                .w(px(126.0))
                .h(px(38.0))
                .rounded(px(10.0))
                .bg(btn_bg)
                .border_1()
                .border_color(btn_border)
                .when(!state.loading, |el| {
                    el.hover(move |s| s.bg(btn_hover).border_color(btn_hover_border))
                })
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(11.0))
                .font_weight(FontWeight::BOLD)
                .text_color(if state.loading {
                    p.c(0x6f7479)
                } else {
                    p.c(0xd8d4cf)
                })
                .cursor_pointer()
                .on_click(move |_, window, cx| on_refresh(window, cx))
                .child(SharedString::from(refresh_label.to_string())),
        );

    let nav_tasks = on_open_section.clone();
    let nav_overdue = on_open_section.clone();
    let nav_deals = on_open_section.clone();
    let nav_fourth = on_open_section.clone();

    let kpi_fourth = if session.can_view_finance {
        brief_kpi_card(
            "kpi-due",
            i18n::t("shell.due"),
            unpaid_debtors.len().to_string(),
            if unpaid_debtors.is_empty() {
                i18n::t("shell.no_overdue_balances").to_string()
            } else {
                format!("{}: {}", i18n::t("common.remaining"), format_eur(total_debt))
            },
            if unpaid_debtors.is_empty() {
                p.ok()
            } else {
                p.warn()
            },
            p,
            move |w, cx| nav_fourth("payments", w, cx),
        )
        .into_any_element()
    } else {
        brief_kpi_card(
            "kpi-notifs",
            i18n::t("shell.notifications"),
            state.unread_notifications.to_string(),
            if state.unread_notifications > 0 {
                i18n::t("shell.unread_events").to_string()
            } else {
                i18n::t("shell.all_caught_up").to_string()
            },
            p.ok(),
            p,
            move |w, cx| nav_fourth("notifications", w, cx),
        )
        .into_any_element()
    };

    let kpi_strip = div()
        .w_full()
        .flex()
        .gap(px(12.0))
        .child(brief_kpi_card(
            "kpi-tasks",
            i18n::t("shell.active_tasks"),
            active_tasks.to_string(),
            if upcoming_tasks > 0 {
                format!("{}: {upcoming_tasks}", i18n::t("shell.upcoming"))
            } else {
                i18n::t("shell.currently_active").to_string()
            },
            p.accent(),
            p,
            move |w, cx| nav_tasks("tasks", w, cx),
        ))
        .child(brief_kpi_card(
            "kpi-overdue",
            i18n::t("common.overdue"),
            overdue_tasks.to_string(),
            if overdue_tasks > 0 {
                i18n::t("shell.urgent_attention").to_string()
            } else {
                i18n::t("shell.all_tasks_on_track").to_string()
            },
            if overdue_tasks > 0 { p.danger() } else { p.ok() },
            p,
            move |w, cx| nav_overdue("tasks", w, cx),
        ))
        .child(brief_kpi_card(
            "kpi-deals",
            i18n::t("shell.open_deals"),
            open_orders.len().to_string(),
            if open_orders.is_empty() {
                i18n::t("shell.no_open_deals").to_string()
            } else {
                format!("{}: {}", i18n::t("common.amount"), format_eur(open_orders_sum))
            },
            p.info(),
            p,
            move |w, cx| nav_deals("deals", w, cx),
        ))
        .child(kpi_fourth);

    let overdue_iter = state
        .tasks
        .overdue
        .iter()
        .take(4)
        .map(|t| (t, "shell.overdue_task", "common.overdue_2", p.danger()));
    let remaining_slots = 5usize.saturating_sub(state.tasks.overdue.len().min(4));
    let active_iter = state
        .tasks
        .active
        .iter()
        .take(remaining_slots)
        .map(|t| (t, "shell.active_task", "common.in_progress", p.accent()));

    let mut task_rows: Vec<gpui::AnyElement> = overdue_iter
        .chain(active_iter)
        .map(|(task, fallback, badge_key, accent)| {
            let mut meta_parts = Vec::new();
            if !task.due_date.is_empty() {
                meta_parts.push(format!("{}: {}", i18n::t("shell.due_2"), format_due(&task.due_date)));
            }
            if !task.client_name.is_empty() {
                meta_parts.push(task.client_name.clone());
            } else if !task.order_number.is_empty() {
                meta_parts.push(format!("{} {}", i18n::t("common.deal"), task.order_number));
            }
            let meta = if meta_parts.is_empty() {
                i18n::t(fallback).to_string()
            } else {
                meta_parts.join(" · ")
            };
            brief_row_item(
                accent,
                task.title.clone(),
                meta,
                None,
                Some((i18n::t(badge_key).to_string(), accent)),
                p,
            )
            .into_any_element()
        })
        .collect();

    if task_rows.is_empty() {
        task_rows.push(
            div()
                .py(px(10.0))
                .px(px(4.0))
                .text_size(px(10.5))
                .font_weight(FontWeight::LIGHT)
                .text_color(p.text_muted())
                .child(SharedString::from(
                    if state.loading {
                        i18n::t("common.loading_tasks")
                    } else {
                        i18n::t("shell.no_urgent_tasks_everything_is_under_control")
                    }
                    .to_string(),
                ))
                .into_any_element(),
        );
    }

    let total_urgent_tasks = overdue_tasks + active_tasks;
    let action_tasks = on_open_section.clone();
    let tasks_card = brief_section_card(
        "dash-all-tasks",
        i18n::t("shell.needs_attention"),
        i18n::t("shell.overdue_and_high_priority_active_tasks"),
        (total_urgent_tasks > 0).then_some(total_urgent_tasks),
        i18n::t("shell.all_tasks"),
        task_rows,
        p,
        move |w, cx| action_tasks("tasks", w, cx),
    );

    let mut deal_rows: Vec<gpui::AnyElement> = open_orders
        .iter()
        .take(5)
        .map(|order| {
            let client = if order.client_name.is_empty() {
                i18n::t("common.no_client_specified").to_string()
            } else {
                order.client_name.clone()
            };
            let meta = if order.created_date_only.is_empty() {
                client
            } else {
                format!("{client} · {}", order.created_date_only)
            };
            let (st_key, st_tint) = order_status_badge(&order.status, p);
            brief_row_item(
                st_tint,
                format!("{} {}", i18n::t("common.deal"), order.order_number),
                meta,
                Some((format_eur(order.total_amount), p.text_bright())),
                Some((i18n::t(st_key).to_string(), st_tint)),
                p,
            )
            .into_any_element()
        })
        .collect();

    if deal_rows.is_empty() {
        deal_rows.push(
            div()
                .py(px(10.0))
                .px(px(4.0))
                .text_size(px(10.5))
                .font_weight(FontWeight::LIGHT)
                .text_color(p.text_muted())
                .child(SharedString::from(
                    if state.loading {
                        i18n::t("common.loading_deals")
                    } else {
                        i18n::t("shell.no_active_deals_yet")
                    }
                    .to_string(),
                ))
                .into_any_element(),
        );
    }

    let action_deals = on_open_section.clone();
    let deals_card = brief_section_card(
        "dash-all-deals",
        i18n::t("shell.active_deals"),
        i18n::t("shell.latest_open_deals_in_progress"),
        (!open_orders.is_empty()).then_some(open_orders.len()),
        i18n::t("shell.all_deals"),
        deal_rows,
        p,
        move |w, cx| action_deals("deals", w, cx),
    );

    let mut root = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(header);

    if !state.error.is_empty() {
        root = root.child(
            div()
                .w_full()
                .py(px(11.0))
                .px(px(12.0))
                .rounded(px(11.0))
                .bg(p.c(0x241c1b))
                .border_1()
                .border_color(p.c(0x654039))
                .text_size(px(10.5))
                .text_color(p.c(0xe9b09d))
                .child(SharedString::from(state.error.clone())),
        );
    }

    root = root.child(kpi_strip).child(tasks_card).child(deals_card);

    if session.can_view_finance {
        let mut debtor_rows: Vec<gpui::AnyElement> = unpaid_debtors
            .iter()
            .take(4)
            .map(|d| {
                let meta = if d.due_date.is_empty() {
                    format!("{} {}", i18n::t("shell.bill"), d.invoice_number)
                } else {
                    format!(
                        "{} {} · {} {}",
                        i18n::t("shell.bill"),
                        d.invoice_number,
                        i18n::t("shell.due_3"),
                        d.due_date
                    )
                };
                let overdue = d.status.eq_ignore_ascii_case("OVERDUE");
                let dot = if overdue { p.danger() } else { p.warn() };
                let badge_key = if overdue {
                    "common.overdue_2"
                } else {
                    "shell.pending"
                };
                brief_row_item(
                    dot,
                    d.client_name.clone(),
                    meta,
                    Some((format_eur(d.outstanding_amount), dot)),
                    Some((i18n::t(badge_key).to_string(), dot)),
                    p,
                )
                .into_any_element()
            })
            .collect();

        if debtor_rows.is_empty() {
            debtor_rows.push(
                div()
                    .py(px(10.0))
                    .px(px(4.0))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::LIGHT)
                    .text_color(p.text_muted())
                    .child(SharedString::from(
                        if state.loading {
                            i18n::t("common.loading_payments")
                        } else {
                            i18n::t("shell.no_overdue_or_unpaid_invoices")
                        }
                        .to_string(),
                    ))
                    .into_any_element(),
            );
        }

        let action_pay = on_open_section.clone();
        root = root.child(brief_section_card(
            "dash-all-payments",
            i18n::t("shell.payment_control"),
            i18n::t("shell.open_invoices_and_overdue_receivables"),
            (!unpaid_debtors.is_empty()).then_some(unpaid_debtors.len()),
            i18n::t("common.payments"),
            debtor_rows,
            p,
            move |w, cx| action_pay("payments", w, cx),
        ));
    }

    let mut notif_rows: Vec<gpui::AnyElement> = state
        .notifications
        .iter()
        .take(4)
        .map(|item| {
            let badge = if !item.read {
                Some((i18n::t("shell.new").to_string(), p.accent()))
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
            brief_row_item(
                if !item.read { p.accent() } else { p.c(0x5e6266) },
                item.title.clone(),
                meta,
                None,
                badge,
                p,
            )
            .into_any_element()
        })
        .collect();

    if notif_rows.is_empty() {
        notif_rows.push(
            div()
                .py(px(10.0))
                .px(px(4.0))
                .text_size(px(10.5))
                .font_weight(FontWeight::LIGHT)
                .text_color(p.text_muted())
                .child(SharedString::from(
                    i18n::t("shell.no_new_notifications").to_string(),
                ))
                .into_any_element(),
        );
    }

    let action_notifs = on_open_section;
    root.child(brief_section_card(
        "dash-all-notifs",
        i18n::t("shell.recent_notifications"),
        i18n::t("shell.latest_events_and_system_alerts"),
        (state.unread_notifications > 0).then_some(state.unread_notifications),
        i18n::t("shell.open_all"),
        notif_rows,
        p,
        move |w, cx| action_notifs("notifications", w, cx),
    ))
}
