//! Notification management, online presence polling, and STOMP-over-WebSocket realtime client.
//!
//! This module extends `ApiClient` with two communication paths used by Corevia Client:
//! - **Request/response endpoints** for fetching active notifications via GraphQL (`active_notifications`),
//!   mutating notification read/dismiss state via REST (`/api/notifications/...`), and querying current
//!   online users (`/api/ws/presence`).
//! - **A lightweight RFC 6455 WebSocket + STOMP 1.2/1.1/1.0 client** (`subscribe_realtime`) that authenticates
//!   using the active session cookie, connects over plain TCP or `tokio-rustls` TLS (`webpki-roots`),
//!   maintains a 10-second heartbeat, dispatches outbound presence/typing STOMP `SEND` frames, and translates
//!   inbound STOMP `MESSAGE` frames into `WsRealtimeEvent` values on an unbounded Tokio channel.
//!
//! # Connection Lifecycle & Invariants
//! - `subscribe_realtime` spawns a background Tokio task that automatically reconnects with bounded linear
//!   backoff (2 s up to 5 s) whenever the stream closes or errors, emitting `WsRealtimeEvent::Disconnected`
//!   between attempts until the receiving `RealtimeSubscription` is dropped (which aborts the task).
//! - Outbound WebSocket frames are always client-masked per RFC 6455; inbound frames larger than 4 MiB are
//!   rejected to bound memory usage.

use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::notifications::{
    parse_active_notifications, parse_crm_realtime_event, parse_notification,
    parse_notification_sync, parse_presence_list, parse_security_alert, NotificationEntry,
    OnlineUserPresence, WsRealtimeEvent,
};
use corevia_core::pagination::{parse_page, PageResult};
use reqwest::{Method, Url};
use serde_json::{json, Value};
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::TcpStream;
use tokio_native_tls::TlsConnector;

/// GraphQL query retrieving all active (undismissed) notifications for the signed-in user.
const ACTIVE_NOTIFICATIONS_QUERY: &str = "query { activeNotifications { id type title message link read params { key value } createdAt } }";
/// GraphQL query retrieving a server-paginated slice of active notifications plus total unread count.
const NOTIFICATION_PAGE_QUERY: &str = "query($unreadOnly: Boolean, $page: Int, $size: Int) { unreadNotificationCount notificationPage(unreadOnly: $unreadOnly, page: $page, size: $size) { content { id type title message link read params { key value } createdAt } totalElements totalPages currentPage size } }";

/// Transport abstraction over an unencrypted TCP socket or an OS-native TLS stream.
enum WsStream {
    /// Plaintext TCP connection used for `http://` base URLs.
    Plain(TcpStream),
    /// OS-native TLS-wrapped TCP connection (SChannel / Security.framework / OpenSSL).
    Tls(Box<tokio_native_tls::TlsStream<TcpStream>>),
}

impl AsyncRead for WsStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match &mut *self {
            WsStream::Plain(s) => Pin::new(s).poll_read(cx, buf),
            WsStream::Tls(s) => Pin::new(s).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for WsStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match &mut *self {
            WsStream::Plain(s) => Pin::new(s).poll_write(cx, buf),
            WsStream::Tls(s) => Pin::new(s).poll_write(cx, buf),
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match &mut *self {
            WsStream::Plain(s) => Pin::new(s).poll_flush(cx),
            WsStream::Tls(s) => Pin::new(s).poll_flush(cx),
        }
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match &mut *self {
            WsStream::Plain(s) => Pin::new(s).poll_shutdown(cx),
            WsStream::Tls(s) => Pin::new(s).poll_shutdown(cx),
        }
    }
}

/// Encodes `input` bytes using standard RFC 4648 base64 with `=` padding.
///
/// Used exclusively to format the 16-byte `Sec-WebSocket-Key` handshake nonce without pulling
/// in an external base64 dependency.
fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Advances the xorshift64 PRNG state in `seed` and returns 4 pseudo-random masking bytes.
///
/// Used for RFC 6455 client-to-server frame masking keys and the initial WebSocket handshake nonce.
fn next_mask(seed: &mut u64) -> [u8; 4] {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed as u32).to_ne_bytes()
}

/// Derives a non-zero initial xorshift64 seed from the current system clock nanoseconds.
fn init_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15);
    nanos ^ 0x517c_c1b7_2722_0a95
}

