use crate::views::shell::Page;
use crate::components::controls::{
    action_button, page_scroll, confirm_modal, dropdown_menu, dropdown_option,
    dropdown_trigger, form_field, highlighted_chip, highlighted_owned, highlighted_text,
    interactive_card, modal_dialog, search_box, ButtonKind,
};
use crate::theme::{at, faded, label, rgb, rgba, FONT, FONT_BOLD, FONT_LIGHT};
use crate::Message;
use corevia_core::products::{
    filter_and_sort_products, format_product_price, unique_categories, ProductEntry,
    ProductFormInput, ProductSearchField, ProductSort,
};
use iced::alignment::Vertical;
use crate::i18n::text;
use iced::widget::{button, column, container, row, space};
use iced::{Animation, Background, Border, Element, Length, Padding, Size};
use std::time::Instant;

const PAGE_SIZE: usize = 12;

use crate::components::animation::modal_anim;

pub struct Products {
    pub items: Vec<ProductEntry>,
    pub loading: bool,
    pub error_message: String,
    pub search_text: String,
    pub search_field: ProductSearchField,
    pub sort: ProductSort,
    pub field_dropdown_open: bool,
    pub sort_dropdown_open: bool,
    pub page: usize,

    pub create_open: bool,
    create_anim: Animation<bool>,
    pub create_busy: bool,
    pub create_error: String,
    pub create_name: String,
    pub create_sku: String,
    pub create_price: String,
    pub create_currency: String,
    pub create_category: String,
    pub create_description: String,

    pub detail_open: bool,
    detail_anim: Animation<bool>,
    pub selected: Option<ProductEntry>,
    pub editing: bool,
    pub edit_busy: bool,
    pub edit_error: String,
    pub edit_name: String,
    pub edit_sku: String,
    pub edit_price: String,
    pub edit_currency: String,
    pub edit_category: String,
    pub edit_description: String,

    pub delete_open: bool,
    delete_anim: Animation<bool>,
    pub delete_busy: bool,

    content_anim: Animation<bool>,
    data_version: u64,
    filter_cache: std::cell::RefCell<ProductFilterCache>,
}

struct ProductFilterCache {
    version: u64,
    categories_version: u64,
    categories: Vec<String>,
    search: String,
    query_lower: String,
    field: ProductSearchField,
    sort: ProductSort,
    indices: Vec<usize>,
}

impl Default for ProductFilterCache {
    fn default() -> Self {
        Self {
            version: u64::MAX,
            categories_version: u64::MAX,
            categories: Vec::new(),
            search: String::new(),
            query_lower: String::new(),
            field: ProductSearchField::All,
            sort: ProductSort::NameAsc,
            indices: Vec::new(),
        }
    }
}

impl Products {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            loading: false,
            error_message: String::new(),
            search_text: String::new(),
            search_field: ProductSearchField::All,
            sort: ProductSort::NameAsc,
            field_dropdown_open: false,
            sort_dropdown_open: false,
            page: 0,

            create_open: false,
            create_anim: modal_anim(),
            create_busy: false,
            create_error: String::new(),
            create_name: String::new(),
            create_sku: String::new(),
            create_price: "0".to_string(),
            create_currency: "EUR".to_string(),
            create_category: String::new(),
            create_description: String::new(),

            detail_open: false,
            detail_anim: modal_anim(),
            selected: None,
            editing: false,
            edit_busy: false,
            edit_error: String::new(),
            edit_name: String::new(),
            edit_sku: String::new(),
            edit_price: String::new(),
            edit_currency: "EUR".to_string(),
            edit_category: String::new(),
            edit_description: String::new(),

            delete_open: false,
            delete_anim: modal_anim(),
            delete_busy: false,

