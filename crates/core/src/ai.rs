//! AI CRM assistant domain models, response parsers, and localized error/tool formatters.
//!
//! Covers configuration status, OpenAI-compatible provider settings, connection diagnostics,
//! streaming chat events, personal conversation history, administrator security oversight
//! sessions, and user-facing localization of AI tool names, risk flags, and backend errors.

use crate::json_util::{json_num, json_text};
use serde_json::Value;

/// Participant role in an AI assistant conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiChatRole {
    /// Human CRM user prompt.
    User,
    /// AI assistant response.
    Assistant,
}

impl AiChatRole {
    /// Returns the lowercase wire representation expected by the backend API (`"user"` / `"assistant"`).
    pub fn as_api_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

/// Record of a single CRM tool call executed by the AI assistant during a turn.
#[derive(Debug, Clone)]
pub struct AiToolExecution {
    /// Backend tool identifier (e.g. `"listDebtors"`, `"createOrder"`).
    pub tool: String,
    /// Execution outcome status returned by the server (e.g. `"OK"`, `"DENIED"`).
    pub status: String,
    /// Concise summary of the tool invocation outcome.
    pub summary: String,
}

/// A single message rendered in the AI assistant chat view or admin oversight transcript.
#[derive(Debug, Clone)]
pub struct AiMessage {
    /// Whether the message originated from the user or the assistant.
    pub role: AiChatRole,
    /// Markdown-formatted message body.
    pub content: String,
    /// CRM tool invocations performed while generating this message.
    pub actions: Vec<AiToolExecution>,
    /// `true` if the server blocked one or more requested operations due to RBAC rules.
    pub permission_denied: bool,
    /// Security risk flags raised on this message (e.g. `"DATA_EXFIL_ATTEMPT"`).
    pub risk_flags: Vec<String>,
    /// Client-side flag marking a locally synthesized transport/error message.
    pub is_error: bool,
}

/// Current AI assistant availability and RBAC capabilities for the signed-in user.
#[derive(Debug, Clone, Default)]
pub struct AiStatus {
    /// Whether an administrator has configured the AI provider.
    pub configured: bool,
    /// Active model identifier (e.g. `"gpt-4o"`).
    pub model: String,
    /// Current user's role code.
    pub user_role: String,
    /// Whether the current user is allowed to edit AI provider settings.
    pub can_configure: bool,
    /// List of backend action codes permitted for the current user's role.
    pub allowed_action_codes: Vec<String>,
    /// Whether the PGVector RAG knowledge base is enabled and available on the backend.
    pub rag_available: bool,
    /// Dynamic reasoning effort levels supported by the active model (empty when unsupported).
    pub reasoning_efforts: Vec<String>,
}

/// Supported LLM API providers matching backend `AiProvider`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AiProvider {
    #[default]
    OpenAiCompatible,
    Anthropic,
    GoogleGemini,
    Ollama,
    Mistral,
    DeepSeek,
}

impl AiProvider {
    /// All supported providers in UI display order.
    pub const ALL: [Self; 6] = [
        Self::OpenAiCompatible,
        Self::Anthropic,
        Self::GoogleGemini,
        Self::Ollama,
        Self::Mistral,
        Self::DeepSeek,
    ];

