//! Seller companies directory view (`Page::Companies`) and CRUD modals.
//!
//! Renders a paginated, searchable, and sortable grid of legal entities
//! (`CompanyEntry`) with banking details, plus modal dialogs for creating,
//! inspecting/editing, and deleting companies. List lifecycle, modal close
//! helpers, and escape/dropdown state are generated via `crud_state` macros.

use crate::views::shell::Page;
use crate::components::controls::{
    action_button, page_scroll, confirm_modal, divider, dropdown_menu, dropdown_option,
    dropdown_trigger, form_field, highlighted_chip, highlighted_text, interactive_card,
    modal_dialog, search_box, ButtonKind,
};
use crate::theme::{at, faded, label, rgb, rgba, spaced, FONT_BOLD, FONT_LIGHT, FONT_SEMIBOLD};
use crate::Message;
use corevia_core::companies::{
    filter_and_sort_companies, CompanyEntry, CompanyFormInput, CompanySearchField, CompanySort,
};
use iced::alignment::Vertical;
use crate::i18n::text;
use iced::widget::{column, container, row, space};
use iced::{Animation, Element, Length, Padding, Size};
use std::time::Instant;

const PAGE_SIZE: usize = 12;

/// Identifies a specific input field in the company create/edit modal forms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanyFieldId {
    Name,
    RegistrationAddress,
    RegistrationNumber,
    VatId,
    Country,
    Phone,
    Email,
    Signatory,
    BankName,
    BankAccount,
    BankAddress,
    Bic,
}

use crate::components::animation::modal_anim;

/// State for the companies directory view, including cached filtering/sorting,
/// pagination, and create/detail/edit/delete modal state.
pub struct Companies {
    /// Complete list of companies fetched from the backend.
    pub items: Vec<CompanyEntry>,
    /// Whether the companies directory is currently refreshing.
    pub loading: bool,
    /// Error message from the last failed directory fetch.
    pub error_message: String,
    /// Current search query text.
    pub search_text: String,
    /// Field targeted by `Self::search_text`.
    pub search_field: CompanySearchField,
    /// Active sort order for the filtered directory grid.
    pub sort: CompanySort,
    /// Whether the search-field dropdown is open.
    pub field_dropdown_open: bool,
    /// Whether the sort-order dropdown is open.
    pub sort_dropdown_open: bool,
    /// Zero-based page index into the paginated grid.
    pub page: usize,

    /// Whether the create-company modal is open.
    pub create_open: bool,
    create_anim: Animation<bool>,
    /// Whether a create-company request is currently in flight.
    pub create_busy: bool,
    /// Validation or server error shown in the create-company modal.
    pub create_error: String,
    /// Draft fields for creating a new company.
    pub create_form: CompanyFormInput,

    /// Whether the company detail/edit modal is open.
    pub detail_open: bool,
    detail_anim: Animation<bool>,
    /// Currently inspected company in the detail modal.
    pub selected: Option<CompanyEntry>,
    /// Whether the detail modal is currently in inline edit mode.
    pub editing: bool,
    /// Whether saving edits is currently in flight.
    pub edit_busy: bool,
    /// Validation or server error shown when editing a company.
    pub edit_error: String,
    /// Draft fields for editing `Self::selected`.
    pub edit_form: CompanyFormInput,

    /// Whether the delete confirmation modal is open.
    pub delete_open: bool,
    delete_anim: Animation<bool>,
    /// Whether a delete request is currently in flight.
    pub delete_busy: bool,

    content_anim: Animation<bool>,
    data_version: u64,
    filter_cache: std::cell::RefCell<CompanyFilterCache>,
}

/// Memoized indices into `Companies::items` for a `(version, search, field, sort)` key.
struct CompanyFilterCache {
    version: u64,
    search: String,
    query_lower: String,
    field: CompanySearchField,
    sort: CompanySort,
    indices: Vec<usize>,
}

impl Default for CompanyFilterCache {
    fn default() -> Self {
        Self {
            version: u64::MAX,
            search: String::new(),
            query_lower: String::new(),
            field: CompanySearchField::All,
            sort: CompanySort::NameAsc,
            indices: Vec::new(),
        }
    }
}

