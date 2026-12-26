//! AI CRM assistant chat view (`Page::Assistant`), session history modal,
//! and admin conversation oversight modal.
//!
//! Supports streaming deltas (`AiChat::append_stream_chunk`), full reply
//! finalization (`AiChat::apply_reply`), one-click prompt retries, collapsible
//! markdown sections (`<details>`), clickable CRM entity deep-links, tool
//! execution audit badges for admins, and an oversight modal for reviewing
//! employee AI conversations and risk flags.

use crate::components::animation::{
    any_animating, any_modal_visible, content_anim, modal_anim, restart_content_anim,
};
use crate::components::controls::{
    action_button, chip, close_circle_button, divider, modal_dialog, page_scroll,
    row_item_button_style, ButtonKind,
};
use crate::components::markdown::render_markdown;
use crate::components::styles::{bordered_surface_style, form_input_style, surface_card_style};
use crate::theme::{
    at, faded, label, rgb, rgba, spaced, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD,
};
use crate::views::shell::Page;
use crate::Message;
use corevia_core::ai::{
    localize_ai_error, localize_risk_flag, localize_risk_level,
    localize_role, localize_tool_name, AiAdminSessionDetail, AiAdminSessionSummary, AiChatReply,
    AiChatRole, AiChatSessionDetail, AiChatSessionSummary, AiMessage, AiStatus, AiToolExecution,
};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::text::LineHeight;
use crate::i18n::text;
use iced::widget::{button, column, container, row, space, text_input};
use iced::{Animation, Background, Border, Color, Element, Length, Padding, Size};
use std::collections::HashSet;
use std::time::Instant;

const QUICK_PROMPTS: &[(&str, &str)] = &[
    ("ai_chat.today_s_invoices", "ai_chat.find_all_invoices_from_today"),
    ("ai_chat.my_tasks", "ai_chat.show_my_active_and_overdue_tasks"),
    ("ai_chat.this_month_s_deals", "ai_chat.show_deals_for_this_month"),
    ("ai_chat.debtors", "ai_chat.show_list_of_overdue_debtors"),
];

/// Lightweight proactive Deal Copilot insight item displayed above the AI chat feed.
#[derive(Debug, Clone)]
pub struct CopilotInsightItem {
    pub id: i64,
    pub kind: String,
    pub severity: String,
    pub summary: String,
}

/// State for the AI assistant view, active conversation stream, session history
/// modal, and admin AI oversight modal.
pub struct AiChat {
    /// Backend AI configuration status, active model, role, and permitted actions.
    pub status: AiStatus,
    /// Whether the initial AI status query has completed.
    pub status_loaded: bool,
    /// Whether a prompt or retry request is currently executing.
    pub busy: bool,
    /// Timestamp when the current AI request started (drives the rotating native spinner).
    busy_since: Option<Instant>,
    /// Whether incremental SSE chunks are currently appending to the last message.
    pub streaming: bool,
    /// Current text inside the prompt composer input.
    pub input: String,
    /// When `true`, enriches AI prompts with PGVector RAG knowledge-base context.
    pub use_rag: bool,
    /// Selected reasoning effort level (`None` = model default / Auto).
    pub reasoning_effort: Option<String>,
    /// Proactive Deal Copilot insights fetched from `/api/ai/copilot`.
    pub copilot_insights: Vec<CopilotInsightItem>,
    /// Whether Deal Copilot analysis is currently refreshing.
    pub copilot_loading: bool,
    /// Ordered messages in the active conversation.
    pub messages: Vec<AiMessage>,
    /// Saved conversation summaries shown in the history modal.
    pub sessions: Vec<AiChatSessionSummary>,
    /// Whether the saved-sessions list is loading.
    pub sessions_loading: bool,
    /// Localized error string from loading or deleting chat sessions.
    pub sessions_error: String,
    /// Server UUID of the active conversation (`None` for an unsaved new chat).
    pub active_session_id: Option<String>,
    /// Prompt currently in flight, retained for retry if the request fails.
    pub pending_prompt: Option<String>,
    /// Last failed prompt eligible for one-click retry on the trailing error bubble.
    pub last_failed_prompt: Option<String>,
    /// Keys of expanded markdown `<details>` sections across rendered messages.
    pub expanded_sections: HashSet<String>,
    /// Per-message telemetry `(model, approx_tokens, latency_ms)` — no cost calculation.
    pub msg_meta: std::collections::HashMap<usize, (String, usize, u64)>,
    /// Cumulative estimated tokens used in the active chat session.
    pub total_tokens: usize,
    /// Message indices where the inline confirmation card was dismissed.
    pub dismissed_confirms: HashSet<usize>,
    /// User-saved custom prompt templates `(label, prompt)`.
    pub saved_prompts: Vec<(String, String)>,
    /// Whether the chat-history modal is open.
    pub history_open: bool,
    history_anim: Animation<bool>,
    /// Whether the admin AI oversight modal is open.
    pub oversight_open: bool,
    oversight_anim: Animation<bool>,
    /// Admin oversight session summaries matching the current filter.
    pub oversight_sessions: Vec<AiAdminSessionSummary>,
    /// Whether the oversight session list is loading.
    pub oversight_loading: bool,
    /// Localized error message for the admin oversight modal.
    pub oversight_error: String,
    /// When `true`, oversight shows only conversations flagged for risk.
    pub oversight_flagged_only: bool,
    /// Admin oversight search filter (username, UUID, topic, or risk).
    pub oversight_search: String,
    /// Detailed transcript currently selected inside the oversight modal.
    pub oversight_selected: Option<AiAdminSessionDetail>,
    /// Whether the selected oversight session transcript is loading.
    pub oversight_detail_loading: bool,
    content_anim: Animation<bool>,
}

impl AiChat {
    /// Creates an empty `AiChat` state with no active session and closed modals.
    pub fn new() -> Self {
        Self {
            status: AiStatus::default(),
            status_loaded: false,
            busy: false,
            busy_since: None,
            streaming: false,
            input: String::new(),
            use_rag: false,
            reasoning_effort: None,
            copilot_insights: Vec::new(),
            copilot_loading: false,
            messages: Vec::new(),
            sessions: Vec::new(),
            sessions_loading: false,
            sessions_error: String::new(),
            active_session_id: None,
            pending_prompt: None,
            last_failed_prompt: None,
            expanded_sections: HashSet::new(),
            msg_meta: std::collections::HashMap::new(),
            total_tokens: 0,
            dismissed_confirms: HashSet::new(),
            saved_prompts: Vec::new(),
            history_open: false,
            history_anim: modal_anim(),
            oversight_open: false,
            oversight_anim: modal_anim(),
            oversight_sessions: Vec::new(),
            oversight_loading: false,
            oversight_error: String::new(),
            oversight_flagged_only: false,
            oversight_search: String::new(),
            oversight_selected: None,
            oversight_detail_loading: false,
            content_anim: content_anim(),
        }
    }

    /// Toggles the expansion state of a markdown collapsible section by `key`.
    pub fn toggle_section(&mut self, key: String) {
        if !self.expanded_sections.remove(&key) {
            self.expanded_sections.insert(key);
        }
    }

    /// Resets all AI chat, session, and oversight state back to defaults.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Opens the chat history modal and ensures the oversight modal is closed.
    pub fn open_history(&mut self, now: Instant) {
        self.oversight_open = false;
        self.oversight_anim.go_mut(false, now);
        self.history_open = true;
        self.history_anim.go_mut(true, now);
    }

    /// Begins closing the chat history modal.
    pub fn close_history(&mut self, now: Instant) {
        self.history_open = false;
        self.history_anim.go_mut(false, now);
    }

    /// Opens the admin AI oversight modal and ensures the history modal is closed.
    pub fn open_oversight(&mut self, now: Instant) {
        self.history_open = false;
        self.history_anim.go_mut(false, now);
        self.oversight_open = true;
        self.oversight_anim.go_mut(true, now);
    }

    /// Closes the admin oversight modal and clears any selected session transcript.
    pub fn close_oversight(&mut self, now: Instant) {
        self.oversight_open = false;
        self.oversight_anim.go_mut(false, now);
        self.oversight_selected = None;
        self.oversight_detail_loading = false;
    }

    /// Returns `true` if either the history or oversight modal is visible or animating out.
    pub fn modal_visible(&self, now: Instant) -> bool {
        any_modal_visible(
            &[
                (self.history_open, &self.history_anim),
                (self.oversight_open, &self.oversight_anim),
            ],
            now,
        )
    }

