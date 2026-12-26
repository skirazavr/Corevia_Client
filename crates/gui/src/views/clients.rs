//! Clients directory view (`Page::Clients`) and client/agreement modals.
//!
//! Renders a paginated, searchable, and sortable grid of client records
//! (`ClientEntry`) with Excel export and CSV/XLSX import actions, plus modal
//! dialogs for creating clients, inspecting/editing client profiles (including
//! advance balance, agreements, and order history), drafting new agreements with
//! an inline date-picker calendar, and confirming client deletion.

use crate::views::shell::Page;
use crate::components::controls::{
    action_button, anchored_popup, page_scroll, chip, confirm_modal, divider, dropdown_menu,
    dropdown_option, dropdown_trigger, field_caption, form_field, help_icon, highlighted_chip,
    highlighted_text, interactive_card, modal_dialog, search_box, ButtonKind,
};
use crate::components::styles::{bordered_surface_style, form_input_style};
use crate::theme::{at, faded, label, raw_rgb, rgb, rgba, spaced, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD};
use crate::Message;
use corevia_core::flexibility::{
    parse_hex_color, AttachmentEntry, ClientAiSummary, ClientRevisionEntry, CustomFieldValueEntry,
    TagEntry,
};
use corevia_core::clients::{
    format_advance, format_date_ru, format_order_amount, order_status_label, AgreementFormInput,
    ClientAgreementEntry, ClientEntry, ClientFormInput, ClientOrderEntry, ClientSearchField,
    ClientSort,
};
use corevia_core::companies::CompanyEntry;
use corevia_core::payments::{parse_iso_date, today_iso};
use corevia_core::tasks::current_year_month;
use iced::alignment::Vertical;
use crate::i18n::text;
use iced::widget::{button, column, container, row, space, text_input};
use iced::{Animation, Background, Border, Color, Element, Length, Padding, Size};
use std::time::Instant;

const PAGE_SIZE: usize = 12;

/// Identifies a field in the client create or edit modal form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientFieldId {
    Name,
    VatId,
    RegistrationNumber,
    Country,
    Address,
    Email,
    Phone,
    Signatory,
}

/// Identifies a field in the client agreement creation modal form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgreementFieldId {
    AgreementNumber,
    AgreementDate,
    PaymentTerms,
    ContractorLegalName,
    ContractorCountry,
    ContractorAddress,
    ContractorSignatory,
    ContractorAuthorityBasis,
    CustomerLegalName,
    CustomerAddress,
    CustomerSignatory,
    CustomerAuthorityBasis,
}

use crate::components::animation::modal_anim;

/// State for the clients directory view, memoized filter cache, and all
/// client-related modal dialogs (create, detail/edit, agreement builder, delete).
pub struct Clients {
    /// Complete list of clients fetched from the backend.
    pub items: Vec<ClientEntry>,
    /// Whether the clients directory is currently loading.
    pub loading: bool,
    /// Current search query string.
    pub search_text: String,
    /// Target field for `Self::search_text`.
    pub search_field: ClientSearchField,
    /// Active sort order for the client grid.
    pub sort: ClientSort,
    /// Whether the search-field dropdown is open.
    pub field_dropdown_open: bool,
    /// Whether the sort-order dropdown is open.
    pub sort_dropdown_open: bool,
    /// Zero-based page index into the paginated grid.
    pub page: usize,
    /// Total number of matching clients reported by the server.
    pub total_elements: usize,
    /// Total number of server pages (at least 1).
    pub total_pages: usize,

    /// Whether the create-client modal is open.
    pub create_open: bool,
    create_anim: Animation<bool>,
    /// Whether a create-client request is in flight.
    pub create_busy: bool,
    /// Validation or server error shown in the create-client modal.
    pub create_error: String,
    /// Draft fields for creating a new client.
    pub create_form: ClientFormInput,

    /// Whether the client detail/edit modal is open.
    pub detail_open: bool,
    detail_anim: Animation<bool>,
    /// Client currently inspected in the detail modal.
    pub selected: Option<ClientEntry>,
    /// Whether the detail modal is currently in inline edit mode.
    pub editing: bool,
    /// Whether a client update request is in flight.
    pub edit_busy: bool,
    /// Validation or server error shown when editing a client.
    pub edit_error: String,
    /// Draft fields for editing `Self::selected`.
    pub edit_form: ClientFormInput,

    /// Whether the client's advance balance is loading.
    pub advance_loading: bool,
    /// Client's pre-paid advance balance in EUR, when loaded.
    pub advance_amount: Option<f64>,
    /// Whether fetching the advance balance failed.
    pub advance_error: bool,

    /// Whether the client's agreements list is loading.
    pub agreements_loading: bool,
    /// Agreements associated with `Self::selected`.
    pub agreements: Vec<ClientAgreementEntry>,
    /// Whether loading agreements failed.
    pub agreements_error: bool,

    /// Whether the client's order history is loading.
    pub orders_loading: bool,
    /// Orders associated with `Self::selected`.
    pub orders: Vec<ClientOrderEntry>,
    /// Whether loading orders failed.
    pub orders_error: bool,

    /// All workspace tags available for assignment in the client detail modal.
    pub all_tags: Vec<TagEntry>,
    /// Tags currently assigned to `Self::selected`.
    pub assigned_tags: Vec<TagEntry>,
    /// Merged custom field definitions and editable values for `Self::selected`.
    pub custom_fields: Vec<CustomFieldValueEntry>,
    /// `true` while saving custom field values for `Self::selected`.
    pub custom_fields_busy: bool,
    /// `true` while generating an AI 360-degree brief for `Self::selected`.
    pub ai_summary_loading: bool,
    /// Latest generated AI 360-degree brief for `Self::selected`.
    pub ai_summary: Option<ClientAiSummary>,
    /// Error text from the last failed AI summary request.
    pub ai_summary_error: String,
    /// Historical Hibernate Envers revisions for `Self::selected`.
    pub revisions: Vec<ClientRevisionEntry>,
    /// `true` while restoring a client to a previous Envers revision.
    pub restoring_revision: bool,
    /// Unified file attachments for `Self::selected`.
    pub attachments: Vec<AttachmentEntry>,
    /// `true` while uploading or deleting an attachment.
    pub attachment_busy: bool,

    /// Whether the delete-confirmation modal is open.
    pub delete_open: bool,
    delete_anim: Animation<bool>,
    /// Whether a client deletion request is in flight.
    pub delete_busy: bool,

    /// Whether the create-agreement modal is open.
    pub agreement_open: bool,
    agreement_anim: Animation<bool>,
    /// Whether submitting the agreement form is in flight.
    pub agreement_busy: bool,
    /// Validation or server error shown in the agreement modal.
    pub agreement_error: String,
    /// Draft agreement fields (seller company, customer, terms, signatories).
    pub agreement_form: AgreementFormInput,
    /// Available seller companies for populating contractor details.
    pub agreement_companies: Vec<CompanyEntry>,
    /// Whether seller companies are still loading for the agreement picker.
    pub agreement_companies_loading: bool,
    /// Whether loading seller companies failed.
    pub agreement_companies_error: bool,
    /// Whether the seller company dropdown inside the agreement modal is open.
    pub agreement_company_dropdown_open: bool,
    /// Whether the agreement-date calendar popup is open.
    pub agreement_cal_open: bool,
    /// Active year shown in the agreement-date calendar.
    pub cal_year: i32,
    /// Active month (1-12) shown in the agreement-date calendar.
    pub cal_month: u32,
    /// Selected day of month in the agreement-date calendar (0 if none).
    pub cal_day: u32,

    content_anim: Animation<bool>,
    /// Client ID currently shown in the right-side Quick-View Drawer (if open).
    pub quick_view_id: Option<String>,
    quick_view_anim: Animation<bool>,
    /// Selected client IDs for bulk actions (bulk CSV export).
    pub selected_ids: std::collections::HashSet<String>,
    data_version: u64,
}