impl Companies {
    /// Creates an empty `Companies` state with default sorting and closed modals.
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            loading: false,
            error_message: String::new(),
            search_text: String::new(),
            search_field: CompanySearchField::All,
            sort: CompanySort::NameAsc,
            field_dropdown_open: false,
            sort_dropdown_open: false,
            page: 0,

            create_open: false,
            create_anim: modal_anim(),
            create_busy: false,
            create_error: String::new(),
            create_form: CompanyFormInput::default(),

            detail_open: false,
            detail_anim: modal_anim(),
            selected: None,
            editing: false,
            edit_busy: false,
            edit_error: String::new(),
            edit_form: CompanyFormInput::default(),

            delete_open: false,
            delete_anim: modal_anim(),
            delete_busy: false,

            content_anim: crate::components::animation::content_anim(),
            data_version: 0,
            filter_cache: std::cell::RefCell::new(CompanyFilterCache::default()),
        }
    }

    /// Closes list dropdowns, resets the draft form, and opens the create-company modal.
    pub fn open_create(&mut self, now: Instant) {
        self.field_dropdown_open = false;
        self.sort_dropdown_open = false;
        self.create_form = CompanyFormInput::default();
        self.create_error.clear();
        self.create_busy = false;
        self.create_open = true;
        self.create_anim.go_mut(true, now);
    }

    /// Selects `company` and opens the detail modal in read-only mode.
    pub fn open_detail(&mut self, company: CompanyEntry, now: Instant) {
        self.field_dropdown_open = false;
        self.sort_dropdown_open = false;
        self.selected = Some(company);
        self.editing = false;
        self.edit_busy = false;
        self.edit_error.clear();
        self.detail_open = true;
        self.detail_anim.go_mut(true, now);
    }

    /// Populates `Self::edit_form` from `Self::selected` and enables inline edit mode.
    pub fn start_edit(&mut self) {
        let Some(c) = self.selected.as_ref() else {
            return;
        };
        self.edit_form = CompanyFormInput {
            name: c.name.clone(),
            registration_address: c.registration_address.clone(),
            registration_number: c.registration_number.clone(),
            vat_id: c.vat_id.clone(),
            country: c.country.clone(),
            phone: c.phone.clone(),
            email: c.email.clone(),
            signatory: c.signatory.clone(),
            bank_name: c.bank_name.clone(),
            bank_account: c.bank_account.clone(),
            bank_address: c.bank_address.clone(),
            bic: c.bic.clone(),
        };
        self.edit_error.clear();
        self.edit_busy = false;
        self.editing = true;
    }

    /// Updates a single field in `form`, truncating to the backend's column character limits.
    pub fn set_field(form: &mut CompanyFormInput, field: CompanyFieldId, value: String) {
        let take = |n: usize| value.chars().take(n).collect::<String>();
        match field {
            CompanyFieldId::Name => form.name = take(255),
            CompanyFieldId::RegistrationAddress => form.registration_address = take(500),
            CompanyFieldId::RegistrationNumber => form.registration_number = take(255),
            CompanyFieldId::VatId => form.vat_id = take(50),
            CompanyFieldId::Country => form.country = take(50),
            CompanyFieldId::Phone => form.phone = take(100),
            CompanyFieldId::Email => form.email = take(255),
            CompanyFieldId::Signatory => form.signatory = take(255),
            CompanyFieldId::BankName => form.bank_name = take(255),
            CompanyFieldId::BankAccount => form.bank_account = take(255),
            CompanyFieldId::BankAddress => form.bank_address = take(500),
            CompanyFieldId::Bic => form.bic = take(50),
        }
    }
}

crate::components::crud_state::impl_crud_list_lifecycle!(Companies, CompanyEntry);
crate::components::crud_state::impl_crud_edit_modals!(Companies);
crate::components::crud_state::impl_crud_standard_controls!(Companies);


use crate::components::crud_modal::kv_line;

