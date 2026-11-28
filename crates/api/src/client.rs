use anyhow::{anyhow, Result};
use reqwest::cookie::{CookieStore, Jar};
use reqwest::header::{HeaderName, HeaderValue, ACCEPT, CONTENT_TYPE};
use reqwest::{Client, Method, RequestBuilder, Response, Url};
use serde::Deserialize;
use serde_json::Value;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEvent {
    Expired,
    Unreachable,
}

pub struct SessionSubscription {
    rx: broadcast::Receiver<SessionEvent>,
}

impl SessionSubscription {
    pub async fn recv(&mut self) -> Option<SessionEvent> {
        loop {
            match self.rx.recv().await {
                Ok(event) => return Some(event),
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }
}

#[derive(Clone)]
pub struct ApiClient {
    pub(crate) client: Arc<RwLock<Client>>,
    pub(crate) cookies: Arc<RwLock<Arc<Jar>>>,
    pub(crate) base_url: String,
    events: broadcast::Sender<SessionEvent>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CsrfResponse {
    pub(crate) header_name: String,
    pub(crate) token: String,
}

pub fn default_base_url() -> String {
    std::env::var("COREVIA_API_URL")
        .ok()
        .or_else(|| option_env!("COREVIA_API_URL").map(str::to_string))
        .unwrap_or_else(|| "http://localhost:8080".to_string())
}

pub(crate) fn describe_http_error(status: u16, body: &str) -> anyhow::Error {
    let server_message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|json| {
            ["detail", "message", "error"]
                .iter()
                .find_map(|key| json.get(*key).and_then(Value::as_str).map(str::to_string))
        })
        .filter(|message| !message.trim().is_empty());

    if let Some(message) = server_message {
        if message.contains("The new password must be different") {
            return anyhow!("{}", corevia_core::i18n::t("common.new_password_must_differ_from_the_current_passwo"));
        }

        if message.contains("The current password is incorrect") {
            return anyhow!("{}", corevia_core::i18n::t("client.current_password_is_incorrect"));
        }

        return anyhow!("{message}");
    }

    anyhow!(match status {
        400 => corevia_core::i18n::t("client.invalid_request_please_check_your_input"),
        401 => corevia_core::i18n::t("client.session_expired_or_current_password_is_incorrect"),
        403 => corevia_core::i18n::t("client.request_rejected_please_try_again"),
        404 => corevia_core::i18n::t("client.resource_not_found"),
        413 => corevia_core::i18n::t("client.file_is_too_large"),
        429 => corevia_core::i18n::t("client.too_many_requests_please_wait_and_try_again"),
        _ => corevia_core::i18n::t("client.operation_failed_please_try_again_later"),
    })
}

impl ApiClient {
    pub(crate) fn build_client_with_jar() -> Result<(Client, Arc<Jar>)> {
        let jar = Arc::new(Jar::default());
        let client = Client::builder()
            .cookie_provider(jar.clone())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok((client, jar))
    }

    pub(crate) fn client(&self) -> Result<Client> {
        self.client
            .read()
            .map(|client| client.clone())
            .map_err(|_| anyhow!("{}", corevia_core::i18n::t("client.failed_to_initialize_http_client")))
    }

    pub fn new(base_url: impl Into<String>) -> Result<Self> {
        let (client, jar) = Self::build_client_with_jar()?;
        let (events, _) = broadcast::channel(16);

        Ok(Self {
            client: Arc::new(RwLock::new(client)),
            cookies: Arc::new(RwLock::new(jar)),
            base_url: base_url.into().trim_end_matches('/').to_string(),
            events,
        })
    }

    pub fn subscribe_session(&self) -> SessionSubscription {
        SessionSubscription {
            rx: self.events.subscribe(),
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub async fn server_version(&self) -> Result<String> {
        let client = self.client()?;
        let response = client
            .get(format!("{}/api/version", self.base_url))
            .header(ACCEPT, "text/plain, application/json")
            .send()
            .await
            .map_err(|_| anyhow!("{}", corevia_core::i18n::t("client.server_unavailable")))?;

        let status = response.status();
        if !status.is_success() {
            return Err(anyhow!("HTTP {}", status.as_u16()));
        }

        let body = response.text().await?.trim().trim_matches('"').to_string();
        if body.is_empty() {
            return Err(anyhow!("{}", corevia_core::i18n::t("core.empty_server_response")));
        }

        Ok(body)
    }

    fn notify(&self, event: SessionEvent) {
        let _ = self.events.send(event);
    }

    pub(crate) fn drop_cookies(&self) {
        if let Ok((new_client, new_jar)) = Self::build_client_with_jar() {
            if let Ok(mut current) = self.client.write() {
                *current = new_client;
            }
            if let Ok(mut current_jar) = self.cookies.write() {
                *current_jar = new_jar;
            }
        }
    }

    pub(crate) fn cookie_header_for_base(&self) -> Option<String> {
        let jar = self.cookies.read().ok()?.clone();
        let url = Url::parse(&format!("{}/ws", self.base_url)).ok()?;
        let header = jar.cookies(&url)?;
        header.to_str().ok().map(str::to_string)
    }

    pub(crate) async fn dispatch(&self, request: RequestBuilder) -> Result<Response> {
        match request.send().await {
            Ok(response) => {
                let code = response.status().as_u16();
                if code == 401 {
                    corevia_core::log_warn!("api", "HTTP 401 Unauthorized — session expired");
                    self.drop_cookies();
                    self.notify(SessionEvent::Expired);
                } else if code >= 500 {
                    corevia_core::log_error!("api", "Server error HTTP {code} from {}", response.url());
                }

                Ok(response)
            }
            Err(error) if error.is_connect() || error.is_timeout() => {
                corevia_core::log_error!("api", "Server unreachable ({}): {error}", self.base_url);
                self.notify(SessionEvent::Unreachable);

                Err(anyhow!(
                    corevia_core::i18n::t("setup.server_unavailable_check_your_connection_and_try")
                ))
            }
            Err(error) => {
                corevia_core::log_error!("api", "HTTP request failed: {error}");
                Err(error.into())
            }
        }
    }

    pub(crate) async fn get_csrf_token(&self) -> Result<CsrfResponse> {
        let client = self.client()?;
        let response = self
            .dispatch(
                client
                    .get(format!("{}/api/auth/csrf", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await?;

        if !response.status().is_success() {
            return Err(anyhow!("{}", corevia_core::i18n::t("core.failed_to_obtain_csrf_token")));
        }

        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("");

        if !content_type.contains("application/json") {
            return Err(anyhow!("{}", corevia_core::i18n::t("core.server_returned_non_json_response_for_csrf_token")));
        }

        let csrf: CsrfResponse = response.json().await?;

        if csrf.header_name.is_empty() || csrf.token.is_empty() {
            return Err(anyhow!("{}", corevia_core::i18n::t("core.server_returned_an_invalid_csrf_token")));
        }

        Ok(csrf)
    }

    pub(crate) async fn csrf_header(&self) -> Result<(HeaderName, HeaderValue)> {
        let csrf = self.get_csrf_token().await?;
        let header_name = HeaderName::from_bytes(csrf.header_name.as_bytes())?;
        let header_value = HeaderValue::from_str(&csrf.token)?;
        Ok((header_name, header_value))
    }

    pub(crate) async fn send_authenticated(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value> {
        let (header_name, header_value) = self.csrf_header().await?;
        let client = self.client()?;

        let mut request = client
            .request(method, format!("{}{}", self.base_url, path))
            .header(ACCEPT, "application/json")
            .header(header_name, header_value);

        if let Some(body) = body {
            request = request
                .header(CONTENT_TYPE, "application/json")
                .json(&body);
        }

        let response = self.dispatch(request).await?;
        let status = response.status();

        if !status.is_success() {
            let message = response.text().await.unwrap_or_default();
            return Err(describe_http_error(status.as_u16(), &message));
        }

        let response_body = response.text().await?;

        if response_body.trim().is_empty() {
            return Ok(Value::Null);
        }

        Ok(serde_json::from_str(&response_body)?)
    }

    pub(crate) async fn graphql(&self, query: &str, variables: Value) -> Result<Value> {
        let (header_name, header_value) = self.csrf_header().await?;
        let client = self.client()?;

        let response = self
            .dispatch(
                client
                    .post(format!("{}/graphql", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(CONTENT_TYPE, "application/json")
                    .header(header_name, header_value)
                    .json(&serde_json::json!({ "query": query, "variables": variables })),
            )
            .await?;

        let status = response.status();

        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(describe_http_error(status.as_u16(), &body));
        }

        let mut body: Value = response.json().await?;

        if let Some(errors) = body.get("errors").and_then(Value::as_array)
            && !errors.is_empty() {
                let messages = errors
                    .iter()
                    .filter_map(|error| error.get("message").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("; ");

                return Err(anyhow!("GraphQL: {}", messages));
            }

        body.get_mut("data")
            .map(Value::take)
            .ok_or_else(|| anyhow!("{}", corevia_core::i18n::t("core.graphql_returned_no_data")))
    }

    pub(crate) async fn get_json(&self, path: &str) -> Result<Value> {
        let client = self.client()?;

        let response = self
            .dispatch(
                client
                    .get(format!("{}{}", self.base_url, path))
                    .header(ACCEPT, "application/json"),
            )
            .await?;

        let status = response.status();

        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(describe_http_error(status.as_u16(), &body));
        }

        Ok(response.json().await?)
    }

    pub(crate) async fn post_for_status(&self, path: &str) -> Result<(u16, Value)> {
        let (header_name, header_value) = self.csrf_header().await?;
        let client = self.client()?;

        let response = self
            .dispatch(
                client
                    .post(format!("{}{}", self.base_url, path))
                    .header(ACCEPT, "application/json")
                    .header(header_name, header_value),
            )
            .await?;

        let status = response.status().as_u16();
        let text = response.text().await.unwrap_or_default();
        let body = serde_json::from_str(&text).unwrap_or(Value::Null);

        Ok((status, body))
    }
}
