//! Initial server setup wizard endpoints on `ApiClient`.
//!
//! Handles pre-login instance initialization before any normal user session exists:
//! 1. Checking whether initial setup is still required (`check_setup_status`).
//! 2. Creating the first administrator account (`setup_create_administrator`).
//! 3. Configuring initial background-task schedules and establishing the initial authenticated
//!    `Session` (`setup_complete_schedules`).
//!
//! Unlike standard authenticated mutations, the `POST` setup endpoints acquire a CSRF token
//! explicitly via `csrf_header()` and map non-success responses into `SetupApiError` via
//! `corevia_core::setup::parse_setup_error` so field/step error codes reach the wizard UI intact.

use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::session::Session;
use corevia_core::setup::{
    build_setup_admin_payload, build_setup_schedule_payload, parse_setup_error, parse_setup_status,
    SetupAdminInput, SetupApiError, SetupScheduleInput, SetupStatus,
};
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use serde_json::Value;

impl ApiClient {
    /// Queries `GET /api/setup/status` to determine whether the server still requires initial setup.
    ///
    /// Maps transport errors, non-2xx HTTP status codes, and malformed JSON bodies to localized
    /// `setup.*` error messages before parsing `SetupStatus`.
    pub async fn check_setup_status(&self) -> Result<SetupStatus> {
        let client = self.client()?;
        let response = client
            .get(format!("{}/api/setup/status", self.base_url))
            .header(ACCEPT, "application/json")
            .send()
            .await
            .map_err(|_| {
                anyhow!("{}", corevia_core::i18n::t("setup.server_unavailable_check_your_connection_and_try"))
            })?;

        if !response.status().is_success() {
            return Err(anyhow!(
                "{}", corevia_core::i18n::tf("setup.failed_to_check_setup_status_http", &[&response.status().to_string()])
            ));
        }

        let value: Value = response
            .json()
            .await
            .map_err(|_| anyhow!("{}", corevia_core::i18n::t("setup.server_returned_an_invalid_response_while_checki")))?;

        parse_setup_status(&value).map_err(|msg| anyhow!("{msg}"))
    }

    /// Creates the initial administrator account (`POST /api/setup/administrator`).
    ///
    /// Validates `input` with `build_setup_admin_payload` (returning `SetupApiError` with code
    /// `"VALIDATION_FAILED"` on client-side validation failure), attaches a CSRF header, and on
    /// success returns the created administrator username from the JSON body (falling back to the
    /// trimmed `input.username`).
    pub async fn setup_create_administrator(
        &self,
        input: &SetupAdminInput,
    ) -> std::result::Result<String, SetupApiError> {
        let payload = build_setup_admin_payload(input)
            .map_err(|msg| SetupApiError::new("VALIDATION_FAILED", msg))?;

        let (header_name, header_value) = self
            .csrf_header()
            .await
            .map_err(|e| SetupApiError::new("", e.to_string()))?;

        let client = self
            .client()
            .map_err(|e| SetupApiError::new("", e.to_string()))?;

        let response = client
            .post(format!("{}/api/setup/administrator", self.base_url))
            .header(ACCEPT, "application/json")
            .header(CONTENT_TYPE, "application/json")
            .header(header_name, header_value)
            .json(&payload)
            .send()
            .await
            .map_err(|_| {
                SetupApiError::new(
                    "",
                    corevia_core::i18n::t("setup.server_unavailable_check_your_connection_and_try"),
                )
            })?;

        let status = response.status();
        let body = response.text().await.unwrap_or_default();

        if !status.is_success() {
            return Err(parse_setup_error(&body));
        }

        let username = serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|v| v.get("username").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_else(|| input.username.trim().to_string());

        Ok(username)
    }

    /// Saves initial background-task schedules and completes setup (`POST /api/setup/schedules`).
    ///
    /// Validates `input` with `build_setup_schedule_payload` (`"VALIDATION_FAILED"` on failure),
    /// attaches a CSRF header, and parses the returned user JSON into an active `Session`.
    pub async fn setup_complete_schedules(
        &self,
        input: &SetupScheduleInput,
    ) -> std::result::Result<Session, SetupApiError> {
        let payload = build_setup_schedule_payload(input)
            .map_err(|msg| SetupApiError::new("VALIDATION_FAILED", msg))?;

        let (header_name, header_value) = self
            .csrf_header()
            .await
            .map_err(|e| SetupApiError::new("", e.to_string()))?;

        let client = self
            .client()
            .map_err(|e| SetupApiError::new("", e.to_string()))?;

        let response = client
            .post(format!("{}/api/setup/schedules", self.base_url))
            .header(ACCEPT, "application/json")
            .header(CONTENT_TYPE, "application/json")
            .header(header_name, header_value)
            .json(&payload)
            .send()
            .await
            .map_err(|_| {
                SetupApiError::new(
                    "",
                    corevia_core::i18n::t("setup.server_unavailable_check_your_connection_and_try"),
                )
            })?;

        let status = response.status();
        let body = response.text().await.unwrap_or_default();

        if !status.is_success() {
            return Err(parse_setup_error(&body));
        }

        let user_json: Value = serde_json::from_str(&body)
            .map_err(|_| SetupApiError::new("", corevia_core::i18n::t("setup.server_returned_an_invalid_response")))?;

        Ok(Session::from_user_json(&user_json))
    }
}
