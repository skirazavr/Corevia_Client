//! Receivables and invoice payment management view.
//!
//! Renders the unpaid/partially paid invoice summary strip, searchable and
//! filterable debtor cards, and stacked modal dialogs for inspecting an
//! invoice's payment history, adjusting its due date, recording new payments,
//! applying client advance credits, and voiding individual payment entries.
//!
//! # Architecture & Caching
//! - `Payments` stores the loaded `DebtorEntry` list, active filters, modal
//!   form inputs, and `Animation<bool>` states for the page and four modals.
//! - `PaymentsFilterCache` memoizes the computed `PaymentSummary` and the
//!   filtered debtor indices keyed by `data_version`, search text, search
//!   field, and status filter so re-renders avoid redundant scans.
//! - Date picking delegates calendar navigation to
//!   `crate::components::calendar::impl_calendar_nav!`.

use crate::views::shell::Page;
use crate::components::controls::{
    action_button, anchored_popup, page_scroll, chevron_icon, chip, confirm_modal,
    dropdown_menu, dropdown_option, dropdown_trigger, field_caption, form_field, highlighted_text,
    hover_surface, interactive_card, modal_dialog, panel_card_surface, search_box, ButtonKind,
};
use crate::theme::{at, faded, label, rgb, rgba, spaced, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD};
use crate::Message;
use corevia_core::pagination::PageResult;
use corevia_core::payments::{
    compute_summary, debtor_matches, format_date, format_price, method_label, parse_iso_date,
    status_label, today_iso, CreatePaymentInput, DebtorEntry, DebtorStatusFilter, PaymentEntry,
    PaymentSearchField, PaymentSummary, PAYMENT_METHODS,
};
use corevia_core::tasks::current_year_month;
use iced::alignment::Vertical;
use iced::animation::Easing;
use crate::i18n::text;
use iced::widget::{button, column, container, row, space};
use iced::{Background, Border};
use iced::{Animation, Color, Element, Length, Padding, Size};
use std::time::{Duration, Instant};

/// Identifies which date input currently owns the shared calendar popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentDateTarget {
    /// The invoice due-date field inside the invoice detail modal.
    DueDate,
    /// The payment date field inside the record-payment modal.
    PaidAt,
}

use crate::components::animation::modal_anim;

/// State container for the Payments & Receivables page and its nested modals.
///
/// Tracks the loaded debtor invoices, toolbar search/filter state, memoized
/// filter/summary cache, and independent open/busy/error states for the
/// invoice detail, payment creation, advance redemption, and voiding modals.
pub struct Payments {
    pub debtors: Vec<DebtorEntry>,
    pub page: usize,
    pub total_elements: usize,
    pub total_pages: usize,
    pub loading: bool,
    pub search_text: String,
    pub search_field: PaymentSearchField,
    pub field_dropdown_open: bool,
    pub filter: DebtorStatusFilter,

    pub detail_open: bool,
    detail_anim: Animation<bool>,
    pub selected_invoice: Option<DebtorEntry>,
    pub selected_advance: f64,
    pub history: Vec<PaymentEntry>,
    pub history_loading: bool,
    pub history_error: String,

    pub due_date_input: String,
    pub due_busy: bool,

    pub create_open: bool,
    create_anim: Animation<bool>,
    pub create_busy: bool,
    pub create_error: String,
    pub create_amount: String,
    pub create_paid_at: String,
    pub create_method: String,
    pub create_method_open: bool,
    pub create_reference: String,
    pub create_note: String,

    pub redeem_open: bool,
    redeem_anim: Animation<bool>,
    pub redeem_busy: bool,

    pub void_open: bool,
    void_anim: Animation<bool>,
    pub void_busy: bool,
    pub void_payment_id: String,
    pub void_payment_subtitle: String,
    pub void_reason: String,

    pub active_calendar: Option<PaymentDateTarget>,
    pub cal_year: i32,
    pub cal_month: u32,
    pub cal_day: u32,

    pub(crate) content_anim: Animation<bool>,
    data_version: u64,
    filter_cache: std::cell::RefCell<PaymentsFilterCache>,
}

/// Memoized summary totals and filtered debtor indices for `Payments::view`.
struct PaymentsFilterCache {
    summary_version: u64,
    summary: Option<PaymentSummary>,
    version: u64,
    filter: DebtorStatusFilter,
    search: String,
    query_lower: String,
    field: PaymentSearchField,
    indices: Vec<usize>,
}

impl Default for PaymentsFilterCache {
    fn default() -> Self {
        Self {
            summary_version: u64::MAX,
            summary: None,
            version: u64::MAX,
            filter: DebtorStatusFilter::All,
            search: String::new(),
            query_lower: String::new(),
            field: PaymentSearchField::All,
            indices: Vec::new(),
        }
    }
}