/// Renders a clickable company directory card with highlighted search matches
/// across legal and banking metadata.
fn company_card<'a>(
    company: &'a CompanyEntry,
    query_lower: &str,
    field: CompanySearchField,
    alpha: f32,
) -> Element<'a, Message> {
    let is_hl = |target: CompanySearchField| field == CompanySearchField::All || field == target;

    let name_display = if company.name.trim().is_empty() {
        "common.untitled"
    } else {
        company.name.as_str()
    };

    let mut top_row: Vec<Element<'a, Message>> = vec![container(highlighted_text(
        name_display,
        query_lower,
        is_hl(CompanySearchField::Name) && !company.name.trim().is_empty(),
        12.5,
        rgb(0xf5f2ee),
        alpha,
    ))
    .width(Length::Fill)
    .height(22.0)
    .align_y(Vertical::Center)
    .into()];

    if !company.country.trim().is_empty() {
        top_row.push(highlighted_chip(
            company.country.as_str(),
            query_lower,
            is_hl(CompanySearchField::Country),
            rgb(0x7fa8d1),
            alpha,
        ));
    }

    let body = column![
        row(top_row)
            .spacing(8.0)
            .height(22.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
        kv_line(
            "common.reg_no",
            &company.registration_number,
            query_lower,
            is_hl(CompanySearchField::RegistrationNumber),
            alpha,
        ),
        kv_line(
            "VAT ID:",
            &company.vat_id,
            query_lower,
            is_hl(CompanySearchField::VatId),
            alpha,
        ),
        kv_line(
            "common.address_2",
            &company.registration_address,
            query_lower,
            is_hl(CompanySearchField::RegistrationAddress),
            alpha,
        ),
        kv_line(
            "common.phone_2",
            &company.phone,
            query_lower,
            is_hl(CompanySearchField::Phone),
            alpha,
        ),
        kv_line(
            "E-mail:",
            &company.email,
            query_lower,
            is_hl(CompanySearchField::Email),
            alpha,
        ),
        divider(rgba(0xffffff14), alpha),
        kv_line(
            "companies.bank",
            &company.bank_name,
            query_lower,
            is_hl(CompanySearchField::BankName),
            alpha,
        ),
        kv_line(
            "companies.account",
            &company.bank_account,
            query_lower,
            is_hl(CompanySearchField::BankAccount),
            alpha,
        ),
        kv_line(
            "companies.bank_address_2",
            &company.bank_address,
            query_lower,
            is_hl(CompanySearchField::BankAddress),
            alpha,
        ),
        kv_line(
            "BIC/SWIFT:",
            &company.bic,
            query_lower,
            is_hl(CompanySearchField::Bic),
            alpha,
        ),
    ]
    .spacing(6.0)
    .width(Length::Fill);

    interactive_card(
        body,
        14.0,
        None,
        false,
        Message::CompanyOpenDetail(company.id.clone()),
        alpha,
    )
}