    /// Handles `Escape` by backing out of an oversight transcript, closing the
    /// oversight modal, or closing the history modal.
    pub fn handle_escape(&mut self, now: Instant) -> bool {
        if self.oversight_open {
            if self.oversight_selected.is_some() {
                self.oversight_selected = None;
                return true;
            }
            self.close_oversight(now);
            return true;
        }
        if self.history_open {
            self.close_history(now);
            return true;
        }
        false
    }

    /// Clears the active conversation and restarts the body fade-in animation.
    pub fn start_new_chat(&mut self, now: Instant) {
        self.active_session_id = None;
        self.messages.clear();
        self.expanded_sections.clear();
        self.pending_prompt = None;
        self.last_failed_prompt = None;
        restart_content_anim(&mut self.content_anim, 260, now);
    }

    /// Applies a loaded `AiStatus` payload and marks status as initialized.
    pub fn apply_status(&mut self, status: AiStatus) {
        self.status = status;
        self.status_loaded = true;
    }

    /// Marks AI status as loaded but unconfigured after a status request failure.
    pub fn apply_status_error(&mut self) {
        self.status_loaded = true;
        self.status.configured = false;
    }

    /// Stores the fetched session list and clears loading/error state.
    pub fn apply_sessions(&mut self, sessions: Vec<AiChatSessionSummary>) {
        self.sessions = sessions;
        self.sessions_loading = false;
        self.sessions_error.clear();
    }

    /// Records a localized session-list error and clears the loading indicator.
    pub fn apply_sessions_error(&mut self, raw_error: String) {
        self.sessions_loading = false;
        self.sessions_error = localize_ai_error(&raw_error);
    }

    /// Loads a selected session transcript into the active conversation view.
    pub fn apply_session_detail(&mut self, detail: AiChatSessionDetail, now: Instant) {
        self.active_session_id = Some(detail.id);
        self.messages = detail.messages;
        self.expanded_sections.clear();
        self.pending_prompt = None;
        self.last_failed_prompt = None;
        self.busy = false;
        restart_content_anim(&mut self.content_anim, 260, now);
    }

    /// Removes a deleted session by `id` and resets the active chat if it was open.
    pub fn remove_session(&mut self, id: &str, now: Instant) {
        self.sessions.retain(|s| s.id != id);
        if self.active_session_id.as_deref() == Some(id) {
            self.start_new_chat(now);
        }
    }

    /// Appends a user prompt message, records it as pending, and sets `busy = true`.
    pub fn push_user_message(&mut self, content: String) {
        self.pending_prompt = Some(content.clone());
        self.last_failed_prompt = None;
        self.messages.push(AiMessage {
            role: AiChatRole::User,
            content,
            actions: Vec::new(),
            permission_denied: false,
            risk_flags: Vec::new(),
            is_error: false,
        });
        self.busy = true;
        self.busy_since = Some(Instant::now());
    }

    /// Pops the trailing error bubble and returns `Self::last_failed_prompt` for retry.
    pub fn prepare_retry(&mut self) -> Option<String> {
        let prompt = self.last_failed_prompt.take()?;
        if self.messages.last().is_some_and(|m| m.is_error) {
            self.messages.pop();
        }
        self.pending_prompt = Some(prompt.clone());
        self.busy = true;
        self.busy_since = Some(Instant::now());
        Some(prompt)
    }

    /// Cancels an in-flight AI request, resetting busy/streaming flags while preserving any
    /// partial response already streamed.
    pub fn cancel_generation(&mut self) {
        self.busy = false;
        self.busy_since = None;
        self.streaming = false;
        self.pending_prompt = None;
    }

    /// Finalizes a completed assistant turn, registering any newly created session
    /// summary and replacing an in-progress streamed message if present.
    pub fn apply_reply(&mut self, reply: AiChatReply) {
        let latency_ms = self
            .busy_since
            .map(|t| t.elapsed().as_millis() as u64)
            .unwrap_or(0);
        let prompt_chars = self.pending_prompt.as_deref().map(str::len).unwrap_or(0);
        self.busy = false;
        self.busy_since = None;
        self.streaming = false;
        self.pending_prompt = None;
        self.last_failed_prompt = None;
        if let Some(sid) = reply.session_id {
            self.active_session_id = Some(sid.clone());
            if !self.sessions.iter().any(|s| s.id == sid) {
                self.sessions.insert(
                    0,
                    AiChatSessionSummary {
                        id: sid,
                        title: if reply.session_title.is_empty() {
                            crate::i18n::t("ai_chat.new_conversation").to_string()
                        } else {
                            reply.session_title.clone()
                        },
                        updated_at: crate::i18n::t("ai_chat.just_now").to_string(),
                    },
                );
            }
        }
        let approx_tokens = ((prompt_chars + reply.reply.len()) / 4).max(1);
        let model_name = if !reply.model.is_empty() {
            self.status.model = reply.model.clone();
            reply.model
        } else {
            self.status.model.clone()
        };
        let assistant_msg = AiMessage {
            role: AiChatRole::Assistant,
            content: reply.reply,
            actions: reply.actions,
            permission_denied: reply.permission_denied,
            risk_flags: Vec::new(),
            is_error: false,
        };
        let target_idx = if let Some(last) = self.messages.last_mut()
            && last.role == AiChatRole::Assistant
            && !last.is_error
            && last.actions.is_empty()
        {
            *last = assistant_msg;
            self.messages.len() - 1
        } else {
            self.messages.push(assistant_msg);
            self.messages.len() - 1
        };
        self.msg_meta
            .insert(target_idx, (model_name, approx_tokens, latency_ms));
        self.total_tokens = self.total_tokens.saturating_add(approx_tokens);
    }

    /// Appends a streamed text delta to the active assistant bubble, creating one
    /// when the first non-empty chunk arrives.
    pub fn append_stream_chunk(&mut self, delta: &str) {
        if delta.is_empty() {
            return;
        }
        if !self.streaming {
            self.streaming = true;
            self.messages.push(AiMessage {
                role: AiChatRole::Assistant,
                content: delta.to_string(),
                actions: Vec::new(),
                permission_denied: false,
                risk_flags: Vec::new(),
                is_error: false,
            });
        } else if let Some(last) = self.messages.last_mut()
            && last.role == AiChatRole::Assistant
            && !last.is_error
        {
            last.content.push_str(delta);
        }
    }

    /// Discards any partial streamed assistant bubble, preserves the pending prompt
    /// for retry, and appends a localized error message bubble.
    pub fn apply_chat_error(&mut self, raw_error: String) {
        self.busy = false;
        self.busy_since = None;
        if self.streaming {
            self.streaming = false;
            if self
                .messages
                .last()
                .is_some_and(|m| m.role == AiChatRole::Assistant && !m.is_error)
            {
                self.messages.pop();
            }
        }
        self.last_failed_prompt = self.pending_prompt.take();
        self.messages.push(AiMessage {
            role: AiChatRole::Assistant,
            content: localize_ai_error(&raw_error),
            actions: Vec::new(),
            permission_denied: false,
            risk_flags: Vec::new(),
            is_error: true,
        });
    }

    /// Returns the last 16 non-error `(role, content)` pairs as context for a new prompt.
    pub fn history_for_api(&self) -> Vec<(String, String)> {
        let len = self.messages.len();
        let skip = len.saturating_sub(16);
        self.messages[skip..]
            .iter()
            .filter(|m| !m.is_error)
            .map(|m| (m.role.as_api_str().to_string(), m.content.clone()))
            .collect()
    }

    /// Returns up to 16 prior non-error `(role, content)` pairs excluding the failed
    /// user prompt itself, suitable for retrying the last turn.
    pub fn history_for_retry(&self) -> Vec<(String, String)> {
        let non_error: Vec<(String, String)> = self
            .messages
            .iter()
            .filter(|m| !m.is_error)
            .map(|m| (m.role.as_api_str().to_string(), m.content.clone()))
            .collect();
        let trimmed_len = non_error.len().saturating_sub(1);
        let skip = trimmed_len.saturating_sub(16);
        non_error[skip..trimmed_len].to_vec()
    }

    /// Returns `true` while content, modal, or active spinner animations are running.
    pub fn animating(&self, now: Instant) -> bool {
        self.busy
            || any_animating(
                &[&self.content_anim, &self.history_anim, &self.oversight_anim],
                now,
            )
    }
}

