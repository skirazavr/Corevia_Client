//! Internal team chat domain models and JSON payload parsers.
//!
//! Defines structures for direct and group conversations (`ChatPeer`, `ChatSummary`), messages
//! with reply/forward/attachment metadata (`ChatMessage`), and real-time WebSocket chat events
//! (`ChatEvent`), along with resilient `serde_json::Value` parsers.

use crate::json_util::json_text;
use serde_json::Value;
use std::collections::BTreeMap;

/// Colleague profile visible in the internal team chat directory and 1:1 headers.
#[derive(Debug, Clone)]
pub struct ChatPeer {
    /// Numeric user ID of the colleague.
    pub id: i64,
    /// Login username.
    pub username: String,
    /// Full display name.
    pub display_name: String,
    /// Role code (`ADMIN`, `MANAGER`, `USER`).
    pub role: String,
    /// Whether the user has a custom uploaded avatar.
    pub has_avatar: bool,
    /// ISO-8601 timestamp of the user's last recorded activity, or empty if unknown.
    pub last_seen_at: String,
}

/// Conversation thread entry shown in the team chat sidebar.
#[derive(Debug, Clone)]
pub struct ChatSummary {
    /// Conversation identifier.
    pub id: String,
    /// `true` for multi-member group channels, `false` for 1:1 direct messages.
    pub is_group: bool,
    /// Custom group title (empty for direct conversations).
    pub title: String,
    /// Number of participants in the conversation.
    pub member_count: usize,
    /// Counterparty peer (for 1:1 chats) or fallback peer metadata.
    pub peer: ChatPeer,
    /// Short preview of the latest message in the thread.
    pub last_message_preview: String,
    /// Timestamp of the latest message.
    pub last_message_at: String,
    /// Number of unread messages for the current user.
    pub unread_count: u64,
    /// Last thread activity timestamp used for sorting.
    pub updated_at: String,
    /// Optional pinned message UUID in the conversation header.
    pub pinned_message_id: Option<String>,
    /// Short decrypted preview of the pinned message, if any.
    pub pinned_message_preview: String,
}

impl ChatSummary {
    /// Returns the group title for non-empty group chats, or the peer's display name otherwise.
    pub fn display_title(&self) -> &str {
        if self.is_group && !self.title.trim().is_empty() {
            self.title.as_str()
        } else {
            self.peer.display_name.as_str()
        }
    }
}

/// Single message inside a team chat conversation, including reply, forward, and file metadata.
#[derive(Debug, Clone)]
pub struct ChatMessage {
    /// Unique message identifier.
    pub id: String,
    /// Parent conversation identifier.
    pub chat_id: String,
    /// Numeric user ID of the sender.
    pub sender_id: i64,
    /// Sender's username.
    pub sender_username: String,
    /// Sender's display name.
    pub sender_display_name: String,
    /// Text body of the message.
    pub content: String,
    /// Identifier of the quoted message when this message is a reply.
    pub reply_to_id: Option<String>,
    /// Display name of the quoted message's author.
    pub reply_to_sender: String,
    /// Snippet of the quoted message's content.
    pub reply_to_preview: String,
    /// Original author/channel name if this message was forwarded.
    pub forwarded_from_name: String,
    /// Original filename of an attached file, or empty if none.
    pub attachment_name: String,
    /// MIME content type of the attachment.
    pub attachment_content_type: String,
    /// Attachment size in bytes (`0` when no attachment is present).
    pub attachment_size: u64,
    /// `true` if sent by the currently authenticated user.
    pub own: bool,
    /// `true` if read by the recipient(s).
    pub read: bool,
    /// `true` if the message has been soft-deleted.
    pub deleted: bool,
    /// ISO-8601 creation timestamp string.
    pub created_at: String,
    /// ISO-8601 edit timestamp string if the message was edited.
    pub edited_at: Option<String>,
    /// Map of emoji -> list of user IDs who reacted.
    pub reactions: BTreeMap<String, Vec<i64>>,
}

/// Real-time chat event received over the backend WebSocket connection.
#[derive(Debug, Clone)]
pub struct ChatEvent {
    /// Event kind (e.g. `"MESSAGE"`, `"READ"`, `"DELETED"`).
    pub kind: String,
    /// Target conversation identifier.
    pub chat_id: String,
    /// Affected message identifier, when applicable.
    pub message_id: Option<String>,
    /// Username of the user who triggered the event.
    pub actor_username: String,
}

/// Parses a single peer JSON object into `ChatPeer`.
pub fn parse_chat_peer(value: &Value) -> ChatPeer {
    ChatPeer {
        id: value.get("id").and_then(Value::as_i64).unwrap_or(0),
        username: json_text(value, "username"),
        display_name: json_text(value, "displayName"),
        role: json_text(value, "role"),
        has_avatar: value
            .get("hasAvatar")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        last_seen_at: json_text(value, "lastSeenAt"),
    }
}

/// Parses a JSON array of chat peers, returning an empty vector for non-array inputs.
pub fn parse_chat_peers(value: &Value) -> Vec<ChatPeer> {
    value
        .as_array()
        .map(|arr| arr.iter().map(parse_chat_peer).collect())
        .unwrap_or_default()
}