/// Encodes, masks, writes, and flushes a single FIN-terminated RFC 6455 WebSocket frame.
///
/// Supports 7-bit, 16-bit (`126`), and 64-bit (`127`) payload lengths. All client frames set the
/// `MASK` bit (`0x80`) and XOR the payload with the 4-byte key generated from `seed`.
async fn write_ws_frame(
    stream: &mut WsStream,
    opcode: u8,
    payload: &[u8],
    seed: &mut u64,
) -> Result<()> {
    let mask = next_mask(seed);
    let len = payload.len();
    let mut frame = Vec::with_capacity(len + 14);
    frame.push(0x80 | (opcode & 0x0f));
    if len < 126 {
        frame.push(0x80 | (len as u8));
    } else if len <= u16::MAX as usize {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(len as u64).to_be_bytes());
    }
    frame.extend_from_slice(&mask);
    for (i, &b) in payload.iter().enumerate() {
        frame.push(b ^ mask[i % 4]);
    }
    stream.write_all(&frame).await?;
    stream.flush().await?;
    Ok(())
}

/// Reads from `stream` into `buf` until at least `count` bytes are buffered, then drains `count` bytes.
///
/// Returns a localized connection-closed error if the peer reaches EOF before `count` bytes arrive.
async fn read_exact_buffered(
    stream: &mut WsStream,
    buf: &mut Vec<u8>,
    count: usize,
) -> Result<Vec<u8>> {
    while buf.len() < count {
        let mut tmp = [0u8; 4096];
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            return Err(anyhow!("{}", corevia_core::i18n::t("notifications.websocket_connection_closed")));
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let out: Vec<u8> = buf.drain(..count).collect();
    Ok(out)
}

/// Reads and decodes a single RFC 6455 WebSocket frame from `stream` using `buf` for read-ahead.
///
/// Returns `(fin, opcode, payload)` with any server-sent mask stripped. Rejects payloads larger
/// than 4 MiB with a localized error to protect against malformed or oversized frames.
async fn read_ws_frame(stream: &mut WsStream, buf: &mut Vec<u8>) -> Result<(bool, u8, Vec<u8>)> {
    let header = read_exact_buffered(stream, buf, 2).await?;
    let fin = (header[0] & 0x80) != 0;
    let opcode = header[0] & 0x0f;
    let masked = (header[1] & 0x80) != 0;
    let mut len = (header[1] & 0x7f) as usize;

    if len == 126 {
        let ext = read_exact_buffered(stream, buf, 2).await?;
        len = u16::from_be_bytes([ext[0], ext[1]]) as usize;
    } else if len == 127 {
        let ext = read_exact_buffered(stream, buf, 8).await?;
        len = u64::from_be_bytes([
            ext[0], ext[1], ext[2], ext[3], ext[4], ext[5], ext[6], ext[7],
        ]) as usize;
    }

    if len > 4 * 1024 * 1024 {
        return Err(anyhow!("{}", corevia_core::i18n::t("notifications.websocket_frame_is_too_large")));
    }

    let mask = if masked {
        let m = read_exact_buffered(stream, buf, 4).await?;
        Some([m[0], m[1], m[2], m[3]])
    } else {
        None
    };

    let mut payload = if len > 0 {
        read_exact_buffered(stream, buf, len).await?
    } else {
        Vec::new()
    };

    if let Some(m) = mask {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= m[i % 4];
        }
    }

    Ok((fin, opcode, payload))
}