/// Formats an ISO-8601 session timestamp (`YYYY-MM-DDTHH:MM...`) as `DD.MM.YYYY · HH:MM`.
fn format_session_date(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 16 {
        let date = &trimmed[..10];
        let time = &trimmed[11..16];
        let parts: Vec<&str> = date.split('-').collect();
        if parts.len() == 3 {
            return format!("{}.{}.{} · {}", parts[2], parts[1], parts[0], time);
        }
    }
    trimmed.to_string()
}

/// Renders a tool execution audit pill (`OK`, `DENIED`, or `ERROR`) attached to
/// an assistant response for users with `can_configure` privileges.
fn tool_badge<'a>(exec: &'a AiToolExecution, alpha: f32) -> Element<'a, Message> {
    let (accent, prefix) = match exec.status.as_str() {
        "OK" => (rgb(0x8faf9a), "✓"),
        "DENIED" => (rgb(0xe18b79), "✕ No permission:"),
        _ => (rgb(0xd9a857), "!"),
    };

    let bg = faded(
        Color {
            r: accent.r,
            g: accent.g,
            b: accent.b,
            a: 0.14,
        },
        alpha,
    );
    let border = faded(
        Color {
            r: accent.r,
            g: accent.g,
            b: accent.b,
            a: 0.36,
        },
        alpha,
    );

    let tool_label = localize_tool_name(&exec.tool);
    let mut parts: Vec<Element<'a, Message>> = vec![text(format!("{prefix} {tool_label}"))
        .font(FONT_SEMIBOLD)
        .size(9.5)
        .color(faded(accent, alpha))
        .into()];

    if exec.status == "DENIED" || exec.status == "ERROR" {
        let raw_summary = localize_ai_error(&exec.summary);
        let lower = raw_summary.to_ascii_lowercase();
        let clean_summary = if lower.contains("statementcallback")
            || lower.contains("bad sql grammar")
            || lower.contains("select * from")
        {
            crate::i18n::t("ai.crm_query_error").to_string()
        } else {
            let first_line = raw_summary.lines().next().unwrap_or("").trim();
            if first_line.chars().count() > 90 {
                let truncated: String = first_line.chars().take(87).collect();
                format!("{truncated}...")
            } else {
                first_line.to_string()
            }
        };
        parts.push(
            text(clean_summary)
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0xc8c4bf), alpha))
                .into(),
        );
    }

    container(row(parts).spacing(6.0).align_y(Vertical::Center))
        .padding(Padding {
            top: 4.0,
            bottom: 4.0,
            left: 9.0,
            right: 9.0,
        })
        .style(bordered_surface_style(bg, border, 8.0, 1.0))
        .into()
}

/// Estimates a responsive bubble width from the longest markdown line after stripping markers.
fn estimate_text_width(text_str: &str, min_w: f32, max_w: f32) -> f32 {
    let max_chars = text_str
        .lines()
        .map(|l| {
            l.trim()
                .replace("**", "")
                .replace('`', "")
                .chars()
                .count()
        })
        .max()
        .unwrap_or(0);
    ((max_chars as f32) * 6.0 + 36.0).clamp(min_w, max_w)
}

/// Strips Markdown formatting while preserving clean line breaks for plain-text clipboard copy.
fn markdown_to_plain_text(md: &str) -> String {
    md.lines()
        .map(|line| {
            let trimmed = line.trim_start();
            let stripped_heading = trimmed.trim_start_matches('#').trim_start();
            stripped_heading
                .replace("**", "")
                .replace("__", "")
                .replace('`', "")
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// Shortens long provider/model IDs (e.g. `org/model-name:free`) for compact single-line footers.
fn compact_model_name(model: &str) -> String {
    let base = model.rsplit('/').next().unwrap_or(model);
    let base = base.strip_suffix(":free").unwrap_or(base).trim();
    if base.is_empty() {
        return "AI".to_string();
    }
    if base.chars().count() > 20 {
        let short: String = base.chars().take(19).collect();
        format!("{short}…")
    } else {
        base.to_string()
    }
}

/// Minimal vector copy-icon (two overlapping rounded rectangles) for compact icon buttons.
struct CopyIconGlyph {
    color: Color,
}

impl<M> iced::widget::canvas::Program<M> for CopyIconGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        use iced::widget::canvas::{Frame, LineCap, LineJoin, Path, Stroke};
        use iced::Point;

        let mut frame = Frame::new(renderer, bounds.size());
        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width(1.25)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        // Front document rectangle
        let front = Path::rounded_rectangle(
            Point::new(4.5, 4.5),
            iced::Size::new(6.5, 7.5),
            1.4.into(),
        );
        frame.stroke(&front, stroke);

        // Back offset corner
        let back = Path::new(|b| {
            b.move_to(Point::new(2.5, 9.0));
            b.line_to(Point::new(2.5, 3.0));
            b.line_to(Point::new(8.5, 3.0));
        });
        frame.stroke(&back, stroke);

        vec![frame.into_geometry()]
    }
}

/// Extracts 2..=12 short bulleted or numbered options ONLY when the AI reply is actually
/// asking the user to pick/clarify (ignoring `Key: Value` metric summaries).
fn extract_ai_choices(content: &str) -> Vec<String> {
    let lower = content.to_lowercase();
    let asks_choice = content.contains('?')
        || lower.contains("уточните")
        || lower.contains("выберите")
        || lower.contains("что именно")
        || lower.contains("choose")
        || lower.contains("select")
        || lower.contains("which");
    if !asks_choice {
        return Vec::new();
    }

    let mut choices = Vec::new();
    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('|') {
            continue;
        }
        let item = if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("• "))
            .or_else(|| trimmed.strip_prefix("* "))
        {
            Some(rest)
        } else {
            let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
            if digits > 0 && digits <= 2 {
                trimmed[digits..]
                    .strip_prefix(". ")
                    .or_else(|| trimmed[digits..].strip_prefix(") "))
            } else {
                None
            }
        };
        if let Some(text_part) = item {
            let clean = text_part
                .replace("**", "")
                .replace('`', "")
                .trim()
                .trim_end_matches([';', '.', ','])
                .trim()
                .to_string();
            // Skip "Metric: 123" summary lines
            if let Some((_, rhs)) = clean.split_once(": ") {
                let r = rhs.trim();
                if r.chars().next().is_some_and(|c| c.is_ascii_digit() || c == '-' || c == '€' || c == '$' || c == '₽') {
                    continue;
                }
            }
            let char_count = clean.chars().count();
            if (2..=72).contains(&char_count) && !choices.contains(&clean) {
                choices.push(clean);
            }
        }
    }
    if (2..=12).contains(&choices.len()) {
        choices
    } else {
        Vec::new()
    }
}

/// Detects whether an AI reply is asking the user to confirm an action before execution.
fn needs_action_confirmation(content: &str) -> bool {
    let lower = content.to_lowercase();
    (lower.contains("подтверд")
        || lower.contains("confirm")
        || lower.contains("пацвердз")
        || lower.contains("выполнить?")
        || lower.contains("создать?")
        || lower.contains("отправить?")
        || lower.contains("proceed?"))
        && content.len() < 1600
}