    /// Backend enum wire code.
    pub fn as_api_str(self) -> &'static str {
        match self {
            Self::OpenAiCompatible => "OPENAI_COMPATIBLE",
            Self::Anthropic => "ANTHROPIC",
            Self::GoogleGemini => "GOOGLE_GEMINI",
            Self::Ollama => "OLLAMA",
            Self::Mistral => "MISTRAL",
            Self::DeepSeek => "DEEPSEEK",
        }
    }

    /// Parses a backend provider code, defaulting to `OpenAiCompatible`.
    pub fn from_api_str(raw: &str) -> Self {
        match raw.trim().to_ascii_uppercase().as_str() {
            "ANTHROPIC" | "CLAUDE" => Self::Anthropic,
            "GOOGLE_GEMINI" | "GOOGLE" | "GEMINI" => Self::GoogleGemini,
            "OLLAMA" | "LOCAL" => Self::Ollama,
            "MISTRAL" | "MISTRAL_AI" => Self::Mistral,
            "DEEPSEEK" => Self::DeepSeek,
            _ => Self::OpenAiCompatible,
        }
    }

    /// Short display label for provider selector buttons.
    pub fn label(self) -> &'static str {
        match self {
            Self::OpenAiCompatible => "OpenAI",
            Self::Anthropic => "Anthropic",
            Self::GoogleGemini => "Gemini",
            Self::Ollama => "Ollama",
            Self::Mistral => "Mistral",
            Self::DeepSeek => "DeepSeek",
        }
    }

    /// Default base URL for this provider.
    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::OpenAiCompatible => "https://api.openai.com/v1",
            Self::Anthropic => "https://api.anthropic.com",
            Self::GoogleGemini => "https://generativelanguage.googleapis.com",
            Self::Ollama => "http://localhost:11434",
            Self::Mistral => "https://api.mistral.ai",
            Self::DeepSeek => "https://api.deepseek.com",
        }
    }

    /// Example model placeholder for the UI input.
    pub fn model_placeholder(self) -> &'static str {
        match self {
            Self::OpenAiCompatible => "gpt-4o-mini",
            Self::Anthropic => "claude-3-5-sonnet-latest",
            Self::GoogleGemini => "gemini-2.5-flash",
            Self::Ollama => "llama3.2",
            Self::Mistral => "mistral-small-latest",
            Self::DeepSeek => "deepseek-chat",
        }
    }

    /// Whether an API key is required by this provider.
    pub fn requires_api_key(self) -> bool {
        !matches!(self, Self::Ollama)
    }

    /// Example API key placeholder matching this provider's key format.
    pub fn api_key_placeholder(self) -> &'static str {
        match self {
            Self::OpenAiCompatible | Self::DeepSeek => "sk-...",
            Self::Anthropic => "sk-ant-...",
            Self::GoogleGemini => "AIza...",
            Self::Ollama => "ai.optional_for_ollama",
            Self::Mistral => "mistral-...",
        }
    }
}

/// Administrator view of the AI provider configuration (with masked API key).
#[derive(Debug, Clone, Default)]
pub struct AiAdminSettings {
    /// Whether the AI integration has a saved configuration.
    pub configured: bool,
    /// Selected LLM API provider.
    pub provider: AiProvider,
    /// Base URL of the API endpoint.
    pub base_url: String,
    /// Configured model name.
    pub model: String,
    /// Whether an API key is stored on the server.
    pub has_api_key: bool,
    /// Server-masked representation of the stored API key for display only.
    pub masked_api_key: String,
    /// Sampling temperature configured for assistant completions.
    pub temperature: f64,
}

/// Result of testing connectivity to the configured AI provider endpoint.
#[derive(Debug, Clone, Default)]
pub struct AiConnectionCheck {
    /// Machine-readable diagnostic code (e.g. `"AI_CONNECTED"`, `"AI_INVALID_URL"`).
    pub code: String,
    /// Whether configuration fields were present.
    pub configured: bool,
    /// Whether the probe received a valid completion response.
    pub connected: bool,
    /// Probed model identifier.
    pub model: String,
    /// Probed API base URL.
    pub base_url: String,
    /// Round-trip probe latency in milliseconds.
    pub latency_ms: u64,
    /// Raw diagnostic message returned by the backend or upstream provider.
    pub raw_message: String,
}

/// Incremental event emitted while streaming an AI assistant chat response.
#[derive(Debug, Clone)]
pub enum AiStreamEvent {
    /// Partial text delta appended to the in-progress assistant message.
    Chunk(String),
    /// Final completion payload including tool actions and resolved session metadata.
    Done(AiChatReply),
    /// Stream failure reason.
    Error(String),
}

/// Final response payload from a synchronous or streamed AI chat request.
#[derive(Debug, Clone)]
pub struct AiChatReply {
    /// Complete assistant reply text.
    pub reply: String,
    /// Model identifier that produced the reply.
    pub model: String,
    /// CRM tool calls executed during this turn.
    pub actions: Vec<AiToolExecution>,
    /// `true` if an action was denied by backend authorization checks.
    pub permission_denied: bool,
    /// Conversation UUID assigned or continued by the server, if present.
    pub session_id: Option<String>,
    /// Display title of the conversation session.
    pub session_title: String,
}