/// Parses a single NUL-delimited STOMP `MESSAGE` frame into a `WsRealtimeEvent`.
///
/// Ignores heartbeat/empty frames, non-`MESSAGE` commands, invalid JSON bodies, unrecognized
/// destinations, and notifications whose `dismissed` flag is already `true`. Routes payloads
/// according to the STOMP `destination` header:
/// - `.../notifications-sync` -> `WsRealtimeEvent::NotificationSync`
/// - `.../notifications` -> `WsRealtimeEvent::Notification`
/// - `.../chat-events` -> `WsRealtimeEvent::ChatEvent`
/// - `.../chat` -> `WsRealtimeEvent::ChatMessage`
/// - `/topic/crm/events*` -> `WsRealtimeEvent::CrmEvent`
/// - `/topic/presence*` -> `WsRealtimeEvent::Presence`
/// - `/topic/admin/security*` -> `WsRealtimeEvent::SecurityAlert`
fn parse_stomp_message(frame_text: &str) -> Option<WsRealtimeEvent> {
    let clean = frame_text.trim_matches('\0');
    if clean.trim().is_empty() {
        return None;
    }

    let (header_part, body_part) = if let Some(pos) = clean.find("\r\n\r\n") {
        (&clean[..pos], &clean[pos + 4..])
    } else {
        let pos = clean.find("\n\n")?;
        (&clean[..pos], &clean[pos + 2..])
    };

    let mut lines = header_part.lines();
    let command = lines.next()?.trim();
    if command != "MESSAGE" {
        return None;
    }

    let mut destination = "";
    for line in lines {
        if let Some(dest) = line.strip_prefix("destination:") {
            destination = dest.trim();
            break;
        }
    }

    let body = body_part.trim_matches('\0').trim();
    let value: Value = serde_json::from_str(body).ok()?;

    if destination.ends_with("/notifications-sync") {
        Some(WsRealtimeEvent::NotificationSync(parse_notification_sync(
            &value,
        )))
    } else if destination.ends_with("/notifications") {
        let entry = parse_notification(&value);
        if entry.dismissed {
            None
        } else {
            Some(WsRealtimeEvent::Notification(entry))
        }
    } else if destination.ends_with("/chat-events") {
        Some(WsRealtimeEvent::ChatEvent(
            corevia_core::chat::parse_chat_event(&value),
        ))
    } else if destination.ends_with("/chat") {
        Some(WsRealtimeEvent::ChatMessage(
            corevia_core::chat::parse_chat_message(&value),
        ))
    } else if destination.starts_with("/topic/crm/events") {
        Some(WsRealtimeEvent::CrmEvent(parse_crm_realtime_event(&value)))
    } else if destination.starts_with("/topic/presence") {
        Some(WsRealtimeEvent::Presence(parse_presence_list(&value)))
    } else if destination.starts_with("/topic/admin/security") {
        Some(WsRealtimeEvent::SecurityAlert(parse_security_alert(&value)))
    } else {
        None
    }
}

/// Outbound STOMP commands forwarded from the UI thread to the active WebSocket session.
enum OutboundWsCmd {
    /// Updates the user's currently viewed page on `/app/presence/page`.
    Page(String),
    /// Emits a chat typing indicator to `/app/chat/typing` for the given chat ID.
    Typing(String),
}

impl ApiClient {
    /// Fetches all active (undismissed) notifications for the current user via GraphQL.
    ///
    /// Executes `ACTIVE_NOTIFICATIONS_QUERY` and parses the response into `NotificationEntry` items.
    pub async fn active_notifications(&self) -> Result<Vec<NotificationEntry>> {
        let data = self.graphql(ACTIVE_NOTIFICATIONS_QUERY, json!({})).await?;
        Ok(parse_active_notifications(&data))
    }

    /// Executes `NOTIFICATION_PAGE_QUERY` and parses a server-paginated `PageResult<NotificationEntry>`
    /// along with the global unread notification count across all pages.
    pub async fn notification_page(
        &self,
        unread_only: bool,
        page: usize,
        size: usize,
    ) -> Result<(PageResult<NotificationEntry>, usize)> {
        let data = self
            .graphql(
                NOTIFICATION_PAGE_QUERY,
                json!({
                    "unreadOnly": unread_only,
                    "page": page.max(1),
                    "size": size.clamp(1, 50),
                }),
            )
            .await?;
        let unread_total = data
            .get("unreadNotificationCount")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let page_val = data.get("notificationPage").unwrap_or(&Value::Null);
        let page_res = parse_page(page_val, |arr| {
            arr.as_array()
                .map(|list| list.iter().map(parse_notification).collect())
                .unwrap_or_default()
        });
        Ok((page_res, unread_total))
    }

    /// Marks a single notification identified by `id` as read (`PATCH /api/notifications/{id}/read`).
    pub async fn mark_notification_read(&self, id: &str) -> Result<()> {
        self.send_authenticated(
            Method::PATCH,
            &format!("/api/notifications/{id}/read"),
            None,
        )
        .await?;
        Ok(())
    }

    /// Marks all notifications for the current user as read (`POST /api/notifications/read-all`).
    pub async fn mark_all_notifications_read(&self) -> Result<()> {
        self.send_authenticated(Method::POST, "/api/notifications/read-all", None)
            .await?;
        Ok(())
    }

    /// Dismisses a single notification identified by `id` (`PATCH /api/notifications/{id}/dismiss`).
    pub async fn dismiss_notification(&self, id: &str) -> Result<()> {
        self.send_authenticated(
            Method::PATCH,
            &format!("/api/notifications/{id}/dismiss"),
            None,
        )
        .await?;
        Ok(())
    }

