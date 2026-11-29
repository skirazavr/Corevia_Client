//! Top-level UI views, pages, and modal overlays for the Corevia desktop GUI.
//!
//! Each submodule owns a self-contained view state struct, modal animation
//! lifecycle, and Iced `view` / `modal_view` rendering functions coordinated by
//! `crate::App` in `main.rs`. Views remain decoupled from networking and
//! dispatch user actions via `crate::Message`.

/// AI CRM assistant chat view, session history, and admin oversight modals.
pub mod ai_chat;
/// Chronological financial and entity audit log view.
pub mod audit;
/// Encrypted team direct and group messaging view.
pub mod chats;
/// Client directory, details, agreements, and 360-timeline entry view.
pub mod clients;
/// Global `Ctrl+K` quick search palette and client 360 timeline modal.
pub mod command_palette;
/// Legal entities and banking details directory view.
pub mod companies;
/// Colored tags, dynamic custom fields, and 30-day recycle bin administration view.
pub mod customization;
/// Central archive of client agreements, proforma invoices, and final invoices.
pub mod documents;
/// Sales leads pipeline KPIs, filtering, and conversion view.
pub mod leads;
/// Authentication screen with animated [`FoxMascot`](login) canvas and rate-limit lockout.
pub mod login;
/// Notification bell popover panel and floating auto-dismiss toast stack.
pub mod notifications;
/// Deals (orders) list, multi-step deal creator, line-item editor, and invoice modals.
pub mod orders;
/// Payments tracking and recording view.
pub mod payments;
/// Product catalog CRUD view.
pub mod products;
/// User profile, password update, and avatar management view.
pub mod profile;
/// Commercial quotes builder and status workflow view.
pub mod quotes;
/// Financial and operational analytics reports view.
pub mod reports;
/// Automated report/task scheduler view.
pub mod scheduler;
/// Application settings, theme, language, and AI configuration view.
pub mod settings;
/// Initial server connection and setup wizard view.
pub mod setup;
/// Authenticated application shell, navigation sidebar, and notice banner.
pub mod shell;
/// Startup splash screen with integrity check and boot progress animation.
pub mod splash;
/// Task management, calendar, and assignment view.
pub mod tasks;
/// User administration and role permissions view.
pub mod users;
/// Outbound webhook subscriptions and delivery logs view.
pub mod webhooks;