/// Parses a conversation summary JSON object into `ChatSummary`.
///
/// Supplies a localized fallback `ChatPeer` when `"peer"` is absent (such as in some group chat
/// payloads) and defaults `member_count` to `2`.
pub fn parse_chat_summary(value: &Value) -> ChatSummary {
    let peer = value
        .get("peer")
        .map(parse_chat_peer)
        .unwrap_or(ChatPeer {
            id: 0,
            username: "unknown".to_string(),
            display_name: crate::i18n::t("settings.user").to_string(),
            role: "USER".to_string(),
            has_avatar: false,
            last_seen_at: String::new(),
        });

    let is_group = value.get("group").and_then(Value::as_bool).unwrap_or(false);
    let title = json_text(value, "title");
    let member_count = value
        .get("memberCount")
        .and_then(Value::as_u64)
        .unwrap_or(2) as usize;

    ChatSummary {
        id: json_text(value, "id"),
        is_group,
        title,
        member_count,
        peer,
        last_message_preview: json_text(value, "lastMessagePreview"),
        last_message_at: json_text(value, "lastMessageAt"),
        unread_count: value
            .get("unreadCount")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        updated_at: json_text(value, "updatedAt"),
        pinned_message_id: value
            .get("pinnedMessageId")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        pinned_message_preview: json_text(value, "pinnedMessagePreview"),
    }
}

/// Parses a JSON array of conversation summaries into `Vec<ChatSummary>`.
pub fn parse_chat_summaries(value: &Value) -> Vec<ChatSummary> {
    value
        .as_array()
        .map(|arr| arr.iter().map(parse_chat_summary).collect())
        .unwrap_or_default()
}

/// Parses a chat message JSON object into `ChatMessage`, normalizing empty `replyToId` strings to `None`.
pub fn parse_chat_message(value: &Value) -> ChatMessage {
    let reply_to_id = value
        .get("replyToId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    ChatMessage {
        id: json_text(value, "id"),
        chat_id: json_text(value, "chatId"),
        sender_id: value.get("senderId").and_then(Value::as_i64).unwrap_or(0),
        sender_username: json_text(value, "senderUsername"),
        sender_display_name: json_text(value, "senderDisplayName"),
        content: json_text(value, "content"),
        reply_to_id,
        reply_to_sender: json_text(value, "replyToSender"),
        reply_to_preview: json_text(value, "replyToPreview"),
        forwarded_from_name: json_text(value, "forwardedFromName"),
        attachment_name: json_text(value, "attachmentName"),
        attachment_content_type: json_text(value, "attachmentContentType"),
        attachment_size: value
            .get("attachmentSize")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        own: value.get("own").and_then(Value::as_bool).unwrap_or(false),
        read: value.get("read").and_then(Value::as_bool).unwrap_or(false),
        deleted: value
            .get("deleted")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        created_at: json_text(value, "createdAt"),
        edited_at: value
            .get("editedAt")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        reactions: value
            .get("reactions")
            .and_then(Value::as_object)
            .map(|obj| {
                obj.iter()
                    .filter_map(|(k, v)| {
                        let ids: Vec<i64> = v
                            .as_array()?
                            .iter()
                            .filter_map(Value::as_i64)
                            .collect();
                        if ids.is_empty() {
                            None
                        } else {
                            Some((k.clone(), ids))
                        }
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// Parses a JSON array of chat messages into `Vec<ChatMessage>`.
pub fn parse_chat_messages(value: &Value) -> Vec<ChatMessage> {
    value
        .as_array()
        .map(|arr| arr.iter().map(parse_chat_message).collect())
        .unwrap_or_default()
}

/// Parses a WebSocket chat event JSON payload into `ChatEvent`.
pub fn parse_chat_event(value: &Value) -> ChatEvent {
    let message_id = value
        .get("messageId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    ChatEvent {
        kind: json_text(value, "type"),
        chat_id: json_text(value, "chatId"),
        message_id,
        actor_username: json_text(value, "actorUsername"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_private_chat_message_with_reply_and_forward() {
        let msg = parse_chat_message(&json!({
            "id": "m-1",
            "chatId": "c-1",
            "senderId": 7,
            "senderUsername": "alex",
            "senderDisplayName": "Alex",
            "content": "Sounds good!",
            "replyToId": "m-0",
            "replyToSender": "Maria",
            "replyToPreview": "Call at 15:00?",
            "forwardedFromName": "Sales department",
            "own": true,
            "read": true,
            "deleted": false,
            "createdAt": "2026-11-26T14:00:00Z"
        }));
        assert_eq!(msg.id, "m-1");
        assert_eq!(msg.reply_to_id.as_deref(), Some("m-0"));
        assert_eq!(msg.reply_to_sender, "Maria");
        assert_eq!(msg.forwarded_from_name, "Sales department");
        assert!(msg.own && msg.read && !msg.deleted);
    }

    #[test]
    fn parses_chat_event() {
        let ev = parse_chat_event(&json!({
            "type": "DELETED",
            "chatId": "c-1",
            "messageId": "m-1",
            "actorUsername": "alex"
        }));
        assert_eq!(ev.kind, "DELETED");
        assert_eq!(ev.message_id.as_deref(), Some("m-1"));
    }
}