impl Clients {
    /// Creates an empty `Clients` state with calendar initialized to the current month.
    pub fn new() -> Self {
        let (year, month) = current_year_month();
        Self {
            items: Vec::new(),
            loading: false,
            search_text: String::new(),
            search_field: ClientSearchField::All,
            sort: ClientSort::NameAsc,
            field_dropdown_open: false,
            sort_dropdown_open: false,
            page: 0,
            total_elements: 0,
            total_pages: 1,

            create_open: false,
            create_anim: modal_anim(),
            create_busy: false,
            create_error: String::new(),
            create_form: ClientFormInput::default(),

            detail_open: false,
            detail_anim: modal_anim(),
            selected: None,
            editing: false,
            edit_busy: false,
            edit_error: String::new(),
            edit_form: ClientFormInput::default(),

            advance_loading: false,
            advance_amount: None,
            advance_error: false,

            agreements_loading: false,
            agreements: Vec::new(),
            agreements_error: false,

            orders_loading: false,
            orders: Vec::new(),
            orders_error: false,

            all_tags: Vec::new(),
            assigned_tags: Vec::new(),
            custom_fields: Vec::new(),
            custom_fields_busy: false,
            ai_summary_loading: false,
            ai_summary: None,
            ai_summary_error: String::new(),
            revisions: Vec::new(),
            restoring_revision: false,
            attachments: Vec::new(),
            attachment_busy: false,

            delete_open: false,
            delete_anim: modal_anim(),
            delete_busy: false,

            agreement_open: false,
            agreement_anim: modal_anim(),
            agreement_busy: false,
            agreement_error: String::new(),
            agreement_form: AgreementFormInput::default(),
            agreement_companies: Vec::new(),
            agreement_companies_loading: false,
            agreement_companies_error: false,
            agreement_company_dropdown_open: false,
            agreement_cal_open: false,
            cal_year: year,
            cal_month: month,
            cal_day: 0,

            content_anim: crate::components::animation::content_anim(),
            quick_view_id: None,
            quick_view_anim: modal_anim(),
            selected_ids: std::collections::HashSet::new(),
            data_version: 0,
        }
    }

    /// Closes directory dropdowns, resets the draft form, and opens the create-client modal.
    pub fn open_create(&mut self, now: Instant) {
        self.field_dropdown_open = false;
        self.sort_dropdown_open = false;
        self.create_form = ClientFormInput::default();
        self.create_error.clear();
        self.create_busy = false;
        self.create_open = true;
        self.create_anim.go_mut(true, now);
    }

    /// Selects `client`, resets advance/agreements/orders loading states, and opens
    /// the detail modal.
    pub fn open_detail(&mut self, client: ClientEntry, now: Instant) {
        self.field_dropdown_open = false;
        self.sort_dropdown_open = false;
        self.selected = Some(client);
        self.editing = false;
        self.edit_busy = false;
        self.edit_error.clear();

        self.advance_loading = true;
        self.advance_amount = None;
        self.advance_error = false;

        self.agreements_loading = true;
        self.agreements.clear();
        self.agreements_error = false;

        self.orders_loading = true;
        self.orders.clear();
        self.orders_error = false;

        self.assigned_tags.clear();
        self.custom_fields.clear();
        self.custom_fields_busy = false;
        self.ai_summary_loading = false;
        self.ai_summary = None;
        self.ai_summary_error.clear();
        self.revisions.clear();
        self.restoring_revision = false;
        self.attachments.clear();
        self.attachment_busy = false;

        self.detail_open = true;
        self.detail_anim.go_mut(true, now);
    }

    /// Closes the detail modal along with any nested delete or agreement sub-modals.
    pub fn close_detail(&mut self, now: Instant) {
        self.detail_open = false;
        self.delete_open = false;
        self.agreement_open = false;
        self.agreement_company_dropdown_open = false;
        self.agreement_cal_open = false;
        self.editing = false;
        self.edit_error.clear();
        self.detail_anim.go_mut(false, now);
        self.delete_anim.go_mut(false, now);
        self.agreement_anim.go_mut(false, now);
    }

    /// Populates `Self::edit_form` from `Self::selected` and enables inline editing.
    pub fn start_edit(&mut self) {
        let Some(c) = self.selected.as_ref() else {
            return;
        };
        self.edit_form = ClientFormInput {
            name: c.name.clone(),
            vat_id: c.vat_id.clone(),
            registration_number: c.registration_number.clone(),
            country: c.country.clone(),
            address: c.address.clone(),
            email: c.email.clone(),
            phone: c.phone.clone(),
            signatory: c.signatory.clone(),
        };
        self.edit_error.clear();
        self.edit_busy = false;
        self.editing = true;
    }

    /// Updates a single client field in `form`, truncating to backend character limits.
    pub fn set_client_field(form: &mut ClientFormInput, field: ClientFieldId, value: String) {
        let take = |n: usize| value.chars().take(n).collect::<String>();
        match field {
            ClientFieldId::Name => form.name = take(255),
            ClientFieldId::VatId => form.vat_id = take(50),
            ClientFieldId::RegistrationNumber => form.registration_number = take(100),
            ClientFieldId::Country => form.country = take(50),
            ClientFieldId::Address => form.address = take(500),
            ClientFieldId::Email => form.email = take(255),
            ClientFieldId::Phone => form.phone = take(100),
            ClientFieldId::Signatory => form.signatory = take(255),
        }
    }

    /// Opens the agreement-creation modal pre-filled with the selected client's legal
    /// details and today's ISO date.
    pub fn open_agreement(&mut self, now: Instant) {
        let Some(client) = self.selected.as_ref() else {
            return;
        };
        let today = today_iso();
        if let Some((y, m, d)) = parse_iso_date(&today) {
            self.cal_year = y;
            self.cal_month = m;
            self.cal_day = d;
        }

        self.agreement_form = AgreementFormInput {
            company_id: String::new(),
            company_name: String::new(),
            agreement_number: String::new(),
            agreement_date: today,
            payment_terms: String::new(),
            contractor_legal_name: String::new(),
            contractor_country: String::new(),
            contractor_address: String::new(),
            contractor_signatory: String::new(),
            contractor_authority_basis: String::new(),
            customer_legal_name: client.name.clone(),
            customer_address: client.address.clone(),
            customer_signatory: client.signatory.clone(),
            customer_authority_basis: String::new(),
        };
        self.agreement_error.clear();
        self.agreement_busy = false;
        self.agreement_companies_loading = true;
        self.agreement_companies_error = false;
        self.agreement_company_dropdown_open = false;
        self.agreement_cal_open = false;
        self.agreement_open = true;
        self.agreement_anim.go_mut(true, now);
    }

    /// Closes the agreement-creation modal and any open picker popups inside it.
    pub fn close_agreement(&mut self, now: Instant) {
        self.agreement_open = false;
        self.agreement_company_dropdown_open = false;
        self.agreement_cal_open = false;
        self.agreement_error.clear();
        self.agreement_anim.go_mut(false, now);
    }

    /// Fills contractor fields in `Self::agreement_form` from the chosen seller
    /// company ID, or clears them if `company_id` is not found.
    pub fn select_agreement_company(&mut self, company_id: &str) {
        self.agreement_company_dropdown_open = false;
        self.agreement_error.clear();
        if let Some(company) = self
            .agreement_companies
            .iter()
            .find(|c| c.id == company_id)
            .cloned()
        {
            self.agreement_form.company_id = company.id;
            self.agreement_form.company_name = company.name.clone();
            self.agreement_form.contractor_legal_name = company.name;
            self.agreement_form.contractor_country = company.country;
            self.agreement_form.contractor_address = company.registration_address;
            self.agreement_form.contractor_signatory = company.signatory;
            self.agreement_form.contractor_authority_basis.clear();
        } else {
            self.agreement_form.company_id.clear();
            self.agreement_form.company_name.clear();
            self.agreement_form.contractor_legal_name.clear();
            self.agreement_form.contractor_country.clear();
            self.agreement_form.contractor_address.clear();
            self.agreement_form.contractor_signatory.clear();
            self.agreement_form.contractor_authority_basis.clear();
        }
    }

