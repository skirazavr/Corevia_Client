//! Deals (orders) view (`Page::Deals`), deal creator subview, line-item editor,
//! and document/action confirmation modals.
//!
//! Organizes the deal lifecycle across two subviews (`OrdersSubView::List` and
//! `OrdersSubView::Create`) and four modal layers (deal detail with proforma
//! and final invoice actions, line-item editor, seller/buyer party preview, and
//! action confirmation for creating a final invoice, closing, cancelling, or
//! deleting a deal).

use crate::views::shell::Page;
use crate::components::controls::{
    action_button, page_scroll, chevron_icon, chip, confirm_modal, divider,
    dropdown_menu, dropdown_option, dropdown_trigger, field_caption, form_field, highlighted_text,
    interactive_card, modal_dialog, panel_card_surface, person_avatar, search_box, ButtonKind,
};
use crate::theme::{at, faded, label, rgb, rgba, spaced, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD};
use crate::components::styles::bordered_surface_style;
use crate::Message;
use corevia_core::clients::{format_date_ru, ClientEntry};
use corevia_core::companies::CompanyEntry;
use corevia_core::orders::{
    compute_draft_totals, compute_row_total, format_eur, format_number_input, items_count_label,
    CreateOrderInput, OrderEntry, OrderItemDraft, OrderItemEntry, OrderManagerOption,
    OrderSearchField, OrderSort, OrderStatusFilter,
};
use corevia_core::pagination::PageResult;
use corevia_core::products::ProductEntry;
use iced::alignment::Vertical;
use iced::animation::Easing;
use crate::i18n::text;
use iced::widget::{button, column, container, image, row, space};
use iced::{Animation, Background, Border, Color, Element, Length, Padding, Size};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const PAGE_SIZE: usize = 12;

/// Active subview displayed by `view`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrdersSubView {
    /// Paginated deal card grid with search, status, and sort controls.
    List,
    /// Full-page deal creation form with party pickers and line items.
    Create,
}

/// Identifies an editable numeric column within an `OrderItemDraft` row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderItemField {
    Quantity,
    UnitPrice,
    VatRate,
}

/// Action awaiting user confirmation inside the order confirmation modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderConfirmKind {
    /// Generate a final invoice (`faktura`) for the selected deal.
    CreateFaktura,
    /// Mark the active deal as closed.
    Close,
    /// Mark the active deal as cancelled while retaining it in history.
    Cancel,
    /// Permanently delete the deal and its associated invoice.
    Delete,
}

/// Party entity kind inspected from the deal-creation preview modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderEntityPreview {
    Company,
    Client,
}

use crate::components::animation::modal_anim;

/// State for the deals directory, deal-creation subview, and associated modals.
pub struct Orders {
    /// Whether the main deal list or the deal creator subview is active.
    pub subview: OrdersSubView,
    /// Loaded deal entries from the backend.
    pub items: Vec<OrderEntry>,
    /// Product catalog available for line-item selection.
    pub products: Vec<ProductEntry>,
    /// Whether the deals list is currently loading.
    pub loading: bool,

    /// Current search query text.
    pub search_text: String,
    /// Target field for `Self::search_text`.
    pub search_field: OrderSearchField,
    /// Deal status filter (`Active`, `Closed`, `Cancelled`, `All`).
    pub status_filter: OrderStatusFilter,
    /// Active sort order for the deals grid.
    pub sort: OrderSort,
    /// Whether the search-field dropdown is open.
    pub field_dropdown_open: bool,
    /// Whether the status-filter dropdown is open.
    pub status_dropdown_open: bool,
    /// Whether the sort-order dropdown is open.
    pub sort_dropdown_open: bool,
    /// Zero-based page index in the paginated deals grid.
    pub page: usize,
    /// Total number of matching deals reported by the server.
    pub total_elements: usize,
    /// Total number of server pages (at least 1).
    pub total_pages: usize,

    /// Whether the deal detail modal is open.
    pub detail_open: bool,
    detail_anim: Animation<bool>,
    /// Deal currently inspected in the detail modal.
    pub selected: Option<OrderEntry>,
    /// Document download in progress: `Some(false)` = proforma, `Some(true)` = final invoice.
    pub doc_downloading: Option<bool>,
    /// Historical Hibernate Envers revisions for `Self::selected`.
    pub revisions: Vec<corevia_core::flexibility::OrderRevisionEntry>,
    /// `true` while restoring an order to a previous Envers revision.
    pub restoring_revision: bool,
    /// Unified file attachments for `Self::selected`.
    pub attachments: Vec<corevia_core::flexibility::AttachmentEntry>,
    /// `true` while uploading or deleting an order attachment.
    pub attachment_busy: bool,

    /// Whether the line-item edit modal is open.
    pub edit_open: bool,
    edit_anim: Animation<bool>,
    /// ID of the deal being edited.
    pub edit_order_id: String,
    /// Display number of the deal being edited.
    pub edit_order_number: String,
    /// Draft line items inside the edit modal.
    pub edit_items: Vec<OrderItemDraft>,
    /// Row index whose product picker dropdown is open in the edit modal.
    pub edit_open_product_row: Option<usize>,
    /// Whether saving line-item edits is in flight.
    pub edit_busy: bool,
    /// Validation or server error shown in the edit modal.
    pub edit_error: String,

    /// Whether the action confirmation modal is open.
    pub confirm_open: bool,
    confirm_anim: Animation<bool>,
    /// Specific action queued in the confirmation modal.
    pub confirm_kind: Option<OrderConfirmKind>,
    /// Whether the confirmed action request is in flight.
    pub confirm_busy: bool,

    /// Seller companies available in the deal creator.
    pub create_companies: Vec<CompanyEntry>,
    /// Buyer clients available in the deal creator.
    pub create_clients: Vec<ClientEntry>,
    /// Assignable managers available in the deal creator.
    pub create_managers: Vec<OrderManagerOption>,
    /// Cached avatar handles keyed by manager ID.
    pub manager_avatars: HashMap<String, image::Handle>,
    /// Whether reference lists (companies, clients, managers) are loading.
    pub create_refs_loading: bool,
    /// Selected seller company ID in the deal creator.
    pub create_company_id: String,
    /// Selected buyer client ID in the deal creator.
    pub create_client_id: String,
    /// Selected manager ID (`None` means automatic assignment).
    pub create_manager_id: Option<String>,
    /// Draft line items in the deal creator.
    pub create_items: Vec<OrderItemDraft>,
    /// Whether the seller company dropdown is open in the deal creator.
    pub create_company_open: bool,
    /// Whether the buyer client dropdown is open in the deal creator.
    pub create_client_open: bool,
    /// Whether the manager dropdown is open in the deal creator.
    pub create_manager_open: bool,
    /// Row index whose product picker dropdown is open in the deal creator.
    pub create_open_product_row: Option<usize>,
    /// Whether deal creation is currently in flight.
    pub create_busy: bool,
    /// Validation or server error shown in the deal creator.
    pub create_error: String,
    /// Raw pasted customer request text for AI Order Intake parsing.
    pub intake_text: String,
    /// Whether AI Order Intake parsing is in flight.
    pub intake_busy: bool,
    /// Latest live Margin Guard preview result: `(margin_percent, requires_approval)`.
    pub margin_preview: Option<(f64, bool)>,
    /// Whether a Margin Guard preview request is in flight.
    pub margin_busy: bool,

    /// Whether the seller/buyer entity preview modal is open.
    pub preview_open: bool,
    preview_anim: Animation<bool>,
    /// Which entity (`Company` or `Client`) is shown in the preview modal.
    pub preview_kind: Option<OrderEntityPreview>,

    /// Selected order IDs for bulk actions (bulk CSV export).
    pub selected_ids: std::collections::HashSet<String>,
    /// User-saved custom filter presets: `(label, status_filter, search_text)`.
    pub saved_presets: Vec<(String, OrderStatusFilter, String)>,

    content_anim: Animation<bool>,
    data_version: u64,
}

impl Orders {
    /// Creates an empty `Orders` state initialized to `OrdersSubView::List`.
    pub fn new() -> Self {
        Self {
            subview: OrdersSubView::List,
            items: Vec::new(),
            products: Vec::new(),
            loading: false,

            search_text: String::new(),
            search_field: OrderSearchField::All,
            status_filter: OrderStatusFilter::Active,
            sort: OrderSort::CreatedDesc,
            field_dropdown_open: false,
            status_dropdown_open: false,
            sort_dropdown_open: false,
            page: 0,
            total_elements: 0,
            total_pages: 1,

            detail_open: false,
            detail_anim: modal_anim(),
            selected: None,
            doc_downloading: None,
            revisions: Vec::new(),
            restoring_revision: false,
            attachments: Vec::new(),
            attachment_busy: false,

            edit_open: false,
            edit_anim: modal_anim(),
            edit_order_id: String::new(),
            edit_order_number: String::new(),
            edit_items: Vec::new(),
            edit_open_product_row: None,
            edit_busy: false,
            edit_error: String::new(),

            confirm_open: false,
            confirm_anim: modal_anim(),
            confirm_kind: None,
            confirm_busy: false,

            create_companies: Vec::new(),
            create_clients: Vec::new(),
            create_managers: Vec::new(),
            manager_avatars: HashMap::new(),
            create_refs_loading: false,
            create_company_id: String::new(),
            create_client_id: String::new(),
            create_manager_id: None,
            create_items: vec![OrderItemDraft::new_for_create()],
            create_company_open: false,
            create_client_open: false,
            create_manager_open: false,
            create_open_product_row: None,
            create_busy: false,
            create_error: String::new(),
            intake_text: String::new(),
            intake_busy: false,
            margin_preview: None,
            margin_busy: false,

            preview_open: false,
            preview_anim: modal_anim(),
            preview_kind: None,
            selected_ids: std::collections::HashSet::new(),
            saved_presets: Vec::new(),

            content_anim: Animation::new(true)
                .easing(Easing::EaseOutQuart)
                .duration(Duration::from_millis(260)),
            data_version: 0,
        }
    }