/// Renders the seller companies directory page with search/field/sort toolbar,
/// memoized filtering via `filter_cache`, and a responsive 1-3 column paginated grid.
#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    c: &'a Companies,
    can_create: bool,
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
    let compact = content_w < 980.0;
    let title_size = (ww * 0.032).clamp(20.0, 27.0);
    let body_alpha = alpha * c.content_anim.interpolate(0.0, 1.0, now);

    let (query_lower, total_items, total_pages, current_page, page_indices) = {
        let mut cache = c.filter_cache.borrow_mut();
        if cache.version != c.data_version
            || cache.search != c.search_text
            || cache.field != c.search_field
            || cache.sort != c.sort
        {
            let q = c.search_text.trim().to_lowercase();
            let base = c.items.as_ptr() as usize;
            let stride = size_of::<CompanyEntry>();
            cache.indices = filter_and_sort_companies(&c.items, &q, c.search_field, c.sort)
                .into_iter()
                .map(|entry| (entry as *const CompanyEntry as usize - base) / stride)
                .collect();
            cache.query_lower = q;
            cache.search = c.search_text.clone();
            cache.field = c.search_field;
            cache.sort = c.sort;
            cache.version = c.data_version;
        }
        let total = cache.indices.len();
        let pages = total.div_ceil(PAGE_SIZE).max(1);
        let cur = c.page.min(pages - 1);
        let start = cur * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(total);
        (
            cache.query_lower.clone(),
            total,
            pages,
            cur,
            cache.indices[start..end].to_vec(),
        )
    };
    let page_items: Vec<&CompanyEntry> = page_indices.into_iter().map(|i| &c.items[i]).collect();

    let search = search_box(
        "companies.search_companies",
        &c.search_text,
        Message::CompaniesSearchChanged,
        alpha,
    );

    let field_trigger = dropdown_menu(
        dropdown_trigger(
            c.search_field.label(),
            c.field_dropdown_open,
            Message::CompaniesToggleFieldDropdown,
            alpha,
        ),
        c.field_dropdown_open,
        || {
            CompanySearchField::ALL
                .into_iter()
                .map(|f| {
                    dropdown_option(
                        f.short_label(),
                        c.search_field == f,
                        Message::CompaniesFieldSelected(f),
                        alpha,
                    )
                })
                .collect()
        },
        300.0,
        alpha,
        Message::CompaniesToggleFieldDropdown,
    );

    let sort_trigger = dropdown_menu(
        dropdown_trigger(
            c.sort.label(),
            c.sort_dropdown_open,
            Message::CompaniesToggleSortDropdown,
            alpha,
        ),
        c.sort_dropdown_open,
        || {
            CompanySort::ALL
                .into_iter()
                .map(|s| {
                    dropdown_option(
                        s.label(),
                        c.sort == s,
                        Message::CompaniesSortSelected(s),
                        alpha,
                    )
                })
                .collect()
        },
        160.0,
        alpha,
        Message::CompaniesToggleSortDropdown,
    );

    let refresh_btn = action_button(
        "common.refresh",
        ButtonKind::Default,
        48.0,
        c.loading,
        Message::CompaniesRefresh,
        alpha,
    );

    let toolbar = crate::components::list_view::search_sort_toolbar(
        compact,
        search,
        field_trigger,
        sort_trigger,
        168.0,
        refresh_btn,
        can_create.then_some(("companies.create_company_2", 174.0, Message::CompanyOpenCreate)),
        alpha,
    );

    let mut scroll_items: Vec<Element<'a, Message>> = Vec::new();

    if !c.error_message.is_empty() {
        scroll_items.push(crate::components::list_view::error_line(
            c.error_message.as_str(),
            alpha,
        ));
    }

    if c.loading && c.items.is_empty() {
        scroll_items.push(
            crate::components::list_view::loading_state_card("common.loading_companies", alpha),
        );
    } else if total_items == 0 && !c.loading {
        scroll_items.push(
            crate::components::list_view::empty_state_card("common.no_companies_found", "companies.no_matching_companies", body_alpha),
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
            Message::CompaniesPageSelected,
            body_alpha,
            |company| company_card(company, &query_lower, c.search_field, body_alpha),
        ));
    }

    let scroll_extra = 11.0_f32.min(page_padding);
    let scroll_body = page_scroll(Page::Companies, 
        column(scroll_items).spacing(16.0).width(Length::Fill),
        4.0,
        scroll_extra,
        8.0,
        alpha,
    );

    let body = container(
        column![
            container(
                column![
                    container(label("common.companies", title_size, faded(rgb(0xf0ece8), alpha)).font(FONT_BOLD))
                        .width(Length::Fill)
                        .height(38.0),
                    container(
                        label(
                            "companies.directory_of_companies_legal_details_and_bank_ac",
                            10.0,
                            faded(rgb(0x898d91), alpha),
                        )
                        .font(FONT_LIGHT),
                    )
                    .width(Length::Fill)
                    .height(22.0),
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
        top: page_padding,
        bottom: page_padding,
        left: page_padding,
        right: (page_padding - scroll_extra).max(0.0),
    })
    .width(ww)
    .height(ph);

    at(wx, wy, ww, ph, body)
}

/// Delegates to `crud_modal::detail_field` for read-only company modal rows.
fn detail_field<'a>(caption: &'a str, value: &str, alpha: f32) -> Element<'a, Message> {
    crate::components::crud_modal::detail_field(caption, value, false, alpha)
}

