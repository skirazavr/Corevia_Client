//! Backend HTTP, GraphQL, SSE, and WebSocket API client crate (`corevia-api`).
//!
//! All endpoint methods live as `impl ApiClient` blocks split by domain
//! across private submodules, keeping `ApiClient` as the single stateful
//! session and transport entry point re-exported at the crate root alongside
//! session, realtime, authentication-lockout, and updater types.

mod ai;
mod audit;
mod auth;
mod avatar;
mod chat;
mod client;
mod clients;
mod companies;
mod documents;
mod flexibility;
mod growth;
mod mail;
mod notifications;
mod orders;
mod payments;
mod platform;
mod products;
mod proprietary;
mod reports;
mod scheduler;
mod setup;
mod tasks;
mod updater;
mod users;

pub use auth::LoginLocked;
pub use auth::MfaRequired;
pub use client::{default_base_url, ApiClient, SessionEvent, SessionSubscription};
pub use notifications::{RealtimePageSender, RealtimeSubscription};
pub use updater::{launch_self_update_installer, UpdateInfo};

/// Sleeps asynchronously for `ms` milliseconds on the Tokio runtime.
pub async fn sleep_ms(ms: u64) {
    tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
}
