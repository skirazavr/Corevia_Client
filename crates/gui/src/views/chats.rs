//! Team direct and group messaging view (`Page::Chats`) with context actions,
//! attachments, typing indicators, and delete/forward/group-creation modals.
//!
//! Renders a split-pane layout with a searchable conversation/employee sidebar
//! on the left and the active message stream + composer on the right. Real-time
//! WebSocket events (`READ`, `DELETED`, `HIDDEN`, `TYPING`) and incoming messages
//! are folded into `Chats` without reloading the full history.

use crate::components::animation::{
    any_animating, any_modal_visible, content_anim, modal_anim, restart_content_anim,
};
use crate::components::controls::{
    action_button, app_scroll, chip, divider, modal_dialog, page_scroll, row_item_button_style,
    unread_badge, ButtonKind,
};
use crate::components::styles::{
    accent_bar_style, bordered_surface_style, form_input_style, surface_card_style,
};
use crate::theme::{
    at, faded, label, rgb, rgba, FONT, FONT_BOLD, FONT_LIGHT, FONT_MEDIUM, FONT_SEMIBOLD,
};
use crate::views::shell::Page;
use crate::Message;
use corevia_core::ai::localize_role;
use corevia_core::chat::{ChatEvent, ChatMessage, ChatPeer, ChatSummary};
use corevia_core::notifications::{format_notification_date, OnlineUserPresence};
use corevia_core::platform::format_file_size;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::text::LineHeight;
use crate::i18n::text;
use iced::widget::{button, column, container, mouse_area, row, space, text_input};
use iced::{Animation, Background, Border, Color, Element, Length, Padding, Size};
use std::time::Instant;

/// Quoted message metadata attached to the composer when replying to a message.
#[derive(Debug, Clone)]
pub struct ReplyTarget {
    /// Server ID of the message being replied to.
    pub message_id: String,
    /// Display name of the original sender.
    pub sender_name: String,
    /// Short preview snippet of the original message body.
    pub preview: String,
}

/// Pending message deletion target shown in the delete-confirmation modal.
#[derive(Debug, Clone)]
pub struct DeleteTarget {
    /// Chat ID containing the message.
    pub chat_id: String,
    /// Message ID slated for deletion.
    pub message_id: String,
    /// Truncated preview of the message content.
    pub preview: String,
    /// Whether the current user authored the message (controls the "delete for everyone" option).
    pub own: bool,
    /// Whether to delete the message for all participants (`true`) or hide it locally (`false`).
    pub for_everyone: bool,
}

/// Message payload staged for forwarding to another chat or teammate.
#[derive(Debug, Clone)]
pub struct ForwardTarget {
    /// Original sender display name preserved on the forwarded copy.
    pub sender_name: String,
    /// Message text to forward.
    pub content: String,
}

/// Filter tab for the team chat conversation sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChatFilterTab {
    #[default]
    All,
    Unread,
    Groups,
}

/// State for the team messaging view, active conversation, real-time typing
/// indicator, drafts, in-chat search, editing, and delete/forward/group-creation modals.
pub struct Chats {
    /// Conversation summaries ordered with most recently active chats first.
    pub list: Vec<ChatSummary>,
    /// Directory of teammates available for direct messaging or group creation.
    pub peers: Vec<ChatPeer>,
    /// Currently open conversation ID (`None` shows the empty-state prompt).
    pub active_chat_id: Option<String>,
    /// Messages belonging to `Self::active_chat_id`.
    pub messages: Vec<ChatMessage>,
    /// Whether the conversation list is loading.
    pub loading_list: bool,
    /// Whether messages for the selected conversation are loading.
    pub loading_messages: bool,
    /// Whether a message send or attachment upload is in flight.
    pub sending: bool,
    /// Current text inside the message composer.
    pub input: String,
    /// Per-chat unsent draft messages keyed by conversation ID.
    pub drafts: std::collections::HashMap<String, String>,
    /// Active sidebar filter tab (`All`, `Unread`, `Groups`).
    pub filter_tab: ChatFilterTab,
    /// Search query filtering messages inside the currently open conversation.
    pub in_chat_search: String,
    /// Message ID currently being edited (`Some` switches composer into edit mode).
    pub editing_msg_id: Option<String>,
    /// Sidebar search query filtering chats or teammates.
    pub search: String,
    /// When `true`, the left sidebar lists teammates to start a new direct chat.
    pub show_peers: bool,
    /// Message ID whose inline right-click context action bar is currently open.
    pub context_menu_msg_id: Option<String>,
    context_menu_anim: Animation<bool>,
    /// Active reply target displayed above the composer.
    pub reply_to: Option<ReplyTarget>,
    /// Pending deletion confirmation target, if the delete modal is open.
    pub delete_target: Option<DeleteTarget>,
    delete_anim: Animation<bool>,
    /// Pending message forward target, if the forward modal is open.
    pub forward_target: Option<ForwardTarget>,
    /// Recipient filter query inside the forward modal.
    pub forward_search: String,
    forward_anim: Animation<bool>,
    /// Whether the new group chat modal is open.
    pub group_modal_open: bool,
    /// Draft title for the new group chat.
    pub group_title: String,
    /// Selected peer user IDs to include in the new group chat.
    pub group_member_ids: Vec<i64>,
    /// Whether the create-group request is in flight.
    pub group_creating: bool,
    group_anim: Animation<bool>,
    /// Chat ID currently exhibiting a remote typing indicator.
    pub typing_chat_id: Option<String>,
    /// Deadline after which the remote typing indicator expires (4 seconds from last event).
    pub typing_until: Option<Instant>,
    /// Timestamp of the last outbound typing event sent by the local user (for throttling).
    pub last_typing_sent: Option<Instant>,
    pub(crate) content_anim: Animation<bool>,
}

impl Chats {
    /// Creates an empty `Chats` state with all modals closed.
    pub fn new() -> Self {
        Self {
            list: Vec::new(),
            peers: Vec::new(),
            active_chat_id: None,
            messages: Vec::new(),
            loading_list: false,
            loading_messages: false,
            sending: false,
            input: String::new(),
            drafts: std::collections::HashMap::new(),
            filter_tab: ChatFilterTab::All,
            in_chat_search: String::new(),
            editing_msg_id: None,
            search: String::new(),
            show_peers: false,
            context_menu_msg_id: None,
            context_menu_anim: Animation::new(false)
                .easing(iced::animation::Easing::EaseOutQuart)
                .duration(std::time::Duration::from_millis(200)),
            reply_to: None,
            delete_target: None,
            delete_anim: modal_anim(),
            forward_target: None,
            forward_search: String::new(),
            forward_anim: modal_anim(),
            group_modal_open: false,
            group_title: String::new(),
            group_member_ids: Vec::new(),
            group_creating: false,
            group_anim: modal_anim(),
            typing_chat_id: None,
            typing_until: None,
            last_typing_sent: None,
            content_anim: content_anim(),
        }
    }

    /// Resets all conversations, messages, and modals back to defaults.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Sums unread message counts across all conversations for the sidebar badge.
    pub fn total_unread(&self) -> usize {
        self.list.iter().map(|c| c.unread_count as usize).sum()
    }

    /// Returns the `ChatSummary` matching `Self::active_chat_id`, if loaded.
    pub fn active_summary(&self) -> Option<&ChatSummary> {
        let id = self.active_chat_id.as_deref()?;
        self.list.iter().find(|c| c.id == id)
    }

    /// Looks up a message in `Self::messages` by its server `msg_id`.
    pub fn find_message(&self, msg_id: &str) -> Option<&ChatMessage> {
        self.messages.iter().find(|m| m.id == msg_id)
    }

    /// Opens the delete confirmation modal for `msg`, defaulting `for_everyone`
    /// to `true` when deleting the local user's own message.
    pub fn open_delete_confirm(&mut self, msg: &ChatMessage, now: Instant) {
        self.context_menu_msg_id = None;
        self.forward_target = None;
        self.forward_anim.go_mut(false, now);
        let preview: String = msg.content.chars().take(120).collect();
        self.delete_target = Some(DeleteTarget {
            chat_id: msg.chat_id.clone(),
            message_id: msg.id.clone(),
            preview,
            own: msg.own,
            for_everyone: msg.own,
        });
        self.delete_anim.go_mut(true, now);
    }

    /// Closes the delete confirmation modal.
    pub fn close_delete_confirm(&mut self, now: Instant) {
        self.delete_target = None;
        self.delete_anim.go_mut(false, now);
    }

    /// Opens the forward-message modal for `msg` and clears any previous recipient filter.
    pub fn open_forward(&mut self, msg: &ChatMessage, now: Instant) {
        self.context_menu_msg_id = None;
        self.delete_target = None;
        self.delete_anim.go_mut(false, now);
        self.forward_search.clear();
        self.forward_target = Some(ForwardTarget {
            sender_name: msg.sender_display_name.clone(),
            content: msg.content.clone(),
        });
        self.forward_anim.go_mut(true, now);
    }

