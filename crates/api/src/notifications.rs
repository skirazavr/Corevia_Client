use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::notifications::{
    parse_active_notifications, parse_crm_realtime_event, parse_notification,
    parse_notification_sync, parse_presence_list, parse_security_alert, NotificationEntry,
    OnlineUserPresence, WsRealtimeEvent,
};
use reqwest::{Method, Url};
use rustls::{ClientConfig, RootCertStore};
use rustls_pki_types::ServerName;
use serde_json::{json, Value};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

const ACTIVE_NOTIFICATIONS_QUERY: &str = "query { activeNotifications { id type title message link read params { key value } createdAt } }";

enum WsStream {
    Plain(TcpStream),
    Tls(Box<tokio_rustls::client::TlsStream<TcpStream>>),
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

fn next_mask(seed: &mut u64) -> [u8; 4] {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed as u32).to_ne_bytes()
}

fn init_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15);
    nanos ^ 0x517c_c1b7_2722_0a95
}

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

enum OutboundWsCmd {
    Page(String),
    Typing(String),
}

impl ApiClient {
    pub async fn active_notifications(&self) -> Result<Vec<NotificationEntry>> {
        let data = self.graphql(ACTIVE_NOTIFICATIONS_QUERY, json!({})).await?;
        Ok(parse_active_notifications(&data))
    }

    pub async fn mark_notification_read(&self, id: &str) -> Result<()> {
        self.send_authenticated(
            Method::PATCH,
            &format!("/api/notifications/{id}/read"),
            None,
        )
        .await?;
        Ok(())
    }

    pub async fn mark_all_notifications_read(&self) -> Result<()> {
        self.send_authenticated(Method::POST, "/api/notifications/read-all", None)
            .await?;
        Ok(())
    }

    pub async fn dismiss_notification(&self, id: &str) -> Result<()> {
        self.send_authenticated(
            Method::PATCH,
            &format!("/api/notifications/{id}/dismiss"),
            None,
        )
        .await?;
        Ok(())
    }

    pub async fn dismiss_all_notifications(&self) -> Result<()> {
        self.send_authenticated(Method::POST, "/api/notifications/dismiss-all", None)
            .await?;
        Ok(())
    }

    pub async fn online_presence(&self) -> Result<Vec<OnlineUserPresence>> {
        let value = self
            .send_authenticated(Method::GET, "/api/ws/presence", None)
            .await?;
        Ok(parse_presence_list(&value))
    }

    pub fn subscribe_realtime(
        &self,
        subscribe_security: bool,
    ) -> (RealtimePageSender, RealtimeSubscription) {
        let api = self.clone();
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel::<OutboundWsCmd>();
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<WsRealtimeEvent>();
        let task = tokio::spawn(async move {
            let mut last_page = "dashboard".to_string();
            let mut backoff_secs = 2u64;
            loop {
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
                if res.is_ok() {
                    backoff_secs = 2;
                } else {
                    backoff_secs = (backoff_secs + 1).min(5);
                }
                tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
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
            let mut roots = RootCertStore::empty();
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            let config = ClientConfig::builder()
                .with_root_certificates(roots)
                .with_no_client_auth();
            let connector = TlsConnector::from(Arc::new(config));
            let server_name = ServerName::try_from(host.clone())
                .map_err(|_| anyhow!("{}", corevia_core::i18n::t("notifications.invalid_tls_hostname")))?;
            let tls = connector.connect(server_name, tcp).await?;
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
        let mut heartbeat = tokio::time::interval(Duration::from_secs(10));
        heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            tokio::select! {
                _ = heartbeat.tick() => {
                    write_ws_frame(&mut stream, 0x1, b"\n", &mut seed).await?;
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

#[derive(Clone)]
pub struct RealtimePageSender {
    tx: tokio::sync::mpsc::UnboundedSender<OutboundWsCmd>,
}

impl RealtimePageSender {
    pub fn send_page(&self, page: &str) {
        let _ = self.tx.send(OutboundWsCmd::Page(page.to_string()));
    }

    pub fn send_typing(&self, chat_id: &str) {
        let _ = self.tx.send(OutboundWsCmd::Typing(chat_id.to_string()));
    }
}

pub struct RealtimeSubscription {
    rx: tokio::sync::mpsc::UnboundedReceiver<WsRealtimeEvent>,
    task: tokio::task::JoinHandle<()>,
}

impl RealtimeSubscription {
    pub async fn recv(&mut self) -> Option<WsRealtimeEvent> {
        self.rx.recv().await
    }
}

impl Drop for RealtimeSubscription {
    fn drop(&mut self) {
        self.task.abort();
    }
}
