//! Internal team chat and attachment endpoints on `ApiClient`.
//!
//! Covers direct and group conversation management, message history, read
//! receipts, message deletion, and multipart file attachment upload/download
//! under `/api/chats/*`, using `corevia_core::chat` parsers for responses.

use crate::client::ApiClient;
use anyhow::Result;
use corevia_core::chat::{
    parse_chat_message, parse_chat_messages, parse_chat_peers, parse_chat_summaries,
    parse_chat_summary, ChatMessage, ChatPeer, ChatSummary,
};
use reqwest::Method;
use serde_json::json;

impl ApiClient {
    /// Lists all conversations visible to the current user via `GET /api/chats`.
    pub async fn chat_list(&self) -> Result<Vec<ChatSummary>> {
        let value = self
            .send_authenticated(Method::GET, "/api/chats", None)
            .await?;
        Ok(parse_chat_summaries(&value))
    }

    /// Lists available chat peers for starting direct or group conversations via
    /// `GET /api/chats/peers`.
    pub async fn chat_peers(&self) -> Result<Vec<ChatPeer>> {
        let value = self
            .send_authenticated(Method::GET, "/api/chats/peers", None)
            .await?;
        Ok(parse_chat_peers(&value))
    }

    /// Opens or creates a direct 1-on-1 conversation with `peer_user_id` via
    /// `POST /api/chats/direct/{peer_user_id}`.
    pub async fn chat_open_direct(&self, peer_user_id: i64) -> Result<ChatSummary> {
        let path = format!("/api/chats/direct/{peer_user_id}");
        let value = self.send_authenticated(Method::POST, &path, None).await?;
        Ok(parse_chat_summary(&value))
    }

    /// Creates a group conversation with `title` and `member_ids` via
    /// `POST /api/chats/group`.
    pub async fn chat_create_group(
        &self,
        title: &str,
        member_ids: &[i64],
    ) -> Result<ChatSummary> {
        let body = json!({
            "title": title,
            "memberIds": member_ids,
        });
        let value = self
            .send_authenticated(Method::POST, "/api/chats/group", Some(body))
            .await?;
        Ok(parse_chat_summary(&value))
    }

    /// Retrieves messages in conversation `chat_id` via
    /// `GET /api/chats/{chat_id}/messages`.
    pub async fn chat_messages(&self, chat_id: &str) -> Result<Vec<ChatMessage>> {
        let path = format!("/api/chats/{chat_id}/messages");
        let value = self.send_authenticated(Method::GET, &path, None).await?;
        Ok(parse_chat_messages(&value))
    }

    /// Sends a text message to `chat_id` via `POST /api/chats/{chat_id}/messages`.
    ///
    /// Optionally links `replyToId` or `forwardedFromName` metadata and parses
    /// the persisted `ChatMessage` returned by the server.
    pub async fn chat_send_message(
        &self,
        chat_id: &str,
        content: &str,
        reply_to_id: Option<&str>,
        forwarded_from_name: Option<&str>,
    ) -> Result<ChatMessage> {
        let path = format!("/api/chats/{chat_id}/messages");
        let body = json!({
            "content": content,
            "replyToId": reply_to_id,
            "forwardedFromName": forwarded_from_name,
        });
        let value = self
            .send_authenticated(Method::POST, &path, Some(body))
            .await?;
        Ok(parse_chat_message(&value))
    }

    /// Marks all messages in `chat_id` as read for the current user via
    /// `POST /api/chats/{chat_id}/read`.
    pub async fn chat_mark_read(&self, chat_id: &str) -> Result<()> {
        let path = format!("/api/chats/{chat_id}/read");
        let _ = self.send_authenticated(Method::POST, &path, None).await?;
        Ok(())
    }

    /// Deletes a chat message via `DELETE /api/chats/{chat_id}/messages/{message_id}`.
    ///
    /// Passes `forEveryone=true` or `forEveryone=false` as a query parameter to
    /// control whether the deletion applies to all participants or only the caller.
    pub async fn chat_delete_message(
        &self,
        chat_id: &str,
        message_id: &str,
        for_everyone: bool,
    ) -> Result<()> {
        let path = format!(
            "/api/chats/{chat_id}/messages/{message_id}?forEveryone={}",
            if for_everyone { "true" } else { "false" }
        );
        let _ = self.send_authenticated(Method::DELETE, &path, None).await?;
        Ok(())
    }