    /// Closes the forward-message modal.
    pub fn close_forward(&mut self, now: Instant) {
        self.forward_target = None;
        self.forward_anim.go_mut(false, now);
    }

    /// Resets draft fields and opens the new group chat modal.
    pub fn open_group_modal(&mut self, now: Instant) {
        self.context_menu_msg_id = None;
        self.group_title.clear();
        self.group_member_ids.clear();
        self.group_creating = false;
        self.group_modal_open = true;
        self.group_anim.go_mut(true, now);
    }

    /// Closes the new group chat modal.
    pub fn close_group_modal(&mut self, now: Instant) {
        self.group_modal_open = false;
        self.group_anim.go_mut(false, now);
    }

    /// Adds or removes `peer_id` from `Self::group_member_ids`.
    pub fn toggle_group_member(&mut self, peer_id: i64) {
        if let Some(pos) = self.group_member_ids.iter().position(|id| *id == peer_id) {
            self.group_member_ids.remove(pos);
        } else {
            self.group_member_ids.push(peer_id);
        }
    }

    /// Returns `true` if any of the delete, forward, or group modals is visible or animating.
    pub fn modal_visible(&self, now: Instant) -> bool {
        any_modal_visible(
            &[
                (self.delete_target.is_some(), &self.delete_anim),
                (self.forward_target.is_some(), &self.forward_anim),
                (self.group_modal_open, &self.group_anim),
            ],
            now,
        )
    }

    /// Handles `Escape` in priority order: group modal, delete modal, forward modal,
    /// inline message context menu, then active reply banner.
    pub fn handle_escape(&mut self, now: Instant) -> bool {
        if self.group_modal_open {
            self.close_group_modal(now);
            return true;
        }
        if self.delete_target.is_some() {
            self.close_delete_confirm(now);
            return true;
        }
        if self.forward_target.is_some() {
            self.close_forward(now);
            return true;
        }
        if self.context_menu_msg_id.is_some() {
            self.context_menu_msg_id = None;
            return true;
        }
        if self.reply_to.is_some() {
            self.reply_to = None;
            return true;
        }
        false
    }

    /// Replaces the conversation summary list and clears loading state.
    pub fn apply_list(&mut self, list: Vec<ChatSummary>) {
        self.list = list;
        self.loading_list = false;
    }

    /// Updates the available teammate directory used for direct chats and group creation.
    pub fn apply_peers(&mut self, peers: Vec<ChatPeer>) {
        self.peers = peers;
    }

    /// Activates `summary` as the current chat, upserts it into `Self::list`, and
    /// marks messages as loading.
    pub fn apply_opened_chat(&mut self, summary: ChatSummary, now: Instant) {
        self.show_peers = false;
        self.context_menu_msg_id = None;
        self.reply_to = None;
        let id = summary.id.clone();
        if let Some(existing) = self.list.iter_mut().find(|c| c.id == id) {
            *existing = summary;
        } else {
            self.list.insert(0, summary);
        }
        self.active_chat_id = Some(id);
        self.loading_messages = true;
        restart_content_anim(&mut self.content_anim, 220, now);
    }

    /// Stores fetched `messages` if `chat_id` is still active and clears its unread badge.
    pub fn apply_messages(&mut self, chat_id: &str, messages: Vec<ChatMessage>) {
        if self.active_chat_id.as_deref() == Some(chat_id) {
            self.messages = messages;
            self.loading_messages = false;
            if let Some(chat) = self.list.iter_mut().find(|c| c.id == chat_id) {
                chat.unread_count = 0;
            }
        }
    }

    /// Folds an incoming real-time message into the active feed (if matching) and moves
    /// its conversation summary to the top of `Self::list`.
    ///
    /// Returns `true` if the target chat already existed in `Self::list`, or `false`
    /// if the caller should refresh the chat list to discover the new conversation.
    pub fn apply_incoming_message(
        &mut self,
        msg: ChatMessage,
        viewing_this_chat: bool,
    ) -> bool {
        let is_new = !self.messages.iter().any(|m| m.id == msg.id);
        if self.active_chat_id.as_deref() == Some(msg.chat_id.as_str()) && is_new {
            self.messages.push(msg.clone());
        }

        if let Some(idx) = self.list.iter().position(|c| c.id == msg.chat_id) {
            let mut summary = self.list.remove(idx);
            summary.last_message_preview = if msg.deleted {
                crate::i18n::t("chats.message_deleted").to_string()
            } else {
                msg.content.chars().take(72).collect()
            };
            summary.last_message_at = msg.created_at.clone();
            summary.updated_at = msg.created_at.clone();
            if !msg.own && !viewing_this_chat {
                summary.unread_count = summary.unread_count.saturating_add(1);
            }
            self.list.insert(0, summary);
            true
        } else {
            false
        }
    }

    /// Applies a real-time WebSocket `ChatEvent` (`READ`, `DELETED`, `HIDDEN`, or `TYPING`)
    /// to the active conversation and summary list.
    pub fn apply_chat_event(&mut self, ev: &ChatEvent) {
        match ev.kind.as_str() {
            "READ" => {
                if self.active_chat_id.as_deref() == Some(ev.chat_id.as_str()) {
                    for msg in &mut self.messages {
                        if msg.own {
                            msg.read = true;
                        }
                    }
                }
                if let Some(chat) = self.list.iter_mut().find(|c| c.id == ev.chat_id)
                    && ev.actor_username != chat.peer.username
                {
                    chat.unread_count = 0;
                }
            }
            "DELETED" => {
                if let Some(mid) = ev.message_id.as_deref()
                    && self.active_chat_id.as_deref() == Some(ev.chat_id.as_str())
                    && let Some(msg) = self.messages.iter_mut().find(|m| m.id == mid)
                {
                    msg.deleted = true;
                    msg.content.clear();
                }
            }
            "HIDDEN" => {
                if let Some(mid) = ev.message_id.as_deref()
                    && self.active_chat_id.as_deref() == Some(ev.chat_id.as_str())
                {
                    self.messages.retain(|m| m.id != mid);
                }
            }
            "TYPING" => {
                self.typing_chat_id = Some(ev.chat_id.clone());
                self.typing_until = Some(Instant::now() + std::time::Duration::from_secs(4));
            }
            _ => {}
        }
    }

    /// Opens or closes the inline message context menu with a smooth reveal animation.
    pub fn set_context_menu(&mut self, msg_id: Option<String>, now: Instant) {
        if self.context_menu_msg_id == msg_id {
            return;
        }
        self.context_menu_msg_id = msg_id.clone();
        if msg_id.is_some() {
            self.context_menu_anim = Animation::new(false)
                .easing(iced::animation::Easing::EaseOutQuart)
                .duration(std::time::Duration::from_millis(200));
            self.context_menu_anim.go_mut(true, now);
        } else {
            self.context_menu_anim.go_mut(false, now);
        }
    }

    /// Returns `true` while the view content or any modal animation is in progress.
    pub fn animating(&self, now: Instant) -> bool {
        any_animating(
            &[
                &self.content_anim,
                &self.context_menu_anim,
                &self.delete_anim,
                &self.forward_anim,
                &self.group_anim,
            ],
            now,
        )
    }
}

/// Renders a conversation summary button in the left sidebar with group badge,
/// last-message preview, timestamp, and unread counter pill.
fn chat_row_item<'a>(
    chat: &'a ChatSummary,
    active: bool,
    draft: Option<&'a str>,
    alpha: f32,
) -> Element<'a, Message> {
    let time_str = format_notification_date(&chat.last_message_at);
    let mut top: Vec<Element<'a, Message>> = vec![text(chat.display_title())
        .font(FONT_SEMIBOLD)
        .size(11.5)
        .color(faded(rgb(0xf0ece8), alpha))
        .into()];
    if chat.is_group {
        top.push(chip("chats.group", rgb(0x7fa8d1), alpha));
    }
    top.push(space().width(Length::Fill).into());
    if !time_str.is_empty() {
        top.push(
            text(time_str)
                .font(FONT_LIGHT)
                .size(9.5)
                .color(faded(rgb(0x898d91), alpha))
                .into(),
        );
    }

    let preview = if let Some(d) = draft {
        format!("{}: {}", crate::i18n::t("chats.draft_prefix"), d.trim())
    } else if chat.last_message_preview.is_empty() {
        if chat.is_group {
            format!("{} {}", chat.member_count, crate::i18n::t("chats.members"))
        } else {
            format!("@{}", chat.peer.username)
        }
    } else {
        chat.last_message_preview.clone()
    };

    let mut bottom = vec![
        text(preview)
            .font(FONT_LIGHT)
            .size(10.0)
            .color(faded(rgb(0xa5a19d), alpha))
            .into(),
        space().width(Length::Fill).into(),
    ];

    if chat.unread_count > 0 {
        bottom.push(unread_badge(chat.unread_count as usize, alpha));
    }

    button(
        column![
            row(top).spacing(6.0).align_y(Vertical::Center),
            row(bottom).spacing(6.0).align_y(Vertical::Center),
        ]
        .spacing(4.0)
        .width(Length::Fill),
    )
    .padding(11.0)
    .width(Length::Fill)
    .on_press(Message::ChatSelect(chat.id.clone()))
    .style(move |theme, status| {
        if active {
            button::Style {
                background: Some(Background::Color(faded(rgb(0x30231f), alpha))),
                border: Border {
                    color: faded(rgba(0xd9775755), alpha),
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..button::Style::default()
            }
        } else {
            row_item_button_style(true, alpha)(theme, status)
        }
    })
    .into()
}