    /// Updates a single field in `Self::agreement_form`, truncating to backend limits
    /// and clearing any previous submission error.
    pub fn set_agreement_field(&mut self, field: AgreementFieldId, value: String) {
        let take = |n: usize| value.chars().take(n).collect::<String>();
        match field {
            AgreementFieldId::AgreementNumber => self.agreement_form.agreement_number = take(255),
            AgreementFieldId::AgreementDate => self.agreement_form.agreement_date = take(20),
            AgreementFieldId::PaymentTerms => self.agreement_form.payment_terms = take(500),
            AgreementFieldId::ContractorLegalName => {
                self.agreement_form.contractor_legal_name = take(255)
            }
            AgreementFieldId::ContractorCountry => {
                self.agreement_form.contractor_country = take(100)
            }
            AgreementFieldId::ContractorAddress => {
                self.agreement_form.contractor_address = take(500)
            }
            AgreementFieldId::ContractorSignatory => {
                self.agreement_form.contractor_signatory = take(255)
            }
            AgreementFieldId::ContractorAuthorityBasis => {
                self.agreement_form.contractor_authority_basis = take(255)
            }
            AgreementFieldId::CustomerLegalName => {
                self.agreement_form.customer_legal_name = take(255)
            }
            AgreementFieldId::CustomerAddress => self.agreement_form.customer_address = take(500),
            AgreementFieldId::CustomerSignatory => {
                self.agreement_form.customer_signatory = take(255)
            }
            AgreementFieldId::CustomerAuthorityBasis => {
                self.agreement_form.customer_authority_basis = take(255)
            }
        }
        self.agreement_error.clear();
    }

    /// Toggles the inline date-picker calendar popup, syncing it to the current
    /// `agreement_date` or the current month if unparseable.
    pub fn toggle_agreement_calendar(&mut self) {
        if self.agreement_cal_open {
            self.agreement_cal_open = false;
            return;
        }
        self.agreement_company_dropdown_open = false;
        if let Some((y, m, d)) = parse_iso_date(&self.agreement_form.agreement_date) {
            self.cal_year = y;
            self.cal_month = m;
            self.cal_day = d;
        } else {
            let (y, m) = current_year_month();
            self.cal_year = y;
            self.cal_month = m;
            self.cal_day = 0;
        }
        self.agreement_cal_open = true;
    }

    /// Formats the picked calendar `day` as `YYYY-MM-DD`, closes the calendar popup,
    /// and clears any agreement error.
    pub fn cal_pick_day(&mut self, day: u32) {
        self.cal_day = day;
        self.agreement_form.agreement_date =
            format!("{:04}-{:02}-{:02}", self.cal_year, self.cal_month, day);
        self.agreement_cal_open = false;
        self.agreement_error.clear();
    }

    /// Closes open modals or dropdowns on `Escape` in inner-to-outer order.
    pub fn handle_escape(&mut self, now: Instant) -> bool {
        if self.delete_open {
            self.close_delete(now);
            return true;
        }
        if self.agreement_open {
            if self.agreement_cal_open || self.agreement_company_dropdown_open {
                self.agreement_cal_open = false;
                self.agreement_company_dropdown_open = false;
            } else {
                self.close_agreement(now);
            }
            return true;
        }
        if self.create_open {
            self.close_create(now);
            return true;
        }
        if self.detail_open {
            self.close_detail(now);
            return true;
        }
        if self.quick_view_id.is_some() && self.quick_view_anim.interpolate(0.0, 1.0, now) > 0.05 {
            self.close_quick_view(now);
            return true;
        }
        if self.field_dropdown_open || self.sort_dropdown_open {
            self.field_dropdown_open = false;
            self.sort_dropdown_open = false;
            return true;
        }
        false
    }

    /// Opens the right-side Quick-View Drawer for client `id`.
    pub fn open_quick_view(&mut self, id: String, now: Instant) {
        self.quick_view_id = Some(id);
        self.quick_view_anim.go_mut(true, now);
    }

    /// Closes the right-side Quick-View Drawer.
    pub fn close_quick_view(&mut self, now: Instant) {
        self.quick_view_anim.go_mut(false, now);
    }

    /// Returns `true` if any of the create, detail, delete, agreement, or quick-view overlays is visible.
    pub fn modal_visible(&self, now: Instant) -> bool {
        crate::components::animation::any_modal_visible(
            &[
                (self.create_open, &self.create_anim),
                (self.detail_open, &self.detail_anim),
                (self.delete_open, &self.delete_anim),
                (self.agreement_open, &self.agreement_anim),
                (self.quick_view_id.is_some(), &self.quick_view_anim),
            ],
            now,
        )
    }

    /// Returns `true` while content or modal animations are active.
    pub fn animating(&self, now: Instant) -> bool {
        crate::components::animation::any_animating(
            &[
                &self.content_anim,
                &self.create_anim,
                &self.detail_anim,
                &self.delete_anim,
                &self.agreement_anim,
                &self.quick_view_anim,
            ],
            now,
        )
    }
}

crate::components::crud_state::impl_crud_list_lifecycle!(Clients, ClientEntry);
crate::components::crud_state::impl_crud_edit_modals!(Clients);
crate::components::calendar::impl_calendar_nav!(Clients);




use crate::components::crud_modal::kv_line;

/// Renders a clickable client directory card with country chip and search-highlighted metadata.
fn client_card<'a>(
    client: &'a ClientEntry,
    selected: bool,
    query_lower: &str,
    field: ClientSearchField,
    alpha: f32,
) -> Element<'a, Message> {
    let is_hl = |target: ClientSearchField| field == ClientSearchField::All || field == target;

    let name_display = if client.name.trim().is_empty() {
        "common.untitled"
    } else {
        client.name.as_str()
    };

    let initials: String = client
        .name
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase();

    let id_hash = client
        .id
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |acc, b| acc.wrapping_mul(0x100000001b3) ^ b as u64);
    let select_btn = crate::components::controls::bulk_select_checkbox(
        id_hash,
        selected,
        Message::ClientToggleSelect(client.id.clone()),
        alpha,
    );

    let mut top_row: Vec<Element<'a, Message>> = vec![
        select_btn,
        crate::components::controls::person_avatar(26.0, None, &initials, alpha),
        container(highlighted_text(
            name_display,
            query_lower,
            is_hl(ClientSearchField::Name) && !client.name.trim().is_empty(),
            12.5,
            rgb(0xf5f2ee),
            alpha,
        ))
        .width(Length::Fill)
        .height(26.0)
        .align_y(Vertical::Center)
        .into(),
    ];

    if !client.country.trim().is_empty() {
        top_row.push(highlighted_chip(
            client.country.as_str(),
            query_lower,
            is_hl(ClientSearchField::Country),
            rgb(0x7fa8d1),
            alpha,
        ));
    }

    let qv_btn = button(
        text(crate::i18n::t("ui.quick_view"))
            .font(FONT_MEDIUM)
            .size(9.0)
            .color(faded(rgb(0xb0aaa6), alpha)),
    )
    .padding(Padding {
        top: 3.0,
        bottom: 3.0,
        left: 7.0,
        right: 7.0,
    })
    .on_press(Message::ClientOpenQuickView(client.id.clone()))
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(faded(
                if hovered { rgb(0x30231f) } else { rgb(0x212428) },
                alpha,
            ))),
            border: Border {
                color: faded(
                    if hovered { rgb(0xd97757) } else { rgba(0xffffff1a) },
                    alpha,
                ),
                width: 1.0,
                radius: 6.0.into(),
            },
            ..button::Style::default()
        }
    });
    top_row.push(qv_btn.into());

    let contact_block = container(
        column![
            kv_line(
                "common.vat_id_2",
                &client.vat_id,
                query_lower,
                is_hl(ClientSearchField::VatId),
                alpha,
            ),
            kv_line(
                "common.reg_no",
                &client.registration_number,
                query_lower,
                is_hl(ClientSearchField::RegistrationNumber),
                alpha,
            ),
            kv_line(
                "E-mail:",
                &client.email,
                query_lower,
                is_hl(ClientSearchField::Email),
                alpha,
            ),
            kv_line(
                "common.phone_2",
                &client.phone,
                query_lower,
                is_hl(ClientSearchField::Phone),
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

    let address_block = container(
        column![
            kv_line(
                "clients.signatory",
                &client.signatory,
                query_lower,
                is_hl(ClientSearchField::Signatory),
                alpha,
            ),
            kv_line(
                "common.address_2",
                &client.address,
                query_lower,
                is_hl(ClientSearchField::Address),
                alpha,
            ),
        ]
        .spacing(4.5)
        .width(Length::Fill),
    )
    .padding([7.0, 10.0])
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(faded(rgba(0xffffff04), alpha))),
        border: Border {
            color: faded(rgba(0xffffff0d), alpha),
            width: 1.0,
            radius: 9.0.into(),
        },
        ..container::Style::default()
    });

    let body = column![
        row(top_row)
            .spacing(8.0)
            .height(26.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
        contact_block,
        address_block,
    ]
    .spacing(8.0)
    .width(Length::Fill);

    interactive_card(
        body,
        14.0,
        None,
        false,
        Message::ClientOpenDetail(client.id.clone()),
        alpha,
    )
}

