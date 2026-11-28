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