fn peer_identity(peer: &ChatPeer, alpha: f32) -> Element<'_, Message> {
    column![
        text(&peer.display_name)
            .font(FONT_SEMIBOLD)
            .size(11.0)
            .color(faded(rgb(0xf0ece8), alpha)),
        text(format!("@{} · {}", peer.username, localize_role(&peer.role)))
            .font(FONT_LIGHT)
            .size(9.5)
            .color(faded(rgb(0x898d91), alpha)),
    ]
    .spacing(2.0)
    .width(Length::Fill)
    .into()
}

#[derive(Debug, Clone, Copy)]
enum ContextIconKind {
    Reply,
    Edit,
    Pin,
    Task,
    Forward,
    Copy,
    Delete,
}

/// Crisp `14×14` monochrome vector icon for message context menu rows.
struct ContextMenuIconCanvas {
    kind: ContextIconKind,
    color: Color,
}

impl iced::widget::canvas::Program<Message> for ContextMenuIconCanvas {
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
        let w = bounds.width;
        let h = bounds.height;
        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width(1.45)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        match self.kind {
            ContextIconKind::Reply => {
                let p = Path::new(|b| {
                    b.move_to(Point::new(w * 0.42, h * 0.25));
                    b.line_to(Point::new(w * 0.16, h * 0.48));
                    b.line_to(Point::new(w * 0.42, h * 0.71));
                    b.move_to(Point::new(w * 0.18, h * 0.48));
                    b.line_to(Point::new(w * 0.64, h * 0.48));
                    b.quadratic_curve_to(
                        Point::new(w * 0.86, h * 0.48),
                        Point::new(w * 0.86, h * 0.76),
                    );
                });
                frame.stroke(&p, stroke);
            }
            ContextIconKind::Edit => {
                let p = Path::new(|b| {
                    b.move_to(Point::new(w * 0.22, h * 0.78));
                    b.line_to(Point::new(w * 0.30, h * 0.56));
                    b.line_to(Point::new(w * 0.68, h * 0.18));
                    b.line_to(Point::new(w * 0.82, h * 0.32));
                    b.line_to(Point::new(w * 0.44, h * 0.70));
                    b.close();
                });
                frame.stroke(&p, stroke);
            }
            ContextIconKind::Pin => {
                let p = Path::new(|b| {
                    b.move_to(Point::new(w * 0.34, h * 0.20));
                    b.line_to(Point::new(w * 0.66, h * 0.20));
                    b.line_to(Point::new(w * 0.60, h * 0.48));
                    b.line_to(Point::new(w * 0.74, h * 0.60));
                    b.line_to(Point::new(w * 0.26, h * 0.60));
                    b.line_to(Point::new(w * 0.40, h * 0.48));
                    b.close();
                    b.move_to(Point::new(w * 0.50, h * 0.60));
                    b.line_to(Point::new(w * 0.50, h * 0.86));
                });
                frame.stroke(&p, stroke);
            }
            ContextIconKind::Task => {
                let p = Path::new(|b| {
                    b.move_to(Point::new(w * 0.22, h * 0.22));
                    b.line_to(Point::new(w * 0.78, h * 0.22));
                    b.line_to(Point::new(w * 0.78, h * 0.78));
                    b.line_to(Point::new(w * 0.22, h * 0.78));
                    b.close();
                    b.move_to(Point::new(w * 0.35, h * 0.51));
                    b.line_to(Point::new(w * 0.46, h * 0.62));
                    b.line_to(Point::new(w * 0.66, h * 0.39));
                });
                frame.stroke(&p, stroke);
            }
            ContextIconKind::Forward => {
                let p = Path::new(|b| {
                    b.move_to(Point::new(w * 0.58, h * 0.25));
                    b.line_to(Point::new(w * 0.84, h * 0.48));
                    b.line_to(Point::new(w * 0.58, h * 0.71));
                    b.move_to(Point::new(w * 0.82, h * 0.48));
                    b.line_to(Point::new(w * 0.36, h * 0.48));
                    b.quadratic_curve_to(
                        Point::new(w * 0.14, h * 0.48),
                        Point::new(w * 0.14, h * 0.76),
                    );
                });
                frame.stroke(&p, stroke);
            }
            ContextIconKind::Copy => {
                let p = Path::new(|b| {
                    b.move_to(Point::new(w * 0.38, h * 0.34));
                    b.line_to(Point::new(w * 0.80, h * 0.34));
                    b.line_to(Point::new(w * 0.80, h * 0.82));
                    b.line_to(Point::new(w * 0.38, h * 0.82));
                    b.close();
                    b.move_to(Point::new(w * 0.62, h * 0.34));
                    b.line_to(Point::new(w * 0.62, h * 0.18));
                    b.line_to(Point::new(w * 0.20, h * 0.18));
                    b.line_to(Point::new(w * 0.20, h * 0.66));
                    b.line_to(Point::new(w * 0.38, h * 0.66));
                });
                frame.stroke(&p, stroke);
            }
            ContextIconKind::Delete => {
                let p = Path::new(|b| {
                    b.move_to(Point::new(w * 0.18, h * 0.28));
                    b.line_to(Point::new(w * 0.82, h * 0.28));
                    b.move_to(Point::new(w * 0.38, h * 0.28));
                    b.line_to(Point::new(w * 0.42, h * 0.16));
                    b.line_to(Point::new(w * 0.58, h * 0.16));
                    b.line_to(Point::new(w * 0.62, h * 0.28));
                    b.move_to(Point::new(w * 0.28, h * 0.28));
                    b.line_to(Point::new(w * 0.33, h * 0.82));
                    b.line_to(Point::new(w * 0.67, h * 0.82));
                    b.line_to(Point::new(w * 0.72, h * 0.28));
                });
                frame.stroke(&p, stroke);
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Renders a full-width row inside the floating vertical message context menu.
fn context_menu_row(
    icon: ContextIconKind,
    label_text: &str,
    danger: bool,
    msg: Message,
    accent: Color,
    alpha: f32,
) -> Element<'_, Message> {
    let fg = faded(
        if danger { rgb(0xe18b79) } else { rgb(0xede9e4) },
        alpha,
    );
    let icon_fg = faded(
        if danger { rgb(0xe18b79) } else { rgb(0xb8b4af) },
        alpha,
    );
    button(
        row![
            iced::widget::canvas::Canvas::new(ContextMenuIconCanvas {
                kind: icon,
                color: icon_fg,
            })
            .width(14.0)
            .height(14.0),
            text(label_text)
                .font(FONT_MEDIUM)
                .size(11.5)
                .color(fg),
        ]
        .spacing(10.0)
        .align_y(Vertical::Center)
        .width(Length::Fill),
    )
    .width(Length::Fill)
    .height(32.0)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: 10.0,
        right: 10.0,
    })
    .on_press(msg)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if hovered {
            if danger {
                faded(rgba(0xe18b7924), alpha)
            } else {
                faded(accent, 0.16 * alpha)
            }
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 8.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

/// Renders a compact pill button inside the inline composer banners (reply/edit cancel).
fn context_action_btn(
    label_text: &str,
    danger: bool,
    msg: Message,
    alpha: f32,
) -> Element<'_, Message> {
    button(
        text(label_text)
            .font(FONT_MEDIUM)
            .size(10.0)
            .color(faded(
                if danger { rgb(0xe18b79) } else { rgb(0xe8e4df) },
                alpha,
            )),
    )
    .padding(Padding {
        top: 6.0,
        bottom: 6.0,
        left: 10.0,
        right: 10.0,
    })
    .on_press(msg)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(faded(
                if hovered {
                    if danger {
                        rgba(0xe18b7924)
                    } else {
                        rgb(0x292c31)
                    }
                } else {
                    rgb(0x1f2226)
                },
                alpha,
            ))),
            border: Border {
                color: faded(rgba(0xffffff22), alpha),
                width: 1.0,
                radius: 8.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

/// Converts a UTC/local Unix day count since 1970-01-01 into `(year, month, day)`.
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
    (year, m as u32, d as u32)
}

/// Converts `(year, month, day)` into days since 1970-01-01.
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

/// Formats an ISO `YYYY-MM-DD` date divider into a human-friendly localized label:
/// `"Today"`, `"Yesterday"`, `"26 декабря"` (current year), or `"25 декабря 2025"` (other years).
fn format_chat_day_header(iso_day: &str) -> String {
    let mut parts = iso_day.split('-');
    let (Some(y), Some(m), Some(d)) = (
        parts.next().and_then(|s| s.parse::<i32>().ok()),
        parts.next().and_then(|s| s.parse::<u32>().ok()),
        parts.next().and_then(|s| s.parse::<u32>().ok()),
    ) else {
        return iso_day.to_string();
    };
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return iso_day.to_string();
    }

    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|dur| dur.as_secs() as i64)
        .unwrap_or(0);
    let today_days = now_secs.div_euclid(86_400);
    let (today_y, _, _) = civil_from_days(today_days);
    let msg_days = days_from_civil(y, m, d);

    if msg_days == today_days {
        return crate::i18n::t("chats.today").to_string();
    }
    if msg_days == today_days - 1 {
        return crate::i18n::t("chats.yesterday").to_string();
    }

    let month_key = match m {
        1 => "chats.month.1",
        2 => "chats.month.2",
        3 => "chats.month.3",
        4 => "chats.month.4",
        5 => "chats.month.5",
        6 => "chats.month.6",
        7 => "chats.month.7",
        8 => "chats.month.8",
        9 => "chats.month.9",
        10 => "chats.month.10",
        11 => "chats.month.11",
        _ => "chats.month.12",
    };
    let month_name = crate::i18n::t(month_key);
    let is_en = crate::i18n::current() == crate::i18n::Language::En;

    if y == today_y {
        if is_en {
            format!("{month_name} {d}")
        } else {
            format!("{d} {month_name}")
        }
    } else if is_en {
        format!("{month_name} {d}, {y}")
    } else {
        format!("{d} {month_name} {y}")
    }
}