/// Renders a user or assistant message bubble with markdown content, optional
/// retry button on errors, clickable quick-choice buttons, confirm card,
/// telemetry footer (model · tokens · latency, no cost), and copy-markdown action.
#[allow(clippy::too_many_arguments)]
fn message_bubble<'a>(
    msg: &'a AiMessage,
    msg_idx: usize,
    expanded_sections: &'a HashSet<String>,
    meta: Option<&'a (String, usize, u64)>,
    show_tools: bool,
    show_retry: bool,
    show_choices: bool,
    show_confirm: bool,
    alpha: f32,
) -> Element<'a, Message> {
    match msg.role {
        AiChatRole::User => {
            let target_w = estimate_text_width(&msg.content, 110.0, 620.0);
            let bubble = container(
                column![
                    text("ai_chat.you")
                        .font(FONT_SEMIBOLD)
                        .size(9.5)
                        .color(faded(rgb(0xd97757), alpha)),
                    text(msg.content.as_str())
                        .font(FONT)
                        .size(12.0)
                        .line_height(LineHeight::Relative(1.45))
                        .color(faded(rgb(0xf5f2ee), alpha)),
                ]
                .spacing(4.0)
                .width(Length::Fill),
            )
            .padding(Padding {
                top: 12.0,
                bottom: 12.0,
                left: 15.0,
                right: 15.0,
            })
            .width(Length::Fill)
            .max_width(target_w)
            .style(bordered_surface_style(
                rgba(0xd9775722),
                rgba(0xd9775755),
                12.0,
                alpha,
            ));

            container(bubble)
                .width(Length::Fill)
                .align_x(Horizontal::Right)
                .into()
        }
        AiChatRole::Assistant => {
            let mut body: Vec<Element<'a, Message>> = Vec::new();

            let mut header_row: Vec<Element<'a, Message>> = vec![text("Corevia AI")
                .font(FONT_SEMIBOLD)
                .size(9.5)
                .color(faded(
                    if msg.is_error || msg.permission_denied {
                        rgb(0xe18b79)
                    } else {
                        rgb(0xd97757)
                    },
                    alpha,
                ))
                .into()];

            if msg.permission_denied {
                header_row.push(chip("ai_chat.access_restricted", rgb(0xe18b79), alpha));
            } else if msg.is_error {
                header_row.push(chip("ai_chat.request_error", rgb(0xe18b79), alpha));
            }

            body.push(
                row(header_row)
                    .spacing(8.0)
                    .align_y(Vertical::Center)
                    .into(),
            );

            let section_prefix = format!("m{msg_idx}");
            body.push(render_markdown(
                msg.content.as_str(),
                if msg.is_error {
                    rgb(0xe18b79)
                } else {
                    rgb(0xeae6e1)
                },
                alpha,
                &section_prefix,
                expanded_sections,
                Message::AiToggleSection,
                Message::AiLinkClicked,
            ));

            if show_choices && !msg.is_error && !msg.permission_denied {
                let choices = extract_ai_choices(&msg.content);
                if !choices.is_empty() {
                    body.push(divider(rgba(0xffffff14), alpha));
                    body.push(
                        text("ai_chat.quick_choices")
                            .font(FONT_SEMIBOLD)
                            .size(9.5)
                            .color(faded(rgb(0xd97757), alpha))
                            .into(),
                    );
                    let choice_buttons: Vec<Element<'a, Message>> = choices
                        .into_iter()
                        .map(|choice| {
                            let label_text = choice.clone();
                            button(
                                text(label_text)
                                    .font(FONT_MEDIUM)
                                    .size(10.5)
                                    .color(faded(rgb(0xf0ece8), alpha)),
                            )
                            .padding([5.0, 10.0])
                            .on_press(Message::AiQuickPrompt(choice))
                            .style(move |_, status| {
                                let hovered = matches!(
                                    status,
                                    button::Status::Hovered | button::Status::Pressed
                                );
                                button::Style {
                                    background: Some(Background::Color(faded(
                                        if hovered { rgb(0x30231f) } else { rgb(0x212428) },
                                        alpha,
                                    ))),
                                    text_color: faded(rgb(0xf0ece8), alpha),
                                    border: Border {
                                        color: faded(
                                            if hovered { rgb(0xd97757) } else { rgba(0xffffff1c) },
                                            alpha,
                                        ),
                                        width: 1.0,
                                        radius: 8.0.into(),
                                    },
                                    ..button::Style::default()
                                }
                            })
                            .into()
                        })
                        .collect();
                    body.push(row(choice_buttons).spacing(6.0).wrap().into());
                }
            }

            if show_confirm && !msg.is_error && !msg.permission_denied && needs_action_confirmation(&msg.content) {
                body.push(
                    container(
                        row![
                            text("ai_chat.confirm_action_title")
                                .font(FONT_SEMIBOLD)
                                .size(10.5)
                                .color(faded(rgb(0xf0ece8), alpha))
                                .width(Length::Fill),
                            container(action_button(
                                "ai_chat.confirm_btn",
                                ButtonKind::Primary,
                                28.0,
                                false,
                                Message::AiQuickPrompt(crate::i18n::t("ai_chat.confirm_btn").to_string()),
                                alpha,
                            ))
                            .width(108.0),
                            container(action_button(
                                "ai_chat.dismiss_btn",
                                ButtonKind::Default,
                                28.0,
                                false,
                                Message::AiDismissConfirm(msg_idx),
                                alpha,
                            ))
                            .width(92.0),
                        ]
                        .spacing(8.0)
                        .align_y(Vertical::Center),
                    )
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(bordered_surface_style(
                        rgba(0xd9775718),
                        rgba(0xd9775755),
                        8.0,
                        alpha,
                    ))
                    .into(),
                );
            }

            if !msg.is_error {
                let mut footer_items: Vec<Element<'a, Message>> = Vec::new();
                if let Some((model, tokens, latency_ms)) = meta {
                    let lat = if *latency_ms >= 1000 {
                        format!("{:.1}s", *latency_ms as f64 / 1000.0)
                    } else {
                        format!("{latency_ms}ms")
                    };
                    let meta_text = format!(
                        "{} · ~{} {} · {}",
                        compact_model_name(model),
                        tokens,
                        crate::i18n::t("ai_chat.tokens_unit"),
                        lat,
                    );
                    footer_items.push(
                        text(meta_text)
                            .font(FONT_LIGHT)
                            .size(9.5)
                            .color(faded(rgb(0x898d91), alpha))
                            .width(Length::Fill)
                            .into(),
                    );
                } else {
                    footer_items.push(space().width(Length::Fill).into());
                }
                let plain_copy = markdown_to_plain_text(&msg.content);
                footer_items.push(
                    button(
                        iced::widget::Canvas::new(CopyIconGlyph {
                            color: faded(rgb(0xa8a39e), alpha),
                        })
                        .width(14.0)
                        .height(14.0),
                    )
                    .padding([5.0, 6.0])
                    .on_press(Message::CopyText {
                        value: plain_copy,
                        label: crate::i18n::t("ui.copy").to_string(),
                    })
                    .style(crate::components::controls::row_item_button_style(false, alpha))
                    .into(),
                );
                body.push(
                    row(footer_items)
                        .spacing(8.0)
                        .align_y(Vertical::Center)
                        .width(Length::Fill)
                        .into(),
                );
            }

            if show_retry {
                body.push(
                    container(action_button(
                        "ai_chat.retry",
                        ButtonKind::Primary,
                        32.0,
                        false,
                        Message::AiRetry,
                        alpha,
                    ))
                    .width(122.0)
                    .padding(Padding {
                        top: 4.0,
                        ..Padding::ZERO
                    })
                    .into(),
                );
            }

            if show_tools && !msg.actions.is_empty() {
                body.push(divider(rgba(0xffffff14), alpha));
                let mut action_col: Vec<Element<'a, Message>> = Vec::with_capacity(msg.actions.len());
                for exec in &msg.actions {
                    action_col.push(tool_badge(exec, alpha));
                }
                body.push(column(action_col).spacing(6.0).into());
            }

            let has_wide_block = (msg.content.contains('|') && msg.content.contains("---"))
                || msg.content.to_ascii_lowercase().contains("<details")
                || msg.content.contains("```");

            let min_w = if msg.permission_denied || msg.is_error {
                260.0
            } else if meta.is_some() {
                290.0
            } else if show_tools && !msg.actions.is_empty() {
                230.0
            } else {
                180.0
            };

            let target_w = if has_wide_block {
                1040.0
            } else {
                estimate_text_width(&msg.content, min_w, 740.0)
            };

            let card_el = if msg.permission_denied || msg.is_error {
                container(column(body).spacing(8.0).width(Length::Fill))
                    .padding(14.0)
                    .width(Length::Fill)
                    .max_width(target_w)
                    .style(bordered_surface_style(
                        rgb(0x241c1b),
                        rgb(0x654039),
                        12.0,
                        alpha,
                    ))
            } else {
                container(column(body).spacing(8.0).width(Length::Fill))
                    .padding(15.0)
                    .width(Length::Fill)
                    .max_width(target_w)
                    .style(surface_card_style(alpha))
            };

            card_el.into()
        }
    }
}

