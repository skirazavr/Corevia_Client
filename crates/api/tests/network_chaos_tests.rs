//! Network chaos, drop, retry, concurrency, and offline-queue resilience tests for `ApiClient`.
//!
//! Spawns programmable loopback TCP servers to simulate unplugged networks, mid-body TCP resets,
//! 502 HTML gateways, 429 rate limits, 401 session expiry, flaky retries, and 100-request bursts.

use corevia_api::{ApiClient, SessionEvent};
use corevia_core::offline_queue::QueuedMutation;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Returns a guaranteed-closed loopback URL by binding an ephemeral port and immediately dropping it.
async fn closed_loopback_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind temp port");
    let addr = listener.local_addr().expect("local addr");
    drop(listener);
    format!("http://{addr}")
}

#[tokio::test]
async fn connection_refused_emits_unreachable_event_without_panic() {
    let dead_url = closed_loopback_url().await;
    let client = ApiClient::new(&dead_url).expect("build api client");
    let mut rx = client.subscribe_session();

    let res = client.get_currency_settings().await;
    assert!(res.is_err(), "request to dead server must fail cleanly");

    let event = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .expect("expected session event within timeout")
        .expect("channel open");
    assert_eq!(event, SessionEvent::Unreachable);
}

#[tokio::test]
async fn mid_body_tcp_drop_fails_cleanly_without_hanging() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf).await;
            // Claim 4096 bytes of JSON, send 12 bytes, then abruptly close TCP socket.
            let partial = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 4096\r\n\r\n{\"partial\": ";
            let _ = stream.write_all(partial.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });

    let client = ApiClient::new(format!("http://{addr}")).expect("client");
    let res = tokio::time::timeout(std::time::Duration::from_secs(10), client.get_currency_settings())
        .await
        .expect("must not hang on mid-body TCP drop");
    assert!(res.is_err());
}

#[tokio::test]
async fn flaky_server_recovers_automatically_on_idempotent_get() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let attempts = Arc::new(AtomicUsize::new(0));
    let attempts_bg = Arc::clone(&attempts);

    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let n = attempts_bg.fetch_add(1, Ordering::SeqCst);
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf).await;
            if n < 2 {
                // First 2 attempts fail with 503 Service Unavailable.
                let body = r#"{"error":"temporarily unavailable"}"#;
                let resp = format!(
                    "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            } else {
                let body = r#"{"baseCurrency":"BYN","rateSource":"NBRB","autoSyncEnabled":true,"lastSyncedAt":null,"lastSyncError":null}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        }
    });

    let client = ApiClient::new(format!("http://{addr}")).expect("client");
    let settings = client
        .get_currency_settings()
        .await
        .expect("GET should recover on 3rd attempt");
    assert_eq!(settings.base_currency, "BYN");
    assert!(attempts.load(Ordering::SeqCst) >= 3);
}