impl Payments {
    /// Creates a new `Payments` state initialized to the current year/month
    /// for calendar pickers and `"BANK_TRANSFER"` as the default payment method.
    pub fn new() -> Self {
        let (year, month) = current_year_month();

        Self {
            debtors: Vec::new(),
            page: 0,
            total_elements: 0,
            total_pages: 1,
            loading: false,
            search_text: String::new(),
            search_field: PaymentSearchField::All,
            field_dropdown_open: false,
            filter: DebtorStatusFilter::All,

            detail_open: false,
            detail_anim: modal_anim(),
            selected_invoice: None,
            selected_advance: 0.0,
            history: Vec::new(),
            history_loading: false,
            history_error: String::new(),

            due_date_input: String::new(),
            due_busy: false,

            create_open: false,
            create_anim: modal_anim(),
            create_busy: false,
            create_error: String::new(),
            create_amount: String::new(),
            create_paid_at: today_iso(),
            create_method: "BANK_TRANSFER".to_string(),
            create_method_open: false,
            create_reference: String::new(),
            create_note: String::new(),

            redeem_open: false,
            redeem_anim: modal_anim(),
            redeem_busy: false,

            void_open: false,
            void_anim: modal_anim(),
            void_busy: false,
            void_payment_id: String::new(),
            void_payment_subtitle: String::new(),
            void_reason: String::new(),

            active_calendar: None,
            cal_year: year,
            cal_month: month,
            cal_day: 0,

            content_anim: Animation::new(true)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(260)),
            data_version: 0,
            filter_cache: std::cell::RefCell::new(PaymentsFilterCache::default()),
        }
    }

    /// Resets all payments state, cached results, and open modals to defaults.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Marks the debtor list as loading, clears any prior error, and starts the
    /// content fade-in animation.
    pub fn begin_load(&mut self, now: Instant) {
        self.loading = true;
        self.content_anim.go_mut(true, now);
    }

    /// Replaces the debtor list, bumps `data_version` to invalidate
    /// `PaymentsFilterCache`, and restarts the content reveal animation.
    pub fn apply_loaded(&mut self, page_res: PageResult<DebtorEntry>, now: Instant) {
        self.loading = false;
        self.page = page_res.zero_based_page();
        self.total_elements = page_res.total_elements;
        self.total_pages = page_res.total_pages.max(1);
        self.debtors = page_res.content;
        self.data_version = self.data_version.wrapping_add(1);
        self.content_anim.go_mut(true, now);
    }

    /// Clears the loading flag and records a page-level error banner message.
    pub fn apply_error(&mut self) {
        self.loading = false;
    }

    /// Opens the invoice detail modal for `debtor`, seeding the due-date input
    /// and resetting history/advance state while history loads asynchronously.
    pub fn open_invoice(&mut self, debtor: DebtorEntry, now: Instant) {
        self.due_date_input = debtor.due_date.clone();
        self.selected_invoice = Some(debtor);
        self.selected_advance = 0.0;
        self.history.clear();
        self.history_loading = true;
        self.history_error.clear();
        self.due_busy = false;
        self.active_calendar = None;
        self.detail_open = true;
        self.detail_anim.go_mut(true, now);
    }

    /// Closes the invoice detail modal along with any child modals and popups.
    pub fn close_invoice(&mut self, now: Instant) {
        self.detail_open = false;
        self.create_open = false;
        self.redeem_open = false;
        self.void_open = false;
        self.active_calendar = None;
        self.create_method_open = false;
        self.detail_anim.go_mut(false, now);
        self.create_anim.go_mut(false, now);
        self.redeem_anim.go_mut(false, now);
        self.void_anim.go_mut(false, now);
    }

    /// Opens the record-payment modal if an invoice is selected, prefilling the
    /// amount with the clamped outstanding balance and today's ISO date.
    pub fn open_create(&mut self, now: Instant) {
        let Some(inv) = self.selected_invoice.as_ref() else {
            return;
        };
        self.create_amount = format!("{:.2}", inv.outstanding_amount.max(0.0));
        self.create_paid_at = today_iso();
        self.create_method = "BANK_TRANSFER".to_string();
        self.create_method_open = false;
        self.create_reference.clear();
        self.create_note.clear();
        self.create_error.clear();
        self.create_busy = false;
        self.active_calendar = None;
        self.create_open = true;
        self.create_anim.go_mut(true, now);
    }

    /// Closes the record-payment modal and clears its `PaidAt` calendar and error.
    pub fn close_create(&mut self, now: Instant) {
        self.create_open = false;
        self.create_method_open = false;
        if self.active_calendar == Some(PaymentDateTarget::PaidAt) {
            self.active_calendar = None;
        }
        self.create_error.clear();
        self.create_anim.go_mut(false, now);
    }

    /// Opens the advance-redemption confirmation modal when an invoice is
    /// selected and the client has a positive advance balance.
    pub fn open_redeem(&mut self, now: Instant) {
        if self.selected_invoice.is_none() || self.selected_advance <= 0.0 {
            return;
        }
        self.redeem_busy = false;
        self.redeem_open = true;
        self.redeem_anim.go_mut(true, now);
    }

    /// Closes the advance-redemption confirmation modal.
    pub fn close_redeem(&mut self, now: Instant) {
        self.redeem_open = false;
        self.redeem_anim.go_mut(false, now);
    }

    /// Opens the payment-void modal for `payment_id`, building a subtitle from
    /// the matching entry in `history` if present.
    pub fn open_void(&mut self, payment_id: &str, now: Instant) {
        let subtitle = self
            .history
            .iter()
            .find(|p| p.id == payment_id)
            .map(|p| {
                format!(
                    "{} · {}",
                    format_price(p.amount, &p.currency),
                    format_date(&p.paid_at)
                )
            })
            .unwrap_or_default();

        self.void_payment_id = payment_id.to_string();
        self.void_payment_subtitle = subtitle;
        self.void_reason.clear();
        self.void_busy = false;
        self.void_open = true;
        self.void_anim.go_mut(true, now);
    }

    /// Closes the payment-void modal.
    pub fn close_void(&mut self, now: Instant) {
        self.void_open = false;
        self.void_anim.go_mut(false, now);
    }

    /// Toggles the calendar popup for `target`, seeding `cal_year`/`cal_month`/
    /// `cal_day` from the field's ISO date or falling back to the current month.
    pub fn toggle_calendar(&mut self, target: PaymentDateTarget) {
        if self.active_calendar == Some(target) {
            self.active_calendar = None;
            return;
        }
        let raw = match target {
            PaymentDateTarget::DueDate => self.due_date_input.as_str(),
            PaymentDateTarget::PaidAt => self.create_paid_at.as_str(),
        };
        if let Some((y, m, d)) = parse_iso_date(raw) {
            self.cal_year = y;
            self.cal_month = m;
            self.cal_day = d;
        } else {
            let (y, m) = current_year_month();
            self.cal_year = y;
            self.cal_month = m;
            self.cal_day = 0;
        }
        self.active_calendar = Some(target);
    }

    /// Applies the selected calendar `day` as a `YYYY-MM-DD` string to the
    /// active target field and closes the calendar popup.
    pub fn cal_pick_day(&mut self, day: u32) {
        self.cal_day = day;
        let iso = format!("{:04}-{:02}-{:02}", self.cal_year, self.cal_month, day);
        match self.active_calendar {
            Some(PaymentDateTarget::DueDate) => self.due_date_input = iso,
            Some(PaymentDateTarget::PaidAt) => self.create_paid_at = iso,
            None => {}
        }
        self.active_calendar = None;
    }

    /// Collects the current payment creation form fields into a
    /// `CreatePaymentInput` payload for submission.
    pub fn create_input(&self) -> CreatePaymentInput {
        CreatePaymentInput {
            amount_raw: self.create_amount.clone(),
            paid_at: self.create_paid_at.clone(),
            payment_method: self.create_method.clone(),
            external_reference: self.create_reference.clone(),
            note: self.create_note.clone(),
        }
    }

    /// Handles `Escape` by closing the topmost open modal or search dropdown.
    ///
    /// Returns `true` if a layer was closed and the key event was consumed.
    pub fn handle_escape(&mut self, now: Instant) -> bool {
        if self.void_open {
            self.close_void(now);
            return true;
        }
        if self.redeem_open {
            self.close_redeem(now);
            return true;
        }
        if self.create_open {
            self.close_create(now);
            return true;
        }
        if self.detail_open {
            self.close_invoice(now);
            return true;
        }
        if self.field_dropdown_open {
            self.field_dropdown_open = false;
            return true;
        }
        false
    }

    /// Returns `true` if any of the four payment modals is open or still fading out.
    pub fn modal_visible(&self, now: Instant) -> bool {
        crate::components::animation::any_modal_visible(
            &[
                (self.detail_open, &self.detail_anim),
                (self.create_open, &self.create_anim),
                (self.redeem_open, &self.redeem_anim),
                (self.void_open, &self.void_anim),
            ],
            now,
        )
    }

    /// Returns `true` while any page content or modal animation is active.
    pub fn animating(&self, now: Instant) -> bool {
        crate::components::animation::any_animating(
            &[
                &self.content_anim,
                &self.detail_anim,
                &self.create_anim,
                &self.redeem_anim,
                &self.void_anim,
            ],
            now,
        )
    }
}

