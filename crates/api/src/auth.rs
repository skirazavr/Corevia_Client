//! Authentication and account credential endpoints on `ApiClient`.
//!
//! Handles CSRF-protected login (`POST /api/auth/login`), logout
//! (`POST /api/auth/logout`), and password changes (`PUT /api/account/password`),
//! translating HTTP status codes (including `429` lockouts via `LoginLocked`)
//! into localized user-facing error messages.

use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::session::Session;
use reqwest::header::{ACCEPT, CONTENT_TYPE, RETRY_AFTER};
use reqwest::Method;
use serde::Serialize;
use serde_json::Value;

/// Request body serialized for `POST /api/auth/login`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LoginRequest<'a> {
    username: &'a str,
    password: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    totp_code: Option<&'a str>,
}

/// Error returned when credentials succeeded but the user must supply a 2FA TOTP or recovery code.
#[derive(Debug, Clone)]
pub struct MfaRequired;

impl std::fmt::Display for MfaRequired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", corevia_core::i18n::t("auth.mfa_required"))
    }
}

impl std::error::Error for MfaRequired {}

/// Error returned when login is rate-limited or temporarily locked (`HTTP 429`).
///
/// Implements `std::fmt::Display` using the localized lockout message and
/// optionally carries the server's `Retry-After` duration in seconds so the UI
/// can display a countdown.
#[derive(Debug, Clone)]
pub struct LoginLocked {
    /// Optional positive number of seconds from the HTTP `Retry-After` header.
    pub retry_after_secs: Option<u64>,
}

impl std::fmt::Display for LoginLocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            corevia_core::i18n::t("auth.too_many_failed_login_attempts_please_wait_and_t")
        )
    }
}

impl std::error::Error for LoginLocked {}

/// Camel-case request body serialized for `PUT /api/account/password`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChangePasswordRequest<'a> {
    current_password: &'a str,
    new_password: &'a str,
}

impl ApiClient {
    /// Authenticates a user via `POST /api/auth/login` and returns a `Session`.
    ///
    /// Validates locally that the trimmed `username` and `password` are non-empty,
    /// obtains a CSRF token, and inspects response codes before parsing JSON:
    /// - `401` returns an invalid-credentials error.
    /// - `403` returns an expired-CSRF / access-denied error.
    /// - `429` parses a positive integer `Retry-After` header (if present) and
    ///   returns `LoginLocked` wrapped in `anyhow::Error`.
    /// - Non-`application/json` 2xx responses are rejected as invalid login responses.
    pub async fn login(&self, username: &str, password: &str) -> Result<Session> {
        self.login_with_mfa(username, password, None).await
    }

    /// Authenticates a user via `POST /api/auth/login` with an optional 2FA TOTP/recovery code.
    pub async fn login_with_mfa(
        &self,
        username: &str,
        password: &str,
        totp_code: Option<&str>,
    ) -> Result<Session> {
        if username.trim().is_empty() || password.is_empty() {
            return Err(anyhow!("{}", corevia_core::i18n::t("app.enter_username_and_password")));
        }

        let (header_name, header_value) = self.csrf_header().await?;
        let client = self.client()?;

        let code = totp_code.map(str::trim).filter(|s| !s.is_empty());
        let response = self
            .dispatch(
                client
                    .post(format!("{}/api/auth/login", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(CONTENT_TYPE, "application/json")
                    .header(header_name, header_value)
                    .json(&LoginRequest {
                        username: username.trim(),
                        password,
                        totp_code: code,
                    }),
            )
            .await?;

        let status = response.status();

        if status.as_u16() == 401 {
            let body = response.text().await.unwrap_or_default();
            if serde_json::from_str::<Value>(&body)
                .ok()
                .and_then(|v| v.get("mfaRequired").and_then(Value::as_bool))
                .unwrap_or(false)
            {
                return Err(anyhow::Error::new(MfaRequired));
            }
            return Err(anyhow!("{}", corevia_core::i18n::t("auth.invalid_username_or_password")));
        }

        if status.as_u16() == 403 {
            return Err(anyhow!(
                corevia_core::i18n::t("auth.access_denied_the_csrf_token_may_have_expired_pl")
            ));
        }

        if status.as_u16() == 429 {
            let retry_after_secs = response
                .headers()
                .get(RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.trim().parse::<u64>().ok())
                .filter(|&seconds| seconds > 0);

            return Err(anyhow::Error::new(LoginLocked { retry_after_secs }));
        }

        if !status.is_success() {
            return Err(anyhow!("{}", corevia_core::i18n::tf("auth.sign_in_failed_http", &[&status.to_string()])));
        }

        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("");

        if !content_type.contains("application/json") {
            return Err(anyhow!("{}", corevia_core::i18n::t("auth.server_returned_non_json_response_on_sign_in")));
        }

        let user_json = response.json::<Value>().await?;
        Ok(Session::from_user_json(&user_json))
    }

    /// Terminates the active server session via `POST /api/auth/logout`.
    ///
    /// Attaches a fresh CSRF header; on a 2xx response, resets the client's
    /// local cookie jar via `drop_cookies` so subsequent requests start clean.
    pub async fn logout(&self) -> Result<()> {
        let (header_name, header_value) = self.csrf_header().await?;
        let client = self.client()?;

        let response = self
            .dispatch(
                client
                    .post(format!("{}/api/auth/logout", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(header_name, header_value),
            )
            .await?;

        let status = response.status();

        if !status.is_success() {
            return Err(anyhow!("{}", corevia_core::i18n::tf("auth.failed_to_end_session_http", &[&status.to_string()])));
        }

        self.drop_cookies();

        Ok(())
    }

    /// Changes the authenticated user's password via `PUT /api/account/password`.
    ///
    /// Enforces client-side invariants before issuing the request: `new_password`
    /// must contain between 8 and 128 Unicode scalar values (`chars().count()`)
    /// and must differ from `current_password`.
    pub async fn change_password(
        &self,
        current_password: &str,
        new_password: &str,
    ) -> Result<()> {
        if new_password.chars().count() < 8 {
            return Err(anyhow!(
                corevia_core::i18n::t("auth.new_password_must_be_at_least_8_characters")
            ));
        }

        if new_password.chars().count() > 128 {
            return Err(anyhow!(
                corevia_core::i18n::t("auth.new_password_cannot_exceed_128_characters")
            ));
        }

        if current_password == new_password {
            return Err(anyhow!(
                corevia_core::i18n::t("common.new_password_must_differ_from_the_current_passwo")
            ));
        }

        self.send_authenticated(
            Method::PUT,
            "/api/account/password",
            Some(serde_json::to_value(ChangePasswordRequest {
                current_password,
                new_password,
            })?),
        )
        .await?;

        Ok(())
    }
}
