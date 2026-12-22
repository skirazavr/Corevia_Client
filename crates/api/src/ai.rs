//! AI assistant, configuration, and session history API endpoints on `ApiClient`.
//!
//! This module implements authenticated REST and Server-Sent Events (SSE) calls
//! under `/api/ai/*`, delegating JSON deserialization to `corevia_core::ai`
//! parsers and normalizing query parameters for admin session filtering.

use crate::client::ApiClient;
use anyhow::Result;
use corevia_core::ai::{
    parse_ai_admin_session_detail, parse_ai_admin_sessions, parse_ai_admin_settings,
    parse_ai_chat_reply, parse_ai_connection_check, parse_ai_session_detail, parse_ai_sessions,
    parse_ai_status, AiAdminSessionDetail, AiAdminSessionSummary, AiAdminSettings, AiChatReply,
    AiChatSessionDetail, AiChatSessionSummary, AiConnectionCheck, AiProvider, AiStatus,
    AiStreamEvent,
};
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::Method;
use serde_json::{json, Value};

/// Percent-encodes a query parameter value using RFC 3986 unreserved bytes
/// (`[A-Za-z0-9\-_.~]`).
///
/// Any other byte is emitted as uppercase `%XX` hex so filter terms (such as
/// usernames or search text) remain safe inside URL query strings.
fn encode_query_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl ApiClient {
    /// Fetches the current AI service availability and configuration status from
    /// `GET /api/ai/status` and parses it into `AiStatus`.
    pub async fn ai_status(&self) -> Result<AiStatus> {
        let value = self
            .send_authenticated(Method::GET, "/api/ai/status", None)
            .await?;
        Ok(parse_ai_status(&value))
    }

    /// Retrieves the administrator AI provider configuration from
    /// `GET /api/ai/settings` and parses it into `AiAdminSettings`.
    pub async fn ai_get_settings(&self) -> Result<AiAdminSettings> {
        let value = self
            .send_authenticated(Method::GET, "/api/ai/settings", None)
            .await?;
        Ok(parse_ai_admin_settings(&value))
    }

    /// Updates the administrator AI provider settings via `PUT /api/ai/settings`.
    pub async fn ai_save_settings(
        &self,
        provider: AiProvider,
        base_url: &str,
        api_key: &str,
        model: &str,
        clear_api_key: bool,
    ) -> Result<AiAdminSettings> {
        let body = json!({
            "provider": provider.as_api_str(),
            "baseUrl": base_url,
            "apiKey": api_key,
            "model": model,
            "clearApiKey": clear_api_key,
        });
        let value = self
            .send_authenticated(Method::PUT, "/api/ai/settings", Some(body))
            .await?;
        Ok(parse_ai_admin_settings(&value))
    }

    /// Tests connectivity to an AI provider configuration via `POST /api/ai/check`.
    pub async fn ai_check_connection(
        &self,
        provider: AiProvider,
        base_url: &str,
        api_key: &str,
        model: &str,
    ) -> Result<AiConnectionCheck> {
        let body = json!({
            "provider": provider.as_api_str(),
            "baseUrl": base_url,
            "apiKey": api_key,
            "model": model,
        });
        let value = self
            .send_authenticated(Method::POST, "/api/ai/check", Some(body))
            .await?;
        Ok(parse_ai_connection_check(&value))
    }

    /// Sends a synchronous (non-streaming) AI chat message via `POST /api/ai/chat`.
    ///
    /// Maps `(role, content)` tuples from `history` into JSON objects, attaches
    /// the optional `sessionId`, and parses the response into `AiChatReply`.
    pub async fn ai_chat(
        &self,
        message: &str,
        history: &[(String, String)],
        session_id: Option<&str>,
    ) -> Result<AiChatReply> {
        let history_json: Vec<serde_json::Value> = history
            .iter()
            .map(|(role, content)| {
                json!({
                    "role": role,
                    "content": content,
                })
            })
            .collect();

        let body = json!({
            "message": message,
            "history": history_json,
            "sessionId": session_id,
            "useRag": false,
        });

        let value = self
            .send_authenticated(Method::POST, "/api/ai/chat", Some(body))
            .await?;
        Ok(parse_ai_chat_reply(&value))
    }

    /// Streams an AI chat reply over Server-Sent Events via `POST /api/ai/chat/stream`.
    ///
    /// Fetches a CSRF header, opens an `Accept: text/event-stream` request with a
    /// 120-second timeout, and incrementally parses `event:` / `data:` lines from
    /// incoming chunks:
    /// - Non-2xx HTTP responses extract `message` from JSON (falling back to
    ///   `HTTP <status>`), emit `AiStreamEvent::Error`, and return `Ok(())`.
    /// - `"chunk"` events emit `AiStreamEvent::Chunk` with the `"text"` delta.
    /// - `"done"` events mark completion and emit `AiStreamEvent::Done`.
    /// - `"error"` events mark completion and emit `AiStreamEvent::Error`.
    /// - If the stream ends without `"done"` or `"error"`, emits an
    ///   `AiStreamEvent::Error` indicating premature connection closure.
    pub async fn ai_chat_stream(
        &self,
        message: &str,
        history: &[(String, String)],
        session_id: Option<&str>,
        on_event: impl FnMut(AiStreamEvent),
    ) -> Result<()> {
        self.ai_chat_stream_with_options(message, history, session_id, false, None, on_event)
            .await
    }

    /// Streams an AI chat reply over SSE with optional PGVector RAG context enrichment and
    /// optional dynamic reasoning effort level.
    pub async fn ai_chat_stream_with_options(
        &self,
        message: &str,
        history: &[(String, String)],
        session_id: Option<&str>,
        use_rag: bool,
        reasoning_effort: Option<&str>,
        mut on_event: impl FnMut(AiStreamEvent),
    ) -> Result<()> {
        let (header_name, header_value) = self.csrf_header().await?;
        let client = self.client()?;

        let history_json: Vec<Value> = history
            .iter()
            .map(|(role, content)| {
                json!({
                    "role": role,
                    "content": content,
                })
            })
            .collect();

        let body = json!({
            "message": message,
            "history": history_json,
            "sessionId": session_id,
            "useRag": use_rag,
            "reasoningEffort": reasoning_effort,
        });

        let mut response = client
            .post(format!("{}/api/ai/chat/stream", self.base_url()))
            .header(ACCEPT, "text/event-stream")
            .header(CONTENT_TYPE, "application/json")
            .header(header_name, header_value)
            .timeout(std::time::Duration::from_secs(120))
            .json(&body)
            .send()
            .await?;

        let status = response.status();
        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            let err_msg = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| {
                    v.get("message")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
            on_event(AiStreamEvent::Error(err_msg));
            return Ok(());
        }

        let mut buffer = String::new();
        let mut current_event = String::new();
        let mut received_done = false;

        while let Some(chunk) = response.chunk().await? {
            let text = String::from_utf8_lossy(&chunk);
            buffer.push_str(&text);

            while let Some(pos) = buffer.find('\n') {
                let line = buffer[..pos].trim_end_matches('\r').to_string();
                buffer.drain(..=pos);

                if line.is_empty() {
                    current_event.clear();
                    continue;
                }
                if let Some(ev) = line.strip_prefix("event:") {
                    current_event = ev.trim().to_string();
                } else if let Some(data) = line.strip_prefix("data:") {
                    let payload = data.trim();
                    if let Ok(json_val) = serde_json::from_str::<Value>(payload) {
                        match current_event.as_str() {
                            "chunk" => {
                                if let Some(delta) = json_val.get("text").and_then(Value::as_str) {
                                    on_event(AiStreamEvent::Chunk(delta.to_string()));
                                }
                            }
                            "done" => {
                                received_done = true;
                                on_event(AiStreamEvent::Done(parse_ai_chat_reply(&json_val)));
                            }
                            "error" => {
                                received_done = true;
                                let msg = json_val
                                    .get("message")
                                    .and_then(Value::as_str)
                                    .unwrap_or("Stream error")
                                    .to_string();
                                on_event(AiStreamEvent::Error(msg));
                            }
                            _ => {}
                        }
                    }
                }
            }
        }

        if !received_done {
            on_event(AiStreamEvent::Error(
                "Connection closed before AI finished replying".to_string(),
            ));
        }

        Ok(())
    }

    /// Lists the current user's AI chat sessions via `GET /api/ai/sessions`.
    pub async fn ai_list_sessions(&self) -> Result<Vec<AiChatSessionSummary>> {
        let value = self
            .send_authenticated(Method::GET, "/api/ai/sessions", None)
            .await?;
        Ok(parse_ai_sessions(&value))
    }

    /// Fetches the full message history for a single AI session via
    /// `GET /api/ai/sessions/{session_id}`.
    pub async fn ai_get_session(&self, session_id: &str) -> Result<AiChatSessionDetail> {
        let path = format!("/api/ai/sessions/{session_id}");
        let value = self.send_authenticated(Method::GET, &path, None).await?;
        Ok(parse_ai_session_detail(&value))
    }

    /// Deletes an AI chat session owned by the current user via
    /// `DELETE /api/ai/sessions/{session_id}`.
    pub async fn ai_delete_session(&self, session_id: &str) -> Result<()> {
        let path = format!("/api/ai/sessions/{session_id}");
        let _ = self.send_authenticated(Method::DELETE, &path, None).await?;
        Ok(())
    }

    /// Lists AI chat sessions across users for administrators via
    /// `GET /api/ai/admin/sessions`.
    ///
    /// Non-empty trimmed `username` and `search` filters are percent-encoded
    /// with `encode_query_value`, and `flaggedOnly=true` is appended when
    /// `flagged_only` is `true`.
    pub async fn ai_admin_list_sessions(
        &self,
        username: &str,
        flagged_only: bool,
        search: &str,
    ) -> Result<Vec<AiAdminSessionSummary>> {
        let mut params = Vec::new();
        if !username.trim().is_empty() {
            params.push(format!("username={}", encode_query_value(username.trim())));
        }
        if flagged_only {
            params.push("flaggedOnly=true".to_string());
        }
        if !search.trim().is_empty() {
            params.push(format!("search={}", encode_query_value(search.trim())));
        }
        let path = if params.is_empty() {
            "/api/ai/admin/sessions".to_string()
        } else {
            format!("/api/ai/admin/sessions?{}", params.join("&"))
        };
        let value = self.send_authenticated(Method::GET, &path, None).await?;
        Ok(parse_ai_admin_sessions(&value))
    }

    /// Fetches administrator-level detail for an AI chat session via
    /// `GET /api/ai/admin/sessions/{session_id}`.
    pub async fn ai_admin_get_session(&self, session_id: &str) -> Result<AiAdminSessionDetail> {
        let path = format!("/api/ai/admin/sessions/{session_id}");
        let value = self.send_authenticated(Method::GET, &path, None).await?;
        Ok(parse_ai_admin_session_detail(&value))
    }
}
