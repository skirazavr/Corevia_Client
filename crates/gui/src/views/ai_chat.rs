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
    localize_action_code, localize_ai_error, localize_risk_flag, localize_risk_level,
    localize_role, localize_tool_name, AiAdminSessionDetail, AiAdminSessionSummary, AiChatReply,
    AiChatRole, AiChatSessionDetail, AiChatSessionSummary, AiMessage, AiStatus, AiToolExecution,
};
use iced::alignment::{Horizontal, Vertical};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, Path, Stroke};
use iced::widget::text::LineHeight;
use crate::i18n::text;
use iced::widget::{button, column, container, row, space, text_input};
use iced::{
    Animation, Background, Border, Color, Element, Length, Padding, Point, Rectangle, Renderer, Size,
    Theme,
};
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
        if !reply.model.is_empty() {
            self.status.model = reply.model;
        }
        let assistant_msg = AiMessage {
            role: AiChatRole::Assistant,
            content: reply.reply,
            actions: reply.actions,
            permission_denied: reply.permission_denied,
            risk_flags: Vec::new(),
            is_error: false,
        };
        if let Some(last) = self.messages.last_mut()
            && last.role == AiChatRole::Assistant
            && !last.is_error
            && last.actions.is_empty()
        {
            *last = assistant_msg;
        } else {
            self.messages.push(assistant_msg);
        }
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

/// OS-matched indeterminate spinner rendered inside the AI Cancel button while a request is in flight:
/// - Windows 11: Fluent `ProgressRing` breathing arc (expanding/contracting sweep + continuous spin)
/// - macOS: AppKit `NSProgressIndicator` 12-tick radial spinner with stepping opacity fade
/// - Linux / other: Adwaita-style smooth circular spinner
struct AiSpinner {
    elapsed: f32,
    color: Color,
}

impl canvas::Program<Message> for AiSpinner {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let radius = (bounds.width.min(bounds.height) * 0.5 - 2.0).max(2.0);

        #[cfg(target_os = "macos")]
        {
            // macOS NSProgressIndicator: 12 radial rounded ticks stepping 12x/sec
            let ticks = 12usize;
            let active = ((self.elapsed * 12.0) as usize) % ticks;
            let inner_r = radius * 0.48;
            for i in 0..ticks {
                let dist = (ticks + active - i) % ticks;
                let fade = 1.0 - (dist as f32 / ticks as f32) * 0.82;
                let angle = (i as f32 / ticks as f32) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let p1 = Point::new(center.x + inner_r * angle.cos(), center.y + inner_r * angle.sin());
                let p2 = Point::new(center.x + radius * angle.cos(), center.y + radius * angle.sin());
                let line = Path::line(p1, p2);
                frame.stroke(
                    &line,
                    Stroke::default()
                        .with_color(Color { a: self.color.a * fade, ..self.color })
                        .with_width(1.7)
                        .with_line_cap(LineCap::Round),
                );
            }
        }

        #[cfg(not(target_os = "macos"))]
        {
            // Windows 11 Fluent ProgressRing / Adwaita breathing indeterminate arc:
            // 1.333s cycle where the arc stretches from ~18 deg to ~250 deg and contracts back
            let cycle = 1.333_f32;
            let cycle_index = (self.elapsed / cycle).floor();
            let phase = (self.elapsed % cycle) / cycle;
            let smooth = |x: f32| x * x * (3.0 - 2.0 * x);
            let (head_extra, tail_extra) = if phase < 0.5 {
                (smooth(phase * 2.0), 0.0)
            } else {
                (1.0, smooth((phase - 0.5) * 2.0))
            };
            let base_rot = self.elapsed * (std::f32::consts::TAU / 2.0);
            let min_arc = 0.32_f32;
            let max_extra = std::f32::consts::PI * 1.25;
            let start = base_rot + (cycle_index + tail_extra) * max_extra;
            let sweep = min_arc + (head_extra - tail_extra) * max_extra;

            let arc = Path::new(|b| {
                let segments = 28;
                for i in 0..=segments {
                    let t = start + sweep * (i as f32 / segments as f32);
                    let pt = Point::new(center.x + radius * t.cos(), center.y + radius * t.sin());
                    if i == 0 {
                        b.move_to(pt);
                    } else {
                        b.line_to(pt);
                    }
                }
            });
            frame.stroke(
                &arc,
                Stroke::default()
                    .with_color(self.color)
                    .with_width(2.0)
                    .with_line_cap(LineCap::Round),
            );
        }