    /// Edits an existing message owned by the current user via
    /// `PATCH /api/chats/{chat_id}/messages/{message_id}`.
    pub async fn chat_edit_message(
        &self,
        chat_id: &str,
        message_id: &str,
        content: &str,
    ) -> Result<ChatMessage> {
        let path = format!("/api/chats/{chat_id}/messages/{message_id}");
        let body = json!({ "content": content });
        let value = self
            .send_authenticated(Method::PATCH, &path, Some(body))
            .await?;
        Ok(parse_chat_message(&value))
    }

    /// Toggles an emoji reaction on a message via
    /// `POST /api/chats/{chat_id}/messages/{message_id}/reactions`.
    pub async fn chat_toggle_reaction(
        &self,
        chat_id: &str,
        message_id: &str,
        emoji: &str,
    ) -> Result<()> {
        let path = format!("/api/chats/{chat_id}/messages/{message_id}/reactions");
        let body = json!({ "emoji": emoji });
        let _ = self
            .send_authenticated(Method::POST, &path, Some(body))
            .await?;
        Ok(())
    }

    /// Pins a message in the conversation header via `POST /api/chats/{chat_id}/pin/{message_id}`.
    pub async fn chat_pin_message(&self, chat_id: &str, message_id: &str) -> Result<()> {
        let path = format!("/api/chats/{chat_id}/pin/{message_id}");
        let _ = self.send_authenticated(Method::POST, &path, None).await?;
        Ok(())
    }

    /// Unpins the current pinned message in `chat_id` via `DELETE /api/chats/{chat_id}/pin`.
    pub async fn chat_unpin_message(&self, chat_id: &str) -> Result<()> {
        let path = format!("/api/chats/{chat_id}/pin");
        let _ = self.send_authenticated(Method::DELETE, &path, None).await?;
        Ok(())
    }

    /// Uploads a file attachment to `chat_id` via
    /// `POST /api/chats/{chat_id}/attachments`.
    ///
    /// Builds a multipart form containing the `"file"` part (and `"caption"` if
    /// `caption.trim()` is non-empty), attaches a CSRF header, and parses the
    /// created `ChatMessage`. Non-2xx responses return a localized HTTP error.
    pub async fn chat_upload_attachment(
        &self,
        chat_id: &str,
        file_name: String,
        bytes: Vec<u8>,
        caption: &str,
    ) -> Result<ChatMessage> {
        let (header_name, header_value) = self.csrf_header().await?;
        let client = self.client()?;
        let part = reqwest::multipart::Part::bytes(bytes).file_name(file_name);
        let mut form = reqwest::multipart::Form::new().part("file", part);
        if !caption.trim().is_empty() {
            form = form.text("caption", caption.trim().to_string());
        }
        let resp = client
            .post(format!("{}/api/chats/{chat_id}/attachments", self.base_url()))
            .header(header_name, header_value)
            .multipart(form)
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow::anyhow!(
                "{}", corevia_core::i18n::tf("chat.file_upload_error_http", &[&resp.status().as_u16().to_string()])
            ));
        }
        let val: serde_json::Value = resp.json().await?;
        Ok(parse_chat_message(&val))
    }

    /// Downloads the raw attachment bytes for `message_id` in `chat_id` via
    /// `GET /api/chats/{chat_id}/messages/{message_id}/attachment`.
    ///
    /// Returns a localized error if the server responds with a non-2xx status.
    pub async fn chat_download_attachment(
        &self,
        chat_id: &str,
        message_id: &str,
    ) -> Result<Vec<u8>> {
        let client = self.client()?;
        let resp = client
            .get(format!(
                "{}/api/chats/{chat_id}/messages/{message_id}/attachment",
                self.base_url()
            ))
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow::anyhow!(
                "{}", corevia_core::i18n::tf("chat.file_download_error_http", &[&resp.status().as_u16().to_string()])
            ));
        }
        Ok(resp.bytes().await?.to_vec())
    }
}
