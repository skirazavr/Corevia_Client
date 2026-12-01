//! Declarative macros implementing standard CRUD list, modal, and Escape-key state methods.
//!
//! Used by view state structs (such as `Products`, `Companies`, `Clients`, `Orders`)
//! that share identical field conventions for pagination, loading banners, create/detail/delete
//! animations, and dropdown dismissal.

/// Generates list lifecycle helpers (`bump_version`, `clear`, `begin_load`, `apply_loaded`,
/// `apply_error`) for a view state struct `$ty` holding `items: Vec<$entry>`.
macro_rules! impl_crud_list_lifecycle {
    ($ty:ty, $entry:ty) => {
        impl $ty {
            pub fn bump_version(&mut self) {
                self.data_version = self.data_version.wrapping_add(1);
            }

            pub fn clear(&mut self) {
                *self = Self::new();
            }

            pub fn begin_load(&mut self, now: std::time::Instant) {
                self.loading = true;
                self.error_message.clear();
                self.content_anim.go_mut(true, now);
            }

            pub fn apply_page(
                &mut self,
                page: corevia_core::pagination::PageResult<$entry>,
                now: std::time::Instant,
            ) {
                self.loading = false;
                self.error_message.clear();
                self.total_elements = page.total_elements;
                self.total_pages = page.total_pages.max(1);
                self.page = page.zero_based_page();
                self.items = page.content;
                self.bump_version();
                crate::components::animation::restart_content_anim(
                    &mut self.content_anim,
                    260,
                    now,
                );
            }

            pub fn apply_error(&mut self, message: String) {
                self.loading = false;
                self.error_message = message;
            }
        }
    };
}
pub(crate) use impl_crud_list_lifecycle;

/// Generates create/edit/delete modal helpers (`close_create`, `cancel_edit`,
/// `open_delete`, `close_delete`) on `$ty`.
macro_rules! impl_crud_edit_modals {
    ($ty:ty) => {
        impl $ty {
            pub fn close_create(&mut self, now: std::time::Instant) {
                self.create_open = false;
                self.create_error.clear();
                self.create_anim.go_mut(false, now);
            }

            pub fn cancel_edit(&mut self) {
                self.editing = false;
                self.edit_error.clear();
            }

            pub fn open_delete(&mut self, now: std::time::Instant) {
                crate::components::animation::open_delete_state(
                    self.selected.is_some(),
                    &mut self.delete_open,
                    &mut self.delete_busy,
                    &mut self.delete_anim,
                    now,
                );
            }

            pub fn close_delete(&mut self, now: std::time::Instant) {
                crate::components::animation::close_delete_state(
                    &mut self.delete_open,
                    &mut self.delete_anim,
                    now,
                );
            }
        }
    };
}
pub(crate) use impl_crud_edit_modals;

/// Generates standard detail/Escape/animation helpers (`close_detail`, `handle_escape`,
/// `modal_visible`, `animating`) on `$ty`.
///
/// `handle_escape` closes open overlays in strict z-order priority:
/// delete modal -> create modal -> detail modal -> filter/sort dropdowns.
macro_rules! impl_crud_standard_controls {
    ($ty:ty) => {
        impl $ty {
            pub fn close_detail(&mut self, now: std::time::Instant) {
                self.detail_open = false;
                self.delete_open = false;
                self.editing = false;
                self.edit_error.clear();
                self.detail_anim.go_mut(false, now);
                self.delete_anim.go_mut(false, now);
            }

            pub fn handle_escape(&mut self, now: std::time::Instant) -> bool {
                if self.delete_open {
                    self.close_delete(now);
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
                if self.field_dropdown_open || self.sort_dropdown_open {
                    self.field_dropdown_open = false;
                    self.sort_dropdown_open = false;
                    return true;
                }
                false
            }

            pub fn modal_visible(&self, now: std::time::Instant) -> bool {
                crate::components::animation::any_modal_visible(
                    &[
                        (self.create_open, &self.create_anim),
                        (self.detail_open, &self.detail_anim),
                        (self.delete_open, &self.delete_anim),
                    ],
                    now,
                )
            }

            pub fn animating(&self, now: std::time::Instant) -> bool {
                crate::components::animation::any_animating(
                    &[
                        &self.content_anim,
                        &self.create_anim,
                        &self.detail_anim,
                        &self.delete_anim,
                    ],
                    now,
                )
            }
        }
    };
}
pub(crate) use impl_crud_standard_controls;