    /// Resets all deals, subviews, and modals back to defaults.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Marks the deals list as loading and clears any prior error message.
    pub fn begin_load(&mut self, now: Instant) {
        self.loading = true;
        self.content_anim.go_mut(true, now);
    }

    /// Replaces `Self::items` with the server-paginated slice in `page`.
    pub fn apply_page(&mut self, page: PageResult<OrderEntry>, now: Instant) {
        self.loading = false;
        self.total_elements = page.total_elements;
        self.total_pages = page.total_pages.max(1);
        self.page = page.zero_based_page();
        if let Some(sel) = self.selected.as_ref() {
            if let Some(updated) = page.content.iter().find(|o| o.id == sel.id).cloned() {
                self.selected = Some(updated);
            } else {
                self.detail_open = false;
                self.detail_anim.go_mut(false, now);
                self.selected = None;
            }
        }
        self.items = page.content;
        self.data_version = self.data_version.wrapping_add(1);
        self.content_anim.go_mut(true, now);
    }

    /// Clears the loading indicator and stores a fetch error string.
    pub fn apply_error(&mut self) {
        self.loading = false;
    }

    /// Closes all toolbar dropdown menus in the deals list subview.
    pub fn close_list_dropdowns(&mut self) {
        self.field_dropdown_open = false;
        self.status_dropdown_open = false;
        self.sort_dropdown_open = false;
    }

    /// Closes all party, manager, and product dropdowns in the deal creator subview.
    pub fn close_create_dropdowns(&mut self) {
        self.create_company_open = false;
        self.create_client_open = false;
        self.create_manager_open = false;
        self.create_open_product_row = None;
    }

    /// Resets deal-creation draft state and switches to `OrdersSubView::Create`.
    pub fn open_create_view(&mut self, now: Instant) {
        self.close_list_dropdowns();
        self.close_create_dropdowns();
        self.create_company_id.clear();
        self.create_client_id.clear();
        self.create_manager_id = None;
        self.create_items = vec![OrderItemDraft::new_for_create()];
        self.create_error.clear();
        self.create_busy = false;
        self.create_refs_loading = true;
        self.subview = OrdersSubView::Create;
        crate::components::animation::trigger_subtab_anim(&mut self.content_anim, now);
    }

    /// Dismisses creation dropdowns/preview and returns to `OrdersSubView::List`.
    pub fn back_to_list(&mut self, now: Instant) {
        self.close_create_dropdowns();
        self.preview_open = false;
        self.preview_anim.go_mut(false, now);
        self.subview = OrdersSubView::List;
        crate::components::animation::trigger_subtab_anim(&mut self.content_anim, now);
    }

    /// Selects `order` and opens the deal detail modal.
    pub fn open_detail(&mut self, order: OrderEntry, now: Instant) {
        self.close_list_dropdowns();
        self.selected = Some(order);
        self.doc_downloading = None;
        self.detail_open = true;
        self.detail_anim.go_mut(true, now);
    }

    /// Closes the detail modal together with any nested edit or confirmation modals.
    pub fn close_detail(&mut self, now: Instant) {
        self.detail_open = false;
        self.edit_open = false;
        self.confirm_open = false;
        self.edit_open_product_row = None;
        self.detail_anim.go_mut(false, now);
        self.edit_anim.go_mut(false, now);
        self.confirm_anim.go_mut(false, now);
    }

    /// Opens the line-item edit modal for `Self::selected` if the deal is still active.
    pub fn open_edit(&mut self, now: Instant) {
        let Some(order) = self.selected.as_ref() else {
            return;
        };
        if !order.is_active() {
            return;
        }
        self.edit_order_id = order.id.clone();
        self.edit_order_number = order.order_number.clone();
        self.edit_items = order.items.iter().map(OrderItemDraft::from_item).collect();
        if self.edit_items.is_empty() {
            self.edit_items.push(OrderItemDraft::new_for_edit());
        }
        self.edit_open_product_row = None;
        self.edit_error.clear();
        self.edit_busy = false;
        self.edit_open = true;
        self.edit_anim.go_mut(true, now);
    }

    /// Closes the line-item edit modal and clears any validation error.
    pub fn close_edit(&mut self, now: Instant) {
        self.edit_open = false;
        self.edit_open_product_row = None;
        self.edit_error.clear();
        self.edit_anim.go_mut(false, now);
    }

    /// Opens the confirmation modal for `kind` when a deal is selected.
    pub fn open_confirm(&mut self, kind: OrderConfirmKind, now: Instant) {
        if self.selected.is_none() {
            return;
        }
        self.confirm_kind = Some(kind);
        self.confirm_busy = false;
        self.confirm_open = true;
        self.confirm_anim.go_mut(true, now);
    }

    /// Closes the action confirmation modal.
    pub fn close_confirm(&mut self, now: Instant) {
        self.confirm_open = false;
        self.confirm_anim.go_mut(false, now);
    }

    /// Opens the read-only party preview modal for the selected seller company or buyer client.
    pub fn open_preview(&mut self, kind: OrderEntityPreview, now: Instant) {
        self.close_create_dropdowns();
        self.preview_kind = Some(kind);
        self.preview_open = true;
        self.preview_anim.go_mut(true, now);
    }

    /// Closes the party preview modal.
    pub fn close_preview(&mut self, now: Instant) {
        self.preview_open = false;
        self.preview_anim.go_mut(false, now);
    }

    /// Builds a `CreateOrderInput` payload from the current deal creator state.
    pub fn create_input(&self) -> CreateOrderInput {
        CreateOrderInput {
            company_id: self.create_company_id.clone(),
            client_id: self.create_client_id.clone(),
            assigned_to_id: self.create_manager_id.clone(),
            items: self.create_items.clone(),
        }
    }

    /// Assigns `product_id` to draft row `idx` and pre-fills its unit price from the
    /// matching `ProductEntry` (defaulting to `"0.00"` if missing or non-finite).
    pub fn select_product_for_row(
        items: &mut [OrderItemDraft],
        products: &[ProductEntry],
        idx: usize,
        product_id: String,
    ) {
        let Some(row) = items.get_mut(idx) else {
            return;
        };
        row.product_id = product_id.clone();
        if let Some(prod) = products.iter().find(|p| p.id == product_id) {
            row.unit_price = if prod.default_price.is_finite() {
                format!("{:.2}", prod.default_price)
            } else {
                "0.00".to_string()
            };
        } else {
            row.unit_price = "0.00".to_string();
        }
    }

    /// Sanitizes numeric input (digits, `.`, `,`, max 18 chars) and updates `field` on row `idx`.
    pub fn set_row_field(
        items: &mut [OrderItemDraft],
        idx: usize,
        field: OrderItemField,
        value: String,
    ) {
        let Some(row) = items.get_mut(idx) else {
            return;
        };
        let clean: String = value
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
            .take(18)
            .collect();
        match field {
            OrderItemField::Quantity => row.quantity = clean,
            OrderItemField::UnitPrice => row.unit_price = clean,
            OrderItemField::VatRate => row.vat_rate = clean,
        }
    }

    /// Handles `Escape` by closing modals, edit/create dropdowns, or returning to the list view.
    pub fn handle_escape(&mut self, now: Instant) -> bool {
        if self.confirm_open {
            self.close_confirm(now);
            return true;
        }
        if self.preview_open {
            self.close_preview(now);
            return true;
        }
        if self.edit_open {
            if self.edit_open_product_row.is_some() {
                self.edit_open_product_row = None;
            } else {
                self.close_edit(now);
            }
            return true;
        }
        if self.detail_open {
            self.close_detail(now);
            return true;
        }
        if self.subview == OrdersSubView::Create {
            if self.create_company_open
                || self.create_client_open
                || self.create_manager_open
                || self.create_open_product_row.is_some()
            {
                self.close_create_dropdowns();
            } else {
                self.back_to_list(now);
            }
            return true;
        }
        if self.field_dropdown_open || self.status_dropdown_open || self.sort_dropdown_open {
            self.close_list_dropdowns();
            return true;
        }
        false
    }

    /// Returns `true` if any of the detail, edit, confirmation, or preview modals is visible.
    pub fn modal_visible(&self, now: Instant) -> bool {
        crate::components::animation::any_modal_visible(
            &[
                (self.detail_open, &self.detail_anim),
                (self.edit_open, &self.edit_anim),
                (self.confirm_open, &self.confirm_anim),
                (self.preview_open, &self.preview_anim),
            ],
            now,
        )
    }

    /// Returns `true` while content or modal animations are active.
    pub fn animating(&self, now: Instant) -> bool {
        crate::components::animation::any_animating(
            &[
                &self.content_anim,
                &self.detail_anim,
                &self.edit_anim,
                &self.confirm_anim,
                &self.preview_anim,
            ],
            now,
        )
    }
}

/// Maps a deal's status (`CANCELLED`, `closed`, or active) to its badge color.
fn status_color(order: &OrderEntry) -> Color {
    if order.is_cancelled() {
        rgb(0xe18b79)
    } else if order.closed {
        rgb(0x7fa8d1)
    } else {
        rgb(0x8faf9a)
    }
}

/// Returns `val.trim()` when non-empty, or `fallback` otherwise.
fn or_text<'a>(val: &'a str, fallback: &'a str) -> &'a str {
    if val.trim().is_empty() {
        fallback
    } else {
        val.trim()
    }
}

/// Formats a product option label as `"Name (SKU: ...)"` when an SKU is present.
fn product_option_label(product: &ProductEntry) -> String {
    if product.sku.trim().is_empty() {
        product.name.clone()
    } else {
        format!("{} (SKU: {})", product.name, product.sku)
    }
}