/// Renders the clients directory page with Excel export, CSV/XLSX import,
/// search/field/sort toolbar, memoized filtering, and paginated card grid.
#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    c: &'a Clients,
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
    let title_size = crate::theme::page_title_size(ww);
    let body_alpha = alpha * c.content_anim.interpolate(0.0, 1.0, now);

    let query_lower = c.search_text.trim().to_lowercase();
    let total_items = c.total_elements;
    let total_pages = c.total_pages.max(1);
    let current_page = c.page.min(total_pages - 1);
    let page_items: Vec<&ClientEntry> = c.items.iter().collect();

    let search = search_box(
        "clients.search_clients",
        &c.search_text,
        Message::ClientsSearchChanged,
        alpha,
    );

    let field_trigger = dropdown_menu(
        dropdown_trigger(
            c.search_field.label(),
            c.field_dropdown_open,
            Message::ClientsToggleFieldDropdown,
            alpha,
        ),
        c.field_dropdown_open,
        || {
            ClientSearchField::ALL
                .into_iter()
                .map(|f| {
                    dropdown_option(
                        f.short_label(),
                        c.search_field == f,
                        Message::ClientsFieldSelected(f),
                        alpha,
                    )
                })
                .collect()
        },
        300.0,
        alpha,
        Message::ClientsToggleFieldDropdown,
    );

    let sort_trigger = dropdown_menu(
        dropdown_trigger(
            c.sort.label(),
            c.sort_dropdown_open,
            Message::ClientsToggleSortDropdown,
            alpha,
        ),
        c.sort_dropdown_open,
        || {
            ClientSort::ALL
                .into_iter()
                .map(|s| {
                    dropdown_option(
                        s.label(),
                        c.sort == s,
                        Message::ClientsSortSelected(s),
                        alpha,
                    )
                })
                .collect()
        },
        160.0,
        alpha,
        Message::ClientsToggleSortDropdown,
    );

    let refresh_btn = crate::components::controls::refresh_button(
        48.0,
        c.loading,
        Message::ClientsRefresh,
        alpha,
        now,
    );

    let toolbar = crate::components::list_view::search_sort_toolbar(
        compact,
        search,
        field_trigger,
        sort_trigger,
        156.0,
        refresh_btn,
        can_create.then_some(("clients.create_client_2", 164.0, Message::ClientOpenCreate)),
        alpha,
    );

    let mut scroll_items: Vec<Element<'a, Message>> = Vec::new();

    let active_filters = usize::from(!c.search_text.trim().is_empty())
        + usize::from(c.search_field != ClientSearchField::All);
    if active_filters > 0 {
        scroll_items.push(
            row![crate::components::list_view::active_filters_chip(
                active_filters,
                Message::ClientsResetFilters,
                alpha,
            )]
            .width(Length::Fill)
            .into(),
        );
    }

    if !c.selected_ids.is_empty() {
        let count_str = c.selected_ids.len().to_string();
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
                        Message::ClientsBulkExportCsv,
                        alpha,
                    ))
                    .width(118.0),
                    container(action_button(
                        "ui.bulk_clear",
                        ButtonKind::Default,
                        28.0,
                        false,
                        Message::ClientsClearSelection,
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

    if c.loading && c.items.is_empty() {
        scroll_items.push(
            crate::components::list_view::loading_state_card("common.loading_clients", alpha),
        );
    } else if total_items == 0 && !c.loading {
        scroll_items.push(
            crate::components::list_view::empty_state_card("common.no_clients_found", "clients.no_matching_clients", body_alpha),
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
            Message::ClientsPageSelected,
            body_alpha,
            |client| {
                client_card(
                    client,
                    c.selected_ids.contains(&client.id),
                    &query_lower,
                    c.search_field,
                    body_alpha,
                )
            },
        ));
    }

    let scroll_extra = 11.0_f32.min(page_padding);
    let scroll_body = page_scroll(Page::Clients, 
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
                                "common.clients",
                                "help.page.clients",
                                title_size,
                                alpha,
                            ))
                                .width(Length::Fill)
                                .height(38.0),
                            container(
                                label(
                                    "clients.directory_of_clients_agreements_and_order_histor",
                                    10.0,
                                    faded(rgb(0x898d91), alpha),
                                )
                                .font(FONT_LIGHT),
                            )
                            .width(Length::Fill)
                            .height(22.0),
                        ]
                        .width(Length::Fill),
                        {
                            let mut header_actions: Vec<Element<'a, Message>> = Vec::new();
                            if can_create {
                                header_actions.push(
                                    container(action_button(
                                        "import.button",
                                        ButtonKind::Default,
                                        38.0,
                                        c.loading,
                                        Message::ImportClientsPick,
                                        alpha,
                                    ))
                                    .width(148.0)
                                    .into(),
                                );
                            }
                            header_actions.push(
                                container(action_button(
                                    "common.export_excel",
                                    ButtonKind::Default,
                                    38.0,
                                    false,
                                    Message::ExportExcel("clients".to_string()),
                                    alpha,
                                ))
                                .width(136.0)
                                .into(),
                            );
                            row(header_actions)
                                .spacing(8.0)
                                .align_y(Vertical::Center)
                        },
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

use crate::components::crud_modal::detail_field;