crate::components::calendar::impl_calendar_nav!(Payments);

/// Maps an invoice payment status code to its semantic accent color.
fn status_color(status: &str) -> Color {
    match status {
        "OVERDUE" => rgb(0xe18b79),
        "PARTIALLY_PAID" => rgb(0xd9a857),
        "PAID" => rgb(0x8faf9a),
        _ => rgb(0x7fa8d1),
    }
}

fn summary_card(
    caption: &str,
    value: String,
    overdue_accent: bool,
    alpha: f32,
) -> Element<'_, Message> {
    let val_color = if overdue_accent {
        rgb(0xe18b79)
    } else {
        rgb(0xf5f2ee)
    };
    let border_accent = overdue_accent.then_some((rgba(0xe18b7955), rgba(0xe18b7988)));

    panel_card_surface(
        column![
            text(caption)
                .font(FONT_MEDIUM)
                .size(10.0)
                .color(faded(rgb(0xa8a39e), alpha))
                .width(Length::Fill),
            text(value)
                .font(FONT_BOLD)
                .size(20.0)
                .color(faded(val_color, alpha))
                .width(Length::Fill),
        ]
        .spacing(6.0)
        .width(Length::Fill),
        Padding::from(16.0),
        border_accent,
        alpha,
    )
}

fn filter_pill(
    caption: &str,
    filter: DebtorStatusFilter,
    active: bool,
    alpha: f32,
) -> Element<'_, Message> {
    crate::components::list_view::filter_pill(
        caption,
        active,
        10.5,
        14.0,
        Message::PaymentsFilterSelected(filter),
        alpha,
    )
}

fn metric_pair(
    caption: &str,
    value: String,
    value_color: Color,
    alpha: f32,
) -> Element<'_, Message> {
    column![
        text(caption)
            .font(FONT_LIGHT)
            .size(9.0)
            .color(faded(rgb(0x7d8286), alpha))
            .width(Length::Fill),
        text(value)
            .font(FONT_LIGHT)
            .size(11.5)
            .color(faded(value_color, alpha))
            .width(Length::Fill),
    ]
    .spacing(3.0)
    .width(Length::Fill)
    .into()
}

/// Renders a responsive debtor card with search-term highlighting for invoice
/// number and client name, plus paid/remaining balances and due date.
fn debtor_card<'a>(
    debtor: &'a DebtorEntry,
    query_lower: &str,
    search_field: PaymentSearchField,
    alpha: f32,
) -> Element<'a, Message> {
    let overdue = debtor.status == "OVERDUE";
    let hl_invoice = matches!(
        search_field,
        PaymentSearchField::All | PaymentSearchField::Invoice
    );
    let hl_client = matches!(
        search_field,
        PaymentSearchField::All | PaymentSearchField::Client
    );

    let header = row![
        container(highlighted_text(
            &debtor.invoice_number,
            query_lower,
            hl_invoice,
            13.0,
            rgb(0xf5f2ee),
            alpha,
        ))
        .width(Length::Fill)
        .height(22.0)
        .align_y(Vertical::Center),
        chip(status_label(&debtor.status), status_color(&debtor.status), alpha),
    ]
    .spacing(8.0)
    .height(22.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let client_line = container(highlighted_text(
        &debtor.client_name,
        query_lower,
        hl_client,
        10.5,
        rgb(0xa0a3a5),
        alpha,
    ))
    .width(Length::Fill)
    .height(17.0)
    .align_y(Vertical::Center);

    let paid_ratio = if debtor.invoice_amount > 0.001 {
        (debtor.paid_amount / debtor.invoice_amount).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let paid_pct = (paid_ratio * 100.0).round() as u16;
    let progress_bar: Element<'a, Message> = if paid_pct == 0 {
        space().width(Length::Fill).height(5.0).into()
    } else if paid_pct >= 100 {
        container(space().width(Length::Fill).height(5.0))
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(rgb(0x8faf9a), alpha))),
                border: Border {
                    radius: 999.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into()
    } else {
        let fill_p = paid_pct.clamp(4, 98);
        let rest_p = 100u16.saturating_sub(fill_p);
        row![
            container(space().width(Length::Fill).height(5.0))
                .width(Length::FillPortion(fill_p))
                .style(move |_| container::Style {
                    background: Some(Background::Color(faded(rgb(0x8faf9a), alpha))),
                    border: Border {
                        radius: 999.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                }),
            space().width(Length::FillPortion(rest_p)),
        ]
        .width(Length::Fill)
        .height(5.0)
        .into()
    };

    let accent_col = if overdue {
        rgb(0xe18b79)
    } else {
        rgb(0xd97757)
    };
    let due_str = format_date(&debtor.due_date);
    let mut balance_row: Vec<Element<'a, Message>> = vec![
        column![
            text(crate::i18n::t("common.remaining"))
                .font(FONT_LIGHT)
                .size(9.0)
                .color(faded(rgb(0x898d91), alpha)),
            text(format_price(debtor.outstanding_amount, &debtor.currency))
                .font(FONT_BOLD)
                .size(16.5)
                .color(faded(accent_col, alpha)),
        ]
        .spacing(1.0)
        .width(Length::Fill)
        .into(),
    ];
    if !debtor.due_date.trim().is_empty() && due_str != "—" {
        balance_row.push(
            container(
                text(due_str)
                    .font(FONT_MEDIUM)
                    .size(9.5)
                    .color(faded(
                        if overdue { rgb(0xe18b79) } else { rgb(0xa8a39e) },
                        alpha,
                    )),
            )
            .padding([3.0, 8.0])
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(
                    if overdue { rgba(0xe18b7922) } else { rgba(0xffffff0a) },
                    alpha,
                ))),
                border: Border {
                    color: faded(
                        if overdue { rgba(0xe18b7955) } else { rgba(0xffffff16) },
                        alpha,
                    ),
                    width: 1.0,
                    radius: 7.0.into(),
                },
                ..container::Style::default()
            })
            .into(),
        );
    }

    let metrics_strip = container(
        row![
            container(metric_pair(
                "common.amount",
                format_price(debtor.invoice_amount, &debtor.currency),
                rgb(0xe8e4df),
                alpha,
            ))
            .width(Length::FillPortion(1)),
            container(space().width(1.0).height(24.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(faded(rgba(0xffffff14), alpha))),
                    ..container::Style::default()
                }),
            container(metric_pair(
                "payments.paid",
                format_price(debtor.paid_amount, &debtor.currency),
                rgb(0x8faf9a),
                alpha,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
    )
    .padding([7.0, 10.0])
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgba(0xffffff05), alpha))),
        border: Border {
            color: faded(rgba(0xffffff0f), alpha),
            width: 1.0,
            radius: 9.0.into(),
        },
        ..container::Style::default()
    });

    let progress_track = container(progress_bar)
        .width(Length::Fill)
        .height(5.0)
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(rgba(0xffffff12), alpha))),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });

    let body = column![
        column![header, client_line].spacing(3.0).width(Length::Fill),
        row(balance_row)
            .spacing(8.0)
            .align_y(Vertical::Bottom)
            .width(Length::Fill),
        progress_track,
        metrics_strip,
    ]
    .spacing(8.0)
    .width(Length::Fill);

    interactive_card(
        body,
        14.0,
        Some(176.0),
        overdue,
        Message::PaymentOpenInvoice(debtor.invoice_id.clone()),
        alpha,
    )
}