/// Delegates to `crud_modal::kv_line_with_fallback` for consistent key-value card rows.
fn kv_line<'a>(
    caption: &'a str,
    value: &'a str,
    fallback: &'a str,
    query_lower: &str,
    highlight_active: bool,
    alpha: f32,
) -> Element<'a, Message> {
    crate::components::crud_modal::kv_line_with_fallback(
        caption,
        value,
        fallback,
        query_lower,
        highlight_active,
        alpha,
    )
}

/// Renders a clickable deal summary card with status chip, parties, manager, date,
/// line-item count, and formatted EUR total.
fn order_card<'a>(
    order: &'a OrderEntry,
    selected: bool,
    query_lower: &str,
    field: OrderSearchField,
    alpha: f32,
) -> Element<'a, Message> {
    let is_hl = |target: OrderSearchField| field == OrderSearchField::All || field == target;
    let badge_color = status_color(order);

    let id_hash = order
        .id
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |acc, b| acc.wrapping_mul(0x100000001b3) ^ b as u64)
        ^ 0x4f52_4445_0000_0000;
    let select_btn = crate::components::controls::bulk_select_checkbox(
        id_hash,
        selected,
        Message::OrderToggleSelect(order.id.clone()),
        alpha,
    );

    let title_row = row![
        select_btn,
        container(row![
            text(format!("{} ", crate::i18n::t("common.deal")))
                .font(FONT)
                .size(12.5)
                .color(faded(rgb(0xa8a39e), alpha)),
            highlighted_text(
                or_text(&order.order_number, "—"),
                query_lower,
                is_hl(OrderSearchField::OrderNumber) && !order.order_number.trim().is_empty(),
                12.5,
                rgb(0xf5f2ee),
                alpha,
            ),
        ])
        .width(Length::Fill)
        .height(22.0)
        .align_y(Vertical::Center),
        chip(order.status_badge(), badge_color, alpha),
    ]
    .spacing(8.0)
    .height(22.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let meta_block = container(
        column![
            kv_line(
                "orders.buyer_4",
                &order.client_name,
                "common.not_specified",
                query_lower,
                is_hl(OrderSearchField::Client),
                alpha,
            ),
            kv_line(
                "orders.seller_2",
                &order.company_name,
                "common.not_specified",
                query_lower,
                is_hl(OrderSearchField::Company),
                alpha,
            ),
            kv_line(
                "orders.manager",
                &order.assigned_to_name,
                "common.unassigned",
                query_lower,
                field == OrderSearchField::All,
                alpha,
            ),
            kv_line(
                "orders.created",
                &order.created_display,
                "—",
                query_lower,
                is_hl(OrderSearchField::CreatedAt),
                alpha,
            ),
        ]
        .spacing(4.5)
        .width(Length::Fill),
    )
    .padding([8.0, 10.0])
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

    let accent = crate::theme::seasonal_accent_color();
    let price_str = format_eur(order.total_amount);
    let price_el: Element<'a, Message> = if !query_lower.is_empty() && field == OrderSearchField::All {
        crate::components::controls::highlighted_owned(
            price_str,
            query_lower,
            true,
            14.5,
            accent,
            alpha,
        )
    } else {
        text(price_str)
            .font(FONT_BOLD)
            .size(14.5)
            .color(faded(accent, alpha))
            .into()
    };

    let body = column![
        title_row,
        meta_block,
        row![
            container(
                text(items_count_label(order.items.len()))
                    .font(FONT_MEDIUM)
                    .size(9.5)
                    .color(faded(rgb(0xa8a39e), alpha)),
            )
            .padding([3.0, 8.0])
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(rgba(0xffffff08), alpha))),
                border: Border {
                    color: faded(rgba(0xffffff14), alpha),
                    width: 1.0,
                    radius: 7.0.into(),
                },
                ..container::Style::default()
            }),
            space().width(Length::Fill),
            price_el,
        ]
        .spacing(8.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
    ]
    .spacing(8.0)
    .width(Length::Fill);

    interactive_card(
        body,
        14.0,
        None,
        order.is_cancelled(),
        Message::OrderOpenDetail(order.id.clone()),
        alpha,
    )
}

