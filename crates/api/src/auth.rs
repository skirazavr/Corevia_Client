use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::session::Session;
use reqwest::header::{ACCEPT, CONTENT_TYPE, RETRY_AFTER};
use reqwest::Method;
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize)]
struct LoginRequest<'a> {
    username: &'a str,
    password: &'a str,
}

#[derive(Debug, Clone)]
pub struct LoginLocked {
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChangePasswordRequest<'a> {
    current_password: &'a str,
    new_password: &'a str,
}

impl ApiClient {
    pub async fn login(&self, username: &str, password: &str) -> Result<Session> {
        if username.trim().is_empty() || password.is_empty() {
            return Err(anyhow!("{}", corevia_core::i18n::t("app.enter_username_and_password")));
        }

        let (header_name, header_value) = self.csrf_header().await?;
        let client = self.client()?;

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
                    }),
            )
            .await?;

        let status = response.status();

        if status.as_u16() == 401 {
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