/// Renders the main Payments & Receivables workspace page inside the shell bounds.
///
/// Updates `PaymentsFilterCache` on demand, adapts summary cards and toolbar
/// layout to available width, and displays a 1–3 column debtor card grid.
pub fn view<'a>(
    p: &'a Payments,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let page_padding = (ww * 0.035).clamp(16.0, 34.0);
    let content_w = (ww - page_padding * 2.0).max(0.0);
    let content_h = (ph - page_padding * 2.0).max(0.0);
    let compact = content_w < 1040.0;
    let title_size = crate::theme::page_title_size(ww);
    let body_alpha = crate::components::animation::subtab_alpha(alpha, &p.content_anim, now);

    let (summary, query_lower, filtered_indices) = {
        let mut cache = p.filter_cache.borrow_mut();
        if cache.summary_version != p.data_version || cache.summary.is_none() {
            cache.summary = Some(compute_summary(&p.debtors));
            cache.summary_version = p.data_version;
        }
        if cache.version != p.data_version
            || cache.filter != p.filter
            || cache.search != p.search_text
            || cache.field != p.search_field
        {
            let q = p.search_text.trim().to_lowercase();
            cache.indices = p
                .debtors
                .iter()
                .enumerate()
                .filter(|(_, d)| debtor_matches(d, p.filter, &q, p.search_field))
                .map(|(i, _)| i)
                .collect();
            cache.query_lower = q;
            cache.filter = p.filter;
            cache.search = p.search_text.clone();
            cache.field = p.search_field;
            cache.version = p.data_version;
        }
        (
            cache.summary.clone().unwrap(),
            cache.query_lower.clone(),
            cache.indices.clone(),
        )
    };
    let filtered: Vec<&DebtorEntry> = filtered_indices.into_iter().map(|i| &p.debtors[i]).collect();

    let summary_row: Element<'a, Message> = if content_w < 680.0 {
        column![
            summary_card(
                "payments.unpaid_invoices",
                summary.total_count.to_string(),
                false,
                alpha,
            ),
            summary_card("payments.total_receivables", summary.outstanding_text, false, alpha),
            summary_card(
                "payments.overdue_invoices",
                summary.overdue_count.to_string(),
                summary.overdue_count > 0,
                alpha,
            ),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into()
    } else {
        row![
            container(summary_card(
                "payments.unpaid_invoices",
                summary.total_count.to_string(),
                false,
                alpha,
            ))
            .width(Length::FillPortion(1)),
            container(summary_card(
                "payments.total_receivables",
                summary.outstanding_text,
                false,
                alpha,
            ))
            .width(Length::FillPortion(1)),
            container(summary_card(
                "payments.overdue_invoices",
                summary.overdue_count.to_string(),
                summary.overdue_count > 0,
                alpha,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(12.0)
        .width(Length::Fill)
        .into()
    };

    let filters = container(
        row![
            filter_pill(
                "payments.all_receivables",
                DebtorStatusFilter::All,
                p.filter == DebtorStatusFilter::All,
                alpha,
            ),
            filter_pill(
                "common.overdue_2",
                DebtorStatusFilter::Overdue,
                p.filter == DebtorStatusFilter::Overdue,
                alpha,
            ),
            filter_pill(
                "payments.partial",
                DebtorStatusFilter::Partial,
                p.filter == DebtorStatusFilter::Partial,
                alpha,
            ),
            filter_pill(
                "payments.unpaid",
                DebtorStatusFilter::Unpaid,
                p.filter == DebtorStatusFilter::Unpaid,
                alpha,
            ),
        ]
        .spacing(4.0)
        .align_y(Vertical::Center),
    )
    .padding(4.0)
    .height(48.0)
    .align_y(Vertical::Center)
    .style(crate::components::styles::bordered_surface_style(rgb(0x1a1d20), rgba(0xffffff18), 10.0, alpha));

    let search = search_box(
        "payments.search_by_invoice_number_or_client",
        &p.search_text,
        Message::PaymentsSearchChanged,
        alpha,
    );

    let field_trigger = dropdown_menu(
        dropdown_trigger(
            p.search_field.label(),
            p.field_dropdown_open,
            Message::PaymentsToggleFieldDropdown,
            alpha,
        ),
        p.field_dropdown_open,
        || {
            PaymentSearchField::ALL
                .into_iter()
                .map(|f| {
                    dropdown_option(
                        f.short_label(),
                        p.search_field == f,
                        Message::PaymentsFieldSelected(f),
                        alpha,
                    )
                })
                .collect()
        },
        220.0,
        alpha,
        Message::PaymentsToggleFieldDropdown,
    );

    let refresh_btn = crate::components::controls::refresh_button(
        48.0,
        p.loading,
        Message::PaymentsRefresh,
        alpha,
        now,
    );

    let toolbar: Element<'a, Message> = if compact {
        column![
            row![
                container(search).width(Length::Fill),
                container(field_trigger).width(184.0),
                container(refresh_btn).width(148.0),
            ]
            .spacing(10.0)
            .height(48.0)
            .width(Length::Fill),
            filters,
        ]
        .spacing(8.0)
        .width(Length::Fill)
        .into()
    } else {
        row![
            container(search).width(Length::Fill),
            container(field_trigger).width(184.0),
            filters,
            container(refresh_btn).width(148.0),
        ]
        .spacing(10.0)
        .height(48.0)
        .width(Length::Fill)
        .into()
    };

    let mut scroll_items: Vec<Element<'a, Message>> = vec![summary_row];

    if p.loading && p.debtors.is_empty() {
        scroll_items.push(
            crate::components::list_view::loading_state_card("payments.loading_receivables", alpha),
        );
    } else if filtered.is_empty() && !p.loading {
        scroll_items.push(
            crate::components::list_view::empty_state_card("payments.no_receivables_found", "payments.no_matching_unpaid_invoices", body_alpha),
        );
    } else {
        let cols = if content_w >= 1120.0 {
            3
        } else if content_w >= 720.0 {
            2
        } else {
            1
        };

        let grid = crate::components::list_view::card_grid(&filtered, cols, |debtor| {
            debtor_card(debtor, &query_lower, p.search_field, body_alpha)
        });

        scroll_items.push(
            container(grid)
                .padding(16.0)
                .width(Length::Fill)
                .style(crate::components::styles::surface_card_style(body_alpha))
                .into(),
        );
        if p.total_pages > 1 {
            scroll_items.push(crate::components::list_view::pagination_bar(
                p.page,
                p.total_pages,
                p.total_elements,
                18,
                Message::PaymentsPageSelected,
                body_alpha,
            ));
        }
    }

    let scroll_extra = 11.0_f32.min(page_padding);
    let scroll_body = page_scroll(
        Page::Payments,
        column(crate::components::animation::stagger_items(scroll_items, 1))
            .spacing(16.0)
            .width(Length::Fill),
        4.0,
        scroll_extra,
        8.0,
        alpha,
    );

    let body = container(
        column![
            container(
                column![
                    row![
                        column![
                            container(crate::components::controls::page_title_with_help(
                                "common.payments",
                                "help.page.payments",
                                title_size,
                                alpha,
                            ))
                                .width(Length::Fill)
                                .height(38.0),
                            container(
                                label(
                                    "payments.track_receivables_due_dates_and_payment_history",
                                    10.0,
                                    faded(rgb(0x898d91), alpha),
                                )
                                .font(FONT_LIGHT),
                            )
                            .width(Length::Fill)
                            .height(22.0),
                        ]
                        .width(Length::Fill),
                        container(action_button(
                            "common.export_excel",
                            ButtonKind::Default,
                            38.0,
                            false,
                            Message::ExportExcel("debtors".to_string()),
                            alpha,
                        ))
                        .width(136.0),
                    ]
                    .spacing(12.0)
                    .align_y(Vertical::Center),
                    space().height(16.0),
                    toolbar,
                    space().height(16.0),
                ]
                .width(Length::Fill),
            )
            .width(content_w),
            container(scroll_body)
                .width(Length::Fill)
                .height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(content_h),
    )
    .padding(Padding {
        top: 24.0,
        bottom: page_padding,
        left: page_padding,
        right: (page_padding - scroll_extra).max(0.0),
    })
    .width(ww)
    .height(ph);

    at(wx, wy, ww, ph, body)
}

fn date_calendar(p: &Payments, alpha: f32) -> Element<'_, Message> {
    crate::components::calendar::calendar_grid(
        p.cal_year,
        p.cal_month,
        p.cal_day,
        Message::PaymentCalYear,
        Message::PaymentCalMonth,
        Message::PaymentCalDay,
        alpha,
    )
}

/// Renders a single payment or advance-redemption entry in the invoice history
/// list, dimming voided records and exposing a Void button when `can_manage`.
fn payment_history_row<'a>(
    payment: &'a PaymentEntry,
    can_manage: bool,
    alpha: f32,
) -> Element<'a, Message> {
    let voided = payment.status == "VOIDED";
    let is_redemption = payment.payment_type == "ADVANCE_REDEMPTION";
    let eff = if voided { 0.58 * alpha } else { alpha };

    let mut top_row: Vec<Element<'a, Message>> = vec![text(format_price(
        payment.amount,
        &payment.currency,
    ))
    .font(FONT_SEMIBOLD)
    .size(13.0)
    .color(faded(rgb(0xf5f2ee), eff))
    .into()];

    if is_redemption {
        top_row.push(chip("payments.from_advance", rgb(0x7fa8d1), eff));
    }
    if voided {
        top_row.push(chip("payments.voided", rgb(0xe18b79), alpha));
    }

    let meta_text = if is_redemption {
        format!("{} · {}", format_date(&payment.paid_at), crate::i18n::t("payments.advance_credit"))
    } else {
        format!(
            "{} · {}",
            format_date(&payment.paid_at),
            method_label(&payment.payment_method)
        )
    };

    let mut info_items: Vec<Element<'a, Message>> = vec![
        row(top_row)
            .spacing(8.0)
            .align_y(Vertical::Center)
            .width(Length::Fill)
            .into(),
        text(meta_text)
            .font(FONT_LIGHT)
            .size(10.0)
            .color(faded(rgb(0x9a9ea2), eff))
            .width(Length::Fill)
            .into(),
    ];

    if !is_redemption && payment.advance_amount > 0.0 {
        info_items.push(
            text(format!(
                "{} {} · {} {}",
                crate::i18n::t("payments.to_invoice"),
                format_price(payment.applied_amount, &payment.currency),
                crate::i18n::t("payments.to_advance"),
                format_price(payment.advance_amount, &payment.currency),
            ))
            .font(FONT)
            .size(10.0)
            .color(faded(rgb(0x8faf9a), eff))
            .width(Length::Fill)
            .into(),
        );
    }

    if !payment.external_reference.is_empty() {
        info_items.push(
            text(payment.external_reference.as_str())
                .font(FONT)
                .size(10.0)
                .color(faded(rgb(0xb5b0aa), eff))
                .width(Length::Fill)
                .into(),
        );
    }

    if !payment.note.is_empty() {
        info_items.push(
            text(payment.note.as_str())
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), eff))
                .width(Length::Fill)
                .into(),
        );
    }

    if voided {
        let mut void_info = crate::i18n::t("payments.voided").to_string();
        if !payment.voided_by_username.is_empty() {
            void_info.push_str(&format!(" ({})", payment.voided_by_username));
        }
        if !payment.void_reason.is_empty() {
            void_info.push_str(&format!(": {}", payment.void_reason));
        }
        info_items.push(
            text(void_info)
                .font(FONT_MEDIUM)
                .size(10.0)
                .color(faded(rgb(0xe18b79), alpha))
                .width(Length::Fill)
                .into(),
        );
    }

    let mut row_parts: Vec<Element<'a, Message>> = vec![
        column(info_items)
            .spacing(4.0)
            .width(Length::Fill)
            .into(),
    ];

    if can_manage && !voided {
        row_parts.push(
            container(action_button(
                "payments.void",
                ButtonKind::Danger,
                34.0,
                false,
                Message::PaymentOpenVoid(payment.id.clone()),
                alpha,
            ))
            .width(126.0)
            .into(),
        );
    }

    let idle_bg = if is_redemption {
        rgb(0x1f252c)
    } else {
        rgb(0x212428)
    };
    let hover_bg = if is_redemption {
        rgb(0x272f38)
    } else {
        rgb(0x292c31)
    };
    let (idle_b, hover_b) = if voided {
        (rgba(0xe18b7938), rgba(0xe18b7960))
    } else {
        (rgba(0xffffff16), rgba(0xffffff28))
    };

    hover_surface(
        container(
            row(row_parts)
                .spacing(12.0)
                .align_y(Vertical::Center)
                .width(Length::Fill),
        )
        .padding(12.0)
        .width(Length::Fill),
        idle_bg,
        hover_bg,
        idle_b,
        hover_b,
        10.0,
        alpha,
    )
}