/// Renders the deals directory list subview with search, field/status/sort dropdowns,
/// Excel export, memoized filtering via `filter_cache`, and paginated card grid.
fn list_view<'a>(
    o: &'a Orders,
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
    let compact = content_w < 1120.0;
    let title_size = crate::theme::page_title_size(ww);
    let body_alpha = crate::components::animation::subtab_alpha(alpha, &o.content_anim, now);

    let query_lower = o.search_text.trim().to_lowercase();
    let total_items = o.total_elements;
    let total_pages = o.total_pages.max(1);
    let current_page = o.page.min(total_pages - 1);
    let page_items: Vec<&OrderEntry> = o.items.iter().collect();

    let search = search_box(
        "orders.search_deals",
        &o.search_text,
        Message::OrdersSearchChanged,
        alpha,
    );

    let field_dd = dropdown_menu(
        dropdown_trigger(
            o.search_field.label(),
            o.field_dropdown_open,
            Message::OrdersToggleFieldDropdown,
            alpha,
        ),
        o.field_dropdown_open,
        || {
            OrderSearchField::ALL
                .into_iter()
                .map(|f| {
                    dropdown_option(
                        f.short_label(),
                        o.search_field == f,
                        Message::OrdersFieldSelected(f),
                        alpha,
                    )
                })
                .collect()
        },
        240.0,
        alpha,
        Message::OrdersToggleFieldDropdown,
    );

    let status_dd = dropdown_menu(
        dropdown_trigger(
            o.status_filter.label(),
            o.status_dropdown_open,
            Message::OrdersToggleStatusDropdown,
            alpha,
        ),
        o.status_dropdown_open,
        || {
            OrderStatusFilter::ALL
                .into_iter()
                .map(|st| {
                    dropdown_option(
                        st.label(),
                        o.status_filter == st,
                        Message::OrdersStatusSelected(st),
                        alpha,
                    )
                })
                .collect()
        },
        210.0,
        alpha,
        Message::OrdersToggleStatusDropdown,
    );

    let sort_dd = dropdown_menu(
        dropdown_trigger(
            o.sort.label(),
            o.sort_dropdown_open,
            Message::OrdersToggleSortDropdown,
            alpha,
        ),
        o.sort_dropdown_open,
        || {
            OrderSort::ALL
                .into_iter()
                .map(|s| {
                    dropdown_option(
                        s.label(),
                        o.sort == s,
                        Message::OrdersSortSelected(s),
                        alpha,
                    )
                })
                .collect()
        },
        260.0,
        alpha,
        Message::OrdersToggleSortDropdown,
    );

    let refresh_btn = crate::components::controls::refresh_button(
        48.0,
        o.loading,
        Message::OrdersRefresh,
        alpha,
        now,
    );

    let create_btn = action_button(
        "orders.create_deal_2",
        ButtonKind::Primary,
        48.0,
        false,
        Message::OrdersOpenCreateView,
        alpha,
    );

    let toolbar: Element<'a, Message> = if compact {
        column![
            row![
                container(search).width(Length::Fill),
                container(refresh_btn).width(148.0),
                container(create_btn).width(156.0),
            ]
            .spacing(10.0)
            .height(48.0)
            .width(Length::Fill),
            row![
                container(field_dd).width(Length::FillPortion(1)),
                container(status_dd).width(Length::FillPortion(1)),
                container(sort_dd).width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .height(48.0)
            .width(Length::Fill),
        ]
        .spacing(8.0)
        .width(Length::Fill)
        .into()
    } else {
        row![
            container(search).width(Length::Fill),
            container(field_dd).width(180.0),
            container(status_dd).width(184.0),
            container(sort_dd).width(176.0),
            container(refresh_btn).width(148.0),
            container(create_btn).width(156.0),
        ]
        .spacing(10.0)
        .height(48.0)
        .width(Length::Fill)
        .into()
    };

    let mut scroll_items: Vec<Element<'a, Message>> = Vec::new();

    {
        let mut preset_pills: Vec<Element<'a, Message>> = vec![
            text("ui.presets")
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), alpha))
                .into(),
            crate::components::controls::filter_pill(
                "ui.preset_all",
                o.status_filter == OrderStatusFilter::All && o.search_text.trim().is_empty(),
                Message::OrdersApplyPreset { status: OrderStatusFilter::All, search: String::new() },
                alpha,
            ),
            crate::components::controls::filter_pill(
                "ui.preset_active_orders",
                o.status_filter == OrderStatusFilter::Active && o.search_text.trim().is_empty(),
                Message::OrdersApplyPreset { status: OrderStatusFilter::Active, search: String::new() },
                alpha,
            ),
            crate::components::controls::filter_pill(
                "ui.preset_closed_orders",
                o.status_filter == OrderStatusFilter::Closed && o.search_text.trim().is_empty(),
                Message::OrdersApplyPreset { status: OrderStatusFilter::Closed, search: String::new() },
                alpha,
            ),
        ];
        for (idx, (label, st, query)) in o.saved_presets.iter().enumerate() {
            let is_active = o.status_filter == *st && o.search_text.trim() == query.trim();
            preset_pills.push(
                row![
                    crate::components::controls::filter_pill(
                        label.as_str(),
                        is_active,
                        Message::OrdersApplyPreset { status: *st, search: query.clone() },
                        alpha,
                    ),
                    button(
                        text("×")
                            .font(FONT_BOLD)
                            .size(10.0)
                            .color(faded(rgb(0x898d91), alpha)),
                    )
                    .padding([2, 5])
                    .on_press(Message::OrdersRemovePreset(idx))
                    .style(crate::components::controls::row_item_button_style(false, alpha)),
                ]
                .spacing(2.0)
                .align_y(Vertical::Center)
                .into(),
            );
        }
        let active_filters = usize::from(!o.search_text.trim().is_empty())
            + usize::from(o.status_filter != OrderStatusFilter::All)
            + usize::from(o.search_field != OrderSearchField::All);
        if active_filters > 0 {
            preset_pills.push(crate::components::list_view::active_filters_chip(
                active_filters,
                Message::OrdersResetFilters,
                alpha,
            ));
            preset_pills.push(crate::components::controls::filter_pill(
                "ui.preset_save",
                false,
                Message::OrdersSavePreset,
                alpha,
            ));
        }
        scroll_items.push(
            row(preset_pills)
                .spacing(6.0)
                .align_y(Vertical::Center)
                .wrap()
                .into(),
        );
    }

    if !o.selected_ids.is_empty() {
        let count_str = o.selected_ids.len().to_string();
        scroll_items.push(
            container(
                row![
                    text(crate::i18n::tf("ui.bulk_selected", &[&count_str]))
                        .font(FONT_SEMIBOLD)
                        .size(11.0)
                        .color(faded(rgb(0xf0ece8), alpha))
                        .width(Length::Fill),
                    container(action_button(
                        "ui.bulk_export_csv",
                        ButtonKind::Primary,
                        28.0,
                        false,
                        Message::OrdersBulkExportCsv,
                        alpha,
                    ))
                    .width(118.0),
                    container(action_button(
                        "ui.bulk_clear",
                        ButtonKind::Default,
                        28.0,
                        false,
                        Message::OrdersClearSelection,
                        alpha,
                    ))
                    .width(84.0),
                ]
                .spacing(8.0)
                .align_y(Vertical::Center),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .style(bordered_surface_style(rgb(0x28211f), rgb(0xd97757), 10.0, alpha))
            .into(),
        );
    }

    if o.loading && o.items.is_empty() {
        scroll_items.push(
            crate::components::list_view::loading_state_card("common.loading_deals", alpha),
        );
    } else if total_items == 0 && !o.loading {
        scroll_items.push(
            crate::components::list_view::empty_state_card("orders.no_deals_found", "orders.no_matching_deals", body_alpha),
        );
    } else {
        let cols = if content_w >= 1180.0 {
            3
        } else if content_w >= 740.0 {
            2
        } else {
            1
        };

        scroll_items.push(crate::components::list_view::paginated_card_grid(
            &page_items,
            cols,
            current_page,
            total_pages,
            total_items,
            PAGE_SIZE,
            Message::OrdersPageSelected,
            body_alpha,
            |order| {
                order_card(
                    order,
                    o.selected_ids.contains(&order.id),
                    &query_lower,
                    o.search_field,
                    body_alpha,
                )
            },
        ));
    }

    let scroll_extra = 11.0_f32.min(page_padding);
    let scroll_body = page_scroll(
        Page::Deals,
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
                                "common.deals",
                                "help.page.orders",
                                title_size,
                                alpha,
                            ))
                                .width(Length::Fill)
                                .height(38.0),
                            container(
                                label(
                                    "orders.manage_deals_line_items_and_accompanying_documen",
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
                            Message::ExportExcel("orders".to_string()),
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

/// Renders the manager assignment dropdown in the deal creator with user avatars
/// and an "Automatic assignment" (`None`) option.
fn manager_picker<'a>(o: &'a Orders, alpha: f32) -> Element<'a, Message> {
    let selected_mgr = o
        .create_manager_id
        .as_deref()
        .and_then(|id| o.create_managers.iter().find(|m| m.id == id));

    let trigger_content: Element<'a, Message> = match selected_mgr {
        Some(mgr) => {
            let avatar = o.manager_avatars.get(&mgr.id);
            row![
                person_avatar(26.0, avatar, &mgr.initials, alpha),
                label(mgr.display_name.as_str(), 11.5, faded(rgb(0xf3f0ec), alpha)).font(FONT_SEMIBOLD),
                container(chevron_icon(
                    o.create_manager_open,
                    faded(
                        if o.create_manager_open {
                            rgb(0xd97757)
                        } else {
                            rgb(0xa5a19d)
                        },
                        alpha,
                    ),
                ))
                .height(Length::Fill)
                .align_y(Vertical::Center),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        }
        None => row![
            person_avatar(26.0, None, "?", alpha),
            label(
                "orders.automatic_assignment",
                11.5,
                faded(rgb(0xd8d4cf), alpha),
            )
            .font(FONT),
            container(chevron_icon(
                o.create_manager_open,
                faded(
                    if o.create_manager_open {
                        rgb(0xd97757)
                    } else {
                        rgb(0xa5a19d)
                    },
                    alpha,
                ),
            ))
            .height(Length::Fill)
            .align_y(Vertical::Center),
        ]
        .spacing(10.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .height(Length::Fill)
        .into(),
    };

    let open = o.create_manager_open;
    let trigger = button(trigger_content)
        .width(Length::Fill)
        .height(48.0)
        .padding(Padding {
            top: 0.0,
            bottom: 0.0,
            left: 12.0,
            right: 14.0,
        })
        .on_press(Message::OrderCreateToggleManagerDropdown)
        .style(crate::components::styles::dropdown_trigger_style(
            open,
            false,
            rgb(0x1a1d20),
            rgba(0xffffff18),
            alpha,
        ));

    dropdown_menu(
        trigger,
        open,
        || {
            let make_mgr_opt = |avatar: Option<&'a image::Handle>,
                                initials: &'a str,
                                title: &'a str,
                                subtitle: String,
                                selected: bool,
                                msg: Message|
             -> Element<'a, Message> {
                let mut parts: Vec<Element<'a, Message>> = vec![
                    person_avatar(28.0, avatar, initials, alpha),
                    column![
                        text(title)
                            .font(FONT)
                            .size(11.0)
                            .color(faded(
                                if selected {
                                    rgb(0xf5f2ee)
                                } else {
                                    rgb(0xd8d4cf)
                                },
                                alpha,
                            )),
                        text(subtitle)
                            .font(FONT_LIGHT)
                            .size(9.0)
                            .color(faded(rgb(0x898d91), alpha)),
                    ]
                    .spacing(2.0)
                    .width(Length::Fill)
                    .into(),
                ];
                crate::components::controls::push_dropdown_check(&mut parts, selected, alpha);
                button(
                    row(parts)
                        .spacing(10.0)
                        .align_y(Vertical::Center)
                        .width(Length::Fill)
                        .height(Length::Fill),
                )
                .width(Length::Fill)
                .height(48.0)
                .padding(Padding {
                    top: 0.0,
                    bottom: 0.0,
                    left: 10.0,
                    right: 12.0,
                })
                .on_press(msg)
                .style(crate::components::controls::dropdown_option_style(
                    selected, alpha,
                ))
                .into()
            };

            let mut opts: Vec<Element<'a, Message>> = Vec::with_capacity(o.create_managers.len() + 1);
            opts.push(make_mgr_opt(
                None,
                "?",
                "orders.automatic_assignment",
                crate::i18n::t("orders.system_will_assign_a_manager").to_string(),
                o.create_manager_id.is_none(),
                Message::OrderCreateManagerSelected(None),
            ));

            for mgr in &o.create_managers {
                let selected = o.create_manager_id.as_deref() == Some(mgr.id.as_str());
                opts.push(make_mgr_opt(
                    o.manager_avatars.get(&mgr.id),
                    &mgr.initials,
                    mgr.display_name.as_str(),
                    format!("@{}", mgr.username),
                    selected,
                    Message::OrderCreateManagerSelected(Some(mgr.id.clone())),
                ));
            }

            opts
        },
        280.0,
        alpha,
        Message::OrderCreateToggleManagerDropdown,
    )
}

/// Renders an editable line-item draft row (product picker, quantity, unit price,
/// VAT percentage, computed row total, and remove button) in compact or wide layout.
#[allow(clippy::too_many_arguments)]
fn draft_item_row<'a>(
    idx: usize,
    item: &'a OrderItemDraft,
    products: &'a [ProductEntry],
    dropdown_open: bool,
    compact: bool,
    on_toggle_product: Message,
    on_select_product: impl Fn(String) -> Message + Copy + 'a,
    on_field: impl Fn(OrderItemField, String) -> Message + Copy + 'a,
    on_remove: Message,
    alpha: f32,
) -> Element<'a, Message> {
    let selected_prod = products.iter().find(|p| p.id == item.product_id);
    let prod_caption = selected_prod
        .map(product_option_label)
        .unwrap_or_else(|| crate::i18n::t("orders.select_product").to_string());

    let product_trigger = button(
        row![
            label(prod_caption, 11.0, faded(rgb(0xf3f0ec), alpha)).font(FONT_LIGHT),
            container(chevron_icon(
                dropdown_open,
                faded(if dropdown_open { rgb(0xd97757) } else { rgb(0xa5a19d) }, alpha),
            ))
            .height(Length::Fill)
            .align_y(Vertical::Center),
        ]
        .spacing(8.0)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(54.0)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 14.0,
        right: 14.0,
    })
    .on_press(on_toggle_product.clone())
    .style(crate::components::styles::field_dropdown_style(
        dropdown_open,
        alpha,
    ));

    let product_dd = column![
        field_caption("orders.product", alpha),
        space().height(8.0),
        dropdown_menu(
            product_trigger,
            dropdown_open,
            || {
                if products.is_empty() {
                    vec![dropdown_option(
                        "common.no_products_found",
                        false,
                        on_toggle_product.clone(),
                        alpha,
                    )]
                } else {
                    products
                        .iter()
                        .map(|p| {
                            let cap = product_option_label(p);
                            let active = item.product_id == p.id;
                            let msg = on_select_product(p.id.clone());
                            dropdown_option(cap, active, msg, alpha)
                        })
                        .collect()
                }
            },
            260.0,
            alpha,
            on_toggle_product.clone(),
        ),
    ]
    .width(Length::Fill);

    let qty_field = form_field(
        "orders.qty",
        "1",
        &item.quantity,
        false,
        move |v| on_field(OrderItemField::Quantity, v),
        alpha,
    );
    let price_field = form_field(
        "orders.price",
        "0.00",
        &item.unit_price,
        false,
        move |v| on_field(OrderItemField::UnitPrice, v),
        alpha,
    );
    let vat_field = form_field(
        "orders.vat_2",
        "21",
        &item.vat_rate,
        false,
        move |v| on_field(OrderItemField::VatRate, v),
        alpha,
    );

    let row_total = compute_row_total(item);
    let total_block = column![
        field_caption("orders.total", alpha),
        space().height(8.0),
        container(
            text(format_eur(row_total))
                .font(FONT)
                .size(12.0)
                .color(faded(rgb(0xe8c4b5), alpha))
                .align_y(Vertical::Center),
        )
        .height(54.0)
        .align_y(Vertical::Center),
    ];

    let remove_btn = container(action_button(
        "common.delete",
        ButtonKind::Danger,
        54.0,
        false,
        on_remove,
        alpha,
    ))
    .width(96.0)
    .height(78.0)
    .align_y(Vertical::Bottom);

    let content: Element<'a, Message> = if compact {
        column![
            row![
                text(format!("{} #{}", crate::i18n::t("orders.item"), idx + 1))
                    .font(FONT)
                    .size(10.0)
                    .color(faded(rgb(0xd97757), alpha))
                    .width(Length::Fill),
                text(format_eur(row_total))
                    .font(FONT)
                    .size(11.5)
                    .color(faded(rgb(0xe8c4b5), alpha)),
            ]
            .align_y(Vertical::Center)
            .width(Length::Fill),
            product_dd,
            row![
                container(qty_field).width(Length::FillPortion(1)),
                container(price_field).width(Length::FillPortion(1)),
                container(vat_field).width(Length::FillPortion(1)),
                remove_btn,
            ]
            .spacing(8.0)
            .width(Length::Fill),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into()
    } else {
        row![
            container(product_dd).width(Length::FillPortion(4)),
            container(qty_field).width(Length::FillPortion(1)),
            container(price_field).width(Length::FillPortion(2)),
            container(vat_field).width(Length::FillPortion(1)),
            container(total_block).width(96.0),
            remove_btn,
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into()
    };

    container(content)
        .padding(12.0)
        .width(Length::Fill)
        .style(crate::components::styles::inset_card_style(alpha))
        .into()
}