/// Renders the shared client input fields used by both the create and edit modals.
fn client_form_fields<'a>(
    form: &'a ClientFormInput,
    make_msg: fn(ClientFieldId, String) -> Message,
    alpha: f32,
) -> Element<'a, Message> {
    let field = |caption: &'static str,
                 placeholder: &'static str,
                 val: &'a str,
                 id: ClientFieldId| {
        form_field(caption, placeholder, val, false, move |v| make_msg(id, v), alpha)
    };

    column![
        field(
            "common.name_2",
            "clients.company_or_client_name",
            &form.name,
            ClientFieldId::Name,
        ),
        row![
            container(field(
                "common.vat_id",
                "common.vat_id",
                &form.vat_id,
                ClientFieldId::VatId,
            ))
            .width(Length::FillPortion(1)),
            container(field(
                "common.registration_number_2",
                "common.registration_number_3",
                &form.registration_number,
                ClientFieldId::RegistrationNumber,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .width(Length::Fill),
        row![
            container(field(
                "common.country_2",
                "clients.e_g_lithuania",
                &form.country,
                ClientFieldId::Country,
            ))
            .width(Length::FillPortion(1)),
            container(field(
                "E-MAIL",
                "client@example.com",
                &form.email,
                ClientFieldId::Email,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .width(Length::Fill),
        row![
            container(field(
                "common.phone",
                "+370 ...",
                &form.phone,
                ClientFieldId::Phone,
            ))
            .width(Length::FillPortion(1)),
            container(field(
                "common.signatory",
                "common.signatory_full_name",
                &form.signatory,
                ClientFieldId::Signatory,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .width(Length::Fill),
        field(
            "clients.address",
            "clients.legal_or_mailing_address",
            &form.address,
            ClientFieldId::Address,
        ),
    ]
    .spacing(12.0)
    .width(Length::Fill)
    .into()
}

/// Maps a client order status (`COMPLETED`, `CANCELLED`, `INVOICED`, `CONFIRMED`) to a chip color.
fn order_status_color(status: &str) -> Color {
    match status {
        "COMPLETED" => rgb(0x8faf9a),
        "CANCELLED" => rgb(0xe18b79),
        "INVOICED" => rgb(0xd9a857),
        "CONFIRMED" => rgb(0x7fa8d1),
        _ => rgb(0x9a9ea2),
    }
}

/// Renders an inset summary card for an agreement linked to the inspected client.
fn agreement_item_card<'a>(
    agreement: &'a ClientAgreementEntry,
    alpha: f32,
) -> Element<'a, Message> {
    let number = if agreement.agreement_number.trim().is_empty() {
        "—"
    } else {
        agreement.agreement_number.as_str()
    };
    let date = format_date_ru(&agreement.agreement_date);

    let mut lines: Vec<Element<'a, Message>> = vec![row![
        text(format!("{} {number}", crate::i18n::t("clients.agreement_no")))
            .font(FONT_SEMIBOLD)
            .size(11.5)
            .color(faded(rgb(0xf0ece8), alpha))
            .width(Length::Fill),
        text(format!("{} {date}", crate::i18n::t("clients.dated")))
            .font(FONT_LIGHT)
            .size(10.0)
            .color(faded(rgb(0x9a9ea2), alpha)),
    ]
    .spacing(8.0)
    .align_y(Vertical::Center)
    .width(Length::Fill)
    .into()];

    if !agreement.payment_terms.trim().is_empty() {
        lines.push(
            text(format!("{}: {}", crate::i18n::t("clients.payment_terms_2"), agreement.payment_terms.trim()))
                .font(FONT)
                .size(10.0)
                .color(faded(rgb(0xb5b0aa), alpha))
                .width(Length::Fill)
                .into(),
        );
    } else if !agreement.file_name.trim().is_empty() {
        lines.push(
            text(agreement.file_name.as_str())
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x898d91), alpha))
                .width(Length::Fill)
                .into(),
        );
    }

    container(column(lines).spacing(4.0).width(Length::Fill))
        .padding(12.0)
        .width(Length::Fill)
        .style(crate::components::styles::inset_card_style(alpha))
        .into()
}

/// Renders an inset summary card for a deal belonging to the inspected client.
fn order_item_card(order: &ClientOrderEntry, alpha: f32) -> Element<'_, Message> {
    let number = if order.order_number.trim().is_empty() {
        "—"
    } else {
        order.order_number.as_str()
    };
    let amount = format_order_amount(order.total_amount);
    let created = format_date_ru(&order.created_at);

    container(
        column![
            row![
                text(format!("{} {number}", crate::i18n::t("clients.order")))
                    .font(FONT_SEMIBOLD)
                    .size(11.5)
                    .color(faded(rgb(0xf0ece8), alpha))
                    .width(Length::Fill),
                chip(
                    order_status_label(&order.status),
                    order_status_color(&order.status),
                    alpha,
                ),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
            text(format!("{}: {amount} · {}: {created}", crate::i18n::t("common.amount"), crate::i18n::t("documents.created")))
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0x9a9ea2), alpha))
                .width(Length::Fill),
        ]
        .spacing(4.0)
        .width(Length::Fill),
    )
    .padding(12.0)
    .width(Length::Fill)
    .style(crate::components::styles::inset_card_style(alpha))
    .into()
}

/// Renders the inline month-grid calendar popup for picking an agreement date.
fn agreement_calendar(c: &Clients, alpha: f32) -> Element<'_, Message> {
    crate::components::calendar::calendar_grid(
        c.cal_year,
        c.cal_month,
        c.cal_day,
        Message::ClientAgreementCalYear,
        Message::ClientAgreementCalMonth,
        Message::ClientAgreementCalDay,
        alpha,
    )
}