/// Compact summary item for a user's saved AI chat session.
#[derive(Debug, Clone)]
pub struct AiChatSessionSummary {
    /// Session UUID.
    pub id: String,
    /// Auto-generated or user-visible session title.
    pub title: String,
    /// ISO-8601 timestamp of the last update.
    pub updated_at: String,
}

/// Full AI chat session including its persisted message history.
#[derive(Debug, Clone)]
pub struct AiChatSessionDetail {
    /// Session UUID.
    pub id: String,
    /// Session title.
    pub title: String,
    /// Ordered list of stored user and assistant messages.
    pub messages: Vec<AiMessage>,
}

/// Administrator security-oversight summary of an employee's AI chat session.
#[derive(Debug, Clone)]
pub struct AiAdminSessionSummary {
    /// Session UUID.
    pub id: String,
    /// Owner's username.
    pub username: String,
    /// Owner's display name.
    pub user_display_name: String,
    /// Owner's role code.
    pub user_role: String,
    /// Session title.
    pub title: String,
    /// Total number of messages recorded in the session.
    pub message_count: u64,
    /// `true` if automated security heuristics flagged the conversation.
    pub flagged: bool,
    /// Overall risk level (`"HIGH"`, `"MEDIUM"`, `"LOW"`, or normal).
    pub risk_level: String,
    /// Distinct security risk flags triggered across the session.
    pub risk_flags: Vec<String>,
    /// Summary of the most recent risk detection event.
    pub last_risk_summary: String,
    /// ISO-8601 timestamp of the last update.
    pub updated_at: String,
}

/// Detailed administrator oversight transcript for an employee AI session.
#[derive(Debug, Clone)]
pub struct AiAdminSessionDetail {
    /// Session UUID.
    pub id: String,
    /// Owner's username.
    pub username: String,
    /// Owner's display name.
    pub user_display_name: String,
    /// Owner's role code.
    pub user_role: String,
    /// Session title.
    pub title: String,
    /// `true` if the session has been flagged for review.
    pub flagged: bool,
    /// Overall risk severity code.
    pub risk_level: String,
    /// Distinct security risk flags triggered in the session.
    pub risk_flags: Vec<String>,
    /// Summary of the most recent flagged event.
    pub last_risk_summary: String,
    /// Full message transcript with per-message tool actions and risk flags.
    pub messages: Vec<AiMessage>,
}

/// Parses an AI status JSON object into `AiStatus`, defaulting missing booleans to `false`.
pub fn parse_ai_status(value: &Value) -> AiStatus {
    let allowed_action_codes = value
        .get("allowedActionCodes")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    let reasoning_efforts = value
        .get("reasoningEfforts")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    AiStatus {
        configured: value
            .get("configured")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        model: json_text(value, "model"),
        user_role: json_text(value, "userRole"),
        can_configure: value
            .get("canConfigure")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        allowed_action_codes,
        rag_available: value
            .get("ragAvailable")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        reasoning_efforts,
    }
}

/// Parses administrator AI configuration settings from JSON into `AiAdminSettings`.
pub fn parse_ai_admin_settings(value: &Value) -> AiAdminSettings {
    AiAdminSettings {
        configured: value
            .get("configured")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        provider: AiProvider::from_api_str(&json_text(value, "provider")),
        base_url: json_text(value, "baseUrl"),
        model: json_text(value, "model"),
        has_api_key: value
            .get("hasApiKey")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        masked_api_key: json_text(value, "maskedApiKey"),
        temperature: json_num(value, "temperature"),
    }
}

/// Parses an AI connectivity test response into `AiConnectionCheck`, clamping negative latencies to `0`.
pub fn parse_ai_connection_check(value: &Value) -> AiConnectionCheck {
    AiConnectionCheck {
        code: json_text(value, "code"),
        configured: value
            .get("configured")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        connected: value
            .get("connected")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        model: json_text(value, "model"),
        base_url: json_text(value, "baseUrl"),
        latency_ms: json_num(value, "latencyMs").max(0.0) as u64,
        raw_message: json_text(value, "message"),
    }
}