/// Renders the net, VAT, and gross EUR totals summary panel shared by the creator,
/// line-item editor, and deal detail views.
fn totals_panel<'a>(net: f64, vat: f64, total: f64, alpha: f32) -> Element<'a, Message> {
    container(
        column![
            row![
                text("orders.no_vat")
                    .font(FONT_LIGHT)
                    .size(10.5)
                    .color(faded(rgb(0x9a9ea2), alpha))
                    .width(Length::Fill),
                text(format_eur(net))
                    .font(FONT_LIGHT)
                    .size(11.5)
                    .color(faded(rgb(0xe8e4df), alpha)),
            ]
            .width(Length::Fill),
            row![
                text("orders.vat")
                    .font(FONT_LIGHT)
                    .size(10.5)
                    .color(faded(rgb(0x9a9ea2), alpha))
                    .width(Length::Fill),
                text(format_eur(vat))
                    .font(FONT_LIGHT)
                    .size(11.5)
                    .color(faded(rgb(0xe8e4df), alpha)),
            ]
            .width(Length::Fill),
            divider(rgba(0xffffff18), alpha),
            row![
                text("orders.total_2")
                    .font(FONT)
                    .size(12.0)
                    .color(faded(rgb(0xf5f2ee), alpha))
                    .width(Length::Fill),
                text(format_eur(total))
                    .font(FONT_BOLD)
                    .size(15.0)
                    .color(faded(rgb(0xd97757), alpha)),
            ]
            .align_y(Vertical::Center)
            .width(Length::Fill),
        ]
        .spacing(6.0)
        .width(Length::Fill),
    )
    .padding(14.0)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgb(0x212428), alpha))),
        border: Border {
            color: faded(rgba(0xffffff1a), alpha),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// Renders the full-page deal creator subview with seller/buyer party cards,
/// manager picker, dynamic line-item editor, live totals, and submit card.
fn create_subview<'a>(
    o: &'a Orders,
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
    let compact = content_w < 920.0;
    let title_size = crate::theme::page_title_size(ww);
    let body_alpha = crate::components::animation::subtab_alpha(alpha, &o.content_anim, now);

    let selected_company = o
        .create_companies
        .iter()
        .find(|c| c.id == o.create_company_id);
    let company_caption = if o.create_refs_loading && o.create_companies.is_empty() {
        "common.loading_companies"
    } else if let Some(c) = selected_company {
        c.name.as_str()
    } else {
        "common.select_company"
    };

    let company_dd = dropdown_menu(
        dropdown_trigger(
            company_caption,
            o.create_company_open,
            Message::OrderCreateToggleCompanyDropdown,
            body_alpha,
        ),
        o.create_company_open,
        || {
            if o.create_companies.is_empty() {
                vec![dropdown_option(
                    "common.no_companies_found",
                    false,
                    Message::OrderCreateToggleCompanyDropdown,
                    body_alpha,
                )]
            } else {
                o.create_companies
                    .iter()
                    .map(|c| {
                        dropdown_option(
                            c.name.as_str(),
                            o.create_company_id == c.id,
                            Message::OrderCreateCompanySelected(c.id.clone()),
                            body_alpha,
                        )
                    })
                    .collect()
            }
        },
        260.0,
        body_alpha,
        Message::OrderCreateToggleCompanyDropdown,
    );

    let mut seller_col: Vec<Element<'a, Message>> = vec![
        text(spaced("orders.deal_party", 0.6, 9.5))
            .font(FONT_SEMIBOLD)
            .size(9.5)
            .color(faded(rgb(0xd97757), body_alpha))
            .into(),
        text("common.seller_2")
            .font(FONT_BOLD)
            .size(16.0)
            .color(faded(rgb(0xf0ece8), body_alpha))
            .into(),
        text("orders.company_issuing_this_deal")
            .font(FONT_LIGHT)
            .size(10.0)
            .color(faded(rgb(0x898d91), body_alpha))
            .into(),
        space().height(4.0).into(),
        field_caption("orders.seller", body_alpha),
        company_dd,
    ];
    if selected_company.is_some() {
        seller_col.push(
            action_button(
                "orders.view_details",
                ButtonKind::Default,
                38.0,
                false,
                Message::OrderCreateOpenPreview(OrderEntityPreview::Company),
                body_alpha,
            ),
        );
    }
    let seller_card = panel_card_surface(
        column(seller_col).spacing(8.0).width(Length::Fill),
        Padding::from(18.0),
        None,
        body_alpha,
    );

    let selected_client = o.create_clients.iter().find(|c| c.id == o.create_client_id);
    let client_caption = if o.create_refs_loading && o.create_clients.is_empty() {
        "common.loading_clients"
    } else if let Some(c) = selected_client {
        c.name.as_str()
    } else {
        "orders.select_buyer"
    };

    let client_dd = dropdown_menu(
        dropdown_trigger(
            client_caption,
            o.create_client_open,
            Message::OrderCreateToggleClientDropdown,
            body_alpha,
        ),
        o.create_client_open,
        || {
            if o.create_clients.is_empty() {
                vec![dropdown_option(
                    "common.no_clients_found",
                    false,
                    Message::OrderCreateToggleClientDropdown,
                    body_alpha,
                )]
            } else {
                o.create_clients
                    .iter()
                    .map(|c| {
                        dropdown_option(
                            c.name.as_str(),
                            o.create_client_id == c.id,
                            Message::OrderCreateClientSelected(c.id.clone()),
                            body_alpha,
                        )
                    })
                    .collect()
            }
        },
        260.0,
        body_alpha,
        Message::OrderCreateToggleClientDropdown,
    );

    let mut buyer_col: Vec<Element<'a, Message>> = vec![
        text(spaced("orders.deal_party", 0.6, 9.5))
            .font(FONT_SEMIBOLD)
            .size(9.5)
            .color(faded(rgb(0xd97757), body_alpha))
            .into(),
        text("orders.buyer_3")
            .font(FONT_BOLD)
            .size(16.0)
            .color(faded(rgb(0xf0ece8), body_alpha))
            .into(),
        text("orders.client_for_whom_this_deal_is_created")
            .font(FONT_LIGHT)
            .size(10.0)
            .color(faded(rgb(0x898d91), body_alpha))
            .into(),
        space().height(4.0).into(),
        field_caption("orders.buyer_2", body_alpha),
        client_dd,
    ];
    if selected_client.is_some() {
        buyer_col.push(
            action_button(
                "orders.view_details",
                ButtonKind::Default,
                38.0,
                false,
                Message::OrderCreateOpenPreview(OrderEntityPreview::Client),
                body_alpha,
            ),
        );
    }
    let buyer_card = panel_card_surface(
        column(buyer_col).spacing(8.0).width(Length::Fill),
        Padding::from(18.0),
        None,
        body_alpha,
    );

    let parties_section: Element<'a, Message> = if compact {
        column![seller_card, buyer_card]
            .spacing(12.0)
            .width(Length::Fill)
            .into()
    } else {
        row![
            container(seller_card).width(Length::FillPortion(1)),
            container(buyer_card).width(Length::FillPortion(1)),
        ]
        .spacing(12.0)
        .width(Length::Fill)
        .into()
    };

    let manager_card = panel_card_surface(
        column![
            text(spaced("orders.purpose", 0.6, 9.5))
                .font(FONT_SEMIBOLD)
                .size(9.5)
                .color(faded(rgb(0xd97757), body_alpha)),
            text("orders.assigned_manager")
                .font(FONT_SEMIBOLD)
                .size(16.0)
                .color(faded(rgb(0xf0ece8), body_alpha)),
            text("orders.choose_the_manager_responsible_for_this_deal_opt")
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), body_alpha)),
            space().height(4.0),
            field_caption("common.manager", body_alpha),
            manager_picker(o, body_alpha),
        ]
        .spacing(8.0)
        .width(Length::Fill),
        Padding::from(18.0),
        None,
        body_alpha,
    );

    let mut items_section: Vec<Element<'a, Message>> = vec![row![
        column![
            text(spaced("orders.deal_items", 0.6, 9.5))
                .font(FONT_SEMIBOLD)
                .size(9.5)
                .color(faded(rgb(0xd97757), body_alpha)),
            text("orders.products_services")
                .font(FONT_SEMIBOLD)
                .size(16.0)
                .color(faded(rgb(0xf0ece8), body_alpha)),
            text("orders.add_line_items_quantities_unit_prices_and_vat_ra")
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x898d91), body_alpha)),
        ]
        .spacing(4.0)
        .width(Length::Fill),
        container(action_button(
            "orders.add_item",
            ButtonKind::Default,
            40.0,
            o.create_busy,
            Message::OrderCreateAddItem,
            body_alpha,
        ))
        .width(168.0),
    ]
    .spacing(12.0)
    .align_y(Vertical::Center)
    .width(Length::Fill)
    .into()];

    if o.create_items.is_empty() {
        items_section.push(
            text("orders.no_items_added_yet_click_add_item")
                .font(FONT_LIGHT)
                .size(10.5)
                .color(faded(rgb(0x898d91), body_alpha))
                .into(),
        );
    } else {
        for (idx, item) in o.create_items.iter().enumerate() {
            items_section.push(draft_item_row(
                idx,
                item,
                &o.products,
                o.create_open_product_row == Some(idx),
                compact,
                Message::OrderCreateToggleProductDropdown(idx),
                move |pid| Message::OrderCreateItemProductSelected(idx, pid),
                move |field, val| Message::OrderCreateItemFieldChanged(idx, field, val),
                Message::OrderCreateRemoveItem(idx),
                body_alpha,
            ));
        }
    }

    let totals = compute_draft_totals(&o.create_items);
    items_section.push(totals_panel(totals.net, totals.vat, totals.total, body_alpha));

    let items_card = panel_card_surface(
        column(items_section).spacing(12.0).width(Length::Fill),
        Padding::from(18.0),
        None,
        body_alpha,
    );

    let mut submit_col: Vec<Element<'a, Message>> = Vec::new();
    if !o.create_error.is_empty() {
        submit_col.push(
            text(o.create_error.as_str())
                .font(FONT_MEDIUM)
                .size(10.5)
                .color(faded(rgb(0xe18b79), body_alpha))
                .width(Length::Fill)
                .into(),
        );
    }
    let submit_info = column![
        text(spaced("orders.completed_at", 0.6, 9.5))
            .font(FONT_SEMIBOLD)
            .size(9.5)
            .color(faded(rgb(0xd97757), body_alpha)),
        text("orders.create_deal")
            .font(FONT_SEMIBOLD)
            .size(16.0)
            .color(faded(rgb(0xf0ece8), body_alpha)),
        text("orders.verify_seller_buyer_and_line_items_before_genera")
            .font(FONT_LIGHT)
            .size(10.0)
            .color(faded(rgb(0x898d91), body_alpha)),
    ]
    .spacing(4.0)
    .width(Length::Fill);

    let margin_btn = action_button(
        if o.margin_busy {
            "common.loading"
        } else {
            "orders.check_margin"
        },
        ButtonKind::Default,
        46.0,
        o.margin_busy || o.create_items.is_empty(),
        Message::OrderMarginPreview,
        body_alpha,
    );

    let create_btn = action_button(
        if o.create_busy {
            "common.creating"
        } else {
            "orders.create_deal_2"
        },
        ButtonKind::Primary,
        46.0,
        o.create_busy,
        Message::OrderCreateSubmit,
        body_alpha,
    );

    let submit_row: Element<'a, Message> = if compact {
        column![
            submit_info,
            row![
                container(margin_btn).width(Length::FillPortion(1)),
                container(create_btn).width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .width(Length::Fill),
        ]
        .spacing(12.0)
        .width(Length::Fill)
        .into()
    } else {
        row![
            submit_info,
            container(margin_btn).width(184.0),
            container(create_btn).width(176.0),
        ]
        .spacing(12.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into()
    };
    submit_col.push(submit_row);

    if let Some((pct, requires_approval)) = o.margin_preview {
        let (badge_text, badge_color) = if requires_approval {
            (
                format!("{}: {pct:.1}% ({})", crate::i18n::t("orders.margin_label"), crate::i18n::t("orders.margin_approval_needed")),
                rgb(0xe18b79),
            )
        } else {
            (
                format!("{}: {pct:.1}%", crate::i18n::t("orders.margin_label")),
                rgb(0x8faf9a),
            )
        };
        submit_col.push(chip(badge_text, badge_color, body_alpha));
    }

    let intake_input = form_field(
        "orders.ai_intake_parse",
        "orders.ai_intake_placeholder",
        &o.intake_text,
        false,
        Message::OrderAiIntakeChanged,
        body_alpha,
    );
    let intake_btn = action_button(
        if o.intake_busy {
            "common.loading"
        } else {
            "orders.ai_intake_parse"
        },
        ButtonKind::Default,
        if compact { 44.0 } else { 54.0 },
        o.intake_busy || o.intake_text.trim().is_empty(),
        Message::OrderAiIntakeParse,
        body_alpha,
    );
    let intake_content: Element<'a, Message> = if compact {
        column![
            container(intake_input).width(Length::Fill),
            container(intake_btn).width(Length::Fill),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into()
    } else {
        row![
            container(intake_input).width(Length::Fill),
            container(intake_btn).width(168.0),
        ]
        .spacing(12.0)
        .align_y(Vertical::Bottom)
        .width(Length::Fill)
        .into()
    };
    let intake_card = panel_card_surface(
        intake_content,
        Padding::from(18.0),
        None,
        body_alpha,
    );

    let submit_card = panel_card_surface(
        column(submit_col).spacing(10.0).width(Length::Fill),
        Padding::from(18.0),
        None,
        body_alpha,
    );

    let scroll_extra = 11.0_f32.min(page_padding);
    let scroll_body = page_scroll(
        Page::Deals,
        column![
            crate::components::animation::stagger_block(intake_card, 1),
            crate::components::animation::stagger_block(parties_section, 2),
            crate::components::animation::stagger_block(manager_card, 3),
            crate::components::animation::stagger_block(items_card, 4),
            crate::components::animation::stagger_block(submit_card, 5),
        ]
            .spacing(14.0)
            .width(Length::Fill),
        4.0,
        scroll_extra,
        8.0,
        alpha,
    );

    let header = row![
        column![
            container(label("orders.create_deal", title_size, faded(rgb(0xf0ece8), alpha)).font(FONT_BOLD))
                .width(Length::Fill)
                .height(38.0),
            container(
                label(
                    "orders.create_a_new_deal_and_generate_a_proforma_invoic",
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
            "orders.back_to_deals",
            ButtonKind::Default,
            42.0,
            o.create_busy,
            Message::OrdersBackToList,
            alpha,
        ))
        .width(136.0),
    ]
    .spacing(12.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let body = container(
        column![
            container(column![header, space().height(16.0)].width(Length::Fill)).width(content_w),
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

/// Renders either the deals directory list or the deal creator according to `Orders::subview`.
pub fn view(
    o: &Orders,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'_, Message> {
    match o.subview {
        OrdersSubView::List => list_view(o, wx, wy, ww, ph, alpha, now),
        OrdersSubView::Create => create_subview(o, wx, wy, ww, ph, alpha, now),
    }
}

/// Delegates to `crud_modal::detail_field_with_fallback` for deal and preview modals.
fn detail_field<'a>(
    caption: &'a str,
    value: &str,
    fallback: &str,
    alpha: f32,
) -> Element<'a, Message> {
    crate::components::crud_modal::detail_field_with_fallback(caption, value, fallback, alpha)
}

/// Renders a read-only line-item card inside the deal detail modal.
fn detail_item_card<'a>(item: &'a OrderItemEntry, alpha: f32) -> Element<'a, Message> {
    let mut header_parts: Vec<Element<'a, Message>> = vec![text(or_text(&item.product_name, "—"))
        .font(FONT_SEMIBOLD)
        .size(11.5)
        .color(faded(rgb(0xf0ece8), alpha))
        .width(Length::Fill)
        .into()];

    if !item.product_sku.trim().is_empty() {
        header_parts.push(chip(
            format!("SKU: {}", item.product_sku.trim()),
            rgb(0x7fa8d1),
            alpha,
        ));
    }

    let desc = if item.product_description.trim().is_empty() {
        "common.no_description"
    } else {
        item.product_description.trim()
    };

    container(
        column![
            row(header_parts)
                .spacing(8.0)
                .align_y(Vertical::Center)
                .width(Length::Fill),
            text(desc)
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x898d91), alpha))
                .width(Length::Fill),
            row![
                text(format!("{} {} × {} · {} {}%", format_number_input(item.quantity), crate::i18n::t("common.pcs"), format_eur(item.unit_price), crate::i18n::t("orders.vat"), format_number_input(item.vat_rate)
                ))
                .font(FONT)
                .size(10.0)
                .color(faded(rgb(0xb5b0aa), alpha))
                .width(Length::Fill),
                text(format_eur(item.total_amount))
                    .font(FONT)
                    .size(11.5)
                    .color(faded(rgb(0xe8c4b5), alpha)),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
        ]
        .spacing(5.0)
        .width(Length::Fill),
    )
    .padding(12.0)
    .width(Length::Fill)
    .style(crate::components::styles::inset_card_style(alpha))
    .into()
}