/// Renders the invoice detail modal with balance metrics, due-date editor,
/// payment history list, and record-payment / apply-advance footer actions.
fn invoice_modal<'a>(
    p: &'a Payments,
    can_manage: bool,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let progress = p.detail_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let Some(inv) = p.selected_invoice.as_ref() else {
        return space().into();
    };

    let overdue = inv.status == "OVERDUE";

    let mut balance_rows: Vec<Element<'a, Message>> = vec![
        row![
            container(metric_pair(
                "payments.invoice_total",
                format_price(inv.invoice_amount, &inv.currency),
                rgb(0xf5f2ee),
                alpha,
            ))
            .width(Length::FillPortion(1)),
            container(metric_pair(
                "payments.paid",
                format_price(inv.paid_amount, &inv.currency),
                rgb(0x8faf9a),
                alpha,
            ))
            .width(Length::FillPortion(1)),
            container(metric_pair(
                "common.remaining",
                format_price(inv.outstanding_amount, &inv.currency),
                if overdue { rgb(0xe18b79) } else { rgb(0xd97757) },
                alpha,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(12.0)
        .width(Length::Fill)
        .into(),
        row![
            container(metric_pair(
                "payments.status",
                status_label(&inv.status).to_string(),
                status_color(&inv.status),
                alpha,
            ))
            .width(Length::FillPortion(1)),
            container(metric_pair(
                "payments.invoice_date",
                format_date(&inv.invoice_date).to_string(),
                rgb(0xe8e4df),
                alpha,
            ))
            .width(Length::FillPortion(1)),
            container(metric_pair(
                "payments.due_date",
                format_date(&inv.due_date).to_string(),
                if overdue { rgb(0xe18b79) } else { rgb(0xe8e4df) },
                alpha,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(12.0)
        .width(Length::Fill)
        .into(),
    ];

    if p.selected_advance > 0.0 {
        balance_rows.push(
            metric_pair(
                "payments.client_advance",
                format_price(p.selected_advance, &inv.currency),
                rgb(0x7fa8d1),
                alpha,
            ),
        );
    }

    let balance_box = container(column(balance_rows).spacing(12.0).width(Length::Fill))
        .padding(16.0)
        .width(Length::Fill)
        .style(crate::components::styles::inset_card_style(alpha));

    let mut scroll_items: Vec<Element<'a, Message>> = vec![balance_box.into()];

    if can_manage {
        let hint_text = if overdue {
            "payments.invoice_is_overdue"
        } else {
            "payments.after_this_date_the_invoice_automatically_become"
        };
        let hint_color = if overdue { rgb(0xe18b79) } else { rgb(0x898d91) };

        let mut due_actions: Vec<Element<'a, Message>> = Vec::new();
        if !inv.due_date.is_empty() {
            due_actions.push(
                container(action_button(
                    "payments.clear_due_date",
                    ButtonKind::Default,
                    38.0,
                    p.due_busy,
                    Message::PaymentClearDueDate,
                    alpha,
                ))
                .width(130.0)
                .into(),
            );
        }
        due_actions.push(
            container(anchored_popup(
                action_button(
                    "common.calendar",
                    ButtonKind::Default,
                    38.0,
                    p.due_busy,
                    Message::PaymentToggleCalendar(PaymentDateTarget::DueDate),
                    alpha,
                ),
                p.active_calendar == Some(PaymentDateTarget::DueDate),
                || date_calendar(p, alpha),
                310.0,
                340.0,
                alpha,
                Message::PaymentToggleCalendar(PaymentDateTarget::DueDate),
            ))
            .width(115.0)
            .into(),
        );
        due_actions.push(
            container(action_button(
                "payments.save_due_date",
                ButtonKind::Primary,
                38.0,
                p.due_busy,
                Message::PaymentSaveDueDate,
                alpha,
            ))
            .width(146.0)
            .into(),
        );

        let presets_row = row![
            crate::components::controls::pill_toggle(
                crate::i18n::t("date.today"),
                false,
                Message::PaymentDuePresetDays(0),
                alpha,
            ),
            crate::components::controls::pill_toggle(
                crate::i18n::t("date.plus_7d"),
                false,
                Message::PaymentDuePresetDays(7),
                alpha,
            ),
            crate::components::controls::pill_toggle(
                crate::i18n::t("date.plus_14d"),
                false,
                Message::PaymentDuePresetDays(14),
                alpha,
            ),
            crate::components::controls::pill_toggle(
                crate::i18n::t("date.end_of_month"),
                false,
                Message::PaymentDuePresetEndOfMonth,
                alpha,
            ),
        ]
        .spacing(6.0)
        .align_y(Vertical::Center)
        .wrap();

        let due_items: Vec<Element<'a, Message>> = vec![
            form_field(
                "payments.due_date_yyyy_mm_dd",
                "payments.e_g_2026_12_31",
                &p.due_date_input,
                false,
                Message::PaymentDueDateInput,
                alpha,
            ),
            presets_row.into(),
            text(hint_text)
                .font(FONT)
                .size(10.0)
                .color(faded(hint_color, alpha))
                .width(Length::Fill)
                .into(),
            row(due_actions)
                .spacing(8.0)
                .height(38.0)
                .width(Length::Fill)
                .into(),
        ];

        scroll_items.push(
            container(column(due_items).spacing(10.0).width(Length::Fill))
                .padding(16.0)
                .width(Length::Fill)
                .style(crate::components::styles::inset_card_style(alpha))
                .into(),
        );
    }

    let mut history_items: Vec<Element<'a, Message>> = vec![
        container(
            label(spaced("payments.payment_history", 0.5, 10.0), 10.0, faded(rgb(0xa8a39e), alpha))
                .font(FONT_SEMIBOLD),
        )
        .width(Length::Fill)
        .height(18.0)
        .into(),
    ];

    if p.history_loading {
        history_items.push(
            text("common.loading_payments")
                .font(FONT_LIGHT)
                .size(10.5)
                .color(faded(rgb(0x898d91), alpha))
                .into(),
        );
    } else if !p.history_error.is_empty() {
        history_items.push(
            text(p.history_error.as_str())
                .font(FONT_MEDIUM)
                .size(10.5)
                .color(faded(rgb(0xe18b79), alpha))
                .into(),
        );
    } else if p.history.is_empty() {
        history_items.push(
            text("payments.no_payments_yet")
                .font(FONT_LIGHT)
                .size(10.5)
                .color(faded(rgb(0x898d91), alpha))
                .into(),
        );
    } else {
        for payment in &p.history {
            history_items.push(payment_history_row(payment, can_manage, alpha));
        }
    }

    scroll_items.push(column(history_items).spacing(10.0).width(Length::Fill).into());

    let scroll_body: Element<'a, Message> =
        column(scroll_items).spacing(14.0).width(Length::Fill).into();

    let mut footer_items: Vec<Element<'a, Message>> = Vec::new();
    if can_manage && inv.outstanding_amount > 0.0 {
        footer_items.push(
            container(action_button(
                "payments.record_payment_2",
                ButtonKind::Primary,
                44.0,
                false,
                Message::PaymentOpenCreate,
                alpha,
            ))
            .width(210.0)
            .into(),
        );
        footer_items.push(
            container(action_button(
                "mail.send_reminder",
                ButtonKind::Default,
                44.0,
                false,
                Message::PaymentSendReminder(inv.invoice_id.clone()),
                alpha,
            ))
            .width(156.0)
            .into(),
        );
    }
    if can_manage && p.selected_advance > 0.0 && inv.outstanding_amount > 0.0 {
        footer_items.push(
            container(action_button(
                "payments.apply_advance",
                ButtonKind::Default,
                44.0,
                false,
                Message::PaymentOpenRedeem,
                alpha,
            ))
            .width(150.0)
            .into(),
        );
    }
    footer_items.push(space().width(Length::Fill).into());
    footer_items.push(
        container(action_button(
            "common.close",
            ButtonKind::Default,
            44.0,
            false,
            Message::PaymentCloseInvoice,
            alpha,
        ))
        .width(110.0)
        .into(),
    );

    let footer = row(footer_items)
        .spacing(10.0)
        .height(44.0)
        .width(Length::Fill)
        .into();

    modal_dialog(
        size,
        820.0,
        840.0,
        progress,
        shell_alpha,
        format!("{} {}", crate::i18n::t("payments.invoice"), inv.invoice_number),
        Some(inv.client_name.clone()),
        Some(chip(
            status_label(&inv.status),
            status_color(&inv.status),
            alpha,
        )),
        scroll_body,
        None,
        footer,
        Message::PaymentCloseInvoice,
        Message::Noop,
    )
}

/// Renders the modal form for recording a new payment against the selected invoice.
fn create_modal<'a>(
    p: &'a Payments,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let progress = p.create_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let subtitle = p
        .selected_invoice
        .as_ref()
        .map(|inv| {
            format!(
                "{} {} · {} {} · {}",
                crate::i18n::t("payments.invoice"),
                inv.invoice_number,
                crate::i18n::t("payments.remaining"),
                format_price(inv.outstanding_amount, &inv.currency),
                crate::i18n::t("payments.excess_amount_will_be_credited_to_client_advance"),
            )
        })
        .unwrap_or_else(|| crate::i18n::t("payments.invoice_payment").to_string());

    let method_open = p.create_method_open;
    let method_trigger = button(
        row![
            label(
                method_label(&p.create_method),
                12.0,
                faded(rgb(0xf3f0ec), alpha),
            )
            .font(FONT),
            container(chevron_icon(
                method_open,
                faded(if method_open { rgb(0xd97757) } else { rgb(0xa5a19d) }, alpha),
            ))
            .height(Length::Fill)
            .align_y(Vertical::Center),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(54.0)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 16.0,
        right: 18.0,
    })
    .on_press(Message::PaymentCreateToggleMethod)
    .style(crate::components::styles::accent_dropdown_style(
        method_open,
        alpha,
    ));

    let method_anchored = dropdown_menu(
        method_trigger,
        method_open,
        || {
            PAYMENT_METHODS
                .into_iter()
                .map(|(code, title)| {
                    dropdown_option(
                        title,
                        p.create_method == code,
                        Message::PaymentCreateMethodSelected(code.to_string()),
                        alpha,
                    )
                })
                .collect()
        },
        220.0,
        alpha,
        Message::PaymentCreateToggleMethod,
    );

    let method_block: Element<'a, Message> = column![
        field_caption("payments.payment_method", alpha),
        space().height(8.0),
        method_anchored,
    ]
    .width(Length::Fill)
    .into();

    let form_items: Vec<Element<'a, Message>> = vec![
        form_field(
            "payments.amount",
            "0.00",
            &p.create_amount,
            false,
            Message::PaymentCreateAmountChanged,
            alpha,
        ),
        row![
            container(form_field(
                "payments.payment_date_yyyy_mm_dd",
                "2026-01-01",
                &p.create_paid_at,
                false,
                Message::PaymentCreatePaidAtChanged,
                alpha,
            ))
            .width(Length::Fill),
            container(anchored_popup(
                action_button(
                    "common.calendar",
                    ButtonKind::Default,
                    54.0,
                    p.create_busy,
                    Message::PaymentToggleCalendar(PaymentDateTarget::PaidAt),
                    alpha,
                ),
                p.active_calendar == Some(PaymentDateTarget::PaidAt),
                || date_calendar(p, alpha),
                310.0,
                340.0,
                alpha,
                Message::PaymentToggleCalendar(PaymentDateTarget::PaidAt),
            ))
            .width(120.0)
            .height(78.0)
            .align_y(Vertical::Bottom),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into(),
        method_block,
        form_field(
            "payments.external_reference",
            "payments.transaction_id",
            &p.create_reference,
            false,
            Message::PaymentCreateReferenceChanged,
            alpha,
        ),
        form_field(
            "common.note",
            "payments.payment_note",
            &p.create_note,
            false,
            Message::PaymentCreateNoteChanged,
            alpha,
        ),
    ];

    let scroll_form: Element<'a, Message> =
        column(form_items).spacing(12.0).width(Length::Fill).into();

    let footer = row![
        container(action_button(
            "common.cancel",
            ButtonKind::Default,
            44.0,
            p.create_busy,
            Message::PaymentCloseCreate,
            alpha,
        ))
        .width(Length::FillPortion(1)),
        container(action_button(
            if p.create_busy {
                "common.saving"
            } else {
                "payments.register"
            },
            ButtonKind::Primary,
            44.0,
            p.create_busy,
            Message::PaymentCreateSubmit,
            alpha,
        ))
        .width(Length::FillPortion(1)),
    ]
    .spacing(10.0)
    .height(44.0)
    .width(Length::Fill)
    .into();

    modal_dialog(
        size,
        600.0,
        700.0,
        progress,
        shell_alpha,
        "payments.record_payment",
        Some(subtitle),
        None,
        scroll_form,
        Some(p.create_error.as_str()),
        footer,
        Message::PaymentCloseCreate,
        Message::Noop,
    )
}

