use crate::json_util::json_text;
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct ChatPeer {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub has_avatar: bool,
    pub last_seen_at: String,
}

#[derive(Debug, Clone)]
pub struct ChatSummary {
    pub id: String,
    pub is_group: bool,
    pub title: String,
    pub member_count: usize,
    pub peer: ChatPeer,
    pub last_message_preview: String,
    pub last_message_at: String,
    pub unread_count: u64,
    pub updated_at: String,
}

impl ChatSummary {
    pub fn display_title(&self) -> &str {
        if self.is_group && !self.title.trim().is_empty() {
            self.title.as_str()
        } else {
            self.peer.display_name.as_str()
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub id: String,
    pub chat_id: String,
    pub sender_id: i64,
    pub sender_username: String,
    pub sender_display_name: String,
    pub content: String,
    pub reply_to_id: Option<String>,
    pub reply_to_sender: String,
    pub reply_to_preview: String,
    pub forwarded_from_name: String,
    pub attachment_name: String,
    pub attachment_content_type: String,
    pub attachment_size: u64,
    pub own: bool,
    pub read: bool,
    pub deleted: bool,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct ChatEvent {
    pub kind: String,
    pub chat_id: String,
    pub message_id: Option<String>,
    pub actor_username: String,
}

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

pub fn parse_chat_peers(value: &Value) -> Vec<ChatPeer> {
    value
        .as_array()
        .map(|arr| arr.iter().map(parse_chat_peer).collect())
        .unwrap_or_default()
}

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
    }
}

pub fn parse_chat_summaries(value: &Value) -> Vec<ChatSummary> {
    value
        .as_array()
        .map(|arr| arr.iter().map(parse_chat_summary).collect())
        .unwrap_or_default()
}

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
    }
}

pub fn parse_chat_messages(value: &Value) -> Vec<ChatMessage> {
    value
        .as_array()
        .map(|arr| arr.iter().map(parse_chat_message).collect())
        .unwrap_or_default()
}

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