/// Renders a direct or group chat bubble with optional sender header (grouped),
/// forwarded-from label, quoted reply block, downloadable attachment button,
/// search highlighting, `(edited)` indicator, emoji reactions, read ticks, and
/// animated right-click context actions.
#[allow(clippy::too_many_arguments)]
fn chat_message_bubble<'a>(
    msg: &'a ChatMessage,
    is_group: bool,
    grouped_with_prev: bool,
    menu_open: bool,
    menu_progress: f32,
    search_query: &str,
    alpha: f32,
) -> Element<'a, Message> {
    let time = format_notification_date(&msg.created_at);
    let body_text = if msg.deleted {
        "chats.message_deleted"
    } else {
        msg.content.as_str()
    };

    let status_ticks = if msg.own {
        if msg.read { " ✓✓" } else { " ✓" }
    } else {
        ""
    };
    let edited_suffix = if !msg.deleted && msg.edited_at.is_some() {
        format!(" {}", crate::i18n::t("chats.edited_tag"))
    } else {
        String::new()
    };

    let mut content_col: Vec<Element<'a, Message>> = Vec::new();

    if is_group && !msg.own && !msg.deleted && !grouped_with_prev {
        content_col.push(
            text(format!(
                "{} (@{})",
                msg.sender_display_name, msg.sender_username
            ))
            .font(FONT_SEMIBOLD)
            .size(9.5)
            .color(faded(rgb(0x7fa8d1), alpha))
            .into(),
        );
    }

    if !msg.deleted && !msg.forwarded_from_name.is_empty() {
        content_col.push(
            text(format!("{} {}", crate::i18n::t("chats.forwarded_from"), msg.forwarded_from_name))
                .font(FONT_MEDIUM)
                .size(9.5)
                .color(faded(rgb(0xd97757), alpha))
                .into(),
        );
    }

    if !msg.deleted && !msg.reply_to_preview.is_empty() {
        let reply_bar = container(space())
            .width(2.5)
            .height(28.0)
            .style(accent_bar_style(alpha));

        content_col.push(
            container(
                row![
                    reply_bar,
                    column![
                        text(&msg.reply_to_sender)
                            .font(FONT_SEMIBOLD)
                            .size(9.5)
                            .color(faded(rgb(0xd97757), alpha)),
                        text(&msg.reply_to_preview)
                            .font(FONT_LIGHT)
                            .size(9.5)
                            .color(faded(rgb(0xa5a19d), alpha)),
                    ]
                    .spacing(1.0),
                ]
                .spacing(8.0)
                .align_y(Vertical::Center),
            )
            .padding(Padding {
                top: 4.0,
                bottom: 4.0,
                left: 6.0,
                right: 8.0,
            })
            .style(bordered_surface_style(
                rgba(0xffffff08),
                rgba(0xffffff10),
                7.0,
                alpha,
            ))
            .into(),
        );
    }

    if !msg.deleted && !msg.attachment_name.is_empty() {
        let size_label = if msg.attachment_size > 0 {
            format!(" · {}", format_file_size(msg.attachment_size))
        } else {
            String::new()
        };
        content_col.push(
            button(
                row![
                    text(format!("{}: {}{}", crate::i18n::t("chats.file"), msg.attachment_name, size_label))
                        .font(FONT_MEDIUM)
                        .size(10.5)
                        .color(faded(rgb(0xf0ece8), alpha)),
                    text("common.download")
                        .font(FONT_SEMIBOLD)
                        .size(9.5)
                        .color(faded(rgb(0xd97757), alpha)),
                ]
                .spacing(10.0)
                .align_y(Vertical::Center),
            )
            .padding(Padding {
                top: 7.0,
                bottom: 7.0,
                left: 10.0,
                right: 10.0,
            })
            .on_press(Message::ChatDownloadAttachment(
                msg.chat_id.clone(),
                msg.id.clone(),
                msg.attachment_name.clone(),
            ))
            .style(row_item_button_style(true, alpha))
            .into(),
        );
    }

    if msg.deleted || !msg.content.is_empty() {
        if !msg.deleted && !search_query.is_empty() {
            content_col.push(crate::components::controls::highlighted_text(
                body_text,
                search_query,
                false,
                11.5,
                rgb(0xf0ece8),
                alpha,
            ));
        } else {
            content_col.push(
                text(body_text)
                    .font(if msg.deleted { FONT_LIGHT } else { FONT })
                    .size(11.5)
                    .line_height(LineHeight::Relative(1.45))
                    .color(faded(
                        if msg.deleted {
                            rgb(0x898d91)
                        } else {
                            rgb(0xf0ece8)
                        },
                        alpha,
                    ))
                    .into(),
            );
        }
    }

    content_col.push(
        container(
            text(format!("{time}{edited_suffix}{status_ticks}"))
                .font(FONT_LIGHT)
                .size(9.0)
                .color(faded(
                    if msg.own && msg.read {
                        rgb(0x8faf9a)
                    } else {
                        rgb(0x898d91)
                    },
                    alpha,
                )),
        )
        .align_x(Horizontal::Right)
        .into(),
    );

    let bubble = container(column(content_col).spacing(5.0))
        .padding(Padding {
            top: 9.0,
            bottom: 7.0,
            left: 13.0,
            right: 13.0,
        })
        .max_width(520.0)
        .style(bordered_surface_style(
            if menu_open {
                rgb(0x382923)
            } else if msg.own {
                rgb(0x30231f)
            } else {
                rgb(0x212428)
            },
            if menu_open {
                rgb(0xd97757)
            } else if msg.own {
                rgba(0xd9775755)
            } else {
                rgba(0xffffff1c)
            },
            14.0,
            alpha,
        ));

    let clickable: Element<'a, Message> = if msg.deleted {
        bubble.into()
    } else {
        mouse_area(bubble)
            .on_right_press(Message::ChatContextMenu(Some(msg.id.clone())))
            .on_press(Message::ChatContextMenu(None))
            .into()
    };

    let mut stack_col: Vec<Element<'a, Message>> = vec![clickable];

    if !msg.deleted && !msg.reactions.is_empty() {
        let mut react_pills: Vec<Element<'a, Message>> = Vec::new();
        for (emoji, users) in &msg.reactions {
            let label = format!("{emoji} {}", users.len());
            react_pills.push(
                button(
                    text(label)
                        .font(FONT_MEDIUM)
                        .size(10.0)
                        .color(faded(rgb(0xf0ece8), alpha)),
                )
                .padding([3.0, 8.0])
                .on_press(Message::ChatToggleReaction(
                    msg.chat_id.clone(),
                    msg.id.clone(),
                    emoji.clone(),
                ))
                .style(row_item_button_style(true, alpha))
                .into(),
            );
        }
        stack_col.push(row(react_pills).spacing(4.0).wrap().into());
    }

    if menu_open && !msg.deleted && menu_progress > 0.01 {
        let m_alpha = alpha * menu_progress;
        let m_slide = (1.0 - menu_progress) * 8.0;
        let accent = crate::theme::seasonal_accent_color();
        let align_side = if msg.own {
            Horizontal::Right
        } else {
            Horizontal::Left
        };

        let quick_reacts: Vec<Element<'a, Message>> = ["👍", "❤️", "🔥", "🎉", "✅", "👀"]
            .into_iter()
            .map(|em| {
                button(
                    container(
                        text(em)
                            .font(FONT)
                            .size(14.0)
                            .color(faded(rgb(0xf0ece8), m_alpha)),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Horizontal::Center)
                    .align_y(Vertical::Center),
                )
                .width(30.0)
                .height(30.0)
                .padding(0.0)
                .on_press(Message::ChatToggleReaction(
                    msg.chat_id.clone(),
                    msg.id.clone(),
                    em.to_string(),
                ))
                .style(move |_, status| {
                    let hovered =
                        matches!(status, button::Status::Hovered | button::Status::Pressed);
                    button::Style {
                        background: Some(Background::Color(if hovered {
                            faded(accent, 0.22 * m_alpha)
                        } else {
                            Color::TRANSPARENT
                        })),
                        border: Border {
                            color: Color::TRANSPARENT,
                            width: 0.0,
                            radius: 999.0.into(),
                        },
                        ..button::Style::default()
                    }
                })
                .into()
            })
            .collect();

        let react_pill = container(
            row(quick_reacts)
                .spacing(2.0)
                .align_y(Vertical::Center),
        )
        .padding([4.0, 7.0])
        .style(move |_| container::Style {
            background: Some(Background::Color(faded(rgb(0x1b1e23), 0.96 * m_alpha))),
            border: Border {
                color: faded(rgba(0xffffff1e), m_alpha),
                width: 1.0,
                radius: 999.0.into(),
            },
            shadow: crate::theme::card_shadow(m_alpha),
            ..container::Style::default()
        });

        let mut menu_rows: Vec<Element<'a, Message>> = vec![context_menu_row(
            ContextIconKind::Reply,
            "chats.reply",
            false,
            Message::ChatStartReply(msg.id.clone()),
            accent,
            m_alpha,
        )];
        if msg.own && !msg.content.is_empty() {
            menu_rows.push(context_menu_row(
                ContextIconKind::Edit,
                "chats.edit",
                false,
                Message::ChatStartEdit(msg.id.clone()),
                accent,
                m_alpha,
            ));
        }
        menu_rows.push(context_menu_row(
            ContextIconKind::Pin,
            "chats.pin",
            false,
            Message::ChatPinMessage(msg.chat_id.clone(), msg.id.clone()),
            accent,
            m_alpha,
        ));
        menu_rows.push(context_menu_row(
            ContextIconKind::Forward,
            "chats.forward",
            false,
            Message::ChatOpenForward(msg.id.clone()),
            accent,
            m_alpha,
        ));

        menu_rows.push(
            container(divider(rgba(0xffffff12), m_alpha))
                .padding([3.0, 6.0])
                .into(),
        );

        if !msg.content.is_empty() {
            menu_rows.push(context_menu_row(
                ContextIconKind::Task,
                "chats.to_task",
                false,
                Message::ChatCreateTaskFromMessage(msg.content.clone()),
                accent,
                m_alpha,
            ));
        }
        menu_rows.push(context_menu_row(
            ContextIconKind::Copy,
            "chats.copy",
            false,
            Message::ChatCopyMessage(msg.content.clone()),
            accent,
            m_alpha,
        ));

        menu_rows.push(
            container(divider(rgba(0xffffff12), m_alpha))
                .padding([3.0, 6.0])
                .into(),
        );

        menu_rows.push(context_menu_row(
            ContextIconKind::Delete,
            "common.delete",
            true,
            Message::ChatOpenDeleteConfirm(msg.id.clone()),
            accent,
            m_alpha,
        ));

        let actions_card = container(column(menu_rows).spacing(2.0).width(Length::Fill))
            .width(214.0)
            .padding(6.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(rgb(0x1b1e23), 0.96 * m_alpha))),
                border: Border {
                    color: faded(rgba(0xffffff1e), m_alpha),
                    width: 1.0,
                    radius: 12.0.into(),
                },
                shadow: crate::theme::card_shadow(m_alpha),
                ..container::Style::default()
            });

        let menu_bar = container(
            column![react_pill, actions_card]
                .spacing(6.0)
                .align_x(align_side),
        )
        .padding(Padding {
            top: m_slide,
            ..Padding::ZERO
        });

        stack_col.push(menu_bar.into());
    }

    container(
        column(stack_col)
            .spacing(4.0)
            .align_x(if msg.own {
                Horizontal::Right
            } else {
                Horizontal::Left
            }),
    )
    .width(Length::Fill)
    .align_x(if msg.own {
        Horizontal::Right
    } else {
        Horizontal::Left
    })
    .into()
}

