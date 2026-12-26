//! Core HTTP/GraphQL client, session cookie management, CSRF handling, and
//! connection health broadcasting for `corevia-api`.
//!
//! `ApiClient` wraps a `reqwest::Client` backed by an in-memory `reqwest::cookie::Jar`
//! inside `Arc<RwLock<_>>` so that `drop_cookies` can atomically swap in a clean
//! client/jar on logout or `401 Unauthorized` without breaking existing clones.
//! All mutating REST requests and GraphQL calls automatically fetch a fresh CSRF
//! header from `/api/auth/csrf` and route HTTP errors through `describe_http_error`
//! and `SessionEvent` broadcasts.

use anyhow::{anyhow, Result};
use reqwest::cookie::{CookieStore, Jar};
use reqwest::header::{HeaderName, HeaderValue, ACCEPT, CONTENT_TYPE};
use reqwest::{Client, Method, RequestBuilder, Response, Url};
use serde::Deserialize;
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;

static TRACE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Generates a W3C Trace Context `traceparent` header (`00-<32-hex-trace-id>-<16-hex-span-id>-01`)
/// for end-to-end OpenTelemetry correlation across desktop client, Spring Boot, and RabbitMQ.
fn generate_w3c_traceparent() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(1);
    let seq = TRACE_SEQ.fetch_add(1, Ordering::Relaxed) as u128;
    let hi = ((nanos ^ (seq.wrapping_mul(0x9e37_79b9_7f4a_7c15))) as u64).max(1);
    let lo = (((nanos >> 64) as u64)
        ^ (seq as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9)
        ^ (std::process::id() as u64).wrapping_mul(0x94d0_49bb_1331_11eb))
        .max(1);
    let span = (hi ^ lo.rotate_left(17) ^ (seq as u64)).max(1);
    format!("00-{hi:016x}{lo:016x}-{span:016x}-01")
}

/// Connectivity and authentication lifecycle events emitted by `ApiClient`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEvent {
    /// Server returned `401 Unauthorized`; local cookies have already been cleared.
    Expired,
    /// Request failed due to a connection error or timeout.
    Unreachable,
}

/// Async receiver for `SessionEvent` notifications emitted by an `ApiClient`.
pub struct SessionSubscription {
    rx: broadcast::Receiver<SessionEvent>,
}

impl SessionSubscription {
    /// Waits for the next `SessionEvent`, skipping lagged messages if the
    /// subscriber fell behind and returning `None` once all senders drop.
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

/// Cloneable HTTP and GraphQL client for the Corevia backend.
///
/// Shares cookie storage, a `reqwest::Client`, and a `tokio::sync::broadcast`
/// channel across clones so any module method (`auth`, `clients`, `chat`, etc.)
/// operates on the same authenticated session.
#[derive(Clone)]
pub struct ApiClient {
    pub(crate) client: Arc<RwLock<Client>>,
    pub(crate) cookies: Arc<RwLock<Arc<Jar>>>,
    pub(crate) base_url: String,
    events: broadcast::Sender<SessionEvent>,
}

/// JSON payload returned by `GET /api/auth/csrf`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CsrfResponse {
    pub(crate) header_name: String,
    pub(crate) token: String,
}

/// Resolves the default backend base URL.
///
/// Checks the runtime `COREVIA_API_URL` environment variable first, then the
/// compile-time `COREVIA_API_URL` variable, falling back to
/// `"http://localhost:8080"`.
pub fn default_base_url() -> String {
    std::env::var("COREVIA_API_URL")
        .ok()
        .or_else(|| option_env!("COREVIA_API_URL").map(str::to_string))
        .unwrap_or_else(|| "http://localhost:8080".to_string())
}