/// Renders a saved session row inside the chat history modal with selection and delete actions.
fn history_modal_item<'a>(
    session: &'a AiChatSessionSummary,
    active: bool,
    busy: bool,
    alpha: f32,
) -> Element<'a, Message> {
    let date_label = format_session_date(&session.updated_at);

    let mut title_row: Vec<Element<'a, Message>> = vec![text(session.title.as_str())
        .font(if active { FONT_SEMIBOLD } else { FONT_MEDIUM })
        .size(11.5)
        .line_height(LineHeight::Relative(1.35))
        .color(faded(
            if active { rgb(0xf5f2ee) } else { rgb(0xe0dcd7) },
            alpha,
        ))
        .into()];

    if active {
        title_row.push(chip("common.current", rgb(0xd97757), alpha));
    }

    let select_btn = button(
        column![
            row(title_row)
                .spacing(8.0)
                .align_y(Vertical::Center)
                .width(Length::Fill),
            text(date_label)
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x898d91), alpha)),
        ]
        .spacing(4.0)
        .width(Length::Fill),
    )
    .padding(Padding {
        top: 11.0,
        bottom: 11.0,
        left: 14.0,
        right: 12.0,
    })
    .width(Length::Fill)
    .on_press_maybe((!busy).then_some(Message::AiSelectSession(session.id.clone())))
    .style(row_item_button_style(!busy, alpha));

    let delete_btn: Element<'a, Message> = if busy {
        container(space()).width(34.0).height(34.0).into()
    } else {
        close_circle_button(Message::AiDeleteSession(session.id.clone()), alpha)
    };

    row![select_btn, delete_btn]
        .spacing(8.0)
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into()
}

/// Maps an AI oversight risk level (`HIGH`, `MEDIUM`, `LOW`) to its badge color.
fn risk_color(level: &str) -> Color {
    match level {
        "HIGH" => rgb(0xe18b79),
        "MEDIUM" => rgb(0xd9a857),
        "LOW" => rgb(0x7fa8d1),
        _ => rgb(0x8faf9a),
    }
}

/// Returns the first 8 characters of a session UUID for compact display.
fn short_uuid(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

/// Renders the admin AI conversation oversight modal, switching between the
/// searchable/flagged session list and a selected session's full transcript.
fn oversight_modal_view<'a>(
    a: &'a AiChat,
    size: Size,
    progress: f32,
    shell_alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let alpha = progress * shell_alpha;

    if let Some(detail) = &a.oversight_selected {
        let mut header_chips: Vec<Element<'a, Message>> = vec![
            chip(
                format!("@{} · {}", detail.username, localize_role(&detail.user_role)),
                rgb(0x7fa8d1),
                alpha,
            ),
            chip(
                localize_risk_level(&detail.risk_level),
                risk_color(&detail.risk_level),
                alpha,
            ),
        ];
        for flag in &detail.risk_flags {
            header_chips.push(chip(localize_risk_flag(flag), rgb(0xe18b79), alpha));
        }

        let mut rows: Vec<Element<'a, Message>> = vec![
            row(header_chips).spacing(6.0).into(),
            text(format!("{}: {}", crate::i18n::t("ai_chat.session_uuid"), detail.id))
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x898d91), alpha))
                .into(),
            divider(rgba(0xffffff14), alpha),
        ];

        for msg in &detail.messages {
            let is_user = msg.role == AiChatRole::User;
            let role_label = if is_user {
                format!("@{} ({})", detail.username, detail.user_display_name)
            } else {
                crate::i18n::t("common.ai_assistant").to_string()
            };
            let mut block: Vec<Element<'a, Message>> = vec![
                text(role_label)
                    .font(FONT_SEMIBOLD)
                    .size(10.0)
                    .color(faded(
                        if is_user { rgb(0xd97757) } else { rgb(0x8faf9a) },
                        alpha,
                    ))
                    .into(),
                text(&msg.content)
                    .font(FONT)
                    .size(11.0)
                    .line_height(LineHeight::Relative(1.45))
                    .color(faded(rgb(0xf0ece8), alpha))
                    .into(),
            ];

            if !msg.risk_flags.is_empty() {
                let flags_row: Vec<Element<'a, Message>> = msg
                    .risk_flags
                    .iter()
                    .map(|f| chip(localize_risk_flag(f), rgb(0xe18b79), alpha))
                    .collect();
                block.push(row(flags_row).spacing(6.0).into());
            }

            if !msg.actions.is_empty() {
                let badges: Vec<Element<'a, Message>> = msg
                    .actions
                    .iter()
                    .map(|exec| tool_badge(exec, alpha))
                    .collect();
                block.push(column(badges).spacing(4.0).into());
            }

            rows.push(
                container(column(block).spacing(6.0).width(Length::Fill))
                    .padding(12.0)
                    .width(Length::Fill)
                    .style(bordered_surface_style(
                        if !msg.risk_flags.is_empty() {
                            rgba(0xe18b7916)
                        } else if is_user {
                            rgba(0xd9775712)
                        } else {
                            rgba(0xffffff06)
                        },
                        if !msg.risk_flags.is_empty() {
                            rgba(0xe18b7944)
                        } else {
                            rgba(0xffffff14)
                        },
                        10.0,
                        alpha,
                    ))
                    .into(),
            );
        }

        let body = column(rows).spacing(8.0).width(Length::Fill).into();
        let footer = row![
            container(action_button(
                "ai_chat.back_to_list",
                ButtonKind::Default,
                40.0,
                false,
                Message::AiOversightBackToList,
                alpha,
            ))
            .width(136.0),
            space().width(Length::Fill),
            container(action_button(
                "common.close",
                ButtonKind::Primary,
                40.0,
                false,
                Message::AiCloseOversight,
                alpha,
            ))
            .width(120.0),
        ]
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into();

        return modal_dialog(
            size,
            760.0,
            640.0,
            progress,
            shell_alpha,
            detail.title.as_str(),
            Some(format!("{} @{}", crate::i18n::t("ai_chat.viewing_conversation"), detail.username)),
            Some(chip(short_uuid(&detail.id), rgb(0xd97757), alpha)),
            body,
            None,
            footer,
            Message::AiCloseOversight,
            Message::Noop,
        );
    }

    let filter_bar = row![
        container(
            text_input(
                crate::i18n::t("ai_chat.search_by_user_uuid_topic_or_risk"),
                &a.oversight_search
            )
            .font(FONT)
            .size(11)
            .padding(10.0)
            .on_input(Message::AiOversightSearchChanged)
            .on_submit(Message::AiOversightRefresh)
            .style(form_input_style(alpha)),
        )
        .width(Length::Fill),
        container(action_button(
            if a.oversight_flagged_only {
                "ai_chat.risks_only"
            } else {
                "ai_chat.all_chats"
            },
            if a.oversight_flagged_only {
                ButtonKind::Primary
            } else {
                ButtonKind::Default
            },
            38.0,
            a.oversight_loading,
            Message::AiOversightToggleFlagged,
            alpha,
        ))
        .width(148.0),
        container(crate::components::controls::refresh_button(
            38.0,
            a.oversight_loading,
            Message::AiOversightRefresh,
            alpha,
            now,
        ))
        .width(148.0),
    ]
    .spacing(8.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let mut items: Vec<Element<'a, Message>> = vec![filter_bar.into()];

    if a.oversight_loading || a.oversight_detail_loading {
        items.push(
            container(
                text("ai_chat.loading_employee_chats")
                    .font(FONT_LIGHT)
                    .size(11.0)
                    .color(faded(rgb(0x898d91), alpha)),
            )
            .padding(14.0)
            .into(),
        );
    } else if a.oversight_sessions.is_empty() && a.oversight_error.is_empty() {
        items.push(
            container(
                text("ai_chat.no_conversations_match_the_selected_filters")
                    .font(FONT_LIGHT)
                    .size(11.0)
                    .color(faded(rgb(0x898d91), alpha)),
            )
            .padding(16.0)
            .width(Length::Fill)
            .style(bordered_surface_style(
                rgba(0xffffff05),
                rgba(0xffffff12),
                10.0,
                alpha,
            ))
            .into(),
        );
    } else {
        for s in &a.oversight_sessions {
            let mut top_chips: Vec<Element<'a, Message>> = vec![
                text(format!("@{} · {}", s.username, s.user_display_name))
                    .font(FONT_SEMIBOLD)
                    .size(11.0)
                    .color(faded(rgb(0xf0ece8), alpha))
                    .into(),
                chip(localize_role(&s.user_role), rgb(0x7fa8d1), alpha),
                chip(
                    localize_risk_level(&s.risk_level),
                    risk_color(&s.risk_level),
                    alpha,
                ),
            ];
            for flag in s.risk_flags.iter().take(2) {
                top_chips.push(chip(localize_risk_flag(flag), rgb(0xe18b79), alpha));
            }

            let mut card_col: Vec<Element<'a, Message>> = vec![
                row(top_chips)
                    .spacing(6.0)
                    .align_y(Vertical::Center)
                    .into(),
                text(format!("{} · {} {} · UUID {} · {}", s.title, s.message_count, crate::i18n::t("ai_chat.msgs"), short_uuid(&s.id), format_session_date(&s.updated_at)
                ))
                .font(FONT_LIGHT)
                .size(10.0)
                .color(faded(rgb(0xa5a19d), alpha))
                .into(),
            ];

            if !s.last_risk_summary.is_empty() {
                card_col.push(
                    text(&s.last_risk_summary)
                        .font(FONT_LIGHT)
                        .size(9.5)
                        .color(faded(rgb(0xe18b79), alpha))
                        .into(),
                );
            }

            items.push(
                button(column(card_col).spacing(4.0).width(Length::Fill))
                    .padding(12.0)
                    .width(Length::Fill)
                    .on_press(Message::AiOversightSelectSession(s.id.clone()))
                    .style(row_item_button_style(true, alpha))
                    .into(),
            );
        }
    }

    let flagged_count = a.oversight_sessions.iter().filter(|s| s.flagged).count();
    let badge_text = if flagged_count > 0 {
        format!("{} · {} {}", a.oversight_sessions.len(), flagged_count, crate::i18n::t("ai_chat.risk"))
    } else {
        format!("{}", a.oversight_sessions.len())
    };

    let footer = row![
        space().width(Length::Fill),
        container(action_button(
            "common.close",
            ButtonKind::Default,
            40.0,
            false,
            Message::AiCloseOversight,
            alpha,
        ))
        .width(120.0),
    ]
    .align_y(Vertical::Center)
    .width(Length::Fill)
    .into();

    modal_dialog(
        size,
        760.0,
        640.0,
        progress,
        shell_alpha,
        "ai_chat.ai_conversation_oversight",
        Some(crate::i18n::t("ai_chat.monitor_all_employee_uuid_sessions_deletion_atte").to_string()),
        Some(chip(
            badge_text,
            if flagged_count > 0 {
                rgb(0xe18b79)
            } else {
                rgb(0x8faf9a)
            },
            alpha,
        )),
        column(items).spacing(8.0).width(Length::Fill).into(),
        (!a.oversight_error.is_empty()).then_some(a.oversight_error.as_str()),
        footer,
        Message::AiCloseOversight,
        Message::Noop,
    )
}