/// Renders the shared two-section legal and banking form used by both create and edit modals.
fn company_form_fields<'a>(
    form: &'a CompanyFormInput,
    make_msg: fn(CompanyFieldId, String) -> Message,
    alpha: f32,
) -> Element<'a, Message> {
    let field = |caption: &'static str,
                 placeholder: &'static str,
                 val: &'a str,
                 id: CompanyFieldId| {
        form_field(caption, placeholder, val, false, move |v| make_msg(id, v), alpha)
    };

    column![
        field(
            "companies.company_name",
            "companies.acme_llc",
            &form.name,
            CompanyFieldId::Name,
        ),
        field(
            "companies.registered_address_2",
            "companies.company_legal_address",
            &form.registration_address,
            CompanyFieldId::RegistrationAddress,
        ),
        row![
            container(field(
                "common.registration_number_2",
                "common.registration_number_3",
                &form.registration_number,
                CompanyFieldId::RegistrationNumber,
            ))
            .width(Length::FillPortion(1)),
            container(field(
                "VAT ID *",
                "common.vat_id",
                &form.vat_id,
                CompanyFieldId::VatId,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .width(Length::Fill),
        row![
            container(field(
                "common.country_2",
                "companies.e_g_germany",
                &form.country,
                CompanyFieldId::Country,
            ))
            .width(Length::FillPortion(1)),
            container(field(
                "companies.phone",
                "+49 ...",
                &form.phone,
                CompanyFieldId::Phone,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .width(Length::Fill),
        row![
            container(field(
                "E-MAIL *",
                "info@company.com",
                &form.email,
                CompanyFieldId::Email,
            ))
            .width(Length::FillPortion(1)),
            container(field(
                "common.signatory_2",
                "common.signatory_full_name",
                &form.signatory,
                CompanyFieldId::Signatory,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .width(Length::Fill),
        divider(rgba(0xffffff16), alpha),
        text(spaced("companies.banking_details", 0.6, 10.0))
            .font(FONT_SEMIBOLD)
            .size(10.0)
            .color(faded(rgb(0xd97757), alpha)),
        row![
            container(field(
                "companies.bank_name_2",
                "companies.bank_name_3",
                &form.bank_name,
                CompanyFieldId::BankName,
            ))
            .width(Length::FillPortion(1)),
            container(field(
                "companies.account_number_2",
                "companies.iban_account_number",
                &form.bank_account,
                CompanyFieldId::BankAccount,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .width(Length::Fill),
        field(
            "companies.bank_address",
            "companies.bank_branch_address",
            &form.bank_address,
            CompanyFieldId::BankAddress,
        ),
        field(
            "BIC/SWIFT *",
            "companies.bic_swift_code",
            &form.bic,
            CompanyFieldId::Bic,
        ),
    ]
    .spacing(12.0)
    .width(Length::Fill)
    .into()
}

/// Renders the create-company modal dialog.
fn create_modal(
    c: &Companies,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'_, Message> {
    let progress = c.create_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let body = company_form_fields(&c.create_form, Message::CompanyCreateFieldChanged, alpha);

    let footer = row![
        container(action_button(
            "common.cancel",
            ButtonKind::Default,
            44.0,
            c.create_busy,
            Message::CompanyCloseCreate,
            alpha,
        ))
        .width(Length::FillPortion(1)),
        container(action_button(
            if c.create_busy {
                "common.creating"
            } else {
                "companies.create_company_2"
            },
            ButtonKind::Primary,
            44.0,
            c.create_busy,
            Message::CompanyCreateSubmit,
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
        680.0,
        780.0,
        progress,
        shell_alpha,
        "companies.create_company",
        Some(crate::i18n::t("companies.add_company_and_banking_details").to_string()),
        None,
        body,
        Some(c.create_error.as_str()),
        footer,
        Message::CompanyCloseCreate,
        Message::Noop,
    )
}

/// Renders the company detail modal supporting read-only inspection and inline editing.
fn detail_modal<'a>(
    c: &'a Companies,
    can_edit: bool,
    can_delete: bool,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let progress = c.detail_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let Some(company) = c.selected.as_ref() else {
        return space().into();
    };

    let body: Element<'a, Message> = if c.editing {
        company_form_fields(&c.edit_form, Message::CompanyEditFieldChanged, alpha)
    } else {
        column![
            detail_field("common.name", &company.name, alpha),
            row![
                container(detail_field(
                    "common.registration_number",
                    &company.registration_number,
                    alpha,
                ))
                .width(Length::FillPortion(1)),
                container(detail_field("common.vat_id", &company.vat_id, alpha))
                    .width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .width(Length::Fill),
            row![
                container(detail_field("common.country", &company.country, alpha))
                    .width(Length::FillPortion(1)),
                container(detail_field("common.phone", &company.phone, alpha))
                    .width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .width(Length::Fill),
            row![
                container(detail_field("E-MAIL", &company.email, alpha))
                    .width(Length::FillPortion(1)),
                container(detail_field("common.signatory", &company.signatory, alpha))
                    .width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .width(Length::Fill),
            detail_field("companies.registered_address", &company.registration_address, alpha),
            divider(rgba(0xffffff16), alpha),
            text(spaced("companies.banking_details", 0.6, 10.0))
                .font(FONT_SEMIBOLD)
                .size(10.0)
                .color(faded(rgb(0xd97757), alpha)),
            row![
                container(detail_field("companies.bank_name", &company.bank_name, alpha))
                    .width(Length::FillPortion(1)),
                container(detail_field("companies.account_number", &company.bank_account, alpha))
                    .width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .width(Length::Fill),
            detail_field("common.bank_address", &company.bank_address, alpha),
            detail_field("BIC/SWIFT", &company.bic, alpha),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into()
    };

    let actions = crate::components::crud_modal::DetailFooterActions::new(
        Message::CompanyCancelEdit,
        Message::CompanySaveEdit,
        Message::CompanyOpenDelete,
        Message::CompanyStartEdit,
        Message::CompanyCloseDetail,
    );
    let footer = crate::components::crud_modal::detail_modal_footer(
        c.editing, c.edit_busy, can_edit, can_delete, None, actions, alpha,
    );

    modal_dialog(
        size,
        680.0,
        780.0,
        progress,
        shell_alpha,
        "common.company_details",
        Some(crate::i18n::t("companies.company_profile_and_banking_details").to_string()),
        None,
        body,
        if c.editing {
            Some(c.edit_error.as_str())
        } else {
            None
        },
        footer,
        Message::CompanyCloseDetail,
        Message::Noop,
    )
}

/// Renders the permanent company-deletion confirmation modal.
fn delete_modal(
    c: &Companies,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'_, Message> {
    let progress = c.delete_anim.interpolate(0.0, 1.0, now);
    let name = c
        .selected
        .as_ref()
        .map(|item| item.name.as_str())
        .unwrap_or("common.company");

    confirm_modal(
        size,
        progress,
        shell_alpha,
        "companies.delete_company",
        None,
        format!("{} «{name}» {}", crate::i18n::t("common.company"), crate::i18n::t("common.will_be_permanently_deleted")),
        if c.delete_busy {
            "common.deleting"
        } else {
            "common.delete"
        },
        ButtonKind::Danger,
        c.delete_busy,
        Message::CompanyCloseDelete,
        Message::CompanyConfirmDelete,
        Message::Noop,
    )
}

/// Composes all visible company modal layers (create, detail/edit, delete).
pub fn modal_view<'a>(
    c: &'a Companies,
    can_edit: bool,
    can_delete: bool,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let mut layers: Vec<Element<'a, Message>> = Vec::new();

    if c.create_open || c.create_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(create_modal(c, size, now, shell_alpha));
    }

    if c.detail_open || c.detail_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(detail_modal(c, can_edit, can_delete, size, now, shell_alpha));
    }

    if c.delete_open || c.delete_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(delete_modal(c, size, now, shell_alpha));
    }

    crate::components::crud_modal::modal_layers(layers)
}