    /// Dismisses all active notifications for the current user (`POST /api/notifications/dismiss-all`).
    pub async fn dismiss_all_notifications(&self) -> Result<()> {
        self.send_authenticated(Method::POST, "/api/notifications/dismiss-all", None)
            .await?;
        Ok(())
    }

    /// Queries the REST presence snapshot (`GET /api/ws/presence`) of currently online users.
    pub async fn online_presence(&self) -> Result<Vec<OnlineUserPresence>> {
        let value = self
            .send_authenticated(Method::GET, "/api/ws/presence", None)
            .await?;
        Ok(parse_presence_list(&value))
    }

    /// Starts a managed background STOMP-over-WebSocket subscription for realtime events.
    ///
    /// Returns a `(RealtimePageSender, RealtimeSubscription)` pair:
    /// - `RealtimePageSender` sends current-page presence updates and chat typing indicators.
    /// - `RealtimeSubscription` yields `WsRealtimeEvent` notifications, chat messages, CRM updates,
    ///   online presence snapshots, and (when `subscribe_security` is `true`) admin security alerts.
    ///
    /// Automatically reconnects on disconnect or transport errors with a 2..=5 second backoff until
    /// `RealtimeSubscription` is dropped or its receiver closes.
    pub fn subscribe_realtime(
        &self,
        subscribe_security: bool,
    ) -> (RealtimePageSender, RealtimeSubscription) {
        let api = self.clone();
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel::<OutboundWsCmd>();
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<WsRealtimeEvent>();
        let task = tokio::spawn(async move {
            let mut last_page = "dashboard".to_string();
            let mut backoff_ms = 1_500u64;
            let mut jitter_seed = init_seed();
            loop {
                let connected_at = std::time::Instant::now();
                let tx_conn = tx.clone();
                let res = api
                    .stream_realtime_once(
                        subscribe_security,
                        &mut cmd_rx,
                        &mut last_page,
                        move |ev| {
                            let _ = tx_conn.send(ev);
                        },
                    )
                    .await;
                let _ = tx.send(WsRealtimeEvent::Disconnected);
                if tx.is_closed() {
                    return;
                }
                if res.is_ok() || connected_at.elapsed() >= Duration::from_secs(20) {
                    backoff_ms = 1_500;
                } else {
                    backoff_ms = (backoff_ms.saturating_mul(2)).min(20_000);
                }
                let jitter = (u32::from_ne_bytes(next_mask(&mut jitter_seed)) as u64) % 600;
                tokio::time::sleep(Duration::from_millis(backoff_ms + jitter)).await;
                if tx.is_closed() {
                    return;
                }
            }
        });
        (
            RealtimePageSender { tx: cmd_tx },
            RealtimeSubscription { rx, task },
        )
    }