/// Renders the deal detail modal showing parties, line items, totals, proforma and
/// final invoice download/creation buttons, and role-gated lifecycle actions.
fn detail_modal<'a>(
    o: &'a Orders,
    can_manage: bool,
    is_admin: bool,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let progress = o.detail_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let Some(order) = o.selected.as_ref() else {
        return space().into();
    };

    let mut body_items: Vec<Element<'a, Message>> = vec![
        crate::components::crud_modal::copyable_detail_field(
            "orders.order_number",
            &format!("#{}", order.order_number),
            "—",
            |v| Message::CopyText {
                value: v,
                label: crate::i18n::t("orders.order_number").to_string(),
            },
            alpha,
        ),
        row![
            container(detail_field("orders.buyer", &order.client_name, "common.not_specified", alpha))
                .width(Length::FillPortion(1)),
            container(detail_field("common.seller", &order.company_name, "common.not_specified", alpha))
                .width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into(),
        row![
            container(detail_field(
                "common.manager",
                &order.assigned_to_name,
                "common.unassigned",
                alpha,
            ))
            .width(Length::FillPortion(1)),
            container(detail_field("orders.created_at", &order.created_display, "—", alpha))
                .width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into(),
        divider(rgba(0xffffff16), alpha),
        text(spaced(&format!("{} ({})", crate::i18n::t("orders.items"), order.items.len()), 0.6, 10.0))
            .font(FONT_SEMIBOLD)
            .size(10.0)
            .color(faded(rgb(0xd97757), alpha))
            .into(),
    ];

    if order.items.is_empty() {
        body_items.push(
            text("orders.no_line_items")
                .font(FONT_LIGHT)
                .size(10.5)
                .color(faded(rgb(0x898d91), alpha))
                .into(),
        );
    } else {
        for item in &order.items {
            body_items.push(detail_item_card(item, alpha));
        }
    }

    body_items.push(totals_panel(
        order.net_amount,
        order.vat_amount,
        order.total_amount,
        alpha,
    ));

    if !order.is_cancelled() {
        let proforma_busy = o.doc_downloading == Some(false);
        let faktura_busy = o.doc_downloading == Some(true);

        let faktura_btn = if order.faktura_exists {
            action_button(
                if faktura_busy {
                    "common.loading"
                } else {
                    "common.final_invoice"
                },
                ButtonKind::Primary,
                40.0,
                o.doc_downloading.is_some(),
                Message::OrderDownloadDocument(true),
                alpha,
            )
        } else {
            action_button(
                "orders.create_final_invoice",
                ButtonKind::Primary,
                40.0,
                o.doc_downloading.is_some() || o.confirm_busy,
                Message::OrderOpenConfirm(OrderConfirmKind::CreateFaktura),
                alpha,
            )
        };

        body_items.push(divider(rgba(0xffffff16), alpha));
        body_items.push(
            text(spaced("orders.deal_documents", 0.6, 10.0))
                .font(FONT_SEMIBOLD)
                .size(10.0)
                .color(faded(rgb(0xd97757), alpha))
                .into(),
        );
        body_items.push(
            row![
                container(action_button(
                    if proforma_busy {
                        "common.loading"
                    } else {
                        "common.proforma_invoice"
                    },
                    ButtonKind::Default,
                    40.0,
                    o.doc_downloading.is_some(),
                    Message::OrderDownloadDocument(false),
                    alpha,
                ))
                .width(Length::FillPortion(1)),
                container(faktura_btn).width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .height(40.0)
            .width(Length::Fill)
            .into(),
        );
        let verify_doc_type = if order.faktura_exists {
            "FAKTURA".to_string()
        } else {
            "PROFORMA_INVOICE".to_string()
        };
        let verify_entity_id = order.id.parse::<i64>().unwrap_or(0);
        body_items.push(
            row![
                container(action_button(
                    "documents.verify_link",
                    ButtonKind::Default,
                    38.0,
                    false,
                    Message::DocumentVerifyIssue {
                        doc_type: verify_doc_type.clone(),
                        entity_id: verify_entity_id,
                        doc_number: order.order_number.clone(),
                        client_name: order.client_name.clone(),
                    },
                    alpha,
                ))
                .width(Length::FillPortion(2)),
                container(action_button(
                    "documents.verify_revoke",
                    ButtonKind::Danger,
                    38.0,
                    false,
                    Message::DocumentVerifyRevoke {
                        doc_type: verify_doc_type,
                        entity_id: verify_entity_id,
                    },
                    alpha,
                ))
                .width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .height(38.0)
            .width(Length::Fill)
            .into(),
        );
    }

    let mut footer_items: Vec<Element<'a, Message>> = Vec::new();
    if is_admin && !order.is_cancelled() {
        footer_items.push(
            container(action_button(
                "common.delete",
                ButtonKind::Danger,
                44.0,
                false,
                Message::OrderOpenConfirm(OrderConfirmKind::Delete),
                alpha,
            ))
            .width(96.0)
            .into(),
        );
    }
    footer_items.push(
        container(action_button(
            "portal.copy_link",
            ButtonKind::Default,
            44.0,
            false,
            Message::OrderCopyPortalLink(order.id.clone()),
            alpha,
        ))
        .width(126.0)
        .into(),
    );
    let amount_str = format!("{:.2}", order.total_amount);
    let ai_prompt = crate::i18n::tf(
        "ai.prompt_order_followup",
        &[&order.id, &order.client_name, &amount_str, &order.status],
    );
    footer_items.push(
        container(action_button(
            "ai.draft_email",
            ButtonKind::Default,
            44.0,
            false,
            Message::AiDraftFromContext(ai_prompt),
            alpha,
        ))
        .width(116.0)
        .into(),
    );
    footer_items.push(space().width(Length::Fill).into());
    if can_manage && order.is_active() {
        footer_items.push(
            container(action_button(
                "common.cancel",
                ButtonKind::Danger,
                44.0,
                false,
                Message::OrderOpenConfirm(OrderConfirmKind::Cancel),
                alpha,
            ))
            .width(104.0)
            .into(),
        );
        footer_items.push(
            container(action_button(
                "orders.close_deal",
                ButtonKind::Default,
                44.0,
                false,
                Message::OrderOpenConfirm(OrderConfirmKind::Close),
                alpha,
            ))
            .width(142.0)
            .into(),
        );
        footer_items.push(
            container(action_button(
                "common.edit",
                ButtonKind::Primary,
                44.0,
                false,
                Message::OrderOpenEdit,
                alpha,
            ))
            .width(110.0)
            .into(),
        );
    }
    footer_items.push(
        container(action_button(
            "common.close",
            ButtonKind::Default,
            44.0,
            false,
            Message::OrderCloseDetail,
            alpha,
        ))
        .width(96.0)
        .into(),
    );

    if let Ok(oid) = order.id.parse::<i64>() {
        body_items.push(order_attachments_section(o, oid, alpha));
        body_items.push(order_revisions_section(o, oid, can_manage, alpha));
    }

    let footer = row(footer_items)
        .spacing(8.0)
        .height(44.0)
        .width(Length::Fill)
        .into();

    modal_dialog(
        size,
        780.0,
        840.0,
        progress,
        shell_alpha,
        format!("{} {}", crate::i18n::t("common.deal"), or_text(&order.order_number, "—")),
        Some(format!("{} {}", crate::i18n::t("orders.created"), order.created_display)),
        Some(chip(order.status_badge(), status_color(order), alpha)),
        column(body_items).spacing(10.0).width(Length::Fill).into(),
        None,
        footer,
        Message::OrderCloseDetail,
        Message::Noop,
    )
}

fn order_attachments_section(
    o: &Orders,
    order_id: i64,
    alpha: f32,
) -> Element<'_, Message> {
    crate::components::controls::entity_attachments_section(
        &o.attachments,
        o.attachment_busy,
        Message::EntityUploadAttachmentPick("ORDER".to_string(), order_id),
        move |att_id| Message::EntityDeleteAttachment("ORDER".to_string(), order_id, att_id),
        alpha,
    )
}

fn order_revisions_section(
    o: &Orders,
    order_id: i64,
    can_manage: bool,
    alpha: f32,
) -> Element<'_, Message> {
    if o.revisions.is_empty() {
        return space().height(0.0).into();
    }
    let mut rows = column![
        row![
            text("clients.revisions_title")
                .size(11.5)
                .font(FONT_SEMIBOLD)
                .color(faded(rgb(0xf0ece8), alpha)),
            crate::components::controls::help_icon("help.card.revisions", alpha),
        ]
        .spacing(6.0)
        .align_y(Vertical::Center),
    ]
    .spacing(6.0)
    .width(Length::Fill);

    for (idx, rev) in o.revisions.iter().take(8).enumerate() {
        let status = rev.status.as_deref().unwrap_or("—");
        let total = rev.total_amount.map(|v| format!("{v:.2}")).unwrap_or_else(|| "—".to_string());
        let mut diffs: Vec<String> = Vec::new();
        if let Some(prev) = o.revisions.get(idx + 1) {
            if prev.status != rev.status {
                diffs.push(format!(
                    "{} → {}",
                    prev.status.as_deref().unwrap_or("—"),
                    status
                ));
            }
            if prev.total_amount != rev.total_amount {
                diffs.push(format!(
                    "{} → {}",
                    prev.total_amount.map(|v| format!("{v:.2}")).unwrap_or_else(|| "—".to_string()),
                    total
                ));
            }
            if prev.closed != rev.closed {
                diffs.push(format!("closed: {} → {}", prev.closed, rev.closed));
            }
        }
        rows = rows.push(crate::components::controls::revision_entry_row(
            rev.revision,
            &rev.timestamp,
            format!("{} · {} · {}", rev.order_number, status, total),
            &diffs,
            can_manage.then_some(Message::OrderRestoreRevision(order_id, rev.revision)),
            o.restoring_revision,
            alpha,
        ));
    }

    container(rows)
        .padding([10, 12])
        .width(Length::Fill)
        .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 10.0, alpha))
        .into()
}