#[tokio::test]
async fn handles_401_expired_429_rate_limit_400_validation_and_502_html() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");

    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("GET");
                let path = parts.next().unwrap_or("/");

                let (status, ctype, body) = match (method, path) {
                    ("GET", "/api/auth/csrf") => (
                        "200 OK",
                        "application/json",
                        r#"{"headerName":"X-CSRF-TOKEN","token":"tok"}"#,
                    ),
                    ("GET", "/api/currency/settings") => (
                        "401 Unauthorized",
                        "application/json",
                        r#"{"error":"Unauthorized"}"#,
                    ),
                    ("POST", "/api/currency/sync") => (
                        "429 Too Many Requests",
                        "application/json",
                        r#"{"code":"RATE_LIMITED","error":"RATE_LIMITED"}"#,
                    ),
                    ("PUT", "/api/users/42") => (
                        "400 Bad Request",
                        "application/json",
                        r#"{"code":"VALIDATION_REQUIRED","field":"lastName"}"#,
                    ),
                    ("GET", "/api/calendar/deadlines") => (
                        "502 Bad Gateway",
                        "text/html",
                        "<html><body><h1>502 Bad Gateway</h1></body></html>",
                    ),
                    _ => ("404 Not Found", "application/json", r#"{"code":"NOT_FOUND"}"#),
                };

                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    let client = ApiClient::new(format!("http://{addr}")).expect("client");
    let mut rx = client.subscribe_session();

    // 401 -> emits SessionEvent::Expired
    assert!(client.get_currency_settings().await.is_err());
    let ev = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .expect("expired event")
        .expect("channel open");
    assert_eq!(ev, SessionEvent::Expired);

    // 429 -> localized rate-limit error
    let rate_err = client.sync_currency_rates().await.unwrap_err().to_string();
    assert!(!rate_err.is_empty());

    // 400 -> structured field validation error
    let val_err = client.update_user("42", "Alex", "").await.unwrap_err().to_string();
    assert!(!val_err.contains("VALIDATION_REQUIRED"));
    assert!(!val_err.is_empty());

    // 502 HTML -> safe fallback without leaking HTML
    let html_err = client.list_calendar_deadlines().await.unwrap_err().to_string();
    assert!(!html_err.contains("<html>"));
}

#[tokio::test]
async fn concurrent_burst_100_requests_under_mixed_chaos() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let counter = Arc::new(AtomicUsize::new(0));
    let counter_bg = Arc::clone(&counter);

    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let idx = counter_bg.fetch_add(1, Ordering::Relaxed);
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf).await;
                match idx % 4 {
                    0 => {
                        let body = r#"{"baseCurrency":"EUR","rateSource":"ECB","autoSyncEnabled":true,"lastSyncedAt":null,"lastSyncError":null}"#;
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                    }
                    1 => {
                        let body = r#"{"code":"RATE_LIMITED"}"#;
                        let resp = format!(
                            "HTTP/1.1 429 Too Many Requests\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                    }
                    2 => {
                        let body = r#"{"error":"internal error"}"#;
                        let resp = format!(
                            "HTTP/1.1 500 Internal Server Error\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                    }
                    _ => {
                        // Abrupt TCP reset
                        let _ = stream.shutdown().await;
                    }
                }
            });
        }
    });

    let client = ApiClient::new(format!("http://{addr}")).expect("client");
    let mut handles = Vec::with_capacity(100);
    for _ in 0..100 {
        let c = client.clone();
        handles.push(tokio::spawn(async move { c.get_currency_settings().await }));
    }

    let mut ok_count = 0usize;
    let mut err_count = 0usize;
    for h in handles {
        match h.await.expect("task must not panic") {
            Ok(_) => ok_count += 1,
            Err(_) => err_count += 1,
        }
    }
    assert_eq!(ok_count + err_count, 100);
    assert!(ok_count > 0, "expected some requests to succeed");
    assert!(err_count > 0, "expected chaos failures to be handled cleanly");
}

#[tokio::test]
async fn offline_mutation_replay_fails_when_offline_and_succeeds_when_back_online() {
    let dead_url = closed_loopback_url().await;
    let offline_client = ApiClient::new(&dead_url).expect("offline client");

    let item = QueuedMutation {
        id: "mut-1".to_string(),
        kind: "ping".to_string(),
        method: "POST".to_string(),
        path: "/api/test/ping".to_string(),
        payload: serde_json::json!({"ok": true}),
        created_at_ms: 1_700_000_000_000,
        attempts: 0,
        last_error: None,
    };

    // Offline -> replay returns Err so queue retains item
    assert!(offline_client.replay_offline_mutation(&item).await.is_err());

    // Bring server online -> replay succeeds
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let body = if first_line.contains("/api/auth/csrf") {
                    r#"{"headerName":"X-CSRF-TOKEN","token":"tok"}"#
                } else {
                    r#"{"status":"ok"}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    let online_client = ApiClient::new(format!("http://{addr}")).expect("online client");
    online_client
        .replay_offline_mutation(&item)
        .await
        .expect("replay must succeed once network recovers");
}
