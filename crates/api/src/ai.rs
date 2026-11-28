use crate::client::ApiClient;
use anyhow::Result;
use corevia_core::ai::{
    parse_ai_admin_session_detail, parse_ai_admin_sessions, parse_ai_admin_settings,
    parse_ai_chat_reply, parse_ai_connection_check, parse_ai_session_detail, parse_ai_sessions,
    parse_ai_status, AiAdminSessionDetail, AiAdminSessionSummary, AiAdminSettings, AiChatReply,
    AiChatSessionDetail, AiChatSessionSummary, AiConnectionCheck, AiStatus, AiStreamEvent,
};
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::Method;
use serde_json::{json, Value};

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
    pub async fn ai_status(&self) -> Result<AiStatus> {
        let value = self
            .send_authenticated(Method::GET, "/api/ai/status", None)
            .await?;
        Ok(parse_ai_status(&value))
    }

    pub async fn ai_get_settings(&self) -> Result<AiAdminSettings> {
        let value = self
            .send_authenticated(Method::GET, "/api/ai/settings", None)
            .await?;
        Ok(parse_ai_admin_settings(&value))
    }

    pub async fn ai_save_settings(
        &self,
        base_url: &str,
        api_key: &str,
        model: &str,
        clear_api_key: bool,
    ) -> Result<AiAdminSettings> {
        let body = json!({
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

    pub async fn ai_check_connection(
        &self,
        base_url: &str,
        api_key: &str,
        model: &str,
    ) -> Result<AiConnectionCheck> {
        let body = json!({
            "baseUrl": base_url,
            "apiKey": api_key,
            "model": model,
        });
        let value = self
            .send_authenticated(Method::POST, "/api/ai/check", Some(body))
            .await?;
        Ok(parse_ai_connection_check(&value))
    }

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
        });

        let value = self
            .send_authenticated(Method::POST, "/api/ai/chat", Some(body))
            .await?;
        Ok(parse_ai_chat_reply(&value))
    }

    pub async fn ai_chat_stream(
        &self,
        message: &str,
        history: &[(String, String)],
        session_id: Option<&str>,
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

    pub async fn ai_list_sessions(&self) -> Result<Vec<AiChatSessionSummary>> {
        let value = self
            .send_authenticated(Method::GET, "/api/ai/sessions", None)
            .await?;
        Ok(parse_ai_sessions(&value))
    }

    pub async fn ai_get_session(&self, session_id: &str) -> Result<AiChatSessionDetail> {
        let path = format!("/api/ai/sessions/{session_id}");
        let value = self.send_authenticated(Method::GET, &path, None).await?;
        Ok(parse_ai_session_detail(&value))
    }

    pub async fn ai_delete_session(&self, session_id: &str) -> Result<()> {
        let path = format!("/api/ai/sessions/{session_id}");
        let _ = self.send_authenticated(Method::DELETE, &path, None).await?;
        Ok(())
    }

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

    pub async fn ai_admin_get_session(&self, session_id: &str) -> Result<AiAdminSessionDetail> {
        let path = format!("/api/ai/admin/sessions/{session_id}");
        let value = self.send_authenticated(Method::GET, &path, None).await?;
        Ok(parse_ai_admin_session_detail(&value))
    }
}