/// Renders either the admin AI oversight modal or the user's chat history modal.
pub fn modal_view<'a>(
    a: &'a AiChat,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let oversight_p = a.oversight_anim.interpolate(0.0, 1.0, now);
    if a.oversight_open || oversight_p > 0.01 {
        return oversight_modal_view(a, size, oversight_p, shell_alpha, now);
    }

    let progress = a.history_anim.interpolate(0.0, 1.0, now);
    let alpha = progress * shell_alpha;

    let mut list_items: Vec<Element<'a, Message>> = Vec::new();
    if a.sessions_loading && a.sessions.is_empty() {
        list_items.push(
            container(
                text("ai_chat.loading_chat_history")
                    .font(FONT_LIGHT)
                    .size(11.0)
                    .color(faded(rgb(0x898d91), alpha)),
            )
            .padding(14.0)
            .into(),
        );
    } else if a.sessions.is_empty() && a.sessions_error.is_empty() {
        list_items.push(
            container(
                column![
                    text("ai_chat.history_is_empty")
                        .font(FONT_SEMIBOLD)
                        .size(12.5)
                        .color(faded(rgb(0xe8e4df), alpha)),
                    text("ai_chat.send_your_first_prompt_to_the_ai_assistant_and_t")
                        .font(FONT_LIGHT)
                        .size(10.5)
                        .line_height(LineHeight::Relative(1.45))
                        .color(faded(rgb(0x898d91), alpha)),
                ]
                .spacing(6.0),
            )
            .padding(16.0)
            .width(Length::Fill)
            .style(bordered_surface_style(
                rgba(0xffffff05),
                rgba(0xffffff12),
                10.0,
                alpha,
            ))
            .into(),
        );
    } else {
        for session in &a.sessions {
            list_items.push(history_modal_item(
                session,
                a.active_session_id.as_deref() == Some(session.id.as_str()),
                a.busy,
                alpha,
            ));
        }
    }

    let body = column(list_items).spacing(8.0).width(Length::Fill).into();

    let footer = row![
        container(action_button(
            "common.close",
            ButtonKind::Default,
            40.0,
            false,
            Message::AiCloseHistory,
            alpha,
        ))
        .width(120.0),
        space().width(Length::Fill),
        container(action_button(
            "common.new_chat",
            ButtonKind::Primary,
            40.0,
            a.busy,
            Message::AiNewChat,
            alpha,
        ))
        .width(136.0),
    ]
    .align_y(Vertical::Center)
    .width(Length::Fill)
    .into();

    modal_dialog(
        size,
        560.0,
        560.0,
        progress,
        shell_alpha,
        "ai_chat.chat_history",
        Some(crate::i18n::t("ai_chat.select_a_conversation_to_continue_or_start_a_new").to_string()),
        Some(chip(format!("{}", a.sessions.len()), rgb(0xd97757), alpha)),
        body,
        (!a.sessions_error.is_empty()).then_some(a.sessions_error.as_str()),
        footer,
        Message::AiCloseHistory,
        Message::Noop,
    )
}