/// Maps a backend DTO field identifier (e.g. `"lastName"`) to a localized field label.
fn localize_error_field(field: &str) -> String {
    let key: Option<&'static str> = match field {
        "username" => Some("err.field.username"),
        "password" => Some("err.field.password"),
        "confirmPassword" => Some("err.field.confirmPassword"),
        "firstName" => Some("err.field.firstName"),
        "lastName" => Some("err.field.lastName"),
        "email" => Some("err.field.email"),
        "phone" => Some("err.field.phone"),
        "name" => Some("err.field.name"),
        "title" => Some("err.field.title"),
        "description" => Some("err.field.description"),
        "amount" => Some("err.field.amount"),
        "price" => Some("err.field.price"),
        "defaultPrice" => Some("err.field.defaultPrice"),
        "quantity" => Some("err.field.quantity"),
        "sku" => Some("err.field.sku"),
        "currency" => Some("err.field.currency"),
        "dueDate" => Some("err.field.dueDate"),
        "role" => Some("err.field.role"),
        "issuerUri" => Some("err.field.issuerUri"),
        "targetUrl" => Some("err.field.targetUrl"),
        "url" => Some("err.field.url"),
        "code" => Some("err.field.code"),
        "displayName" => Some("err.field.displayName"),
        "clientId" => Some("err.field.clientId"),
        "vatId" => Some("err.field.vatId"),
        "registrationNumber" => Some("err.field.registrationNumber"),
        "address" => Some("err.field.address"),
        "bankName" => Some("err.field.bankName"),
        "bankAccount" => Some("err.field.bankAccount"),
        "bic" => Some("err.field.bic"),
        "category" => Some("err.field.category"),
        "status" => Some("err.field.status"),
        _ => None,
    };

    match key {
        Some(k) => corevia_core::i18n::t(k).to_string(),
        None => field.to_string(),
    }
}

/// Maps a structured backend error code (`"code"` + optional `"field"`) into a localized message.
fn localize_structured_error(code: &str, field: Option<&str>) -> Option<String> {
    let validation_key = match code {
        "VALIDATION_REQUIRED" => Some("err.validation.required"),
        "VALIDATION_SIZE" => Some("err.validation.size"),
        "VALIDATION_EMAIL" => Some("err.validation.email"),
        "VALIDATION_PATTERN" => Some("err.validation.pattern"),
        "VALIDATION_MIN" => Some("err.validation.min"),
        "VALIDATION_MAX" => Some("err.validation.max"),
        "VALIDATION_INVALID" => Some("err.validation.invalid"),
        _ => None,
    };

    if let Some(key) = validation_key {
        if let Some(raw_field) = field.filter(|f| !f.trim().is_empty()) {
            let label = localize_error_field(raw_field.trim());
            return Some(corevia_core::i18n::tf(key, &[&label]));
        }
        return Some(
            corevia_core::i18n::t("client.invalid_request_please_check_your_input").to_string(),
        );
    }

    match code {
        "RATE_LIMITED" => Some(corevia_core::i18n::t("err.rate_limited").to_string()),
        "ACCESS_DENIED" => Some(corevia_core::i18n::t("err.access_denied").to_string()),
        "NOT_FOUND" => Some(corevia_core::i18n::t("err.not_found").to_string()),
        "CONFLICT" => Some(corevia_core::i18n::t("err.conflict").to_string()),
        _ => None,
    }
}

/// Maps an HTTP error status code and response body into a localized `anyhow::Error`.
///
/// Prefers structured backend error codes (`"code"` + optional `"field"`), then attempts to
/// extract a non-empty `"detail"`, `"message"`, or `"error"` field from JSON `body`, translating
/// known password error messages to i18n keys. Otherwise falls back to a localized message based
/// on common HTTP status codes (`400`, `401`, `403`, `404`, `413`, `429`, or generic).
pub(crate) fn describe_http_error(status: u16, body: &str) -> anyhow::Error {
    if let Ok(json) = serde_json::from_str::<Value>(body) {
        if let Some(code) = json.get("code").and_then(Value::as_str) {
            let field = json.get("field").and_then(Value::as_str);
            if let Some(localized) = localize_structured_error(code, field) {
                return anyhow!("{localized}");
            }
        }

        let server_message = ["detail", "message", "error"]
            .iter()
            .find_map(|key| json.get(*key).and_then(Value::as_str).map(str::to_string))
            .filter(|message| !message.trim().is_empty());

        if let Some(message) = server_message {
            if message.contains("The new password must be different") {
                return anyhow!(
                    "{}",
                    corevia_core::i18n::t("common.new_password_must_differ_from_the_current_passwo")
                );
            }

            if message.contains("The current password is incorrect") {
                return anyhow!(
                    "{}",
                    corevia_core::i18n::t("client.current_password_is_incorrect")
                );
            }

            return anyhow!("{message}");
        }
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

/// Translates raw GraphQL `"errors"` messages into a user-friendly localized error,
/// logging the full technical details for diagnostics.
pub(crate) fn describe_graphql_error(messages: &str) -> anyhow::Error {
    corevia_core::log_error!("api", "GraphQL error: {messages}");

    let lower = messages.to_ascii_lowercase();
    let is_internal = messages.trim().is_empty()
        || messages.len() > 140
        || lower.contains("non null")
        || lower.contains("non-nullable")
        || lower.contains("graphql specification")
        || lower.contains("within parent type")
        || lower.contains("cannot query field")
        || lower.contains("syntax error")
        || lower.contains("expected type");

    if is_internal {
        anyhow!(
            "{}",
            corevia_core::i18n::t("client.operation_failed_please_try_again_later")
        )
    } else {
        anyhow!("{messages}")
    }
}

/// Computes an exponential retry delay with deterministic clock jitter for idempotent GET retries.
fn retry_backoff_ms(attempt: usize) -> u64 {
    let base = match attempt {
        1 => 250,
        2 => 650,
        _ => 1200,
    };
    let jitter = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.subsec_nanos() as u64) % 120)
        .unwrap_or(40);
    base + jitter
}