/// Renders the modal for editing an active deal's line items and recalculating totals.
fn edit_modal<'a>(
    o: &'a Orders,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let progress = o.edit_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let compact = size.width < 880.0;
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    for (idx, item) in o.edit_items.iter().enumerate() {
        rows.push(draft_item_row(
            idx,
            item,
            &o.products,
            o.edit_open_product_row == Some(idx),
            compact,
            Message::OrderEditToggleProductDropdown(idx),
            move |pid| Message::OrderEditItemProductSelected(idx, pid),
            move |field, val| Message::OrderEditItemFieldChanged(idx, field, val),
            Message::OrderEditRemoveItem(idx),
            alpha,
        ));
    }

    rows.push(
        container(action_button(
            "orders.add_product",
            ButtonKind::Default,
            40.0,
            o.edit_busy,
            Message::OrderEditAddItem,
            alpha,
        ))
        .width(164.0)
        .into(),
    );

    let totals = compute_draft_totals(&o.edit_items);
    rows.push(totals_panel(totals.net, totals.vat, totals.total, alpha));

    let footer = row![
        container(action_button(
            "common.cancel",
            ButtonKind::Default,
            44.0,
            o.edit_busy,
            Message::OrderCloseEdit,
            alpha,
        ))
        .width(Length::FillPortion(1)),
        container(action_button(
            if o.edit_busy {
                "common.saving"
            } else {
                "orders.save_changes"
            },
            ButtonKind::Primary,
            44.0,
            o.edit_busy,
            Message::OrderEditSubmit,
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
        820.0,
        840.0,
        progress,
        shell_alpha,
        format!("{} {}", crate::i18n::t("orders.edit_deal"), o.edit_order_number),
        Some(crate::i18n::t("orders.edit_deal_items").to_string()),
        None,
        column(rows).spacing(10.0).width(Length::Fill).into(),
        Some(o.edit_error.as_str()),
        footer,
        Message::OrderCloseEdit,
        Message::Noop,
    )
}

/// Renders the read-only seller company or buyer client preview modal opened from
/// the deal creator.
fn preview_modal<'a>(
    o: &'a Orders,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let progress = o.preview_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let (title, body): (&str, Element<'a, Message>) = match o.preview_kind {
        Some(OrderEntityPreview::Company) => {
            let Some(c) = o
                .create_companies
                .iter()
                .find(|item| item.id == o.create_company_id)
            else {
                return space().into();
            };
            let grid = column![
                detail_field("common.name", &c.name, "common.not_specified", alpha),
                row![
                    container(detail_field(
                        "common.registration_number",
                        &c.registration_number,
                        "common.not_specified",
                        alpha,
                    ))
                    .width(Length::FillPortion(1)),
                    container(detail_field("common.vat_id", &c.vat_id, "common.not_specified", alpha))
                        .width(Length::FillPortion(1)),
                ]
                .spacing(10.0)
                .width(Length::Fill),
                row![
                    container(detail_field("common.country", &c.country, "common.not_specified", alpha))
                        .width(Length::FillPortion(1)),
                    container(detail_field("common.phone", &c.phone, "common.not_specified", alpha))
                        .width(Length::FillPortion(1)),
                ]
                .spacing(10.0)
                .width(Length::Fill),
                row![
                    container(detail_field("E-MAIL", &c.email, "common.not_specified", alpha))
                        .width(Length::FillPortion(1)),
                    container(detail_field("common.signatory", &c.signatory, "common.not_specified", alpha))
                        .width(Length::FillPortion(1)),
                ]
                .spacing(10.0)
                .width(Length::Fill),
                detail_field(
                    "orders.legal_address",
                    &c.registration_address,
                    "common.not_specified",
                    alpha,
                ),
                row![
                    container(detail_field("orders.bank", &c.bank_name, "common.not_specified", alpha))
                        .width(Length::FillPortion(1)),
                    container(detail_field("orders.bank_account", &c.bank_account, "common.not_specified", alpha))
                        .width(Length::FillPortion(1)),
                ]
                .spacing(10.0)
                .width(Length::Fill),
                row![
                    container(detail_field("common.bank_address", &c.bank_address, "common.not_specified", alpha))
                        .width(Length::FillPortion(1)),
                    container(detail_field("BIC", &c.bic, "common.not_specified", alpha))
                        .width(Length::FillPortion(1)),
                ]
                .spacing(10.0)
                .width(Length::Fill),
            ]
            .spacing(10.0)
            .width(Length::Fill)
            .into();
            ("common.company_details", grid)
        }
        Some(OrderEntityPreview::Client) => {
            let Some(c) = o
                .create_clients
                .iter()
                .find(|item| item.id == o.create_client_id)
            else {
                return space().into();
            };
            let created = format_date_ru(&c.created_at);
            let updated = format_date_ru(&c.updated_at);
            let grid = column![
                detail_field("common.name", &c.name, "common.not_specified", alpha),
                row![
                    container(detail_field("common.vat_id", &c.vat_id, "common.not_specified", alpha))
                        .width(Length::FillPortion(1)),
                    container(detail_field(
                        "common.registration_number",
                        &c.registration_number,
                        "common.not_specified",
                        alpha,
                    ))
                    .width(Length::FillPortion(1)),
                ]
                .spacing(10.0)
                .width(Length::Fill),
                row![
                    container(detail_field("common.country", &c.country, "common.not_specified", alpha))
                        .width(Length::FillPortion(1)),
                    container(detail_field("E-MAIL", &c.email, "common.not_specified", alpha))
                        .width(Length::FillPortion(1)),
                ]
                .spacing(10.0)
                .width(Length::Fill),
                row![
                    container(detail_field("common.phone", &c.phone, "common.not_specified", alpha))
                        .width(Length::FillPortion(1)),
                    container(detail_field("common.signatory", &c.signatory, "common.not_specified", alpha))
                        .width(Length::FillPortion(1)),
                ]
                .spacing(10.0)
                .width(Length::Fill),
                detail_field("common.address", &c.address, "common.not_specified", alpha),
                row![
                    container(detail_field("common.created", &created, "—", alpha))
                        .width(Length::FillPortion(1)),
                    container(detail_field("orders.updated", &updated, "—", alpha))
                        .width(Length::FillPortion(1)),
                ]
                .spacing(10.0)
                .width(Length::Fill),
            ]
            .spacing(10.0)
            .width(Length::Fill)
            .into();
            ("orders.buyer_details", grid)
        }
        None => return space().into(),
    };

    let footer = row![
        space().width(Length::Fill),
        container(action_button(
            "common.close",
            ButtonKind::Default,
            44.0,
            false,
            Message::OrderCreateClosePreview,
            alpha,
        ))
        .width(120.0),
    ]
    .height(44.0)
    .width(Length::Fill)
    .into();

    modal_dialog(
        size,
        680.0,
        780.0,
        progress,
        shell_alpha,
        title,
        Some(crate::i18n::t("orders.details_of_the_selected_deal_party").to_string()),
        None,
        body,
        None,
        footer,
        Message::OrderCreateClosePreview,
        Message::Noop,
    )
}