            content_anim: crate::components::animation::content_anim(),
            data_version: 0,
            filter_cache: std::cell::RefCell::new(ProductFilterCache::default()),
        }
    }

    fn cached_categories(&self) -> Vec<String> {
        let mut cache = self.filter_cache.borrow_mut();
        if cache.categories_version != self.data_version {
            cache.categories = unique_categories(&self.items);
            cache.categories_version = self.data_version;
        }
        cache.categories.clone()
    }

    pub fn open_create(&mut self, now: Instant) {
        self.field_dropdown_open = false;
        self.sort_dropdown_open = false;
        self.create_name.clear();
        self.create_sku.clear();
        self.create_price = "0".to_string();
        self.create_currency = "EUR".to_string();
        self.create_category.clear();
        self.create_description.clear();
        self.create_error.clear();
        self.create_busy = false;
        self.create_open = true;
        self.create_anim.go_mut(true, now);
    }

    pub fn create_input(&self) -> ProductFormInput {
        ProductFormInput {
            name: self.create_name.clone(),
            sku: self.create_sku.clone(),
            default_price_raw: self.create_price.clone(),
            currency: self.create_currency.clone(),
            category: self.create_category.clone(),
            description: self.create_description.clone(),
        }
    }

    pub fn open_detail(&mut self, product: ProductEntry, now: Instant) {
        self.field_dropdown_open = false;
        self.sort_dropdown_open = false;
        self.selected = Some(product);
        self.editing = false;
        self.edit_busy = false;
        self.edit_error.clear();
        self.detail_open = true;
        self.detail_anim.go_mut(true, now);
    }

    pub fn start_edit(&mut self) {
        let Some(p) = self.selected.as_ref() else {
            return;
        };
        self.edit_name = p.name.clone();
        self.edit_sku = p.sku.clone();
        self.edit_price = format!("{:.2}", p.default_price);
        self.edit_currency = if p.currency.is_empty() {
            "EUR".to_string()
        } else {
            p.currency.clone()
        };
        self.edit_category = p.category.clone();
        self.edit_description = p.description.clone();
        self.edit_error.clear();
        self.edit_busy = false;
        self.editing = true;
    }

    pub fn edit_input(&self) -> ProductFormInput {
        ProductFormInput {
            name: self.edit_name.clone(),
            sku: self.edit_sku.clone(),
            default_price_raw: self.edit_price.clone(),
            currency: self.edit_currency.clone(),
            category: self.edit_category.clone(),
            description: self.edit_description.clone(),
        }
    }
}

crate::components::crud_state::impl_crud_list_lifecycle!(Products, ProductEntry);
crate::components::crud_state::impl_crud_edit_modals!(Products);
crate::components::crud_state::impl_crud_standard_controls!(Products);

fn truncate_preview(value: &str, max_chars: usize) -> String {
    let trimmed = value.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max_chars).collect();
        out.push_str("...");
        out
    }
}