/// Renders the AI assistant page with role/configuration header actions, welcome
/// quick prompts, scrollable markdown message feed, and prompt composer.
#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    a: &'a AiChat,
    mention_clients: &'a [corevia_core::clients::ClientEntry],
    mention_orders: &'a [corevia_core::orders::OrderEntry],
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let page_padding = (ww * 0.035).clamp(16.0, 34.0);
    let title_size = crate::theme::page_title_size(ww);
    let content_t = a.content_anim.interpolate(0.0, 1.0, now);
    let body_alpha = alpha * content_t;

    let mut header_actions: Vec<Element<'a, Message>> = Vec::new();
    if a.status.can_configure {
        if !a.status_loaded {
            header_actions.push(chip("common.loading", rgb(0xa5a19d), alpha));
        } else if !a.status.configured {
            header_actions.push(chip("common.not_configured", rgb(0xe18b79), alpha));
        }
    }
    if a.status.configured {
        header_actions.push(crate::components::controls::hover_hint(
            container(crate::components::controls::refresh_button_labeled(
                "ai_chat.copilot_scan",
                36.0,
                a.copilot_loading,
                Message::AiCopilotRefresh,
                alpha,
                now,
            ))
            .width(152.0),
            "tip.ai_copilot",
            alpha,
        ));
        header_actions.push(
            container(action_button(
                "ai_chat.history",
                ButtonKind::Default,
                36.0,
                a.busy,
                Message::AiOpenHistory,
                alpha,
            ))
            .width(102.0)
            .into(),
        );
        header_actions.push(
            container(action_button(
                "common.new_chat",
                ButtonKind::Default,
                36.0,
                a.busy,
                Message::AiNewChat,
                alpha,
            ))
            .width(108.0)
            .into(),
        );
    }
    if a.status.can_configure {
        header_actions.push(crate::components::controls::hover_hint(
            container(action_button(
                "common.ai_oversight",
                ButtonKind::Default,
                36.0,
                false,
                Message::AiOpenOversight,
                alpha,
            ))
            .width(126.0),
            "tip.ai_oversight",
            alpha,
        ));
    }

    let heading_text = column![
        container(crate::components::controls::page_title_with_help(
            "common.ai_assistant",
            "help.page.ai",
            title_size,
            alpha,
        ))
            .width(Length::Fill)
            .height(38.0),
        container(
            label(
                "ai_chat.date_search_analytics_and_data_management_inside",
                10.0,
                faded(rgb(0x898d91), alpha),
            )
            .font(FONT_LIGHT),
        )
        .width(Length::Fill)
        .height(22.0),
    ]
    .width(Length::Fill);

    let header_bar = row![
        heading_text,
        row(header_actions)
            .spacing(8.0)
            .align_y(Vertical::Center),
    ]
    .spacing(12.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let mut feed_items: Vec<Element<'a, Message>> = Vec::new();
    if !a.copilot_insights.is_empty() {
        let mut insight_rows: Vec<Element<'a, Message>> = Vec::new();
        for ins in a.copilot_insights.iter().take(5) {
            let sev_color = match ins.severity.as_str() {
                "HIGH" => rgb(0xe18b79),
                "MEDIUM" => rgb(0xd9a857),
                _ => rgb(0x8faf9a),
            };
            let id = ins.id;
            insight_rows.push(
                row![
                    chip(ins.kind.clone(), sev_color, body_alpha),
                    text(ins.summary.clone())
                        .font(FONT)
                        .size(11.0)
                        .color(faded(rgb(0xe8e4df), body_alpha))
                        .width(Length::Fill),
                    close_circle_button(Message::AiCopilotDismiss(id), body_alpha),
                ]
                .spacing(10.0)
                .align_y(Vertical::Center)
                .width(Length::Fill)
                .into(),
            );
        }
        feed_items.push(
            container(
                column![
                    text("ai_chat.copilot_title")
                        .font(FONT_SEMIBOLD)
                        .size(11.5)
                        .color(faded(rgb(0xd97757), body_alpha)),
                    column(insight_rows).spacing(8.0).width(Length::Fill),
                ]
                .spacing(8.0)
                .width(Length::Fill),
            )
            .padding(14.0)
            .width(Length::Fill)
            .style(bordered_surface_style(
                rgba(0xd9775712),
                rgba(0xd9775740),
                12.0,
                body_alpha,
            ))
            .into(),
        );
    }

    if a.status_loaded && !a.status.configured {
        let not_configured_parts: Vec<Element<'a, Message>> = vec![
            text(spaced("ai_chat.system_not_configured", 0.6, 9.5))
                .font(FONT_SEMIBOLD)
                .size(9.5)
                .color(faded(rgb(0xe18b79), body_alpha))
                .into(),
            text("ai_chat.ai_assistant_is_not_configured_yet")
                .font(FONT_BOLD)
                .size(17.0)
                .color(faded(rgb(0xf5f2ee), body_alpha))
                .into(),
            text("ai_chat.ai_assistant_is_not_configured_yet_please_contac")
                .font(FONT_LIGHT)
                .size(11.5)
                .line_height(LineHeight::Relative(1.5))
                .color(faded(rgb(0xa5a19d), body_alpha))
                .into(),
        ];

        feed_items.push(
            container(
                column(not_configured_parts)
                    .spacing(10.0)
                    .width(Length::Fill),
            )
            .padding(24.0)
            .width(Length::Fill)
            .style(surface_card_style(body_alpha))
            .into(),
        );
    } else if a.messages.is_empty() {
        let hero_orb = corevia_ui::shaders::ai_plasma_orb(
            crate::theme::frame_time_s(),
            crate::theme::seasonal_accent_color(),
            false,
            body_alpha,
            56.0,
        );

        let prompt_card = |title_key: &'static str, prompt_key: &'static str| -> Element<'a, Message> {
            let accent = crate::theme::seasonal_accent_color();
            button(
                column![
                    text(title_key)
                        .font(FONT_SEMIBOLD)
                        .size(12.5)
                        .color(faded(rgb(0xf5f2ee), body_alpha)),
                    text(prompt_key)
                        .font(FONT_LIGHT)
                        .size(10.5)
                        .line_height(LineHeight::Relative(1.35))
                        .color(faded(rgb(0x898d91), body_alpha)),
                ]
                .spacing(4.0)
                .width(Length::Fill),
            )
            .padding([14.0, 16.0])
            .width(Length::Fill)
            .on_press(Message::AiQuickPrompt(crate::i18n::t(prompt_key).to_string()))
            .style(move |_, status| {
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(faded(
                        if hovered { rgba(0xffffff0f) } else { rgba(0xffffff07) },
                        body_alpha,
                    ))),
                    border: Border {
                        color: faded(
                            if hovered {
                                Color { a: 0.55, ..accent }
                            } else {
                                rgba(0xffffff16)
                            },
                            body_alpha,
                        ),
                        width: 1.0,
                        radius: 14.0.into(),
                    },
                    ..button::Style::default()
                }
            })
            .into()
        };

        let mut hero_items: Vec<Element<'a, Message>> = vec![
            container(hero_orb).center_x(Length::Fill).into(),
            container(crate::theme::seasonal_gradient_text(
                crate::i18n::t("ai_chat.how_can_i_help_with_your_crm"),
                FONT_BOLD,
                24.0,
                body_alpha,
            ))
            .center_x(Length::Fill)
            .into(),
            container(
                text("ai_chat.the_assistant_only_answers_based_on_corevia_crm")
                    .font(FONT_LIGHT)
                    .size(11.5)
                    .line_height(LineHeight::Relative(1.45))
                    .color(faded(rgb(0x898d91), body_alpha))
                    .align_x(Horizontal::Center),
            )
            .max_width(640.0)
            .center_x(Length::Fill)
            .into(),
        ];

        if a.status.configured && QUICK_PROMPTS.len() >= 4 {
            let prompt_grid = column![
                row![
                    prompt_card(QUICK_PROMPTS[0].0, QUICK_PROMPTS[0].1),
                    prompt_card(QUICK_PROMPTS[1].0, QUICK_PROMPTS[1].1),
                ]
                .spacing(10.0)
                .width(Length::Fill),
                row![
                    prompt_card(QUICK_PROMPTS[2].0, QUICK_PROMPTS[2].1),
                    prompt_card(QUICK_PROMPTS[3].0, QUICK_PROMPTS[3].1),
                ]
                .spacing(10.0)
                .width(Length::Fill),
            ]
            .spacing(10.0)
            .width(Length::Fill);
            hero_items.push(space().height(8.0).into());
            hero_items.push(prompt_grid.into());
        }

        feed_items.push(
            container(
                column(hero_items)
                    .spacing(10.0)
                    .align_x(Horizontal::Center)
                    .width(Length::Fill),
            )
            .padding(Padding {
                top: 28.0,
                bottom: 12.0,
                left: 0.0,
                right: 0.0,
            })
            .width(Length::Fill)
            .into(),
        );
    } else {
        let last_idx = a.messages.len().saturating_sub(1);
        for (idx, msg) in a.messages.iter().enumerate() {
            let show_retry =
                idx == last_idx && msg.is_error && a.last_failed_prompt.is_some() && !a.busy;
            let show_choices = idx == last_idx && !a.busy;
            let show_confirm = idx == last_idx && !a.busy && !a.dismissed_confirms.contains(&idx);
            feed_items.push(message_bubble(
                msg,
                idx,
                &a.expanded_sections,
                a.msg_meta.get(&idx),
                a.status.can_configure,
                show_retry,
                show_choices,
                show_confirm,
                body_alpha,
            ));
        }
        if a.busy && !a.streaming {
            let orb = corevia_ui::shaders::ai_plasma_orb(
                crate::theme::frame_time_s(),
                crate::theme::seasonal_accent_color(),
                true,
                body_alpha,
                24.0,
            );

            feed_items.push(
                container(
                    row![
                        orb,
                        text("ai_chat.assistant_is_querying_corevia_crm_and_drafting_a")
                            .font(FONT_LIGHT)
                            .size(11.5)
                            .color(faded(rgb(0xa5a19d), body_alpha)),
                    ]
                    .spacing(10.0)
                    .align_y(Vertical::Center),
                )
                .padding(14.0)
                .style(surface_card_style(body_alpha))
                .into(),
            );
        }
    }

    let scroll_extra = 11.0_f32.min(page_padding);
    let chat_col_w = (ww - page_padding * 2.0).clamp(320.0, 860.0);

    let chat_scroll = page_scroll(
        Page::Assistant,
        container(
            container(
                column(crate::components::animation::stagger_items(feed_items, 1))
                    .spacing(12.0)
                    .width(Length::Fill),
            )
            .width(chat_col_w),
        )
        .width(Length::Fill)
        .center_x(Length::Fill),
        4.0,
        scroll_extra,
        8.0,
        alpha,
    );

    let can_chat = a.status.configured && !a.busy;
    let placeholder = if !a.status_loaded {
        "ai_chat.loading_ai_status"
    } else if !a.status.configured {
        "ai_chat.ai_assistant_is_not_configured"
    } else {
        "ai_chat.ask_anything_e_g_find_invoices_for_2026_or_show"
    };

    let mut input_field = text_input(crate::i18n::t(placeholder), &a.input)
        .font(FONT)
        .size(12)
        .line_height(LineHeight::Absolute(16.0.into()))
        .padding(Padding {
            top: 15.0,
            bottom: 15.0,
            left: 16.0,
            right: 16.0,
        })
        .width(Length::Fill)
        .style(form_input_style(alpha));

    if can_chat {
        input_field = input_field
            .on_input(Message::AiInputChanged)
            .on_submit(Message::AiSend);
    }

    let send_disabled = !can_chat || a.input.trim().is_empty();
    let send_btn: Element<'a, Message> = if a.busy {
        container(action_button(
            "common.cancel",
            ButtonKind::Danger,
            48.0,
            false,
            Message::AiCancel,
            alpha,
        ))
        .width(126.0)
        .into()
    } else {
        container(action_button(
            "common.send",
            ButtonKind::Primary,
            48.0,
            send_disabled,
            Message::AiSend,
            alpha,
        ))
        .width(126.0)
        .into()
    };

    let mut composer_items: Vec<Element<'a, Message>> = Vec::with_capacity(3);
    if a.status.rag_available {
        let rag_btn = crate::components::controls::hover_hint(
            container(action_button(
                if a.use_rag { "ai_chat.rag_on" } else { "ai_chat.rag_off" },
                if a.use_rag { ButtonKind::Primary } else { ButtonKind::Default },
                48.0,
                !can_chat,
                Message::AiToggleUseRag,
                alpha,
            ))
            .width(116.0),
            "tip.ai_rag",
            alpha,
        );
        composer_items.push(rag_btn);
    }
    composer_items.push(container(input_field).width(Length::Fill).height(48.0).into());
    composer_items.push(send_btn);

    let composer = iced::widget::Row::with_children(composer_items)
        .spacing(10.0)
        .align_y(Vertical::Center)
        .width(Length::Fill);

    let disclaimer = container(
        text("ai_chat.ai_can_make_mistakes_double_check_important_figu")
            .font(FONT_LIGHT)
            .size(9.5)
            .line_height(LineHeight::Relative(1.35))
            .color(faded(rgb(0x74787d), alpha))
            .align_x(Horizontal::Center),
    )
    .width(Length::Fill)
    .center_x(Length::Fill);

    let mut bottom_items: Vec<Element<'a, Message>> = Vec::new();

    if can_chat {
        if let Some(last_tok) = a.input.split_whitespace().last() {
            if let Some(q) = last_tok.strip_prefix('@') {
                let ql = q.to_lowercase();
                let matches: Vec<Element<'a, Message>> = mention_clients
                    .iter()
                    .filter(|c| ql.is_empty() || c.name.to_lowercase().contains(&ql))
                    .take(5)
                    .map(|c| {
                        let insert = format!("@{}", c.name);
                        button(
                            text(insert.clone())
                                .font(FONT_MEDIUM)
                                .size(10.0)
                                .color(faded(rgb(0xf0ece8), alpha)),
                        )
                        .padding([4.0, 9.0])
                        .on_press(Message::AiInsertMention(insert))
                        .style(crate::components::controls::row_item_button_style(true, alpha))
                        .into()
                    })
                    .collect();
                if !matches.is_empty() {
                    bottom_items.push(row(matches).spacing(6.0).wrap().into());
                }
            } else if let Some(q) = last_tok.strip_prefix('#') {
                let ql = q.to_lowercase();
                let matches: Vec<Element<'a, Message>> = mention_orders
                    .iter()
                    .filter(|o| {
                        ql.is_empty()
                            || o.order_number.to_lowercase().contains(&ql)
                            || o.client_name.to_lowercase().contains(&ql)
                    })
                    .take(5)
                    .map(|o| {
                        let insert = format!("#{} ({})", o.order_number, o.client_name);
                        button(
                            text(insert.clone())
                                .font(FONT_MEDIUM)
                                .size(10.0)
                                .color(faded(rgb(0xf0ece8), alpha)),
                        )
                        .padding([4.0, 9.0])
                        .on_press(Message::AiInsertMention(insert))
                        .style(crate::components::controls::row_item_button_style(true, alpha))
                        .into()
                    })
                    .collect();
                if !matches.is_empty() {
                    bottom_items.push(row(matches).spacing(6.0).wrap().into());
                }
            }
        }

        if !a.status.reasoning_efforts.is_empty() {
            let mut effort_items: Vec<Element<'a, Message>> = vec![
                crate::components::controls::hover_hint(
                    text("ai_chat.effort_label")
                        .font(FONT_LIGHT)
                        .size(9.5)
                        .color(faded(rgb(0x898d91), alpha)),
                    "tip.ai_effort",
                    alpha,
                ),
                crate::components::controls::filter_pill(
                    "ai_chat.effort_auto",
                    a.reasoning_effort.is_none(),
                    Message::AiSetReasoningEffort(None),
                    alpha,
                ),
            ];
            for level in &a.status.reasoning_efforts {
                let is_active = a.reasoning_effort.as_deref() == Some(level.as_str());
                effort_items.push(crate::components::controls::filter_pill(
                    level.as_str(),
                    is_active,
                    Message::AiSetReasoningEffort(Some(level.clone())),
                    alpha,
                ));
            }
            bottom_items.push(
                row(effort_items)
                    .spacing(6.0)
                    .align_y(Vertical::Center)
                    .wrap()
                    .into(),
            );
        }

        let mut tpl_items: Vec<Element<'a, Message>> = vec![
            text("ai_chat.prompt_templates")
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x898d91), alpha))
                .into(),
            crate::components::controls::filter_pill(
                "ai_chat.tpl_weekly",
                false,
                Message::AiQuickPrompt(crate::i18n::t("ai_chat.tpl_weekly_prompt").to_string()),
                alpha,
            ),
            crate::components::controls::filter_pill(
                "ai_chat.tpl_debtors",
                false,
                Message::AiQuickPrompt(crate::i18n::t("ai_chat.tpl_debtors_prompt").to_string()),
                alpha,
            ),
            crate::components::controls::filter_pill(
                "ai_chat.tpl_followup",
                false,
                Message::AiQuickPrompt(crate::i18n::t("ai_chat.tpl_followup_prompt").to_string()),
                alpha,
            ),
        ];
        for (idx, (lbl, prompt)) in a.saved_prompts.iter().enumerate() {
            tpl_items.push(
                row![
                    crate::components::controls::filter_pill(
                        lbl.as_str(),
                        false,
                        Message::AiQuickPrompt(prompt.clone()),
                        alpha,
                    ),
                    button(
                        text("×")
                            .font(FONT_BOLD)
                            .size(9.5)
                            .color(faded(rgb(0x898d91), alpha)),
                    )
                    .padding([2, 5])
                    .on_press(Message::AiRemovePromptTemplate(idx))
                    .style(crate::components::controls::row_item_button_style(false, alpha)),
                ]
                .spacing(2.0)
                .align_y(Vertical::Center)
                .into(),
            );
        }
        if !a.input.trim().is_empty() {
            tpl_items.push(crate::components::controls::filter_pill(
                "ai_chat.save_prompt",
                false,
                Message::AiSavePromptTemplate,
                alpha,
            ));
        }
        bottom_items.push(row(tpl_items).spacing(6.0).align_y(Vertical::Center).wrap().into());
    }

    bottom_items.push(composer.into());

    let composer_capsule = container(
        column(bottom_items)
            .spacing(10.0)
            .width(Length::Fill),
    )
    .padding([12.0, 14.0])
    .width(chat_col_w)
    .style(surface_card_style(alpha));

    let layout = column![
        container(crate::components::animation::stagger_block(header_bar, 0))
            .padding(Padding {
                top: 24.0,
                bottom: 14.0,
                left: page_padding,
                right: page_padding,
            })
            .width(Length::Fill),
        container(chat_scroll)
            .padding(Padding {
                top: 0.0,
                bottom: 0.0,
                left: page_padding,
                right: page_padding - scroll_extra,
            })
            .width(Length::Fill)
            .height(Length::Fill),
        container(
            column![
                container(composer_capsule).width(Length::Fill).center_x(Length::Fill),
                container(disclaimer).width(chat_col_w).center_x(Length::Fill),
            ]
            .spacing(8.0)
            .align_x(Horizontal::Center)
            .width(Length::Fill),
        )
        .padding(Padding {
            top: 8.0,
            bottom: 16.0,
            left: page_padding,
                right: page_padding,
            })
            .width(Length::Fill),
    ]
    .width(ww)
    .height(ph);

    at(wx, wy, ww, ph, layout)
}
