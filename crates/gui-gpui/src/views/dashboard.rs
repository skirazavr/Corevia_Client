//! 1-to-1 GPUI Executive Dashboard rendering live KPIs, overdue & active tasks,
//! and recent deals fetched from `corevia_api::ApiClient`.

use crate::theme::Palette;
use corevia_core::i18n;
use corevia_core::orders::{format_eur, OrderEntry};
use corevia_core::payments::DebtorEntry;
use corevia_core::session::Session;
use corevia_core::tasks::{format_due, priority_text, status_text, TaskBoard};
use gpui::{div, px, IntoElement, ParentElement, SharedString, Styled};

#[derive(Default)]
pub struct DashboardState {
    pub loading: bool,
    pub error: String,
    pub orders: Vec<OrderEntry>,
    pub tasks: TaskBoard,
    pub clients_count: usize,
    pub debtors: Vec<DebtorEntry>,
}

fn kpi_card(
    title: impl Into<SharedString>,
    value: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    accent: gpui::Rgba,
    p: Palette,
) -> impl IntoElement {
    div()
        .flex_1()
        .p_4()
        .rounded_xl()
        .bg(p.bg_surface())
        .border_1()
        .border_color(p.border())
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_xs()
                .text_color(p.text_muted())
                .child(title.into()),
        )
        .child(
            div()
                .text_xl()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(accent)
                .child(value.into()),
        )
        .child(
            div()
                .text_xs()
                .text_color(p.text_secondary())
                .child(subtitle.into()),
        )
}

pub fn render_dashboard(
    state: &DashboardState,
    session: &Session,
    p: Palette,
) -> impl IntoElement {
    let active_deals: Vec<&OrderEntry> = state
        .orders
        .iter()
        .filter(|o| !o.closed && !o.is_cancelled())
        .collect();
    let active_deals_volume: f64 = active_deals.iter().map(|o| o.total_amount).sum();
    let active_tasks_count = state.tasks.active.len() + state.tasks.upcoming.len();
    let overdue_tasks_count = state.tasks.overdue.len();
    let debtors_total: f64 = state.debtors.iter().map(|d| d.outstanding_amount).sum();

    let role_label = if session.can_administer {
        i18n::t("common.administrator")
    } else if session.can_view_finance {
        i18n::t("common.manager")
    } else {
        i18n::t("common.user")
    };

    let mut root = div()
        .flex()
        .flex_col()
        .gap_5()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_xl()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(p.text_primary())
                                .child(SharedString::from(format!(
                                    "{}, {}",
                                    i18n::t("common.dashboard"),
                                    session.display_name
                                ))),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.text_muted())
                                .child(SharedString::from(format!(
                                    "@{} • {}",
                                    session.username, role_label
                                ))),
                        ),
                )
                .child(
                    div()
                        .px_3()
                        .py_1()
                        .rounded_full()
                        .bg(p.accent_soft())
                        .border_1()
                        .border_color(p.accent())
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(p.accent())
                        .child(SharedString::from(role_label.to_string())),
                ),
        );

    if !state.error.is_empty() {
        root = root.child(
            div()
                .p_3()
                .rounded_lg()
                .bg(p.danger_soft())
                .border_1()
                .border_color(p.danger())
                .text_xs()
                .text_color(p.danger())
                .child(SharedString::from(state.error.clone())),
        );
    }

    root = root.child(
        div()
            .flex()
            .gap_3()
            .child(kpi_card(
                i18n::t("common.deals").to_string(),
                active_deals.len().to_string(),
                format_eur(active_deals_volume),
                p.accent(),
                p,
            ))
            .child(kpi_card(
                i18n::t("common.tasks").to_string(),
                active_tasks_count.to_string(),
                format!("{}: {overdue_tasks_count}", i18n::t("common.overdue_2")),
                if overdue_tasks_count > 0 {
                    p.danger()
                } else {
                    p.info()
                },
                p,
            ))
            .child(kpi_card(
                i18n::t("ai_chat.debtors").to_string(),
                state.debtors.len().to_string(),
                format_eur(debtors_total),
                if state.debtors.is_empty() {
                    p.ok()
                } else {
                    p.danger()
                },
                p,
            ))
            .child(kpi_card(
                i18n::t("common.clients").to_string(),
                state.clients_count.to_string(),
                if state.loading {
                    i18n::t("common.loading").to_string()
                } else {
                    i18n::t("common.ready").to_string()
                },
                p.ok(),
                p,
            )),
    );

    let mut task_rows: Vec<_> = Vec::new();
    for t in state
        .tasks
        .overdue
        .iter()
        .chain(state.tasks.active.iter())
        .take(7)
    {
        let due = format_due(&t.due_date);
        task_rows.push(
            div()
                .p_3()
                .rounded_lg()
                .bg(p.bg_surface2())
                .border_1()
                .border_color(p.border())
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(p.text_primary())
                                .child(SharedString::from(t.title.clone())),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.text_muted())
                                .child(SharedString::from(format!(
                                    "{} • {} • {}",
                                    if t.order_number.is_empty() {
                                        "—"
                                    } else {
                                        &t.order_number
                                    },
                                    i18n::t(priority_text(&t.priority)),
                                    due
                                ))),
                        ),
                )
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(p.bg_surface())
                        .border_1()
                        .border_color(p.border_strong())
                        .text_xs()
                        .text_color(p.info())
                        .child(SharedString::from(
                            i18n::t(status_text(&t.status)).to_string(),
                        )),
                ),
        );
    }
    if task_rows.is_empty() {
        task_rows.push(
            div()
                .p_4()
                .text_xs()
                .text_color(p.text_muted())
                .child(SharedString::from(
                    i18n::t("tasks.no_active_tasks").to_string(),
                )),
        );
    }

    let mut deal_rows: Vec<_> = Vec::new();
    for o in state.orders.iter().take(7) {
        deal_rows.push(
            div()
                .p_3()
                .rounded_lg()
                .bg(p.bg_surface2())
                .border_1()
                .border_color(p.border())
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(p.text_primary())
                                .child(SharedString::from(format!(
                                    "{} — {}",
                                    o.order_number, o.client_name
                                ))),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.text_muted())
                                .child(SharedString::from(format!(
                                    "{} • {}",
                                    o.company_name, o.created_date_only
                                ))),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(p.accent())
                        .child(SharedString::from(format_eur(o.total_amount))),
                ),
        );
    }
    if deal_rows.is_empty() {
        deal_rows.push(
            div()
                .p_4()
                .text_xs()
                .text_color(p.text_muted())
                .child(SharedString::from(i18n::t("common.loading").to_string())),
        );
    }

    root.child(
        div()
            .flex()
            .gap_4()
            .child(
                div()
                    .flex_1()
                    .p_4()
                    .rounded_xl()
                    .bg(p.bg_surface())
                    .border_1()
                    .border_color(p.border())
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(p.text_primary())
                            .child(SharedString::from(i18n::t("common.tasks").to_string())),
                    )
                    .child(div().h(px(1.0)).w_full().bg(p.border()))
                    .children(task_rows),
            )
            .child(
                div()
                    .flex_1()
                    .p_4()
                    .rounded_xl()
                    .bg(p.bg_surface())
                    .border_1()
                    .border_color(p.border())
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(p.text_primary())
                            .child(SharedString::from(i18n::t("common.deals").to_string())),
                    )
                    .child(div().h(px(1.0)).w_full().bg(p.border()))
                    .children(deal_rows),
            ),
    )
}
