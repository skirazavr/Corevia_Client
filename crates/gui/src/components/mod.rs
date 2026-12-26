//! Reusable UI building blocks, layout helpers, and custom Iced widgets for Corevia Client.
//!
//! Organizes shared chrome (`title_bar`, `backdrop`), form and modal primitives
//! (`controls`, `crud_modal`, `crud_state`, `calendar`, `list_view`), styling
//! factories (`styles`), transition helpers (`animation`), and rich markdown
//! rendering (`markdown`).

/// Animation constructors and modal/content transition helpers.
pub mod animation;
/// Full-window dithered radial backdrop renderer.
pub mod backdrop;
/// Interactive month/year calendar grid picker and navigation macro.
pub mod calendar;
/// Core interactive widgets, custom canvas icons, search inputs, anchored dropdowns, and modals.
pub mod controls;
/// Shared detail-modal key/value rows, action footers, and overlay layer stackers.
pub mod crud_modal;
/// Declarative macros implementing common CRUD list, modal, and Escape-key state methods.
pub mod crud_state;
/// Single-pass GPU WGSL physical bloom shader for the festive top garland.
pub mod garland_bloom;
/// Native GPU Dual Kawase Blur backdrop widget for modal dialogs and frosted popovers.
pub mod kawase_blur;
/// Animated two-column masonry grid with direct drag-and-drop reordering.
pub mod masonry_drag;
/// Cursor-following GPU WGSL spotlight border sheen for interactive cards.
pub mod spotlight;
/// Pagination, filter pills, responsive card grids, and search/sort toolbars.
pub mod list_view;
/// Lightweight CommonMark/GFM-subset renderer with collapsible `<details>` and entity links.
pub mod markdown;
/// Animated Corevia fox mascot canvas (`FoxMascot`) and splash-screen wrapper.
pub mod mascot;
/// Non-blocking GPU-accelerated seasonal ambient particles and festive garland overlay.
pub mod season_overlay;
/// Single-pass GPU WGSL variable-radius progressive blur for scroll viewport edges.
pub mod scroll_blur;
/// Reusable Iced container, text-input, and dropdown style closures.
pub mod styles;
/// Custom frameless window title bar with app branding, notification/settings triggers, and OS controls.
pub mod title_bar;
/// Native document-style preview renderers for Word (DOCX), Excel (XLSX), and HTML email templates.
pub mod template_preview;