/// Renders the create-client modal dialog.
fn create_modal(
    c: &Clients,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'_, Message> {
    let progress = c.create_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let body = client_form_fields(&c.create_form, Message::ClientCreateFieldChanged, alpha);

    let footer = row![
        container(action_button(
            "common.cancel",
            ButtonKind::Default,
            44.0,
            c.create_busy,
            Message::ClientCloseCreate,
            alpha,
        ))
        .width(Length::FillPortion(1)),
        container(action_button(
            if c.create_busy {
                "common.creating"
            } else {
                "clients.create_client_2"
            },
            ButtonKind::Primary,
            44.0,
            c.create_busy,
            Message::ClientCreateSubmit,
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
        660.0,
        740.0,
        progress,
        shell_alpha,
        "clients.create_client",
        Some(crate::i18n::t("clients.add_a_new_client_to_the_directory").to_string()),
        None,
        body,
        Some(c.create_error.as_str()),
        footer,
        Message::ClientCloseCreate,
        Message::Noop,
    )
}

/// Renders the client detail modal with profile fields, advance balance, 360 timeline
/// and favorite buttons, related agreements/orders lists, and inline edit mode.
fn detail_modal<'a>(
    c: &'a Clients,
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

    let Some(client) = c.selected.as_ref() else {
        return space().into();
    };

    let body: Element<'a, Message> = if c.editing {
        client_form_fields(&c.edit_form, Message::ClientEditFieldChanged, alpha)
    } else {
        let (advance_text, advance_color) = if c.advance_loading {
            (crate::i18n::t("common.loading").to_string(), rgb(0x898d91))
        } else if c.advance_error {
            ("—".to_string(), rgb(0x898d91))
        } else {
            let amt = c.advance_amount.unwrap_or(0.0);
            (
                format_advance(amt),
                if amt > 0.0 {
                    rgb(0x8faf9a)
                } else {
                    rgb(0xf0ece8)
                },
            )
        };

        let advance_card = container(
            row![
                text("clients.client_advance_eur")
                    .font(FONT_LIGHT)
                    .size(10.5)
                    .color(faded(rgb(0x898d91), alpha))
                    .width(Length::Fill),
                text(advance_text)
                    .font(FONT_LIGHT)
                    .size(13.0)
                    .color(faded(advance_color, alpha)),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
        )
        .padding(12.0)
        .width(Length::Fill)
        .style(crate::components::styles::inset_card_style(alpha));

        #[allow(clippy::too_many_arguments)]
        fn related_section_items<'a, T>(
            title: &str,
            items: &'a [T],
            loading: bool,
            error: bool,
            loading_text: &'static str,
            error_text: &'static str,
            empty_text: &'static str,
            alpha: f32,
            render: impl Fn(&'a T, f32) -> Element<'a, Message>,
        ) -> Vec<Element<'a, Message>> {
            let translated_title = crate::i18n::t_str(title);
            let heading = if items.is_empty() {
                translated_title.to_string()
            } else {
                format!("{translated_title} ({})", items.len())
            };
            let mut col: Vec<Element<'a, Message>> = vec![text(spaced(&heading, 0.6, 10.0))
                .font(FONT_SEMIBOLD)
                .size(10.0)
                .color(faded(rgb(0xd97757), alpha))
                .into()];

            if loading {
                col.push(
                    text(loading_text)
                        .font(FONT_LIGHT)
                        .size(10.5)
                        .color(faded(rgb(0x898d91), alpha))
                        .into(),
                );
            } else if error {
                col.push(
                    text(error_text)
                        .font(FONT_MEDIUM)
                        .size(10.5)
                        .color(faded(rgb(0xe18b79), alpha))
                        .into(),
                );
            } else if items.is_empty() {
                col.push(
                    text(empty_text)
                        .font(FONT_LIGHT)
                        .size(10.5)
                        .color(faded(rgb(0x898d91), alpha))
                        .into(),
                );
            } else {
                for item in items {
                    col.push(render(item, alpha));
                }
            }
            col
        }

        let agreements_col = related_section_items(
            "clients.agreements",
            &c.agreements,
            c.agreements_loading,
            c.agreements_error,
            "clients.loading_agreements",
            "clients.failed_to_load_agreements",
            "clients.no_client_agreements_yet",
            alpha,
            agreement_item_card,
        );

        let orders_col = related_section_items(
            "clients.orders",
            &c.orders,
            c.orders_loading,
            c.orders_error,
            "clients.loading_orders",
            "clients.failed_to_load_orders",
            "clients.no_client_orders_yet",
            alpha,
            order_item_card,
        );

        column![
            detail_field("common.name", &client.name, false, alpha),
            row![
                container(crate::components::crud_modal::copyable_detail_field(
                    "common.vat_id",
                    &client.vat_id,
                    "common.not_specified",
                    |v| Message::CopyText { value: v, label: crate::i18n::t("common.vat_id").to_string() },
                    alpha,
                ))
                    .width(Length::FillPortion(1)),
                container(detail_field(
                    "common.registration_number",
                    &client.registration_number,
                    false,
                    alpha,
                ))
                .width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .width(Length::Fill),
            row![
                container(detail_field("common.country", &client.country, true, alpha))
                    .width(Length::FillPortion(1)),
                container(crate::components::crud_modal::copyable_detail_field(
                    "E-MAIL",
                    &client.email,
                    "common.not_specified",
                    |v| Message::CopyText { value: v, label: "E-mail".to_string() },
                    alpha,
                ))
                    .width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .width(Length::Fill),
            row![
                container(crate::components::crud_modal::copyable_detail_field(
                    "common.phone",
                    &client.phone,
                    "common.not_specified",
                    |v| Message::CopyText { value: v, label: crate::i18n::t("common.phone").to_string() },
                    alpha,
                ))
                    .width(Length::FillPortion(1)),
                container(detail_field("common.signatory", &client.signatory, false, alpha))
                    .width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .width(Length::Fill),
            detail_field("common.address", &client.address, false, alpha),
            advance_card,
            Element::<'a, Message>::from(if let Ok(cid) = client.id.parse::<i64>() {
                Element::<'a, Message>::from(
                    row![
                        container(action_button(
                            "clients.360_timeline_notes",
                            ButtonKind::Primary,
                            38.0,
                            false,
                            Message::ClientOpenTimeline(cid, client.name.clone()),
                            alpha,
                        ))
                        .width(Length::Fill),
                        container(action_button(
                            "clients.ai_summary",
                            ButtonKind::Default,
                            38.0,
                            c.ai_summary_loading,
                            Message::ClientRequestAiSummary(cid),
                            alpha,
                        ))
                        .width(154.0),
                        container(action_button(
                            "clients.favorite",
                            ButtonKind::Default,
                            38.0,
                            false,
                            Message::PinToggle {
                                entity_type: crate::i18n::t("common.client").to_string(),
                                entity_id: client.id.clone(),
                                title: client.name.clone(),
                                subtitle: client.email.clone(),
                            },
                            alpha,
                        ))
                        .width(136.0),
                    ]
                    .spacing(8.0)
                    .width(Length::Fill),
                )
            } else {
                space().height(0.0).into()
            }),
            client_ai_summary_section(c, alpha),
            client_tags_section(c, client.id.parse::<i64>().ok(), alpha),
            client_custom_fields_section(c, client.id.parse::<i64>().ok(), alpha),
            divider(rgba(0xffffff16), alpha),
            column(agreements_col).spacing(8.0).width(Length::Fill),
            divider(rgba(0xffffff16), alpha),
            column(orders_col).spacing(8.0).width(Length::Fill),
            client_attachments_section(c, client.id.parse::<i64>().ok(), alpha),
            client_revisions_section(c, client.id.parse::<i64>().ok(), alpha),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into()
    };

    let actions = crate::components::crud_modal::DetailFooterActions::new(
        Message::ClientCancelEdit,
        Message::ClientSaveEdit,
        Message::ClientOpenDelete,
        Message::ClientStartEdit,
        Message::ClientCloseDetail,
    );
    let footer = crate::components::crud_modal::detail_modal_footer(
        c.editing, c.edit_busy, can_edit, can_delete, None, actions, alpha,
    );

    modal_dialog(
        size,
        740.0,
        820.0,
        progress,
        shell_alpha,
        "clients.client_details",
        Some(crate::i18n::t("clients.client_profile_agreements_and_orders").to_string()),
        None,
        body,
        if c.editing {
            Some(c.edit_error.as_str())
        } else {
            None
        },
        footer,
        Message::ClientCloseDetail,
        Message::Noop,
    )
}

