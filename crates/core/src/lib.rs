//! Core domain models, validation, localization, security, and local persistence for Corevia Client.
//!
//! `corevia-core` is the UI-agnostic foundation crate shared by the API layer (`corevia-api`) and
//! the Iced desktop application (`corevia-gui`). It holds:
//! - JSON response parsers and request payload builders for every Corevia CRM domain,
//! - Client-side filtering, sorting, formatting, and localized error translation helpers,
//! - Cross-platform OS-native credential storage (`credentials`) and atomic user settings (`settings`),
//! - Dynamic/embedded `i18n` loading with constant-time SHA-256 verification (`i18n`), and
//! - Buffered rotating file logging and crash report generation (`logging`).
//!
//! All modules in this crate are strictly independent of Iced widgets and HTTP transport details.

/// AI assistant status, session history, admin oversight models, and error/tool localization.
pub mod ai;
/// Runtime loader for external binary assets (`assets.cdf`).
pub mod assets;
/// Audit log entry model and localized entity/action formatters.
pub mod audit;
/// Avatar image validation, circular RGBA masking, and upload size optimization.
pub mod avatar;
/// OS-native biometric verification (Windows Hello / Touch ID / Linux).
pub mod biometrics;
/// Native Windows WebAuthn / FIDO2 (`webauthn.dll`) passkey and hardware security key support.
pub mod webauthn;
/// Local JSON reference cache for instant warm-start and offline read-only fallback.
pub mod cache;
/// Internal team chat peers, summaries, messages, and WebSocket event models.
pub mod chat;
/// Client directory models, search/sort helpers, agreement builders, and validation.
pub mod clients;
/// Seller company profiles, bank details, search/sort helpers, and payload validation.
pub mod companies;
/// Cross-platform OS-native encrypted storage for remembered login credentials.
pub mod credentials;
/// Native OS-backed persistence for the draggable Dashboard widget layout.
pub mod dashboard_layout;
/// CRM document registry models, timestamp formatting, and filtering helpers.
pub mod documents;
/// Shared SHA-256 verified Corevia Data File (`.cdf`) compressed archive loader.
pub(crate) mod cdf;
/// Flexibility domain models: colored tags, custom fields, 30-day recycle bin, and AI client summary.
pub mod flexibility;
/// Growth CRM domain models for leads, commercial quotes, API keys, webhooks, and imports.
pub mod growth;
/// Runtime localization loader (`EN` / `RU` / `BE`), integrity verification, and pluralization.
pub mod i18n;
/// Lenient `serde_json::Value` field extraction helpers for heterogeneous backend payloads.
pub mod json_util;
/// Buffered rotating file logger, console ANSI formatter, and panic crash-report hook.
pub mod logging;
/// SMTP mail settings, email delivery logs, and public client portal link models.
pub mod mail;
/// In-app notification models, page metadata, and presence localization.
pub mod notifications;
/// Offline-first FIFO mutation outbox queue for disconnected CRM edits.
pub mod offline_queue;
/// Sales order / deal models, line-item math, filtering, and status transitions.
pub mod orders;
/// Generic server-side pagination response DTO (`PageResult<T>`).
pub mod pagination;
/// Invoice receivables, payments, advance balances, and financial formatting helpers.
pub mod payments;
/// Platform administration, system diagnostics, and server configuration models.
pub mod platform;
/// Product catalog models, pricing/VAT helpers, and search/sort logic.
pub mod products;
/// Periodic financial and operational report models and export helpers.
pub mod reports;
/// Background scheduler job status and cron configuration models.
pub mod scheduler;
/// Global cross-entity search query and result models.
pub mod search;
/// Calendar-aware seasonal themes and runtime seasonal state.
pub mod season;
/// Runtime loader for the external theme palette (`theme.dll` / `.so` / `.dylib`).
pub mod theme_palette;
/// Active session management, security posture, and password validation helpers.
pub mod security;
/// Authenticated user session state and role/permission helpers.
pub mod session;
/// Persistent client configuration (`settings.json`), theme mode, and app data directories.
pub mod settings;
/// Initial CRM bootstrap/setup wizard validation and payload builders.
pub mod setup;
/// Task management models, Kanban status transitions, comments, and filtering.
pub mod tasks;
/// User account administration models, role localization, and validation.
pub mod users;