fn product_card<'a>(
    product: &'a ProductEntry,
    query_lower: &str,
    active_field: ProductSearchField,
    alpha: f32,
) -> Element<'a, Message> {
    let hl_name = matches!(
        active_field,
        ProductSearchField::All | ProductSearchField::Name
    );
    let hl_sku = matches!(
        active_field,
        ProductSearchField::All | ProductSearchField::Sku
    );
    let hl_category = matches!(
        active_field,
        ProductSearchField::All | ProductSearchField::Category
    );
    let hl_desc = matches!(
        active_field,
        ProductSearchField::All | ProductSearchField::Description
    );

    let sku_display = if product.sku.is_empty() {
        "—"
    } else {
        product.sku.as_str()
    };

    let mut top_row: Vec<Element<'a, Message>> = vec![container(highlighted_text(
        &product.name,
        query_lower,
        hl_name,
        12.5,
        rgb(0xf5f2ee),
        alpha,
    ))
    .width(Length::Fill)
    .height(22.0)
    .align_y(Vertical::Center)
    .into()];

    if !product.category.is_empty() {
        top_row.push(highlighted_chip(
            &product.category,
            query_lower,
            hl_category,
            rgb(0x7fa8d1),
            alpha,
        ));
    }

    let sku_line = row![
        text("SKU")
            .font(FONT_LIGHT)
            .size(9.5)
            .color(faded(rgb(0x7d8286), alpha)),
        highlighted_text(sku_display, query_lower, hl_sku, 10.0, rgb(0xd97757), alpha),
    ]
    .spacing(6.0)
    .height(18.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let desc_preview = if product.description.trim().is_empty() {
        crate::i18n::t("common.no_description").to_string()
    } else {
        truncate_preview(&product.description, 110)
    };
    let desc_color = if product.description.trim().is_empty() {
        rgb(0x787c80)
    } else {
        rgb(0xa0a3a5)
    };

    let desc_el: Element<'a, Message> = if product.description.trim().is_empty() {
        text(desc_preview)
            .font(FONT)
            .size(10.0)
            .color(faded(desc_color, alpha))
            .width(Length::Fill)
            .into()
    } else {
        highlighted_owned(desc_preview, query_lower, hl_desc, 10.0, desc_color, alpha)
    };

    let unit_text = if product.unit.is_empty() {
        "pcs"
    } else {
        product.unit.as_str()
    };
    let currency_text = if product.currency.is_empty() {
        "EUR"
    } else {
        product.currency.as_str()
    };

    let footer_row = row![
        container(
            text(format_product_price(
                product.default_price,
                &product.currency,
            ))
            .font(FONT)
            .size(12.0)
            .color(faded(rgb(0xf5f2ee), alpha)),
        )
        .width(Length::Fill)
        .height(20.0)
        .align_y(Vertical::Center),
        text(format!("{unit_text} · {currency_text}"))
            .font(FONT_LIGHT)
            .size(10.0)
            .color(faded(rgb(0x898d91), alpha))
            .height(20.0)
            .align_y(Vertical::Center),
    ]
    .spacing(8.0)
    .height(20.0)
    .width(Length::Fill);

    let body = column![
        row(top_row)
            .spacing(8.0)
            .height(22.0)
            .align_y(Vertical::Center)
            .width(Length::Fill),
        sku_line,
        container(desc_el)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Vertical::Top),
        footer_row,
    ]
    .spacing(8.0)
    .width(Length::Fill)
    .height(Length::Fill);

    interactive_card(
        body,
        14.0,
        Some(156.0),
        false,
        Message::ProductOpenDetail(product.id.clone()),
        alpha,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    p: &'a Products,
    can_manage: bool,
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
    let compact = content_w < 960.0;
    let title_size = (ww * 0.032).clamp(20.0, 27.0);
    let body_alpha = alpha * p.content_anim.interpolate(0.0, 1.0, now);

    let (query_lower, total_items, total_pages, current_page, page_indices) = {
        let mut cache = p.filter_cache.borrow_mut();
        if cache.version != p.data_version
            || cache.search != p.search_text
            || cache.field != p.search_field
            || cache.sort != p.sort
        {
            let q = p.search_text.trim().to_lowercase();
            let base = p.items.as_ptr() as usize;
            let stride = size_of::<ProductEntry>();
            cache.indices = filter_and_sort_products(&p.items, &q, p.search_field, p.sort)
                .into_iter()
                .map(|entry| (entry as *const ProductEntry as usize - base) / stride)
                .collect();
            cache.query_lower = q;
            cache.search = p.search_text.clone();
            cache.field = p.search_field;
            cache.sort = p.sort;
            cache.version = p.data_version;
        }
        let total = cache.indices.len();
        let pages = total.div_ceil(PAGE_SIZE).max(1);
        let cur = p.page.min(pages - 1);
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
    let page_items: Vec<&ProductEntry> = page_indices.into_iter().map(|i| &p.items[i]).collect();

    let search = search_box(
        "products.search_products",
        &p.search_text,
        Message::ProductsSearchChanged,
        alpha,
    );

    let field_trigger = dropdown_menu(
        dropdown_trigger(
            p.search_field.label(),
            p.field_dropdown_open,
            Message::ProductsToggleFieldDropdown,
            alpha,
        ),
        p.field_dropdown_open,
        || {
            ProductSearchField::ALL
                .into_iter()
                .map(|field| {
                    dropdown_option(
                        field.short_label(),
                        p.search_field == field,
                        Message::ProductsFieldSelected(field),
                        alpha,
                    )
                })
                .collect()
        },
        240.0,
        alpha,
        Message::ProductsToggleFieldDropdown,
    );
    let sort_trigger = dropdown_menu(
        dropdown_trigger(
            p.sort.label(),
            p.sort_dropdown_open,
            Message::ProductsToggleSortDropdown,
            alpha,
        ),
        p.sort_dropdown_open,
        || {
            ProductSort::ALL
                .into_iter()
                .map(|sort| {
                    dropdown_option(
                        sort.label(),
                        p.sort == sort,
                        Message::ProductsSortSelected(sort),
                        alpha,
                    )
                })
                .collect()
        },
        220.0,
        alpha,
        Message::ProductsToggleSortDropdown,
    );

    let refresh_btn = action_button(
        "common.refresh",
        ButtonKind::Default,
        48.0,
        p.loading,
        Message::ProductsRefresh,
        alpha,
    );

    let toolbar = crate::components::list_view::search_sort_toolbar(
        compact,
        search,
        field_trigger,
        sort_trigger,
        182.0,
        refresh_btn,
        can_manage.then_some(("products.create_product_2", 156.0, Message::ProductOpenCreate)),
        alpha,
    );

    let mut scroll_items: Vec<Element<'a, Message>> = Vec::new();

    if can_manage {
        scroll_items.push(
            row![
                space().width(Length::Fill),
                container(action_button(
                    "import.button",
                    ButtonKind::Default,
                    34.0,
                    p.loading,
                    Message::ImportProductsPick,
                    alpha,
                ))
                .width(154.0),
            ]
            .width(Length::Fill)
            .into(),
        );
    }

    if !p.error_message.is_empty() {
        scroll_items.push(crate::components::list_view::error_line(
            p.error_message.as_str(),
            alpha,
        ));
    }

    if p.loading && p.items.is_empty() {
        scroll_items.push(
            crate::components::list_view::loading_state_card("products.loading_products", alpha),
        );
    } else if total_items == 0 && !p.loading {
        scroll_items.push(
            crate::components::list_view::empty_state_card("common.no_products_found", "products.no_matching_products", body_alpha),
        );
    } else {
        let cols = if content_w >= 1120.0 {
            3
        } else if content_w >= 720.0 {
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
            Message::ProductsPageSelected,
            body_alpha,
            |product| product_card(product, &query_lower, p.search_field, body_alpha),
        ));
    }

    let scroll_extra = 11.0_f32.min(page_padding);
    let scroll_body = page_scroll(Page::Products, 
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
                    container(label("common.products", title_size, faded(rgb(0xf0ece8), alpha)).font(FONT_BOLD))
                        .width(Length::Fill)
                        .height(38.0),
                    container(
                        label(
                            "products.catalog_of_products_services_prices_and_specs",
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

fn category_suggestions<'a>(
    categories: Vec<String>,
    current: &str,
    make_msg: fn(String) -> Message,
    alpha: f32,
) -> Option<Element<'a, Message>> {
    if categories.is_empty() {
        return None;
    }

    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    for chunk in categories.chunks(4) {
        let mut pills: Vec<Element<'a, Message>> = Vec::new();
        for cat in chunk {
            let selected = current.trim().eq_ignore_ascii_case(cat);
            let cat_owned = cat.clone();
            pills.push(
                button(
                    text(cat.clone())
                        .font(FONT)
                        .size(10.0)
                        .color(faded(
                            if selected {
                                rgb(0xf2dcd3)
                            } else {
                                rgb(0xb0aaa6)
                            },
                            alpha,
                        )),
                )
                .padding(Padding {
                    top: 5.0,
                    bottom: 5.0,
                    left: 10.0,
                    right: 10.0,
                })
                .on_press(make_msg(cat_owned))
                .style(move |_, status| {
                    let hovered =
                        matches!(status, button::Status::Hovered | button::Status::Pressed);
                    button::Style {
                        background: Some(Background::Color(faded(
                            if selected {
                                rgb(0x30231f)
                            } else if hovered {
                                rgb(0x2c2f33)
                            } else {
                                rgb(0x212428)
                            },
                            alpha,
                        ))),
                        border: Border {
                            color: faded(
                                if selected {
                                    rgb(0x76503f)
                                } else if hovered {
                                    rgba(0xffffff30)
                                } else {
                                    rgba(0xffffff18)
                                },
                                alpha,
                            ),
                            width: 1.0,
                            radius: 999.0.into(),
                        },
                        ..button::Style::default()
                    }
                })
                .into(),
            );
        }
        rows.push(row(pills).spacing(6.0).width(Length::Fill).into());
    }

    Some(
        column![
            text("products.existing_categories")
                .font(FONT_LIGHT)
                .size(9.0)
                .color(faded(rgb(0x7d8286), alpha)),
            column(rows).spacing(6.0).width(Length::Fill),
        ]
        .spacing(6.0)
        .width(Length::Fill)
        .into(),
    )
}

fn detail_field(caption: &str, value: String, alpha: f32) -> Element<'_, Message> {
    crate::components::crud_modal::detail_field_with_fallback(caption, &value, "—", alpha)
}

fn create_modal<'a>(
    p: &'a Products,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let progress = p.create_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let mut form_items: Vec<Element<'a, Message>> = vec![
        form_field(
            "common.name_2",
            "products.product_or_service_name",
            &p.create_name,
            false,
            Message::ProductCreateNameChanged,
            alpha,
        ),
        row![
            container(form_field(
                "SKU",
                "products.automatic",
                &p.create_sku,
                false,
                Message::ProductCreateSkuChanged,
                alpha,
            ))
            .width(Length::FillPortion(2)),
            container(form_field(
                "products.price",
                "0.00",
                &p.create_price,
                false,
                Message::ProductCreatePriceChanged,
                alpha,
            ))
            .width(Length::FillPortion(2)),
            container(form_field(
                "products.currency_2",
                "EUR",
                &p.create_currency,
                false,
                Message::ProductCreateCurrencyChanged,
                alpha,
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into(),
        form_field(
            "products.category",
            "products.e_g_electronics",
            &p.create_category,
            false,
            Message::ProductCreateCategoryChanged,
            alpha,
        ),
    ];

    if let Some(pills) = category_suggestions(
        p.cached_categories(),
        &p.create_category,
        Message::ProductCreateCategoryChanged,
        alpha,
    ) {
        form_items.push(pills);
    }

    form_items.push(form_field(
        "common.description",
        "products.product_or_service_description",
        &p.create_description,
        false,
        Message::ProductCreateDescriptionChanged,
        alpha,
    ));

    let body: Element<'a, Message> = column(form_items).spacing(12.0).width(Length::Fill).into();

    let footer = row![
        container(action_button(
            "common.cancel",
            ButtonKind::Default,
            44.0,
            p.create_busy,
            Message::ProductCloseCreate,
            alpha,
        ))
        .width(Length::FillPortion(1)),
        container(action_button(
            if p.create_busy {
                "common.creating"
            } else {
                "products.create_product_2"
            },
            ButtonKind::Primary,
            44.0,
            p.create_busy,
            Message::ProductCreateSubmit,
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
        640.0,
        700.0,
        progress,
        shell_alpha,
        "products.create_product",
        Some(crate::i18n::t("products.add_a_new_product_to_the_catalog").to_string()),
        None,
        body,
        Some(p.create_error.as_str()),
        footer,
        Message::ProductCloseCreate,
        Message::Noop,
    )
}

fn detail_modal<'a>(
    p: &'a Products,
    can_manage: bool,
    can_delete: bool,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let progress = p.detail_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;
    if alpha <= 0.001 {
        return space().into();
    }

    let Some(product) = p.selected.as_ref() else {
        return space().into();
    };

    let body_content: Element<'a, Message> = if p.editing {
        let mut items: Vec<Element<'a, Message>> = vec![
            form_field(
                "common.name_2",
                "products.product_or_service_name",
                &p.edit_name,
                false,
                Message::ProductEditNameChanged,
                alpha,
            ),
            row![
                container(form_field(
                    "SKU",
                    "products.product_sku",
                    &p.edit_sku,
                    false,
                    Message::ProductEditSkuChanged,
                    alpha,
                ))
                .width(Length::FillPortion(2)),
                container(form_field(
                    "products.price",
                    "0.00",
                    &p.edit_price,
                    false,
                    Message::ProductEditPriceChanged,
                    alpha,
                ))
                .width(Length::FillPortion(2)),
                container(form_field(
                    "products.currency_2",
                    "EUR",
                    &p.edit_currency,
                    false,
                    Message::ProductEditCurrencyChanged,
                    alpha,
                ))
                .width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .width(Length::Fill)
            .into(),
            form_field(
                "products.category",
                "products.e_g_electronics",
                &p.edit_category,
                false,
                Message::ProductEditCategoryChanged,
                alpha,
            ),
        ];

        if let Some(pills) = category_suggestions(
            p.cached_categories(),
            &p.edit_category,
            Message::ProductEditCategoryChanged,
            alpha,
        ) {
            items.push(pills);
        }

        items.push(form_field(
            "common.description",
            "products.product_or_service_description",
            &p.edit_description,
            false,
            Message::ProductEditDescriptionChanged,
            alpha,
        ));

        column(items).spacing(12.0).width(Length::Fill).into()
    } else {
        let show_or_dash = |s: &str| {
            if s.trim().is_empty() {
                "—".to_string()
            } else {
                s.to_string()
            }
        };

        column![
            detail_field("common.name", show_or_dash(&product.name), alpha),
            row![
                container(detail_field("SKU", show_or_dash(&product.sku), alpha))
                    .width(Length::FillPortion(1)),
                container(detail_field(
                    "products.default_price",
                    format_product_price(product.default_price, &product.currency),
                    alpha,
                ))
                .width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .width(Length::Fill),
            row![
                container(detail_field(
                    "products.unit",
                    show_or_dash(&product.unit),
                    alpha,
                ))
                .width(Length::FillPortion(1)),
                container(detail_field("products.currency", show_or_dash(&product.currency), alpha))
                    .width(Length::FillPortion(1)),
                container(detail_field(
                    "products.category",
                    show_or_dash(&product.category),
                    alpha,
                ))
                .width(Length::FillPortion(1)),
            ]
            .spacing(10.0)
            .width(Length::Fill),
            detail_field("common.description", show_or_dash(&product.description), alpha),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .into()
    };

    let body = body_content;

    let actions = crate::components::crud_modal::DetailFooterActions::new(
        Message::ProductCancelEdit,
        Message::ProductSaveEdit,
        Message::ProductOpenDelete,
        Message::ProductStartEdit,
        Message::ProductCloseDetail,
    );
    let footer = crate::components::crud_modal::detail_modal_footer(
        p.editing, p.edit_busy, can_manage, can_delete, None, actions, alpha,
    );

    modal_dialog(
        size,
        660.0,
        700.0,
        progress,
        shell_alpha,
        "products.product_details",
        Some(
            if p.editing {
                "products.edit_product_details"
            } else {
                "products.view_and_edit_product_details"
            }
            .to_string(),
        ),
        None,
        body,
        if p.editing {
            Some(p.edit_error.as_str())
        } else {
            None
        },
        footer,
        Message::ProductCloseDetail,
        Message::Noop,
    )
}

fn delete_modal(
    p: &Products,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'_, Message> {
    let progress = p.delete_anim.interpolate(0.0, 1.0, now);
    let name = p
        .selected
        .as_ref()
        .map(|item| item.name.as_str())
        .unwrap_or("products.product");

    confirm_modal(
        size,
        progress,
        shell_alpha,
        "products.delete_product",
        None,
        format!("{} «{name}» {}", crate::i18n::t("products.product"), crate::i18n::t("common.will_be_permanently_deleted")),
        if p.delete_busy {
            "common.deleting"
        } else {
            "common.delete"
        },
        ButtonKind::Danger,
        p.delete_busy,
        Message::ProductCloseDelete,
        Message::ProductConfirmDelete,
        Message::Noop,
    )
}

pub fn modal_view<'a>(
    p: &'a Products,
    can_manage: bool,
    can_delete: bool,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let mut layers: Vec<Element<'a, Message>> = Vec::new();

    if p.create_open || p.create_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(create_modal(p, size, now, shell_alpha));
    }

    if p.detail_open || p.detail_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(detail_modal(p, can_manage, can_delete, size, now, shell_alpha));
    }

    if p.delete_open || p.delete_anim.interpolate(0.0, 1.0, now) > 0.001 {
        layers.push(delete_modal(p, size, now, shell_alpha));
    }

    crate::components::crud_modal::modal_layers(layers)
}
