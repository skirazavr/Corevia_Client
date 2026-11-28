//! User avatar upload, deletion, and RGBA decoding endpoints on `ApiClient`.
//!
//! Interacts with `/api/users/me/avatar` and `/api/users/{id}/avatar`, converting
//! downloaded image bytes into circular RGBA pixel buffers using
//! `corevia_core::avatar::decode_circular_avatar`.

use crate::client::{describe_http_error, ApiClient};
use anyhow::{anyhow, Result};
use corevia_core::avatar::{decode_circular_avatar, PendingAvatar};
use reqwest::header::ACCEPT;
use reqwest::Method;

impl ApiClient {
    /// Uploads a new avatar image for the current user via `PUT /api/users/me/avatar`.
    ///
    /// Packages `PendingAvatar` as a multipart `"file"` part with its filename
    /// and MIME type, attaches a CSRF header, and maps non-2xx responses through
    /// `describe_http_error`.
    pub async fn upload_avatar(&self, pending: PendingAvatar) -> Result<()> {
        let (header_name, header_value) = self.csrf_header().await?;
        let client = self.client()?;

        let part = reqwest::multipart::Part::bytes(pending.bytes)
            .file_name(pending.name.to_string())
            .mime_str(pending.mime)?;

        let form = reqwest::multipart::Form::new().part("file", part);

        let response = self
            .dispatch(
                client
                    .put(format!("{}/api/users/me/avatar", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(header_name, header_value)
                    .multipart(form),
            )
            .await?;

        let status = response.status();

        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(describe_http_error(status.as_u16(), &body));
        }

        Ok(())
    }

    /// Deletes the current user's custom avatar via `DELETE /api/users/me/avatar`.
    pub async fn delete_avatar(&self) -> Result<()> {
        self.send_authenticated(Method::DELETE, "/api/users/me/avatar", None)
            .await?;
        Ok(())
    }

    /// Fetches the current user's avatar from `GET /api/users/me/avatar` and
    /// decodes it into a circular RGBA byte buffer.
    ///
    /// Returns `Ok(None)` when the server responds with `404` or sets the
    /// `X-Avatar-Type: default` header, or when image decoding yields `None`.
    pub async fn get_my_avatar_rgba(&self) -> Result<Option<Vec<u8>>> {
        let client = self.client()?;

        let response = self
            .dispatch(client.get(format!("{}/api/users/me/avatar", self.base_url)))
            .await?;

        if response.status().as_u16() == 404 {
            return Ok(None);
        }

        if !response.status().is_success() {
            return Err(anyhow!(
                "{}", corevia_core::i18n::tf("avatar.failed_to_upload_avatar_http", &[&response.status().to_string()])
            ));
        }

        let is_default = response
            .headers()
            .get("X-Avatar-Type")
            .and_then(|value| value.to_str().ok())
            .map(|value| value == "default")
            .unwrap_or(false);

        if is_default {
            return Ok(None);
        }

        let bytes = response.bytes().await?;
        Ok(decode_circular_avatar(&bytes))
    }

    /// Fetches another user's avatar from `GET /api/users/{id}/avatar` and
    /// decodes it into a circular RGBA byte buffer.
    ///
    /// Returns `Ok(None)` when the server responds with `404` or when
    /// `decode_circular_avatar` cannot decode the image payload.
    pub async fn get_user_avatar_rgba(&self, id: &str) -> Result<Option<Vec<u8>>> {
        let client = self.client()?;

        let response = self
            .dispatch(client.get(format!("{}/api/users/{}/avatar", self.base_url, id)))
            .await?;

        if response.status().as_u16() == 404 {
            return Ok(None);
        }

        if !response.status().is_success() {
            return Err(anyhow!(
                "{}", corevia_core::i18n::tf("avatar.failed_to_load_user_photo_http", &[&response.status().to_string()])
            ));
        }

        let bytes = response.bytes().await?;
        Ok(decode_circular_avatar(&bytes))
    }
}