/// Renders the confirmation modal for applying client advance credit to an invoice.
fn redeem_modal(
    p: &Payments,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'_, Message> {
    let progress = p.redeem_anim.interpolate(0.0, 1.0, now);
    let Some(inv) = p.selected_invoice.as_ref() else {
        return space().into();
    };

    let redeemable = p.selected_advance.min(inv.outstanding_amount.max(0.0));
    let message = format!(
        "{} {} {}",
        format_price(redeemable, &inv.currency),
        crate::i18n::t("payments.from_client_advance_will_be_applied_to_invoice"),
        inv.invoice_number,
    );

    confirm_modal(
        size,
        progress,
        shell_alpha,
        "payments.apply_advance_payment",
        Some(inv.client_name.clone()),
        message,
        if p.redeem_busy { "payments.applying" } else { "payments.apply" },
        ButtonKind::Primary,
        p.redeem_busy,
        Message::PaymentCloseRedeem,
        Message::PaymentConfirmRedeem,
        Message::Noop,
    )
}

/// Renders the modal dialog for entering an optional reason and voiding a payment.
fn void_modal(
    p: &Payments,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'_, Message> {
    let progress = p.void_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let body = form_field(
        "payments.void_reason",
        "payments.enter_reason_optional",
        &p.void_reason,
        false,
        Message::PaymentVoidReasonChanged,
        alpha,
    );

    let footer = row![
        container(action_button(
            "common.cancel",
            ButtonKind::Default,
            44.0,
            p.void_busy,
            Message::PaymentCloseVoid,
            alpha,
        ))
        .width(Length::FillPortion(1)),
        container(action_button(
            if p.void_busy {
                "payments.voiding"
            } else {
                "payments.void"
            },
            ButtonKind::Danger,
            44.0,
            p.void_busy,
            Message::PaymentConfirmVoid,
            alpha,
        ))
        .width(Length::FillPortion(1)),
    ]
    .spacing(10.0)
    .height(44.0)
    .width(Length::Fill)
    .into();

    modal_dialog(
        size,
        460.0,
        300.0,
        progress,
        shell_alpha,
        "payments.void_payment",
        Some(p.void_payment_subtitle.clone()),
        None,
        body,
        None,
        footer,
        Message::PaymentCloseVoid,
        Message::Noop,
    )
}

/// Renders all active and transitioning payment modals stacked in z-order:
/// invoice detail, payment creation, advance redemption, and payment voiding.
pub fn modal_view<'a>(
    p: &'a Payments,
    can_manage: bool,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let mut layers: Vec<Element<'a, Message>> = Vec::new();

    if p.detail_open || p.detail_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(invoice_modal(p, can_manage, size, now, shell_alpha));
    }

    if p.create_open || p.create_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(create_modal(p, size, now, shell_alpha));
    }

    if p.redeem_open || p.redeem_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(redeem_modal(p, size, now, shell_alpha));
    }

    if p.void_open || p.void_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(void_modal(p, size, now, shell_alpha));
    }

    crate::components::crud_modal::modal_layers(layers)
}