        vec![frame.into_geometry()]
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

/// Renders a user or assistant message bubble with markdown content, optional
/// retry button on errors, and admin tool-execution audit badges.
fn message_bubble<'a>(
    msg: &'a AiMessage,
    msg_idx: usize,
    expanded_sections: &'a HashSet<String>,
    show_tools: bool,
    show_retry: bool,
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
            } else if show_tools && !msg.actions.is_empty() {
                230.0
            } else {
                160.0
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

/// Renders a suggested starter prompt chip shown on the empty-chat welcome card.
fn quick_prompt_btn<'a>(title: &'a str, prompt: &'a str, alpha: f32) -> Element<'a, Message> {
    button(
        text(title)
            .font(FONT_SEMIBOLD)
            .size(10.5)
            .color(faded(rgb(0xe8e4df), alpha)),
    )
    .padding(Padding {
        top: 8.0,
        bottom: 8.0,
        left: 14.0,
        right: 14.0,
    })
    .on_press(Message::AiQuickPrompt(crate::i18n::t_str(prompt).into_owned()))
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(faded(
                if hovered { rgb(0x2d2420) } else { rgb(0x1f2226) },
                alpha,
            ))),
            border: Border {
                color: faded(
                    if hovered {
                        rgb(0xd97757)
                    } else {
                        rgba(0xffffff20)
                    },
                    alpha,
                ),
                width: 1.0,
                radius: 9.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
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
        container(action_button(
            "common.refresh",
            ButtonKind::Default,
            38.0,
            a.oversight_loading,
            Message::AiOversightRefresh,
            alpha,
        ))
        .width(108.0),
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
        return oversight_modal_view(a, size, oversight_p, shell_alpha);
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
pub fn view<'a>(
    a: &'a AiChat,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let page_padding = (ww * 0.035).clamp(16.0, 34.0);
    let title_size = (ww * 0.025).clamp(20.0, 28.0);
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
    if !a.status.user_role.is_empty() {
        header_actions.push(chip(
            format!("{}: {}", crate::i18n::t("common.role"), localize_role(&a.status.user_role)),
            rgb(0xd97757),
            alpha,
        ));
    }
    if a.status.configured {
        header_actions.push(
            container(action_button(
                if a.copilot_loading { "common.loading" } else { "ai_chat.copilot_scan" },
                ButtonKind::Default,
                36.0,
                a.copilot_loading,
                Message::AiCopilotRefresh,
                alpha,
            ))
            .width(118.0)
            .into(),
        );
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
        header_actions.push(
            container(action_button(
                "common.ai_oversight",
                ButtonKind::Default,
                36.0,
                false,
                Message::AiOpenOversight,
                alpha,
            ))
            .width(126.0)
            .into(),
        );
        header_actions.push(
            container(action_button(
                "ai_chat.ai_settings",
                ButtonKind::Default,
                36.0,
                false,
                Message::SettingsOpenAi,
                alpha,
            ))
            .width(126.0)
            .into(),
        );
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
        let mut not_configured_parts: Vec<Element<'a, Message>> = vec![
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
            text(if a.status.can_configure {
                "ai_chat.enter_your_openai_compatible_api_url_api_key_and"
            } else {
                "ai_chat.ai_assistant_is_not_configured_yet_please_contac"
            })
            .font(FONT_LIGHT)
            .size(11.5)
            .line_height(LineHeight::Relative(1.5))
            .color(faded(rgb(0xa5a19d), body_alpha))
            .into(),
        ];

        if a.status.can_configure {
            not_configured_parts.push(space().height(4.0).into());
            not_configured_parts.push(
                container(action_button(
                    "ai_chat.configure_ai_connection",
                    ButtonKind::Primary,
                    42.0,
                    false,
                    Message::SettingsOpenAi,
                    body_alpha,
                ))
                .width(230.0)
                .into(),
            );
        }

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
        let mut welcome_parts: Vec<Element<'a, Message>> = vec![
            text(spaced("ai_chat.corevia_ai_strict_crm_mode", 0.6, 9.5))
                .font(FONT_SEMIBOLD)
                .size(9.5)
                .color(faded(rgb(0xd97757), body_alpha))
                .into(),
            text("ai_chat.how_can_i_help_with_your_crm")
                .font(FONT_BOLD)
                .size(17.0)
                .color(faded(rgb(0xf5f2ee), body_alpha))
                .into(),
            text("ai_chat.the_assistant_only_answers_based_on_corevia_crm")
                .font(FONT_LIGHT)
                .size(11.5)
                .line_height(LineHeight::Relative(1.45))
                .color(faded(rgb(0xa5a19d), body_alpha))
                .into(),
        ];

        if !a.status.allowed_action_codes.is_empty() {
            welcome_parts.push(divider(rgba(0xffffff14), body_alpha));
            let perms_text = a
                .status
                .allowed_action_codes
                .iter()
                .map(|code| format!("• {}", localize_action_code(code)))
                .collect::<Vec<_>>()
                .join("\n");
            welcome_parts.push(
                text(perms_text)
                    .font(FONT_LIGHT)
                    .size(10.5)
                    .line_height(LineHeight::Relative(1.5))
                    .color(faded(rgb(0xc8c4bf), body_alpha))
                    .into(),
            );
        }

        if a.status.configured {
            let prompts: Vec<Element<'a, Message>> = QUICK_PROMPTS
                .iter()
                .map(|(title, prompt)| quick_prompt_btn(title, prompt, body_alpha))
                .collect();
            welcome_parts.push(space().height(4.0).into());
            welcome_parts.push(row(prompts).spacing(8.0).into());
        }

        feed_items.push(
            container(column(welcome_parts).spacing(10.0).width(Length::Fill))
                .padding(22.0)
                .width(Length::Fill)
                .style(surface_card_style(body_alpha))
                .into(),
        );
    } else {
        let last_idx = a.messages.len().saturating_sub(1);
        for (idx, msg) in a.messages.iter().enumerate() {
            let show_retry =
                idx == last_idx && msg.is_error && a.last_failed_prompt.is_some() && !a.busy;
            feed_items.push(message_bubble(
                msg,
                idx,
                &a.expanded_sections,
                a.status.can_configure,
                show_retry,
                body_alpha,
            ));
        }
        if a.busy && !a.streaming {
            let elapsed = a
                .busy_since
                .map(|s| now.saturating_duration_since(s).as_secs_f32())
                .unwrap_or(0.0);
            let spinner = Canvas::new(AiSpinner {
                elapsed,
                color: faded(rgb(0xd97757), body_alpha),
            })
            .width(18.0)
            .height(18.0);

            feed_items.push(
                container(
                    row![
                        spinner,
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
    let chat_scroll = page_scroll(
        Page::Assistant,
        column(feed_items).spacing(12.0).width(Length::Fill),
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
        let rag_btn = container(action_button(
            if a.use_rag { "ai_chat.rag_on" } else { "ai_chat.rag_off" },
            if a.use_rag { ButtonKind::Primary } else { ButtonKind::Default },
            48.0,
            !can_chat,
            Message::AiToggleUseRag,
            alpha,
        ))
        .width(116.0);
        composer_items.push(rag_btn.into());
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
            .color(faded(rgb(0x898d91), alpha)),
    )
    .padding(Padding {
        top: 6.0,
        bottom: 6.0,
        left: 11.0,
        right: 11.0,
    })
    .width(Length::Fill)
    .style(bordered_surface_style(
        rgba(0xffffff05),
        rgba(0xffffff10),
        8.0,
        alpha,
    ));

    let layout = column![
        container(header_bar)
            .padding(Padding {
                top: 22.0,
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
        container(column![composer, disclaimer].spacing(8.0).width(Length::Fill))
            .padding(Padding {
                top: 10.0,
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