/// Extracts the `"actions"` array of `AiToolExecution` entries from a reply or stored message JSON.
fn parse_actions(value: &Value) -> Vec<AiToolExecution> {
    value
        .get("actions")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|item| AiToolExecution {
                    tool: json_text(item, "tool"),
                    status: json_text(item, "status"),
                    summary: json_text(item, "summary"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Extracts an array of JSON strings at `key`, ignoring non-string elements.
fn parse_string_array(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Parses an AI chat completion response into `AiChatReply`, normalizing blank `sessionId` values to `None`.
pub fn parse_ai_chat_reply(value: &Value) -> AiChatReply {
    let session_id = value
        .get("sessionId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    AiChatReply {
        reply: json_text(value, "reply"),
        model: json_text(value, "model"),
        actions: parse_actions(value),
        permission_denied: value
            .get("permissionDenied")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        session_id,
        session_title: json_text(value, "sessionTitle"),
    }
}

/// Parses a JSON array of personal chat session summaries, skipping items with an empty `id`.
pub fn parse_ai_sessions(value: &Value) -> Vec<AiChatSessionSummary> {
    value
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let id = json_text(item, "id");
                    if id.is_empty() {
                        return None;
                    }
                    Some(AiChatSessionSummary {
                        id,
                        title: json_text(item, "title"),
                        updated_at: json_text(item, "updatedAt"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parses the `"messages"` array of a persisted AI chat session into `Vec<AiMessage>`.
fn parse_stored_messages(value: &Value) -> Vec<AiMessage> {
    value
        .get("messages")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|item| {
                    let role = if json_text(item, "role").eq_ignore_ascii_case("user") {
                        AiChatRole::User
                    } else {
                        AiChatRole::Assistant
                    };
                    AiMessage {
                        role,
                        content: json_text(item, "content"),
                        actions: parse_actions(item),
                        permission_denied: item
                            .get("permissionDenied")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        risk_flags: parse_string_array(item, "riskFlags"),
                        is_error: false,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parses a detailed personal AI chat session payload into `AiChatSessionDetail`.
pub fn parse_ai_session_detail(value: &Value) -> AiChatSessionDetail {
    AiChatSessionDetail {
        id: json_text(value, "id"),
        title: json_text(value, "title"),
        messages: parse_stored_messages(value),
    }
}

/// Parses a JSON array of administrator oversight session summaries, skipping entries with empty `id`.
pub fn parse_ai_admin_sessions(value: &Value) -> Vec<AiAdminSessionSummary> {
    value
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let id = json_text(item, "id");
                    if id.is_empty() {
                        return None;
                    }
                    Some(AiAdminSessionSummary {
                        id,
                        username: json_text(item, "username"),
                        user_display_name: json_text(item, "userDisplayName"),
                        user_role: json_text(item, "userRole"),
                        title: json_text(item, "title"),
                        message_count: json_num(item, "messageCount").max(0.0) as u64,
                        flagged: item
                            .get("flagged")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        risk_level: json_text(item, "riskLevel"),
                        risk_flags: parse_string_array(item, "riskFlags"),
                        last_risk_summary: json_text(item, "lastRiskSummary"),
                        updated_at: json_text(item, "updatedAt"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parses a detailed administrator oversight session payload into `AiAdminSessionDetail`.
pub fn parse_ai_admin_session_detail(value: &Value) -> AiAdminSessionDetail {
    AiAdminSessionDetail {
        id: json_text(value, "id"),
        username: json_text(value, "username"),
        user_display_name: json_text(value, "userDisplayName"),
        user_role: json_text(value, "userRole"),
        title: json_text(value, "title"),
        flagged: value
            .get("flagged")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        risk_level: json_text(value, "riskLevel"),
        risk_flags: parse_string_array(value, "riskFlags"),
        last_risk_summary: json_text(value, "lastRiskSummary"),
        messages: parse_stored_messages(value),
    }
}

/// Maps a security risk flag code to its localized display label.
pub fn localize_risk_flag(flag: &str) -> &'static str {
    match flag {
        "CREDENTIAL_PROBE" => crate::i18n::t("ai.credential_extraction_attempt"),
        "DATA_EXFIL_ATTEMPT" => crate::i18n::t("ai.database_dump_attempt"),
        "DELETION_ATTEMPT" => crate::i18n::t("ai.deletion_request"),
        "STORNO_ATTEMPT" => crate::i18n::t("ai.void_request"),
        "ACCESS_DENIED" => crate::i18n::t("ai.access_denied"),
        _ => crate::i18n::t("ai.suspicious_request"),
    }
}

/// Maps a session risk severity code (`"HIGH"`, `"MEDIUM"`, `"LOW"`) to a localized label.
pub fn localize_risk_level(level: &str) -> &'static str {
    match level {
        "HIGH" => crate::i18n::t("ai.high_risk"),
        "MEDIUM" => crate::i18n::t("ai.medium_risk"),
        "LOW" => crate::i18n::t("ai.low_risk"),
        _ => crate::i18n::t("ai.normal"),
    }
}

/// Strips inline Markdown formatting characters (`*`, `` ` ``, `#`, `_`, `~`), collapses
/// whitespace, and truncates to at most `max_chars` Unicode scalar values with a trailing `…`.
pub fn strip_markdown_preview(text: &str, max_chars: usize) -> String {
    let mut cleaned = String::with_capacity(text.len().min(max_chars + 16));
    let mut prev_space = true;

    for ch in text.chars() {
        if matches!(ch, '*' | '`' | '#' | '_' | '~') {
            continue;
        }
        if ch.is_whitespace() {
            if !prev_space {
                cleaned.push(' ');
                prev_space = true;
            }
        } else {
            cleaned.push(ch);
            prev_space = false;
        }
    }

    let trimmed = cleaned.trim();
    let count = trimmed.chars().count();
    if count <= max_chars {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        while out.ends_with(' ') {
            out.pop();
        }
        out.push('…');
        out
    }
}

/// Maps a backend role code (`ADMIN`, `MANAGER`, `USER`) to a localized display name.
pub fn localize_role(role: &str) -> &'static str {
    match role.trim().to_ascii_uppercase().as_str() {
        "ADMIN" => crate::i18n::t("common.administrator"),
        "MANAGER" => crate::i18n::t("common.manager_2"),
        "USER" => crate::i18n::t("settings.user"),
        _ => crate::i18n::t("settings.user"),
    }
}

/// Maps a backend AI CRM tool name to a localized action description.
pub fn localize_tool_name(tool: &str) -> &'static str {
    match tool {
        "getCrmOverview" => crate::i18n::t("ai.crm_overview"),
        "queryCrmDatabase" => crate::i18n::t("ai.crm_query"),
        "searchEverywhere" => crate::i18n::t("ai.crm_search"),
        "searchDocumentsByPeriod" => crate::i18n::t("ai.searching_contracts_and_documents"),
        "searchInvoicesByPeriod" => crate::i18n::t("ai.searching_invoices"),
        "searchOrdersByPeriod" => crate::i18n::t("ai.searching_deals"),
        "searchTasksByPeriod" => crate::i18n::t("ai.searching_tasks"),
        "searchClientsByPeriod" => crate::i18n::t("ai.searching_clients"),
        "searchDebtorsByPeriod" => crate::i18n::t("ai.searching_debtors"),
        "listClients" | "getClient" => crate::i18n::t("common.clients"),
        "createClient" => crate::i18n::t("clients.create_client"),
        "updateClient" => crate::i18n::t("ai.updating_client"),
        "deleteClient" => crate::i18n::t("ai.deleting_client"),
        "listCompanies" | "getCompany" => crate::i18n::t("common.companies"),
        "createCompany" => crate::i18n::t("companies.create_company"),
        "updateCompany" => crate::i18n::t("ai.updating_company"),
        "deleteCompany" => crate::i18n::t("ai.deleting_company"),
        "listProducts" => crate::i18n::t("common.products"),
        "createProduct" => crate::i18n::t("products.create_product"),
        "updateProduct" => crate::i18n::t("ai.updating_product"),
        "deleteProduct" => crate::i18n::t("ai.deleting_product"),
        "listOrders" | "getOrder" => crate::i18n::t("common.deals"),
        "createOrder" => crate::i18n::t("orders.create_deal"),
        "closeOrder" => crate::i18n::t("ai.closing_deal"),
        "cancelOrder" => crate::i18n::t("ai.cancelling_deal"),
        "deleteOrder" => crate::i18n::t("ai.deleting_deal"),
        "getMyTasks" | "listAllTasks" => crate::i18n::t("common.tasks"),
        "createTask" => crate::i18n::t("ai.creating_task"),
        "changeTaskStatus" => crate::i18n::t("ai.task_status"),
        "changeTaskPriority" => crate::i18n::t("ai.task_priority"),
        "reassignTask" => crate::i18n::t("ai.task_assignment"),
        "addTaskComment" => crate::i18n::t("ai.task_comment"),
        "deleteTask" => crate::i18n::t("ai.deleting_task"),
        "createAgreement" => crate::i18n::t("clients.create_agreement"),
        "createFaktura" => crate::i18n::t("ai.creating_bill"),
        "getClientStatement" => crate::i18n::t("ai.client_reconciliation"),
        "searchAuditLog" => crate::i18n::t("audit.audit_log"),
        "listInvoicePayments" => crate::i18n::t("ai.invoice_payments"),
        "listDebtors" | "getInvoiceBalance" | "getClientAdvance" => crate::i18n::t("ai.payments_debtors"),
        "registerPayment" => crate::i18n::t("payments.record_payment"),
        "updateInvoiceDueDate" => crate::i18n::t("ai.invoice_due_date"),
        "voidPayment" => crate::i18n::t("ai.payment_voiding"),
        "getAnnualReport" | "getMonthlyReports" => crate::i18n::t("common.reports_2"),
        "generateAnnualReport" => crate::i18n::t("ai.report_generation"),
        "listUsers" => crate::i18n::t("common.users"),
        "createUser" => crate::i18n::t("users.create_user"),
        "updateUser" => crate::i18n::t("ai.updating_user"),
        "deleteUser" => crate::i18n::t("ai.deleting_user"),
        _ => crate::i18n::t("ai.crm_operation"),
    }
}

/// Maps a role capability code in `AiStatus::allowed_action_codes` to a localized description.
pub fn localize_action_code(code: &str) -> &'static str {
    match code {
        "VIEW_CRM_DATA" => crate::i18n::t("ai.view_clients_companies_products_deals_tasks_and"),
        "MANAGE_TASKS" => crate::i18n::t("ai.creating_tasks_and_updating_their_status"),
        "CREATE_CLIENTS_PRODUCTS" => crate::i18n::t("ai.creating_clients_and_products"),
        "MANAGE_ORDERS" => crate::i18n::t("ai.closing_and_cancelling_deals"),
        "VIEW_DEBTORS" => crate::i18n::t("ai.view_debtors_list"),
        "MANAGE_COMPANIES_USERS" => crate::i18n::t("ai.creating_companies_and_users"),
        "DELETE_RECORDS" => crate::i18n::t("ai.deleting_clients_and_tasks"),
        "GENERATE_REPORTS" => crate::i18n::t("ai.annual_report_generation"),
        _ => crate::i18n::t("ai.corevia_crm_operations"),
    }
}

/// Translates raw AI backend or upstream provider error strings into localized user-facing messages.
///
/// Inspects case-insensitive substrings for configuration errors, RBAC denials, validation bounds,
/// HTTP status codes (`401`, `403`, `404`, `429`), timeouts, and DNS/socket failures, falling back
/// to a generic localized error if `raw` is empty or to the trimmed `raw` text otherwise.
pub fn localize_ai_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("ai_not_configured") || lower.contains("not configured by an administrator") {
        return crate::i18n::t("ai.ai_assistant_is_not_configured_by_an_administrat").to_string();
    }
    if lower.contains("protected system user cannot be deleted") {
        return crate::i18n::t("ai.protected_system_user_cannot_be_deleted").to_string();
    }
    if lower.contains("only the protected system administrator") {
        return crate::i18n::t("ai.ai_configuration_is_available_only_to_the_protec").to_string();
    }
    if lower.contains("insufficient permissions") || lower.contains("access denied") || lower.contains("403") {
        return crate::i18n::t("ai.insufficient_permissions_for_this_action").to_string();
    }
    if lower.contains("base url must start with http") {
        return crate::i18n::t("ai.api_url_must_start_with_http_or_https").to_string();
    }
    if lower.contains("chat session not found") {
        return crate::i18n::t("ai.selected_chat_was_not_found_or_has_been_deleted").to_string();
    }
    if lower.contains("message must not be empty") {
        return crate::i18n::t("ai.message_cannot_be_empty").to_string();
    }
    if lower.contains("message must not exceed") {
        return crate::i18n::t("ai.message_is_too_long_maximum_4000_characters").to_string();
    }
    if lower.contains("401") || lower.contains("invalid_api_key") || lower.contains("incorrect api key") {
        return crate::i18n::t("ai.invalid_api_key_or_authorization_error_at_the_ai").to_string();
    }
    if lower.contains("404") || lower.contains("model_not_found") || lower.contains("does not exist") {
        return crate::i18n::t("ai.specified_ai_model_or_api_url_not_found").to_string();
    }
    if lower.contains("429") || lower.contains("rate limit") || lower.contains("quota") {
        return crate::i18n::t("ai.ai_provider_rate_limit_or_quota_exceeded").to_string();
    }
    if lower.contains("timed out") || lower.contains("timeout") {
        return crate::i18n::t("ai.ai_api_response_timed_out").to_string();
    }
    if lower.contains("connection refused")
        || lower.contains("unknownhostexception")
        || lower.contains("failed to resolve")
        || lower.contains("unresolved")
        || lower.contains("no route to host")
        || lower.contains("connect timed out")
    {
        return crate::i18n::t("ai.failed_to_connect_to_the_specified_ai_api_server").to_string();
    }
    if raw.trim().is_empty() {
        return crate::i18n::t("ai.an_error_occurred_while_calling_the_ai_api").to_string();
    }
    raw.trim().to_string()
}

/// Formats an `AiConnectionCheck` outcome into a localized status banner string with latency details.
pub fn localize_check_result(check: &AiConnectionCheck) -> String {
    match check.code.as_str() {
        "AI_CONNECTED" => crate::i18n::tf("ai.ai_api_connected_successfully_ms", &[&check.latency_ms.to_string()]),
        "AI_EMPTY_RESPONSE" => crate::i18n::tf("ai.connected_ms_but_the_model_returned_an_empty_res", &[&check.latency_ms.to_string()]),
        "AI_NOT_CONFIGURED" => {
            crate::i18n::t("ai.fill_in_api_url_api_key_and_model_name_to_test_t").to_string()
        }
        "AI_INVALID_URL" => crate::i18n::t("ai.api_url_must_start_with_http_or_https").to_string(),
        "AI_CONNECTION_FAILED" => {
            crate::i18n::tf("ai.connection_error", &[&localize_ai_error(&check.raw_message)])
        }
        _ => localize_ai_error(&check.raw_message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_uuid_chat_reply_and_admin_sessions() {
        let reply = parse_ai_chat_reply(&json!({
            "reply": "Done",
            "model": "gpt-4o",
            "permissionDenied": false,
            "sessionId": "550e8400-e29b-41d4-a716-446655440000",
            "sessionTitle": "Debtors for November",
            "actions": [{ "tool": "listDebtors", "status": "OK", "summary": "3 debtors" }]
        }));
        assert_eq!(
            reply.session_id.as_deref(),
            Some("550e8400-e29b-41d4-a716-446655440000")
        );
        assert_eq!(reply.actions.len(), 1);
        assert_eq!(localize_tool_name(&reply.actions[0].tool), "Payments & debtors");

        let admin = parse_ai_admin_sessions(&json!([{
            "id": "550e8400-e29b-41d4-a716-446655440000",
            "username": "manager1",
            "userDisplayName": "Anna",
            "userRole": "MANAGER",
            "title": "Export",
            "messageCount": 4,
            "flagged": true,
            "riskLevel": "HIGH",
            "riskFlags": ["DATA_EXFIL_ATTEMPT"],
            "lastRiskSummary": "DATA_EXFIL_ATTEMPT: export all clients",
            "updatedAt": "2026-11-26T12:00:00Z"
        }]));
        assert_eq!(admin.len(), 1);
        assert!(admin[0].flagged);
        assert_eq!(localize_risk_flag(&admin[0].risk_flags[0]), "Database dump attempt");
        assert_eq!(localize_risk_level(&admin[0].risk_level), "High risk");
    }

    #[test]
    fn strips_markdown_and_localizes_roles_and_errors() {
        assert_eq!(strip_markdown_preview("**Hello** `world` #1", 40), "Hello world 1");
        assert_eq!(localize_role("ADMIN"), "Administrator");
        assert_eq!(localize_role("MANAGER"), "Manager");
        assert_eq!(localize_role("USER"), "User");
        assert!(localize_ai_error("401 invalid_api_key").contains("API key"));
    }
}