/// Renders the create-agreement modal with seller company picker, date calendar popup,
/// and contractor/customer counterparty fields.
fn agreement_modal<'a>(
    c: &'a Clients,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let progress = c.agreement_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let field = |caption: &'static str,
                 placeholder: &'static str,
                 val: &'a str,
                 id: AgreementFieldId| {
        form_field(
            caption,
            placeholder,
            val,
            false,
            move |v| Message::ClientAgreementFieldChanged(id, v),
            alpha,
        )
    };

    let company_caption: &str = if c.agreement_companies_loading {
        "common.loading_companies"
    } else if c.agreement_companies_error {
        "common.failed_to_load_companies"
    } else if c.agreement_form.company_name.is_empty() {
        "common.select_company"
    } else {
        c.agreement_form.company_name.as_str()
    };

    let company_picker = column![
        field_caption("clients.company", alpha),
        space().height(8.0),
        dropdown_menu(
            dropdown_trigger(
                company_caption,
                c.agreement_company_dropdown_open,
                Message::ClientAgreementToggleCompanyDropdown,
                alpha,
            ),
            c.agreement_company_dropdown_open,
            || {
                if c.agreement_companies.is_empty() {
                    vec![dropdown_option(
                        if c.agreement_companies_loading {
                            "common.loading"
                        } else {
                            "common.no_companies_found"
                        },
                        false,
                        Message::ClientAgreementToggleCompanyDropdown,
                        alpha,
                    )]
                } else {
                    c.agreement_companies
                        .iter()
                        .map(|comp| {
                            dropdown_option(
                                comp.name.as_str(),
                                c.agreement_form.company_id == comp.id,
                                Message::ClientAgreementCompanySelected(comp.id.clone()),
                                alpha,
                            )
                        })
                        .collect()
                }
            },
            240.0,
            alpha,
            Message::ClientAgreementToggleCompanyDropdown,
        ),
    ]
    .width(Length::Fill);

    let date_row = row![
        container(field(
            "clients.agreement_date_yyyy_mm_dd",
            "2026-01-01",
            &c.agreement_form.agreement_date,
            AgreementFieldId::AgreementDate,
        ))
        .width(Length::Fill),
        container(anchored_popup(
            action_button(
                "common.calendar",
                ButtonKind::Default,
                54.0,
                c.agreement_busy,
                Message::ClientAgreementToggleCalendar,
                alpha,
            ),
            c.agreement_cal_open,
            || agreement_calendar(c, alpha),
            310.0,
            340.0,
            alpha,
            Message::ClientAgreementToggleCalendar,
        ))
        .width(114.0)
        .height(78.0)
        .align_y(Vertical::Bottom),
    ]
    .spacing(8.0)
    .width(Length::Fill);

    let body = column![
        row![
            container(field(
                "clients.agreement_number",
                "clients.e_g_agr_2026_001",
                &c.agreement_form.agreement_number,
                AgreementFieldId::AgreementNumber,
            ))
            .width(Length::FillPortion(1)),
            container(date_row).width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .width(Length::Fill),
        field(
            "clients.payment_terms",
            "clients.e_g_100_prepayment_within_5_business_days",
            &c.agreement_form.payment_terms,
            AgreementFieldId::PaymentTerms,
        ),
        divider(rgba(0xffffff16), alpha),
        text(spaced("common.seller", 0.6, 10.0))
            .font(FONT_SEMIBOLD)
            .size(10.0)
            .color(faded(rgb(0xd97757), alpha)),
        company_picker,
        row![
            container(field(
                "common.name_2",
                "clients.seller_legal_name",
                &c.agreement_form.contractor_legal_name,
                AgreementFieldId::ContractorLegalName,
            ))
            .width(Length::FillPortion(1)),
            container(field(
                "common.country_2",
                "clients.seller_country",
                &c.agreement_form.contractor_country,
                AgreementFieldId::ContractorCountry,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .width(Length::Fill),
        field(
            "clients.address",
            "clients.seller_legal_address",
            &c.agreement_form.contractor_address,
            AgreementFieldId::ContractorAddress,
        ),
        row![
            container(field(
                "common.signatory_2",
                "clients.seller_signatory_full_name",
                &c.agreement_form.contractor_signatory,
                AgreementFieldId::ContractorSignatory,
            ))
            .width(Length::FillPortion(1)),
            container(field(
                "clients.acting_on_the_basis_of",
                "clients.charter_power_of_attorney",
                &c.agreement_form.contractor_authority_basis,
                AgreementFieldId::ContractorAuthorityBasis,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .width(Length::Fill),
        divider(rgba(0xffffff16), alpha),
        text(spaced("common.client", 0.6, 10.0))
            .font(FONT_SEMIBOLD)
            .size(10.0)
            .color(faded(rgb(0xd97757), alpha)),
        field(
            "common.name_2",
            "clients.client_legal_name",
            &c.agreement_form.customer_legal_name,
            AgreementFieldId::CustomerLegalName,
        ),
        field(
            "clients.address",
            "clients.client_legal_address",
            &c.agreement_form.customer_address,
            AgreementFieldId::CustomerAddress,
        ),
        row![
            container(field(
                "common.signatory_2",
                "clients.client_signatory_full_name",
                &c.agreement_form.customer_signatory,
                AgreementFieldId::CustomerSignatory,
            ))
            .width(Length::FillPortion(1)),
            container(field(
                "clients.acting_on_the_basis_of",
                "clients.charter_power_of_attorney",
                &c.agreement_form.customer_authority_basis,
                AgreementFieldId::CustomerAuthorityBasis,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .width(Length::Fill),
    ]
    .spacing(12.0)
    .width(Length::Fill)
    .into();

    let footer = row![
        container(action_button(
            "common.cancel",
            ButtonKind::Default,
            44.0,
            c.agreement_busy,
            Message::ClientCloseAgreement,
            alpha,
        ))
        .width(Length::FillPortion(1)),
        container(action_button(
            if c.agreement_busy {
                "common.creating"
            } else {
                "clients.create_agreement_2"
            },
            ButtonKind::Primary,
            44.0,
            c.agreement_busy,
            Message::ClientAgreementSubmit,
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
        740.0,
        840.0,
        progress,
        shell_alpha,
        "clients.create_agreement",
        Some(crate::i18n::t("clients.agreement_details_and_counterparty_information").to_string()),
        None,
        body,
        Some(c.agreement_error.as_str()),
        footer,
        Message::ClientCloseAgreement,
        Message::Noop,
    )
}

/// Renders the permanent client-deletion confirmation modal.
fn delete_modal(
    c: &Clients,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'_, Message> {
    let progress = c.delete_anim.interpolate(0.0, 1.0, now);
    let name = c
        .selected
        .as_ref()
        .map(|item| item.name.as_str())
        .unwrap_or("common.client_2");

    confirm_modal(
        size,
        progress,
        shell_alpha,
        "clients.delete_client",
        None,
        format!("{} «{name}» {}", crate::i18n::t("common.client_2"), crate::i18n::t("common.will_be_permanently_deleted")),
        if c.delete_busy {
            "common.deleting"
        } else {
            "common.delete"
        },
        ButtonKind::Danger,
        c.delete_busy,
        Message::ClientCloseDelete,
        Message::ClientConfirmDelete,
        Message::Noop,
    )
}

/// Composes all visible client modal layers (create, detail/edit, agreement, delete).
pub fn modal_view<'a>(
    c: &'a Clients,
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

    if c.agreement_open || c.agreement_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(agreement_modal(c, size, now, shell_alpha));
    }

    if c.delete_open || c.delete_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(delete_modal(c, size, now, shell_alpha));
    }

    let qv_t = c.quick_view_anim.interpolate(0.0, 1.0, now);
    if qv_t > 0.001
        && let Some(ref qv_id) = c.quick_view_id
        && let Some(client) = c.items.iter().find(|it| &it.id == qv_id)
    {
        let initials: String = client
            .name
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let eff = qv_t * shell_alpha;
        let subtitle = if client.country.trim().is_empty() {
            crate::i18n::t("custom.entity.client").to_string()
        } else {
            format!("{} · {}", crate::i18n::t("custom.entity.client"), client.country)
        };
        let drawer_body = column![
            crate::components::crud_modal::copyable_detail_field(
                "common.vat_id_2",
                &client.vat_id,
                "common.not_specified",
                |v| Message::CopyText { value: v, label: crate::i18n::t("common.vat_id").to_string() },
                eff,
            ),
            crate::components::crud_modal::detail_field("common.reg_no", &client.registration_number, false, eff),
            crate::components::crud_modal::copyable_detail_field(
                "E-mail:",
                &client.email,
                "common.not_specified",
                |v| Message::CopyText { value: v, label: "E-mail".to_string() },
                eff,
            ),
            crate::components::crud_modal::copyable_detail_field(
                "common.phone_2",
                &client.phone,
                "common.not_specified",
                |v| Message::CopyText { value: v, label: crate::i18n::t("common.phone").to_string() },
                eff,
            ),
            crate::components::crud_modal::detail_field("clients.signatory", &client.signatory, false, eff),
            crate::components::crud_modal::detail_field("common.address_2", &client.address, false, eff),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into();

        let drawer_footer = row![
            action_button(
                "ui.open_full",
                ButtonKind::Primary,
                40.0,
                false,
                Message::ClientOpenDetail(client.id.clone()),
                eff,
            ),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into();

        layers.push(crate::components::crud_modal::quick_view_drawer(
            size,
            qv_t,
            shell_alpha,
            client.name.clone(),
            subtitle,
            initials,
            drawer_body,
            drawer_footer,
            Message::ClientCloseQuickView,
        ));
    }

    crate::components::crud_modal::modal_layers(layers)
}

/// Renders the optional AI 360-degree executive summary card inside the client detail modal.
fn client_ai_summary_section(c: &Clients, alpha: f32) -> Element<'_, Message> {
    if c.ai_summary_loading {
        return container(
            text("clients.ai_summary_loading")
                .size(11.0)
                .font(FONT_MEDIUM)
                .color(faded(rgb(0xf2dcd3), alpha)),
        )
        .padding([10, 14])
        .width(Length::Fill)
        .style(bordered_surface_style(rgb(0x1f2226), rgb(0x35393d), 10.0, alpha))
        .into();
    }
    if !c.ai_summary_error.is_empty() {
        return container(
            text(&c.ai_summary_error)
                .size(10.5)
                .font(FONT_MEDIUM)
                .color(faded(rgb(0xe18b79), alpha)),
        )
        .padding([8, 12])
        .width(Length::Fill)
        .style(bordered_surface_style(rgb(0x292322), rgb(0x75443d), 10.0, alpha))
        .into();
    }
    let Some(summary) = c.ai_summary.as_ref() else {
        return space().height(0.0).into();
    };
    let badge_key = if summary.ai_generated {
        "clients.ai_summary_badge_ai"
    } else {
        "clients.ai_summary_badge_local"
    };
    container(
        column![
            row![
                text("clients.ai_summary")
                    .size(11.5)
                    .font(FONT_BOLD)
                    .color(faded(rgb(0xf0ece8), alpha))
                    .width(Length::Fill),
                chip(
                    crate::i18n::t(badge_key),
                    if summary.ai_generated {
                        rgb(0xd97757)
                    } else {
                        rgb(0x7fa8d1)
                    },
                    alpha,
                ),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center),
            text(&summary.summary)
                .size(11.0)
                .font(FONT)
                .color(faded(rgb(0xd8d4cf), alpha))
                .width(Length::Fill),
        ]
        .spacing(8.0)
        .width(Length::Fill),
    )
    .padding([12, 14])
    .width(Length::Fill)
    .style(bordered_surface_style(rgb(0x1f2226), rgb(0x76503f), 10.0, alpha))
    .into()
}

/// Renders assigned colored tags (clickable to unassign) and available tags (clickable to assign).
fn client_tags_section(
    c: &Clients,
    client_id: Option<i64>,
    alpha: f32,
) -> Element<'_, Message> {
    let Some(cid) = client_id else {
        return space().height(0.0).into();
    };
    if c.all_tags.is_empty() && c.assigned_tags.is_empty() {
        return space().height(0.0).into();
    }

    let mut assigned_row = row![].spacing(6.0).align_y(Vertical::Center);
    for tag in &c.assigned_tags {
        let col = raw_rgb(parse_hex_color(&tag.color_hex));
        let tag_btn = button(
            text(format!("{} ×", tag.name))
                .size(10.0)
                .font(FONT_SEMIBOLD)
                .color(Color { a: alpha, ..col }),
        )
        .padding([4, 9])
        .on_press(Message::ClientUnassignTag(cid, tag.id))
        .style(move |_, _| button::Style {
            background: Some(Background::Color(Color { a: 0.16 * alpha, ..col })),
            border: Border {
                color: Color { a: 0.55 * alpha, ..col },
                width: 1.0,
                radius: 10.0.into(),
            },
            ..button::Style::default()
        });
        assigned_row = assigned_row.push(tag_btn);
    }

    let mut avail_row = row![].spacing(6.0).align_y(Vertical::Center);
    let mut has_avail = false;
    for tag in &c.all_tags {
        if c.assigned_tags.iter().any(|t| t.id == tag.id) {
            continue;
        }
        has_avail = true;
        let col = raw_rgb(parse_hex_color(&tag.color_hex));
        let add_btn = button(
            text(format!("+ {}", tag.name))
                .size(9.5)
                .font(FONT_MEDIUM)
                .color(faded(rgb(0xb8b4af), alpha)),
        )
        .padding([3, 8])
        .on_press(Message::ClientAssignTag(cid, tag.id))
        .style(move |_, _| button::Style {
            background: Some(Background::Color(faded(rgb(0x212428), alpha))),
            border: Border {
                color: Color { a: 0.35 * alpha, ..col },
                width: 1.0,
                radius: 10.0.into(),
            },
            ..button::Style::default()
        });
        avail_row = avail_row.push(add_btn);
    }

    let mut content = column![
        text("clients.tags")
            .size(10.5)
            .font(FONT_SEMIBOLD)
            .color(faded(rgb(0x9a9ea2), alpha)),
    ]
    .spacing(6.0)
    .width(Length::Fill);

    if !c.assigned_tags.is_empty() {
        content = content.push(assigned_row);
    }
    if has_avail {
        content = content.push(avail_row);
    }

    container(content)
        .padding([10, 12])
        .width(Length::Fill)
        .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 10.0, alpha))
        .into()
}

/// Renders dynamic administrator-defined custom fields for the inspected client.
fn client_custom_fields_section(
    c: &Clients,
    client_id: Option<i64>,
    alpha: f32,
) -> Element<'_, Message> {
    let Some(cid) = client_id else {
        return space().height(0.0).into();
    };
    if c.custom_fields.is_empty() {
        return space().height(0.0).into();
    }

    let mut rows = column![
        row![
            text("clients.custom_fields")
                .size(10.5)
                .font(FONT_SEMIBOLD)
                .color(faded(rgb(0x9a9ea2), alpha))
                .width(Length::Fill),
            container(action_button(
                "clients.save_custom_fields",
                ButtonKind::Primary,
                28.0,
                c.custom_fields_busy,
                Message::ClientSaveCustomFields(cid),
                alpha,
            ))
            .width(120.0),
        ]
        .spacing(8.0)
        .align_y(Vertical::Center),
    ]
    .spacing(8.0)
    .width(Length::Fill);

    for field in &c.custom_fields {
        let def_id = field.definition_id;
        let placeholder = field.options.as_deref().unwrap_or(&field.label);
        rows = rows.push(
            row![
                text(&field.label)
                    .size(11.0)
                    .font(FONT_MEDIUM)
                    .color(faded(rgb(0xc8c4bf), alpha))
                    .width(Length::FillPortion(2)),
                text_input(placeholder, &field.value)
                    .on_input(move |v| Message::ClientCustomFieldChanged(def_id, v))
                    .font(FONT)
                    .size(11.5)
                    .padding([6, 10])
                    .width(Length::FillPortion(3))
                    .style(form_input_style(alpha)),
            ]
            .spacing(10.0)
            .align_y(Vertical::Center),
        );
    }

    container(rows)
        .padding([10, 12])
        .width(Length::Fill)
        .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 10.0, alpha))
        .into()
}

fn client_attachments_section(
    c: &Clients,
    client_id: Option<i64>,
    alpha: f32,
) -> Element<'_, Message> {
    let Some(cid) = client_id else {
        return space().height(0.0).into();
    };
    crate::components::controls::entity_attachments_section(
        &c.attachments,
        c.attachment_busy,
        Message::ClientUploadAttachmentPick(cid),
        move |att_id| Message::ClientDeleteAttachment(cid, att_id),
        alpha,
    )
}

fn client_revisions_section(
    c: &Clients,
    client_id: Option<i64>,
    alpha: f32,
) -> Element<'_, Message> {
    if c.revisions.is_empty() {
        return space().height(0.0).into();
    }
    let Some(cid) = client_id else {
        return space().height(0.0).into();
    };

    let mut rows = column![
        row![
            text("clients.revisions_title")
                .size(11.5)
                .font(FONT_SEMIBOLD)
                .color(faded(rgb(0xf0ece8), alpha)),
            help_icon("help.card.revisions", alpha),
        ]
        .spacing(6.0)
        .align_y(Vertical::Center),
    ]
    .spacing(6.0)
    .width(Length::Fill);

    for (idx, rev) in c.revisions.iter().take(8).enumerate() {
        let detail = format!(
            "{} · {} {}",
            rev.name,
            rev.country.as_deref().unwrap_or(""),
            rev.email.as_deref().unwrap_or("")
        );
        let mut diffs: Vec<String> = Vec::new();
        if let Some(prev) = c.revisions.get(idx + 1) {
            if prev.name != rev.name {
                diffs.push(format!("{} → {}", prev.name, rev.name));
            }
            if prev.email != rev.email {
                diffs.push(format!(
                    "{} → {}",
                    prev.email.as_deref().unwrap_or("—"),
                    rev.email.as_deref().unwrap_or("—")
                ));
            }
            if prev.phone != rev.phone {
                diffs.push(format!(
                    "{} → {}",
                    prev.phone.as_deref().unwrap_or("—"),
                    rev.phone.as_deref().unwrap_or("—")
                ));
            }
            if prev.vat_id != rev.vat_id {
                diffs.push(format!(
                    "VAT: {} → {}",
                    prev.vat_id.as_deref().unwrap_or("—"),
                    rev.vat_id.as_deref().unwrap_or("—")
                ));
            }
        }
        rows = rows.push(crate::components::controls::revision_entry_row(
            rev.revision,
            &rev.timestamp,
            detail.trim().to_string(),
            &diffs,
            Some(Message::ClientRestoreRevision(cid, rev.revision)),
            c.restoring_revision,
            alpha,
        ));
    }

    container(rows)
        .padding([10, 12])
        .width(Length::Fill)
        .style(bordered_surface_style(rgb(0x1f2226), rgb(0x2c2f33), 10.0, alpha))
        .into()
}