/// Renders the confirmation modal for creating a final invoice, closing, cancelling,
/// or deleting the selected deal.
fn confirm_action_modal(
    o: &Orders,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'_, Message> {
    let progress = o.confirm_anim.interpolate(0.0, 1.0, now);
    let Some(kind) = o.confirm_kind else {
        return space().into();
    };
    let num = o
        .selected
        .as_ref()
        .map(|s| s.order_number.as_str())
        .unwrap_or("—");

    let (title, message, caption, btn_kind) = match kind {
        OrderConfirmKind::CreateFaktura => (
            "orders.create_invoice",
            format!("{} «{num}»", crate::i18n::t("orders.a_final_invoice_will_be_created_for_deal")),
            if o.confirm_busy {
                "common.creating"
            } else {
                "common.create"
            },
            ButtonKind::Primary,
        ),
        OrderConfirmKind::Close => (
            "orders.close_deal_2",
            format!("«{num}» · {}", crate::i18n::t("orders.deal_will_be_moved_to_closed")),
            if o.confirm_busy {
                "orders.closing"
            } else {
                "common.close"
            },
            ButtonKind::Primary,
        ),
        OrderConfirmKind::Cancel => (
            "orders.cancel_deal_2",
            format!("«{num}» · {}", crate::i18n::t("orders.deal_will_be_marked_as_cancelled_and_kept_in_the")),
            if o.confirm_busy {
                "orders.cancelling"
            } else {
                "orders.cancel_deal"
            },
            ButtonKind::Danger,
        ),
        OrderConfirmKind::Delete => (
            "orders.delete_deal",
            format!("«{num}» · {}", crate::i18n::t("orders.deal_and_invoice_will_be_deleted_products_remain")),
            if o.confirm_busy {
                "common.deleting"
            } else {
                "common.delete"
            },
            ButtonKind::Danger,
        ),
    };

    confirm_modal(
        size,
        progress,
        shell_alpha,
        title,
        None,
        message,
        caption,
        btn_kind,
        o.confirm_busy,
        Message::OrderCloseConfirm,
        Message::OrderConfirmAction,
        Message::Noop,
    )
}

/// Composes all visible deal modal layers (detail, edit, party preview, confirmation).
pub fn modal_view<'a>(
    o: &'a Orders,
    can_manage: bool,
    is_admin: bool,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let mut layers: Vec<Element<'a, Message>> = Vec::new();

    if o.detail_open || o.detail_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(detail_modal(o, can_manage, is_admin, size, now, shell_alpha));
    }

    if o.edit_open || o.edit_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(edit_modal(o, size, now, shell_alpha));
    }

    if o.preview_open || o.preview_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(preview_modal(o, size, now, shell_alpha));
    }

    if o.confirm_open || o.confirm_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(confirm_action_modal(o, size, now, shell_alpha));
    }

    crate::components::crud_modal::modal_layers(layers)
}