/// Renders the active chat modal layer (delete confirmation, forward recipient
/// picker, or new encrypted group chat creator) when open or animating out.
pub fn modal_view<'a>(
    c: &'a Chats,
    size: Size,
    now: Instant,
    shell_alpha: f32,
) -> Element<'a, Message> {
    let del_p = c.delete_anim.interpolate(0.0, 1.0, now);
    if let Some(target) = &c.delete_target
        && del_p > 0.01
    {
        let alpha = del_p * shell_alpha;
        let mut body_items: Vec<Element<'a, Message>> = vec![
            container(
                text(format!("«{}»", target.preview))
                    .font(FONT_LIGHT)
                    .size(11.0)
                    .line_height(LineHeight::Relative(1.45))
                    .color(faded(rgb(0xc8c4bf), alpha)),
            )
            .padding(12.0)
            .width(Length::Fill)
            .style(bordered_surface_style(
                rgba(0xffffff06),
                rgba(0xffffff14),
                10.0,
                alpha,
            ))
            .into(),
        ];

        if target.own {
            let checked = target.for_everyone;
            let checkbox_box = container(
                text(if checked { "✓" } else { "" })
                    .font(FONT_BOLD)
                    .size(11.0)
                    .color(faded(rgb(0x1a1d21), alpha)),
            )
            .width(20.0)
            .height(20.0)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(faded(
                    if checked {
                        rgb(0xd97757)
                    } else {
                        rgba(0xffffff0c)
                    },
                    alpha,
                ))),
                border: Border {
                    color: faded(
                        if checked {
                            rgb(0xd97757)
                        } else {
                            rgba(0xffffff30)
                        },
                        alpha,
                    ),
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..container::Style::default()
            });

            body_items.push(
                button(
                    row![
                        checkbox_box,
                        text("chats.delete_for_all_participants")
                            .font(FONT_MEDIUM)
                            .size(11.5)
                            .color(faded(rgb(0xf0ece8), alpha)),
                    ]
                    .spacing(10.0)
                    .align_y(Vertical::Center),
                )
                .padding(8.0)
                .width(Length::Fill)
                .on_press(Message::ChatToggleDeleteForEveryone)
                .style(row_item_button_style(true, alpha))
                .into(),
            );
        } else {
            body_items.push(
                text("chats.this_message_will_only_be_deleted_for_you")
                    .font(FONT_LIGHT)
                    .size(10.5)
                    .color(faded(rgb(0x898d91), alpha))
                    .into(),
            );
        }

        let footer = row![
            container(action_button(
                "common.cancel",
                ButtonKind::Default,
                40.0,
                false,
                Message::ChatCloseDeleteConfirm,
                alpha,
            ))
            .width(120.0),
            space().width(Length::Fill),
            container(action_button(
                if target.own && target.for_everyone {
                    "chats.delete_for_everyone"
                } else {
                    "common.delete"
                },
                ButtonKind::Danger,
                40.0,
                false,
                Message::ChatConfirmDelete,
                alpha,
            ))
            .width(156.0),
        ]
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into();

        return modal_dialog(
            size,
            460.0,
            320.0,
            del_p,
            shell_alpha,
            "chats.delete_message",
            Some(crate::i18n::t("chats.this_action_cannot_be_undone").to_string()),
            None,
            column(body_items).spacing(12.0).width(Length::Fill).into(),
            None,
            footer,
            Message::ChatCloseDeleteConfirm,
            Message::Noop,
        );
    }

    let fwd_p = c.forward_anim.interpolate(0.0, 1.0, now);
    if let Some(target) = &c.forward_target
        && fwd_p > 0.01
    {
        let alpha = fwd_p * shell_alpha;
        let q = c.forward_search.trim().to_lowercase();
        let preview: String = target.content.chars().take(100).collect();

        let mut items: Vec<Element<'a, Message>> = vec![
            container(
                text(format!("{}: «{preview}»", crate::i18n::t("chats.forwarded_message")))
                    .font(FONT_LIGHT)
                    .size(10.5)
                    .color(faded(rgb(0xa5a19d), alpha)),
            )
            .padding(10.0)
            .width(Length::Fill)
            .style(bordered_surface_style(
                rgba(0xffffff06),
                rgba(0xffffff14),
                8.0,
                alpha,
            ))
            .into(),
            text_input(crate::i18n::t("chats.search_recipient"), &c.forward_search)
                .font(FONT)
                .size(11)
                .padding(10.0)
                .on_input(Message::ChatForwardSearchChanged)
                .style(form_input_style(alpha))
                .into(),
        ];

        for chat in &c.list {
            if !q.is_empty()
                && !chat.peer.username.to_lowercase().contains(&q)
                && !chat.peer.display_name.to_lowercase().contains(&q)
            {
                continue;
            }
            items.push(
                button(
                    row![
                        column![
                            text(&chat.peer.display_name)
                                .font(FONT_SEMIBOLD)
                                .size(11.0)
                                .color(faded(rgb(0xf0ece8), alpha)),
                            text(format!("@{}", chat.peer.username))
                                .font(FONT_LIGHT)
                                .size(9.5)
                                .color(faded(rgb(0x898d91), alpha)),
                        ]
                        .spacing(2.0)
                        .width(Length::Fill),
                        text("chats.forward_2")
                            .font(FONT_MEDIUM)
                            .size(10.0)
                            .color(faded(rgb(0xd97757), alpha)),
                    ]
                    .align_y(Vertical::Center),
                )
                .padding(10.0)
                .width(Length::Fill)
                .on_press(Message::ChatForwardToChat(chat.id.clone()))
                .style(row_item_button_style(true, alpha))
                .into(),
            );
        }

        for peer in &c.peers {
            if c.list.iter().any(|ch| ch.peer.id == peer.id) {
                continue;
            }
            if !q.is_empty()
                && !peer.username.to_lowercase().contains(&q)
                && !peer.display_name.to_lowercase().contains(&q)
            {
                continue;
            }
            items.push(
                button(
                    row![
                        peer_identity(peer, alpha),
                        text("chats.forward_2")
                            .font(FONT_MEDIUM)
                            .size(10.0)
                            .color(faded(rgb(0xd97757), alpha)),
                    ]
                    .align_y(Vertical::Center),
                )
                .padding(10.0)
                .width(Length::Fill)
                .on_press(Message::ChatForwardToPeer(peer.id))
                .style(row_item_button_style(true, alpha))
                .into(),
            );
        }

        let footer = row![
            space().width(Length::Fill),
            container(action_button(
                "common.cancel",
                ButtonKind::Default,
                40.0,
                false,
                Message::ChatCloseForward,
                alpha,
            ))
            .width(120.0),
        ]
        .width(Length::Fill)
        .into();

        return modal_dialog(
            size,
            500.0,
            520.0,
            fwd_p,
            shell_alpha,
            "chats.forward_message",
            Some(crate::i18n::t("chats.select_a_chat_or_teammate").to_string()),
            None,
            column(items).spacing(8.0).width(Length::Fill).into(),
            None,
            footer,
            Message::ChatCloseForward,
            Message::Noop,
        );
    }

    let grp_p = c.group_anim.interpolate(0.0, 1.0, now);
    if c.group_modal_open || grp_p > 0.01 {
        let alpha = grp_p * shell_alpha;
        let can_create =
            !c.group_creating && !c.group_title.trim().is_empty() && !c.group_member_ids.is_empty();
        let mut items: Vec<Element<'a, Message>> = vec![
            text_input(crate::i18n::t("chats.group_name_e_g_sales_team"), &c.group_title)
                .font(FONT)
                .size(12)
                .padding(11.0)
                .on_input(Message::ChatGroupTitleChanged)
                .style(form_input_style(alpha))
                .into(),
            text(format!(
                "{}: {})", crate::i18n::t("chats.members_selected"),
                c.group_member_ids.len()
            ))
            .font(FONT_SEMIBOLD)
            .size(10.5)
            .color(faded(rgb(0xd97757), alpha))
            .into(),
        ];

        for peer in &c.peers {
            let selected = c.group_member_ids.contains(&peer.id);
            items.push(
                button(
                    row![
                        container(
                            text(if selected { "✓" } else { "" })
                                .font(FONT_BOLD)
                                .size(10.5)
                                .color(faded(rgb(0x1a1d21), alpha)),
                        )
                        .width(18.0)
                        .height(18.0)
                        .align_x(Horizontal::Center)
                        .align_y(Vertical::Center)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(faded(
                                if selected {
                                    rgb(0xd97757)
                                } else {
                                    rgba(0xffffff0c)
                                },
                                alpha,
                            ))),
                            border: Border {
                                color: faded(
                                    if selected {
                                        rgb(0xd97757)
                                    } else {
                                        rgba(0xffffff2c)
                                    },
                                    alpha,
                                ),
                                width: 1.0,
                                radius: 5.0.into(),
                            },
                            ..container::Style::default()
                        }),
                        peer_identity(peer, alpha),
                    ]
                    .spacing(10.0)
                    .align_y(Vertical::Center),
                )
                .padding(9.0)
                .width(Length::Fill)
                .on_press(Message::ChatGroupToggleMember(peer.id))
                .style(row_item_button_style(true, alpha))
                .into(),
            );
        }

        let footer = row![
            container(action_button(
                "common.cancel",
                ButtonKind::Default,
                40.0,
                c.group_creating,
                Message::ChatCloseGroupModal,
                alpha,
            ))
            .width(120.0),
            space().width(Length::Fill),
            container(action_button(
                if c.group_creating {
                    "common.creating"
                } else {
                    "chats.create_group"
                },
                ButtonKind::Primary,
                40.0,
                !can_create,
                Message::ChatCreateGroupSubmit,
                alpha,
            ))
            .width(156.0),
        ]
        .align_y(Vertical::Center)
        .width(Length::Fill)
        .into();

        return modal_dialog(
            size,
            520.0,
            540.0,
            grp_p,
            shell_alpha,
            "chats.new_group_chat",
            Some(crate::i18n::t("chats.shared_encrypted_channel_for_a_team_or_departmen").to_string()),
            None,
            column(items).spacing(8.0).width(Length::Fill).into(),
            None,
            footer,
            Message::ChatCloseGroupModal,
            Message::Noop,
        );
    }

    space().into()
}