    /// Runs a single WebSocket + STOMP session from TCP/TLS handshake until close or error.
    ///
    /// Flow:
    /// 1. Extracts the session `Cookie` header from `self.cookie_header_for_base()`.
    /// 2. Connects to `{base_url}/ws` (with an 8-second TCP connect timeout), wrapping in `rustls`
    ///    TLS with `webpki_roots::TLS_SERVER_ROOTS` when the scheme is `https`.
    /// 3. Performs the HTTP/1.1 `Upgrade: websocket` handshake (8-second read timeout, 16 KiB header
    ///    limit, requiring a `101` response status).
    /// 4. Sends STOMP `CONNECT` (`heart-beat:10000,10000`), and upon `CONNECTED` subscribes to user
    ///    notification, notification-sync, chat, chat-event, CRM, presence, and optionally
    ///    `/topic/admin/security` destinations, reports `last_page`, and emits `WsRealtimeEvent::Connected`.
    /// 5. Loops over 10-second heartbeat newlines, `cmd_rx` outbound STOMP frames, and inbound
    ///    WebSocket frames (reassembling fragmented text/continuation frames, replying to `Ping` with
    ///    `Pong`, echoing `Close`, and failing on STOMP `ERROR`).
    async fn stream_realtime_once<F>(
        &self,
        subscribe_security: bool,
        cmd_rx: &mut tokio::sync::mpsc::UnboundedReceiver<OutboundWsCmd>,
        last_page: &mut String,
        mut on_event: F,
    ) -> Result<()>
    where
        F: FnMut(WsRealtimeEvent),
    {
        let cookie = self
            .cookie_header_for_base()
            .ok_or_else(|| anyhow!("{}", corevia_core::i18n::t("notifications.missing_session_cookie_for_websocket")))?;

        let url = Url::parse(&format!("{}/ws", self.base_url))?;
        let is_tls = url.scheme() == "https";
        let host = url
            .host_str()
            .ok_or_else(|| anyhow!("{}", corevia_core::i18n::t("notifications.invalid_server_host")))?
            .to_string();
        let port = url.port_or_known_default().unwrap_or(if is_tls { 443 } else { 80 });
        let host_header = match url.port() {
            Some(p) => format!("{host}:{p}"),
            None => host.clone(),
        };
        let path = url.path();

        let tcp = tokio::time::timeout(
            Duration::from_secs(8),
            TcpStream::connect((host.as_str(), port)),
        )
        .await??;

        let mut stream = if is_tls {
            let native = native_tls::TlsConnector::new()?;
            let connector = TlsConnector::from(native);
            let tls = connector.connect(&host, tcp).await?;
            WsStream::Tls(Box::new(tls))
        } else {
            WsStream::Plain(tcp)
        };

        let mut seed = init_seed();
        let mut nonce = [0u8; 16];
        for chunk in nonce.chunks_mut(4) {
            chunk.copy_from_slice(&next_mask(&mut seed));
        }
        let ws_key = base64_encode(&nonce);

        let handshake = format!(
            "GET {path} HTTP/1.1\r\n\
             Host: {host_header}\r\n\
             Upgrade: websocket\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Key: {ws_key}\r\n\
             Sec-WebSocket-Version: 13\r\n\
             Origin: {}\r\n\
             Cookie: {cookie}\r\n\r\n",
            self.base_url
        );

        stream.write_all(handshake.as_bytes()).await?;
        stream.flush().await?;

        let mut buf: Vec<u8> = Vec::with_capacity(4096);
        let header_end = loop {
            let mut tmp = [0u8; 2048];
            let n = tokio::time::timeout(Duration::from_secs(8), stream.read(&mut tmp)).await??;
            if n == 0 {
                return Err(anyhow!("{}", corevia_core::i18n::t("core.server_closed_connection_during_websocket_handsh")));
            }
            buf.extend_from_slice(&tmp[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
            if buf.len() > 16384 {
                return Err(anyhow!("{}", corevia_core::i18n::t("core.websocket_handshake_response_is_too_long")));
            }
        };

        let resp_head = String::from_utf8_lossy(&buf[..header_end]).to_string();
        buf.drain(..header_end);

        let status_line = resp_head.lines().next().unwrap_or("");
        if !status_line.contains(" 101 ") {
            return Err(anyhow!("{}", corevia_core::i18n::tf("core.websocket_upgrade_rejected", &[status_line])));
        }

        let connect_frame = format!(
            "CONNECT\naccept-version:1.2,1.1,1.0\nhost:{host_header}\nheart-beat:10000,10000\n\n\0"
        );
        write_ws_frame(&mut stream, 0x1, connect_frame.as_bytes(), &mut seed).await?;

        let mut subscribed = false;
        let mut assembled = Vec::new();
        let mut last_rx = std::time::Instant::now();
        let mut heartbeat = tokio::time::interval(Duration::from_secs(10));
        heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            tokio::select! {
                _ = heartbeat.tick() => {
                    if last_rx.elapsed() > Duration::from_secs(32) {
                        corevia_core::log_warn!("api", "WebSocket heartbeat timeout (>32s); reconnecting");
                        return Err(anyhow!("WebSocket heartbeat timeout"));
                    }
                    write_ws_frame(&mut stream, 0x1, b"\n", &mut seed).await?;
                    write_ws_frame(&mut stream, 0x9, &[], &mut seed).await?;
                }
                Some(cmd) = cmd_rx.recv() => {
                    match cmd {
                        OutboundWsCmd::Page(page) => {
                            *last_page = page;
                            if subscribed {
                                let body = json!({ "page": last_page.as_str() }).to_string();
                                let send_frame = format!(
                                    "SEND\ndestination:/app/presence/page\ncontent-type:application/json\n\n{body}\0"
                                );
                                write_ws_frame(&mut stream, 0x1, send_frame.as_bytes(), &mut seed).await?;
                            }
                        }
                        OutboundWsCmd::Typing(chat_id) => {
                            if subscribed {
                                let body = json!({ "chatId": chat_id }).to_string();
                                let send_frame = format!(
                                    "SEND\ndestination:/app/chat/typing\ncontent-type:application/json\n\n{body}\0"
                                );
                                write_ws_frame(&mut stream, 0x1, send_frame.as_bytes(), &mut seed).await?;
                            }
                        }
                    }
                }
                frame = read_ws_frame(&mut stream, &mut buf) => {
                    let (fin, opcode, payload) = frame?;
                    last_rx = std::time::Instant::now();
                    match opcode {
                        0x8 => {
                            let _ = write_ws_frame(&mut stream, 0x8, &[], &mut seed).await;
                            return Ok(());
                        }
                        0x9 => {
                            write_ws_frame(&mut stream, 0xA, &payload, &mut seed).await?;
                        }
                        0xA => {}
                        0x1 | 0x0 => {
                            assembled.extend_from_slice(&payload);
                            if fin {
                                let text = String::from_utf8_lossy(&assembled).to_string();
                                assembled.clear();

                                for part in text.split('\0') {
                                    let trimmed = part.trim();
                                    if trimmed.is_empty() {
                                        continue;
                                    }
                                    let cmd = trimmed.lines().next().unwrap_or("").trim();
                                    if cmd == "CONNECTED" && !subscribed {
                                        subscribed = true;
                                        let subs = [
                                            ("sub-notif", "/user/queue/notifications"),
                                            ("sub-sync", "/user/queue/notifications-sync"),
                                            ("sub-chat", "/user/queue/chat"),
                                            ("sub-chat-ev", "/user/queue/chat-events"),
                                            ("sub-crm", "/topic/crm/events"),
                                            ("sub-presence", "/topic/presence"),
                                        ];
                                        for (id, dest) in subs {
                                            let sub = format!("SUBSCRIBE\nid:{id}\ndestination:{dest}\n\n\0");
                                            write_ws_frame(&mut stream, 0x1, sub.as_bytes(), &mut seed).await?;
                                        }
                                        if subscribe_security {
                                            let sub = "SUBSCRIBE\nid:sub-security\ndestination:/topic/admin/security\n\n\0";
                                            write_ws_frame(&mut stream, 0x1, sub.as_bytes(), &mut seed).await?;
                                        }
                                        let body = json!({ "page": last_page.as_str() }).to_string();
                                        let send_frame = format!(
                                            "SEND\ndestination:/app/presence/page\ncontent-type:application/json\n\n{body}\0"
                                        );
                                        write_ws_frame(&mut stream, 0x1, send_frame.as_bytes(), &mut seed).await?;
                                        on_event(WsRealtimeEvent::Connected);
                                    } else if cmd == "MESSAGE" {
                                        if let Some(ev) = parse_stomp_message(part) {
                                            on_event(ev);
                                        }
                                    } else if cmd == "ERROR" {
                                        return Err(anyhow!("STOMP ERROR"));
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

/// Cloneable handle for sending presence and typing notifications over an active `RealtimeSubscription`.
///
/// Messages are queued asynchronously and silently ignored if the underlying subscription task has
/// already terminated.
#[derive(Clone)]
pub struct RealtimePageSender {
    tx: tokio::sync::mpsc::UnboundedSender<OutboundWsCmd>,
}

impl RealtimePageSender {
    /// Reports the user's active UI `page` slug to `/app/presence/page`.
    ///
    /// Also updates the cached page in the subscription task so it is re-sent automatically after
    /// any reconnect.
    pub fn send_page(&self, page: &str) {
        let _ = self.tx.send(OutboundWsCmd::Page(page.to_string()));
    }

    /// Notifies the server that the current user is typing in `chat_id` via `/app/chat/typing`.
    pub fn send_typing(&self, chat_id: &str) {
        let _ = self.tx.send(OutboundWsCmd::Typing(chat_id.to_string()));
    }
}

/// Async stream handle receiving `WsRealtimeEvent` items from the background STOMP WebSocket task.
///
/// Dropping this handle aborts the background Tokio task immediately via its `Drop` implementation.
pub struct RealtimeSubscription {
    rx: tokio::sync::mpsc::UnboundedReceiver<WsRealtimeEvent>,
    task: tokio::task::JoinHandle<()>,
}

impl RealtimeSubscription {
    /// Awaits the next `WsRealtimeEvent`, returning `None` only if the background task exits.
    pub async fn recv(&mut self) -> Option<WsRealtimeEvent> {
        self.rx.recv().await
    }
}

impl Drop for RealtimeSubscription {
    /// Aborts the background WebSocket reconnect loop when the subscription is dropped.
    fn drop(&mut self) {
        self.task.abort();
    }
}