impl ApiClient {
    /// Builds a fresh `reqwest::Client` paired with an empty cookie `Jar`,
    /// configured with TCP keep-alive, connection pooling, a 5-second connect
    /// timeout, and a 30-second request timeout.
    pub(crate) fn build_client_with_jar() -> Result<(Client, Arc<Jar>)> {
        let jar = Arc::new(Jar::default());
        let client = Client::builder()
            .cookie_provider(jar.clone())
            .tcp_keepalive(Duration::from_secs(30))
            .pool_idle_timeout(Duration::from_secs(60))
            .pool_max_idle_per_host(8)
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok((client, jar))
    }

    /// Returns a cloned handle to the current inner `reqwest::Client`.
    pub(crate) fn client(&self) -> Result<Client> {
        self.client
            .read()
            .map(|client| client.clone())
            .map_err(|_| anyhow!("{}", corevia_core::i18n::t("client.failed_to_initialize_http_client")))
    }

    /// Creates a new `ApiClient` targeting `base_url` (trailing slashes stripped)
    /// with an empty cookie jar and a capacity-16 `SessionEvent` broadcast channel.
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

    /// Subscribes to `SessionEvent` broadcasts (`Expired`, `Unreachable`).
    pub fn subscribe_session(&self) -> SessionSubscription {
        SessionSubscription {
            rx: self.events.subscribe(),
        }
    }

    /// Returns the normalized backend base URL without a trailing slash.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Queries `GET /api/version` to check reachability and read the server version string.
    ///
    /// Trims whitespace and surrounding quotes from the response body, returning
    /// an error if the server is unavailable, returns a non-2xx status, or yields
    /// an empty string.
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

    /// Broadcasts a `SessionEvent` to active subscribers, ignoring send errors
    /// when no receivers are listening.
    fn notify(&self, event: SessionEvent) {
        let _ = self.events.send(event);
    }

    /// Replaces the internal HTTP client and cookie jar with fresh instances,
    /// discarding all stored session cookies.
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

    /// Reads the `Cookie` header value stored for `{base_url}/ws` from the jar,
    /// used to authenticate WebSocket upgrade handshakes.
    pub(crate) fn cookie_header_for_base(&self) -> Option<String> {
        let jar = self.cookies.read().ok()?.clone();
        let url = Url::parse(&format!("{}/ws", self.base_url)).ok()?;
        let header = jar.cookies(&url)?;
        header.to_str().ok().map(str::to_string)
    }