/// Renders the split-pane team messaging page with searchable conversation/peer
/// list, presence/typing header, scrollable message feed, and file/reply composer.
#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    c: &'a Chats,
    online_users: &'a [OnlineUserPresence],
    is_protected_admin: bool,
    wx: f32,
    wy: f32,
    ww: f32,
    ph: f32,
    alpha: f32,
    now: Instant,
) -> Element<'a, Message> {
    let page_padding = (ww * 0.035).clamp(16.0, 34.0);
    let title_size = crate::theme::page_title_size(ww);
    let body_alpha = crate::components::animation::subtab_alpha(alpha, &c.content_anim, now);

    let subtitle_text = "chats.direct_team_messaging_right_click_a_message_for";
    let _ = is_protected_admin;

    let mut header_right: Vec<Element<'a, Message>> = Vec::new();
    header_right.push(
        container(action_button(
            "chats.group",
            ButtonKind::Default,
            36.0,
            false,
            Message::ChatOpenGroupModal,
            alpha,
        ))
        .width(96.0)
        .into(),
    );
    header_right.push(
        container(action_button(
            if c.show_peers { "chats.back_to_chats" } else { "common.new_chat" },
            ButtonKind::Primary,
            36.0,
            false,
            Message::ChatTogglePeers,
            alpha,
        ))
        .width(122.0)
        .into(),
    );

    let header_bar = row![
        column![
            container(crate::components::controls::page_title_with_help(
                "common.chats",
                "help.page.chats",
                title_size,
                alpha,
            ))
                .width(Length::Fill)
                .height(38.0),
            container(
                label(subtitle_text, 10.0, faded(rgb(0x898d91), alpha)).font(FONT_LIGHT),
            )
            .width(Length::Fill)
            .height(22.0),
        ]
        .width(Length::Fill),
        row(header_right)
            .spacing(10.0)
            .align_y(Vertical::Center),
    ]
    .spacing(10.0)
    .align_y(Vertical::Center)
    .width(Length::Fill);

    let search_input = text_input(crate::i18n::t("chats.search_teammate_or_chat"), &c.search)
        .font(FONT)
        .size(11)
        .padding(10.0)
        .on_input(Message::ChatSearchChanged)
        .style(form_input_style(alpha));

    let q = c.search.trim().to_lowercase();
    let mut left_items: Vec<Element<'a, Message>> = Vec::new();

    if c.show_peers {
        left_items.push(
            text("common.select_employee")
                .font(FONT_SEMIBOLD)
                .size(10.5)
                .color(faded(rgb(0xd97757), alpha))
                .into(),
        );
        for peer in &c.peers {
            if !q.is_empty()
                && !peer.username.to_lowercase().contains(&q)
                && !peer.display_name.to_lowercase().contains(&q)
            {
                continue;
            }
            left_items.push(
                button(row![peer_identity(peer, alpha)].align_y(Vertical::Center))
                    .padding(10.0)
                .width(Length::Fill)
                .on_press(Message::ChatOpenDirect(peer.id))
                .style(row_item_button_style(true, alpha))
                .into(),
            );
        }
    } else if c.list.is_empty() {
        left_items.push(
            container(
                text(if c.loading_list {
                    "chats.loading_chats"
                } else {
                    "chats.no_active_conversations_click_new_chat_to_messag"
                })
                .font(FONT_LIGHT)
                .size(10.5)
                .line_height(LineHeight::Relative(1.45))
                .color(faded(rgb(0x898d91), alpha)),
            )
            .padding(12.0)
            .into(),
        );
    } else {
        for chat in &c.list {
            match c.filter_tab {
                ChatFilterTab::All => {}
                ChatFilterTab::Unread if chat.unread_count == 0 => continue,
                ChatFilterTab::Groups if !chat.is_group => continue,
                _ => {}
            }
            if !q.is_empty()
                && !chat.peer.username.to_lowercase().contains(&q)
                && !chat.peer.display_name.to_lowercase().contains(&q)
                && !chat.last_message_preview.to_lowercase().contains(&q)
            {
                continue;
            }
            let active = c.active_chat_id.as_deref() == Some(chat.id.as_str());
            let draft = if !active {
                c.drafts
                    .get(&chat.id)
                    .map(String::as_str)
                    .filter(|d| !d.trim().is_empty())
            } else {
                None
            };
            left_items.push(chat_row_item(chat, active, draft, alpha));
        }
    }

    let filter_pills = row![
        crate::components::controls::filter_pill(
            "chats.filter_all",
            c.filter_tab == ChatFilterTab::All,
            Message::ChatSetFilterTab(ChatFilterTab::All),
            alpha,
        ),
        crate::components::controls::filter_pill(
            "chats.filter_unread",
            c.filter_tab == ChatFilterTab::Unread,
            Message::ChatSetFilterTab(ChatFilterTab::Unread),
            alpha,
        ),
        crate::components::controls::filter_pill(
            "chats.filter_groups",
            c.filter_tab == ChatFilterTab::Groups,
            Message::ChatSetFilterTab(ChatFilterTab::Groups),
            alpha,
        ),
    ]
    .spacing(6.0)
    .wrap();

    let left_w = (ww * 0.29).clamp(220.0, 310.0);
    let left_pane = container(
        column![
            search_input,
            filter_pills,
            divider(rgba(0xffffff12), alpha),
            app_scroll(
                column(left_items).spacing(6.0).width(Length::Fill),
                3.0,
                4.0,
                0.0,
                alpha,
            ),
        ]
        .spacing(10.0)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .padding(12.0)
    .width(Length::Fill)
    .height(Length::Fill)
    .style(surface_card_style(alpha));

    let right_pane: Element<'a, Message> = if let Some(summary) = c.active_summary() {
        let is_typing = c.typing_chat_id.as_deref() == Some(summary.id.as_str())
            && c.typing_until.is_some_and(|until| now < until);
        let peer_online = online_users
            .iter()
            .any(|u| u.username.eq_ignore_ascii_case(&summary.peer.username));
        let status_text = if is_typing {
            crate::i18n::t("chats.typing").to_string()
        } else if summary.is_group {
            format!("{} · {} {}", crate::i18n::t("chats.group_chat"), summary.member_count, crate::i18n::t("chats.members"))
        } else if peer_online {
            crate::i18n::t("chats.online").to_string()
        } else if !summary.peer.last_seen_at.is_empty() {
            format!(
                "{} {}", crate::i18n::t("chats.last_seen_at"),
                format_notification_date(&summary.peer.last_seen_at)
            )
        } else {
            localize_role(&summary.peer.role).to_string()
        };
        let status_color = if is_typing {
            rgb(0xd97757)
        } else if summary.is_group {
            rgb(0x7fa8d1)
        } else if peer_online {
            rgb(0x8faf9a)
        } else {
            rgb(0x898d91)
        };

        let header_sub = if summary.is_group {
            status_text
        } else {
            format!("@{} · {}", summary.peer.username, status_text)
        };

        let in_chat_search_input = text_input(
            crate::i18n::t("chats.search_in_chat"),
            &c.in_chat_search,
        )
        .font(FONT)
        .size(10.5)
        .padding([6.0, 10.0])
        .width(175.0)
        .on_input(Message::ChatInChatSearchChanged)
        .style(form_input_style(alpha));

        let peer_avatar_badge: Element<'a, Message> = {
            let initials = crate::views::settings::user_initials(
                summary.display_title(),
                &summary.peer.username,
            );
            let av = crate::components::controls::person_avatar(28.0, None, &initials, alpha);
            if peer_online {
                corevia_ui::widgets::presence_halo(
                    av,
                    rgb(0x8faf9a),
                    crate::theme::frame_time_s() * 2.4,
                )
            } else {
                av
            }
        };

        let mut peer_header_items: Vec<Element<'a, Message>> = vec![
            peer_avatar_badge,
            column![
                text(summary.display_title())
                    .font(FONT_BOLD)
                    .size(14.0)
                    .color(faded(rgb(0xf0ece8), alpha)),
                text(header_sub)
                    .font(if is_typing || peer_online || summary.is_group {
                        FONT_MEDIUM
                    } else {
                        FONT_LIGHT
                    })
                    .size(9.5)
                    .color(faded(status_color, alpha)),
            ]
            .spacing(2.0)
            .width(Length::Fill)
            .into(),
            in_chat_search_input.into(),
        ];

        if !c.messages.is_empty() {
            peer_header_items.push(crate::components::controls::hover_hint(
                container(action_button(
                    "chats.ai_summary",
                    ButtonKind::Default,
                    30.0,
                    false,
                    Message::ChatSummarizeWithAi,
                    alpha,
                ))
                .width(108.0),
                "chats.ai_summary_tip",
                alpha,
            ));
        }

        let mut peer_header_col: Vec<Element<'a, Message>> = vec![
            row(peer_header_items)
                .spacing(10.0)
                .align_y(Vertical::Center)
                .width(Length::Fill)
                .into(),
        ];

        if summary.pinned_message_id.is_some() && !summary.pinned_message_preview.is_empty() {
            peer_header_col.push(
                container(
                    row![
                        container(space())
                            .width(2.5)
                            .height(22.0)
                            .style(accent_bar_style(alpha)),
                        column![
                            text("chats.pinned")
                                .font(FONT_SEMIBOLD)
                                .size(9.5)
                                .color(faded(crate::theme::seasonal_accent_color(), alpha)),
                            text(&summary.pinned_message_preview)
                                .font(FONT_LIGHT)
                                .size(10.5)
                                .color(faded(rgb(0xd8d4cf), alpha)),
                        ]
                        .spacing(1.0)
                        .width(Length::Fill),
                        context_action_btn(
                            "chats.unpin",
                            false,
                            Message::ChatUnpinMessage(summary.id.clone()),
                            alpha,
                        ),
                    ]
                    .spacing(8.0)
                    .align_y(Vertical::Center)
                    .width(Length::Fill),
                )
                .padding([6.0, 10.0])
                .width(Length::Fill)
                .style(bordered_surface_style(
                    rgba(0xffffff07),
                    rgba(0xffffff16),
                    9.0,
                    alpha,
                ))
                .into(),
            );
        }

        let peer_header = column(peer_header_col).spacing(8.0).width(Length::Fill);

        let mut msg_items: Vec<Element<'a, Message>> = Vec::new();
        if c.loading_messages && c.messages.is_empty() {
            msg_items.push(
                text("chats.loading_messages")
                    .font(FONT_LIGHT)
                    .size(11.0)
                    .color(faded(rgb(0x898d91), body_alpha))
                    .into(),
            );
        } else if c.messages.is_empty() {
            msg_items.push(
                container(
                    text("chats.send_the_first_message_to_start_the_conversation")
                        .font(FONT_LIGHT)
                        .size(11.0)
                        .line_height(LineHeight::Relative(1.5))
                        .color(faded(rgb(0x898d91), body_alpha)),
                )
                .padding(16.0)
                .width(Length::Fill)
                .style(bordered_surface_style(
                    rgb(0x212428),
                    rgba(0xffffff18),
                    10.0,
                    body_alpha,
                ))
                .into(),
            );
        } else {
            let search_q = c.in_chat_search.trim().to_lowercase();
            let mut last_day: Option<&str> = None;
            let mut prev_sender: Option<i64> = None;
            for msg in &c.messages {
                if !search_q.is_empty()
                    && !msg.content.to_lowercase().contains(&search_q)
                    && !msg.attachment_name.to_lowercase().contains(&search_q)
                {
                    continue;
                }
                let day_changed = msg.created_at.get(..10).is_some_and(|day| {
                    if last_day != Some(day) {
                        last_day = Some(day);
                        true
                    } else {
                        false
                    }
                });
                if day_changed && let Some(day) = last_day {
                    prev_sender = None;
                    let day_label = format_chat_day_header(day);
                    msg_items.push(
                        container(
                            container(
                                text(day_label)
                                    .font(FONT_MEDIUM)
                                    .size(9.5)
                                    .color(faded(rgb(0xa8a39e), body_alpha)),
                            )
                            .padding([3.0, 10.0])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(faded(rgba(0xffffff0a), body_alpha))),
                                border: Border {
                                    color: faded(rgba(0xffffff14), body_alpha),
                                    width: 1.0,
                                    radius: 999.0.into(),
                                },
                                ..container::Style::default()
                            }),
                        )
                        .width(Length::Fill)
                        .align_x(Horizontal::Center)
                        .padding([4.0, 0.0])
                        .into(),
                    );
                }
                let grouped = prev_sender == Some(msg.sender_id);
                prev_sender = Some(msg.sender_id);
                let menu_open = c.context_menu_msg_id.as_deref() == Some(msg.id.as_str());
                let menu_progress = if menu_open {
                    c.context_menu_anim.interpolate(0.0, 1.0, now)
                } else {
                    0.0
                };
                msg_items.push(chat_message_bubble(
                    msg,
                    summary.is_group,
                    grouped,
                    menu_open,
                    menu_progress,
                    &search_q,
                    body_alpha,
                ));
            }
            if is_typing {
                let dots_phase = crate::theme::frame_time_s();
                msg_items.push(
                    container(
                        row![
                            iced::widget::canvas::Canvas::new(TypingDotsCanvas {
                                time_s: dots_phase,
                                color: crate::theme::seasonal_accent_color(),
                                alpha: body_alpha,
                            })
                            .width(34.0)
                            .height(14.0),
                            text("chats.typing")
                                .font(FONT_LIGHT)
                                .size(10.0)
                                .color(faded(rgb(0xa8a39e), body_alpha)),
                        ]
                        .spacing(6.0)
                        .align_y(Vertical::Center),
                    )
                    .padding([6.0, 12.0])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(faded(rgba(0xffffff08), body_alpha))),
                        border: Border {
                            color: faded(rgba(0xffffff14), body_alpha),
                            width: 1.0,
                            radius: 12.0.into(),
                        },
                        ..container::Style::default()
                    })
                    .into(),
                );
            }
        }

        let feed = page_scroll(
            Page::Chats,
            column(crate::components::animation::stagger_items(msg_items, 2))
                .spacing(8.0)
                .width(Length::Fill),
            4.0,
            6.0,
            8.0,
            alpha,
        );

        let mut composer_col: Vec<Element<'a, Message>> = Vec::new();

        if c.editing_msg_id.is_some() {
            composer_col.push(
                container(
                    row![
                        container(space())
                            .width(2.5)
                            .height(22.0)
                            .style(accent_bar_style(alpha)),
                        text("chats.editing")
                            .font(FONT_SEMIBOLD)
                            .size(10.5)
                            .color(faded(crate::theme::seasonal_accent_color(), alpha))
                            .width(Length::Fill),
                        context_action_btn("common.cancel", false, Message::ChatCancelEdit, alpha),
                    ]
                    .spacing(8.0)
                    .align_y(Vertical::Center)
                    .width(Length::Fill),
                )
                .padding([6.0, 10.0])
                .width(Length::Fill)
                .style(bordered_surface_style(
                    rgba(0xffffff07),
                    rgba(0xffffff18),
                    9.0,
                    alpha,
                ))
                .into(),
            );
        }

        if let Some(reply) = &c.reply_to {
            composer_col.push(
                container(
                    row![
                        container(space())
                            .width(2.5)
                            .height(28.0)
                            .style(accent_bar_style(alpha)),
                        column![
                            text(format!("{} · {}", crate::i18n::t("chats.reply"), reply.sender_name))
                                .font(FONT_SEMIBOLD)
                                .size(10.0)
                                .color(faded(rgb(0xd97757), alpha)),
                            text(&reply.preview)
                                .font(FONT_LIGHT)
                                .size(10.0)
                                .color(faded(rgb(0xa5a19d), alpha)),
                        ]
                        .spacing(1.0)
                        .width(Length::Fill),
                        context_action_btn("common.cancel", false, Message::ChatCancelReply, alpha),
                    ]
                    .spacing(8.0)
                    .align_y(Vertical::Center)
                    .width(Length::Fill),
                )
                .padding(Padding {
                    top: 6.0,
                    bottom: 6.0,
                    left: 10.0,
                    right: 8.0,
                })
                .width(Length::Fill)
                .style(bordered_surface_style(
                    rgb(0x30231f),
                    rgba(0xd9775755),
                    8.0,
                    alpha,
                ))
                .into(),
            );
        }

        let can_send = !c.sending && !c.input.trim().is_empty();
        composer_col.push(
            row![
                container(action_button(
                    "chats.file",
                    ButtonKind::Default,
                    42.0,
                    c.sending,
                    Message::ChatPickAttachment,
                    alpha,
                ))
                .width(86.0),
                container(
                    text_input(crate::i18n::t("chats.write_a_message"), &c.input)
                        .font(FONT)
                        .size(12)
                        .padding(12.0)
                        .on_input(Message::ChatInputChanged)
                        .on_submit(Message::ChatSend)
                        .style(form_input_style(alpha)),
                )
                .width(Length::Fill),
                container(action_button(
                    if c.sending { "..." } else { "common.send" },
                    ButtonKind::Primary,
                    42.0,
                    !can_send,
                    Message::ChatSend,
                    alpha,
                ))
                .width(120.0),
            ]
            .spacing(8.0)
            .align_y(Vertical::Center)
            .width(Length::Fill)
            .into(),
        );

        container(
            column![
                peer_header,
                divider(rgba(0xffffff12), alpha),
                container(feed).width(Length::Fill).height(Length::Fill),
                divider(rgba(0xffffff12), alpha),
                column(composer_col).spacing(8.0).width(Length::Fill),
            ]
            .spacing(10.0)
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .padding(16.0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(surface_card_style(alpha))
        .into()
    } else {
        container(
            column![
                text("chats.select_a_conversation_on_the_left_or_start_a_new")
                    .font(FONT_MEDIUM)
                    .size(14.0)
                    .color(faded(rgb(0xe8e4df), alpha)),
                text("chats.private_messages_are_visible_only_to_chat_partic")
                    .font(FONT_LIGHT)
                    .size(11.0)
                    .color(faded(rgb(0x898d91), alpha)),
            ]
            .spacing(8.0)
            .align_x(Horizontal::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center)
        .style(surface_card_style(alpha))
        .into()
    };

    let layout = column![
        container(crate::components::animation::stagger_block(header_bar, 0))
            .padding(Padding {
                top: 24.0,
                bottom: 14.0,
                left: page_padding,
                right: page_padding,
            })
            .width(Length::Fill),
        container(
            row![
                container(crate::components::animation::stagger_block(left_pane, 1))
                    .width(left_w)
                    .height(Length::Fill),
                container(crate::components::animation::stagger_block(right_pane, 2))
                    .width(Length::Fill)
                    .height(Length::Fill),
            ]
                .spacing(14.0)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .padding(Padding {
            top: 0.0,
            bottom: 18.0,
            left: page_padding,
            right: page_padding,
        })
        .width(Length::Fill)
        .height(Length::Fill),
    ]
    .width(ww)
    .height(ph);

    at(wx, wy, ww, ph, layout)
}

struct TypingDotsCanvas {
    time_s: f32,
    color: iced::Color,
    alpha: f32,
}

impl iced::widget::canvas::Program<Message> for TypingDotsCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        let mut frame = iced::widget::canvas::Frame::new(renderer, bounds.size());
        let cy = bounds.height * 0.5;
        for i in 0..3 {
            let phase = self.time_s * 5.2 - (i as f32) * 0.85;
            let bounce = phase.sin().max(0.0);
            let x = 6.0 + (i as f32) * 11.0;
            let y = cy - bounce * 3.2;
            let a = (0.45 + bounce * 0.55) * self.alpha;
            frame.fill(
                &iced::widget::canvas::Path::circle(iced::Point::new(x, y), 2.6),
                faded(self.color, a),
            );
        }
        vec![frame.into_geometry()]
    }
}
