//! Contract tests verifying `ApiClient` HTTP serialization and JSON deserialization
//! against realistic Spring Boot backend responses using a local loopback mock server.

use corevia_api::ApiClient;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn spawn_mock_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("GET");
                let path = parts.next().unwrap_or("/");

                let (status, body) = match (method, path) {
                    ("GET", "/api/auth/csrf") => (
                        "200 OK",
                        r#"{"headerName":"X-CSRF-TOKEN","token":"test-csrf-token"}"#,
                    ),
                    ("GET", "/api/inventory/summary") => (
                        "200 OK",
                        r#"[{"productId":10,"sku":"WDG-1","name":"Widget","unit":"pcs","trackInventory":true,"stockQuantity":12.0,"reservedQuantity":2.0,"availableQuantity":10.0,"lowStockThreshold":5.0,"lowStock":false}]"#,
                    ),
                    ("POST", "/api/inventory/products/10/adjust") => (
                        "200 OK",
                        r#"{"productId":10,"sku":"WDG-1","name":"Widget","unit":"pcs","trackInventory":true,"stockQuantity":22.0,"reservedQuantity":2.0,"availableQuantity":20.0,"lowStockThreshold":5.0,"lowStock":false}"#,
                    ),
                    ("GET", "/api/currency/settings") => (
                        "200 OK",
                        r#"{"baseCurrency":"BYN","rateSource":"NBRB","autoSyncEnabled":true,"lastSyncedAt":"2026-12-02T08:00:00Z","lastSyncError":null}"#,
                    ),
                    ("PUT", "/api/currency/settings") => (
                        "200 OK",
                        r#"{"baseCurrency":"EUR","rateSource":"ECB","autoSyncEnabled":true,"lastSyncedAt":null,"lastSyncError":null}"#,
                    ),
                    ("GET", "/api/currency/rates") => (
                        "200 OK",
                        r#"[{"id":1,"baseCurrency":"EUR","targetCurrency":"USD","rate":1.085,"source":"ECB","effectiveDate":"2026-12-02","updatedAt":"2026-12-02T08:00:00Z"}]"#,
                    ),
                    ("GET", p) if p.starts_with("/api/currency/convert") => (
                        "200 OK",
                        r#"{"originalAmount":100.0,"fromCurrency":"EUR","convertedAmount":108.5,"toCurrency":"USD","rateUsed":1.085}"#,
                    ),
                    ("GET", "/api/calendar/deadlines") => (
                        "200 OK",
                        r#"[{"kind":"INVOICE","entityId":42,"title":"Invoice INV-2026-001","dueDate":"2026-12-10","status":"UNPAID","overdue":false}]"#,
                    ),
                    ("GET", "/api/admin/automation/executions") => (
                        "200 OK",
                        r#"[{"id":7,"ruleId":3,"eventType":"crm.payment.registered","status":"SUCCESS","summary":"Broadcasted","executedAt":"2026-12-02T10:00:00Z"}]"#,
                    ),
                    ("GET", "/api/portal/orders/99/comments") => (
                        "200 OK",
                        r#"[{"id":1,"orderId":99,"authorName":"Alice","message":"When will this ship?","createdAt":"2026-12-02T11:00:00Z"}]"#,
                    ),
                    ("GET", "/api/auth/oidc/providers") => (
                        "200 OK",
                        r#"[{"code":"authentik","displayName":"Authentik SSO","issuerUri":"https://sso.example.com"}]"#,
                    ),
                    ("POST", "/api/admin/revisions/orders/99/restore/4") => (
                        "200 OK",
                        r#"{"revision":4,"timestamp":"2026-12-02T12:00:00Z","orderNumber":"ORD-99","status":"CONFIRMED","totalAmount":1200.0,"closed":false}"#,
                    ),
                    _ => ("404 Not Found", r#"{"error":"not found"}"#),
                };

                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
            });
        }
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn contract_inventory_currency_calendar_portal_and_revisions() {
    let base_url = spawn_mock_server().await;
    let api = ApiClient::new(base_url).expect("api client");

    let inv = api.list_inventory_summary().await.expect("inventory summary");
    assert_eq!(inv.len(), 1);
    assert_eq!(inv[0].sku.as_deref(), Some("WDG-1"));
    assert_eq!(inv[0].available_quantity, 10.0);

    let adjusted = api
        .adjust_stock(10, 10.0, "RESTOCK", "Delivery")
        .await
        .expect("adjust stock");
    assert_eq!(adjusted.stock_quantity, 22.0);

    let cur_cfg = api.get_currency_settings().await.expect("currency settings");
    assert_eq!(cur_cfg.base_currency, "BYN");
    assert_eq!(cur_cfg.rate_source, "NBRB");

    let updated_cfg = api
        .update_currency_settings("EUR", "ECB", true)
        .await
        .expect("update currency settings");
    assert_eq!(updated_cfg.rate_source, "ECB");

    let rates = api.list_exchange_rates().await.expect("exchange rates");
    assert_eq!(rates.len(), 1);
    assert_eq!(rates[0].target_currency, "USD");

    let converted = api
        .convert_currency(100.0, "EUR", "USD")
        .await
        .expect("convert currency");
    assert_eq!(converted.converted_amount, 108.5);

    let deadlines = api.list_calendar_deadlines().await.expect("deadlines");
    assert_eq!(deadlines.len(), 1);
    assert_eq!(deadlines[0].kind, "INVOICE");

    let execs = api
        .list_automation_executions()
        .await
        .expect("automation executions");
    assert_eq!(execs.len(), 1);
    assert_eq!(execs[0].status, "SUCCESS");

    let comments = api
        .list_order_portal_comments(99)
        .await
        .expect("portal comments");
    assert_eq!(comments.len(), 1);
    assert_eq!(comments[0].author_name, "Alice");

    let providers = api
        .list_public_oidc_providers()
        .await
        .expect("public oidc providers");
    assert_eq!(providers.len(), 1);
    assert_eq!(providers[0].code, "authentik");

    let restored = api
        .restore_order_revision(99, 4)
        .await
        .expect("restore order revision");
    assert!(restored.contains("99"));
}