    /// Executes a `RequestBuilder` and centralizes session/connectivity side effects.
    ///
    /// - Automatically retries idempotent `GET`/`HEAD` requests up to 2 times with
    ///   exponential backoff + jitter on transient connect/timeout errors or HTTP
    ///   `502`/`503`/`504`.
    /// - On `401 Unauthorized`, clears cookies via `Self::drop_cookies` and
    ///   broadcasts `SessionEvent::Expired`.
    /// - On `5xx`, logs the server error URL and status code.
    /// - On connect/timeout failures, broadcasts `SessionEvent::Unreachable` and
    ///   returns a localized unavailability error.
    pub(crate) async fn dispatch(&self, request: RequestBuilder) -> Result<Response> {
        const MAX_IDEMPOTENT_RETRIES: usize = 2;

        // Propagate W3C Trace Context (`traceparent`) for end-to-end OpenTelemetry correlation.
        let request = request.header("traceparent", generate_w3c_traceparent());

        let can_retry = request
            .try_clone()
            .and_then(|cloned| cloned.build().ok())
            .is_some_and(|req| matches!(*req.method(), Method::GET | Method::HEAD));

        let mut attempt = 0usize;
        let mut current = request;

        loop {
            let next_clone = if can_retry && attempt < MAX_IDEMPOTENT_RETRIES {
                current.try_clone()
            } else {
                None
            };

            match current.send().await {
                Ok(response) => {
                    let code = response.status().as_u16();
                    if matches!(code, 502..=504)
                        && let Some(retry_req) = next_clone
                    {
                        attempt += 1;
                        let delay_ms = retry_backoff_ms(attempt);
                        corevia_core::log_warn!(
                            "api",
                            "Transient HTTP {code} on {}, retrying ({attempt}/{MAX_IDEMPOTENT_RETRIES}) in {delay_ms}ms",
                            response.url()
                        );
                        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                        current = retry_req;
                        continue;
                    }
                    if code == 401 {
                        corevia_core::log_warn!("api", "HTTP 401 Unauthorized — session expired");
                        self.drop_cookies();
                        self.notify(SessionEvent::Expired);
                    } else if code >= 500 {
                        corevia_core::log_error!(
                            "api",
                            "Server error HTTP {code} from {}",
                            response.url()
                        );
                    }

                    return Ok(response);
                }
                Err(error) if error.is_connect() || error.is_timeout() => {
                    if let Some(retry_req) = next_clone {
                        attempt += 1;
                        let delay_ms = retry_backoff_ms(attempt);
                        corevia_core::log_warn!(
                            "api",
                            "Transient network error ({error}), retrying ({attempt}/{MAX_IDEMPOTENT_RETRIES}) in {delay_ms}ms"
                        );
                        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                        current = retry_req;
                        continue;
                    }

                    corevia_core::log_error!("api", "Server unreachable ({}): {error}", self.base_url);
                    self.notify(SessionEvent::Unreachable);

                    return Err(anyhow!(
                        corevia_core::i18n::t("setup.server_unavailable_check_your_connection_and_try")
                    ));
                }
                Err(error) => {
                    corevia_core::log_error!("api", "HTTP request failed: {error}");
                    return Err(error.into());
                }
            }
        }
    }

    /// Fetches a CSRF header name and token from `GET /api/auth/csrf`, validating
    /// the status code, JSON content type, and non-empty fields.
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

    /// Fetches and converts the CSRF token pair into typed `reqwest::header` values.
    pub(crate) async fn csrf_header(&self) -> Result<(HeaderName, HeaderValue)> {
        let csrf = self.get_csrf_token().await?;
        let header_name = HeaderName::from_bytes(csrf.header_name.as_bytes())?;
        let header_value = HeaderValue::from_str(&csrf.token)?;
        Ok((header_name, header_value))
    }

    /// Sends an authenticated JSON request with a fresh CSRF header to `path`.
    ///
    /// Non-2xx responses are mapped through `describe_http_error`; empty
    /// response bodies return `Value::Null` rather than failing JSON parsing.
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

    /// Executes a CSRF-protected GraphQL request against `POST /graphql`.
    ///
    /// Inspects HTTP status first, then checks the GraphQL `"errors"` array and
    /// joins error messages with `"; "` if present, returning the `"data"` field.
    pub async fn graphql(&self, query: &str, variables: Value) -> Result<Value> {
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

                return Err(describe_graphql_error(&messages));
            }

        body.get_mut("data")
            .map(Value::take)
            .ok_or_else(|| anyhow!("{}", corevia_core::i18n::t("core.graphql_returned_no_data")))
    }

    /// Performs a `GET` request to `path` and deserializes the JSON body,
    /// translating non-2xx responses via `describe_http_error`.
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

    /// Sends a CSRF-protected `POST` request to `path` and returns the raw HTTP
    /// status code alongside the parsed JSON body (or `Value::Null` if invalid/empty).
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

#[cfg(test)]
mod tests {
    use super::describe_http_error;

    #[test]
    fn localizes_structured_validation_and_rate_limit_errors() {
        let validation_err = describe_http_error(
            400,
            r#"{"code":"VALIDATION_REQUIRED","field":"lastName","error":"lastName: VALIDATION_REQUIRED"}"#,
        )
        .to_string();
        assert_eq!(validation_err, "Last name: this field is required");

        let rate_err = describe_http_error(
            429,
            r#"{"code":"RATE_LIMITED","error":"RATE_LIMITED","message":"Too many requests"}"#,
        )
        .to_string();
        assert_eq!(
            rate_err,
            "Too many requests. Please wait a minute and try again."
        );
    }
}
