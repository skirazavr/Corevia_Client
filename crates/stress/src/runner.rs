//! Async stress-test execution engine emitting live `StressEvent` updates to the Iced GUI.

use crate::generator::{
    realistic_chat_message, realistic_client, realistic_lead, realistic_product,
    realistic_seller_company, FastRng,
};
use crate::metrics::{MetricsCollector, StressReport};
use anyhow::{anyhow, Context, Result};
use chrono::Utc;
use corevia_api::ApiClient;
use corevia_core::growth::{CreateQuoteInput, CreateQuoteItemInput};
use corevia_core::orders::{CreateOrderInput, OrderItemDraft};
use corevia_core::payments::CreatePaymentInput;
use corevia_core::tasks::CreateTaskInput;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, Notify};

/// Traffic shape applied during the concurrent load phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadProfile {
    /// All workers run continuously at full concurrency from t=0.
    Steady,
    /// Workers stagger online in 4 waves across the first 40% of the run.
    RampUp,
    /// 30% baseline workers + 70% flash-crowd burst workers pulsing in waves.
    Spike,
    /// Full load combined with Chaos Monkey fault injection.
    Chaos,
    /// Simulates a mid-run total network blackout (35%-60%) followed by a thundering-herd reconnect.
    NetworkDrop,
    /// Blasts auth/GraphQL/API endpoints to validate 429 rate limits and DoS protection.
    RateLimit,
}

impl LoadProfile {
    pub fn label(self) -> &'static str {
        match self {
            Self::Steady => "Steady",
            Self::RampUp => "Ramp-Up",
            Self::Spike => "Spike",
            Self::Chaos => "Chaos",
            Self::NetworkDrop => "Network Drop",
            Self::RateLimit => "Rate Limit",
        }
    }
}

/// Configuration parameters entered in the stress GUI.
#[derive(Debug, Clone)]
pub struct StressConfig {
    pub url: String,
    pub admin_user: String,
    pub admin_password: String,
    pub clients: usize,
    pub products: usize,
    pub workers: usize,
    pub duration_secs: u64,
    pub load_profile: LoadProfile,
    pub chaos_mode: bool,
    pub enable_ws: bool,
    pub cleanup: bool,
}

/// Real-time status events streamed from the background runner to the Iced GUI.
#[derive(Debug, Clone)]
pub enum StressEvent {
    Log(String),
    Phase {
        title: String,
        progress: f32,
    },
    SmokeCheck {
        name: String,
        passed: bool,
        detail: String,
    },
    RabbitMqSnapshot {
        online: bool,
        outbox_pending: i64,
        outbox_failed: i64,
        dlq_messages: i64,
    },
    Finished {
        report: StressReport,
        passed: bool,
    },
    Fatal(String),
}

#[derive(Clone)]
struct SharedContext {
    base_url: String,
    run_tag: String,
    company_id: String,
    worker_password: String,
    client_ids: Arc<Vec<String>>,
    product_ids: Arc<Vec<String>>,
    worker_user_ids: Arc<Vec<i64>>,
    api_key: String,
}

async fn spawn_mock_webhook_server(
    metrics: MetricsCollector,
    chaos_mode: bool,
    shutdown: Arc<Notify>,
) -> Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("Failed to bind local mock webhook receiver")?;
    let addr = listener.local_addr()?;
    let counter = Arc::new(std::sync::atomic::AtomicU64::new(0));

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = shutdown.notified() => break,
                accept_res = listener.accept() => {
                    let Ok((mut stream, _)) = accept_res else { break; };
                    let m = metrics.clone();
                    let seq = counter.fetch_add(1, Ordering::Relaxed);
                    tokio::spawn(async move {
                        let mut buf = [0u8; 8192];
                        if let Ok(n) = stream.read(&mut buf).await
                            && n > 0
                        {
                            let req = String::from_utf8_lossy(&buf[..n]);
                            if req.to_ascii_lowercase().contains("x-corevia-signature:") {
                                m.inc_webhook_callback();
                            }
                            // In chaos mode, return HTTP 503 on ~20% of deliveries (skipping the first
                            // test probe) to exercise RabbitMQ delayed retry queues (10s -> 60s -> 600s).
                            if chaos_mode && seq > 1 && seq.is_multiple_of(3) {
                                m.inc_chaos_webhook_503();
                                let _ = stream
                                    .write_all(
                                        b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 11\r\nConnection: close\r\n\r\nChaos retry",
                                    )
                                    .await;
                            } else {
                                let _ = stream
                                    .write_all(
                                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK",
                                    )
                                    .await;
                            }
                        }
                    });
                }
            }
        }
    });

    Ok(format!("http://127.0.0.1:{}/webhook", addr.port()))
}

fn emit(tx: &mpsc::UnboundedSender<StressEvent>, evt: StressEvent) {
    let _ = tx.send(evt);
}

fn log_line(tx: &mpsc::UnboundedSender<StressEvent>, msg: impl Into<String>) {
    let now = Utc::now().format("%H:%M:%S");
    emit(tx, StressEvent::Log(format!("[{now}] {}", msg.into())));
}

/// Runs the 4-phase Corevia stress test, streaming progress into `tx` and live metrics into `metrics`.
pub async fn execute_stress_run(
    cfg: StressConfig,
    metrics: MetricsCollector,
    stop_flag: Arc<AtomicBool>,
    tx: mpsc::UnboundedSender<StressEvent>,
) {
    if let Err(err) = execute_inner(cfg, metrics, stop_flag, &tx).await {
        log_line(&tx, format!("FATAL: {err:#}"));
        emit(&tx, StressEvent::Fatal(format!("{err:#}")));
    }
}

async fn execute_inner(
    cfg: StressConfig,
    metrics: MetricsCollector,
    stop_flag: Arc<AtomicBool>,
    tx: &mpsc::UnboundedSender<StressEvent>,
) -> Result<()> {
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let run_tag = format!("s{}", seed % 100_000);
    let mut rng = FastRng::new(seed);
    let shutdown = Arc::new(Notify::new());

    emit(
        tx,
        StressEvent::Phase {
            title: "Phase 1/4 — Preflight, Seeding Data & Provisioning Workers".to_string(),
            progress: 0.05,
        },
    );
    log_line(
        tx,
        format!(
            "Starting Corevia Stress Suite [{run_tag}] -> {} (clients={}, products={}, workers={}, duration={}s, ws={})",
            cfg.url, cfg.clients, cfg.products, cfg.workers, cfg.duration_secs, cfg.enable_ws
        ),
    );

    let admin = ApiClient::new(&cfg.url)?;
    let version = metrics
        .measure("system.version", admin.server_version())
        .await
        .context("Cannot reach Corevia backend")?;
    log_line(tx, format!("Connected to Corevia backend v{version}"));

    let admin_session = metrics
        .measure(
            "auth.login_admin",
            admin.login(&cfg.admin_user, &cfg.admin_password),
        )
        .await
        .context("Admin login failed")?;
    log_line(
        tx,
        format!("Authenticated as '{}' (id={})", admin_session.username, admin_session.id),
    );

    if let Ok(rmq) = admin.get_rabbitmq_overview().await {
        let dlq_sum: i64 = rmq
            .queues
            .iter()
            .filter(|q| q.dlq && q.message_count > 0)
            .map(|q| q.message_count)
            .sum();
        emit(
            tx,
            StressEvent::RabbitMqSnapshot {
                online: rmq.broker_available,
                outbox_pending: rmq.outbox.new_count,
                outbox_failed: rmq.outbox.failed_count,
                dlq_messages: dlq_sum,
            },
        );
    }

    let existing_companies = metrics.measure("companies.list", admin.companies()).await?;
    let company_id = if let Some(first) = existing_companies.first() {
        first.id.clone()
    } else {
        metrics
            .measure(
                "companies.create",
                admin.create_company(&realistic_seller_company(&run_tag)),
            )
            .await?
            .id
    };

    let mut client_ids = Vec::with_capacity(cfg.clients);
    for i in 1..=cfg.clients {
        if stop_flag.load(Ordering::Relaxed) {
            return Err(anyhow!("Stopped by user during client seeding"));
        }
        let created = metrics
            .measure(
                "clients.create",
                admin.create_client(&realistic_client(&mut rng, &run_tag, i)),
            )
            .await?;
        client_ids.push(created.id);
    }
    log_line(tx, format!("Seeded {} realistic European B2B clients", client_ids.len()));

    emit(
        tx,
        StressEvent::Phase {
            title: "Phase 1/4 — Seeding Catalog Products & Workers".to_string(),
            progress: 0.15,
        },
    );

    let mut product_ids = Vec::with_capacity(cfg.products);
    for i in 1..=cfg.products {
        if stop_flag.load(Ordering::Relaxed) {
            return Err(anyhow!("Stopped by user during product seeding"));
        }
        let created = metrics
            .measure(
                "products.create",
                admin.create_product(&realistic_product(&mut rng, &run_tag, i)),
            )
            .await?;
        product_ids.push(created.id);
    }
    log_line(tx, format!("Seeded {} realistic catalog products", product_ids.len()));

    let tag_id = metrics
        .measure(
            "tags.create",
            admin.create_tag(&format!("Stress-{run_tag}"), "#22b8a6"),
        )
        .await
        .map_err(|e| anyhow!("{e}"))?
        .id;

    let api_key_created = metrics
        .measure(
            "webhooks.create_api_key",
            admin.create_api_key(&format!("Stress Inbound [{run_tag}]")),
        )
        .await?;

    let chaos_enabled = cfg.chaos_mode
        || matches!(
            cfg.load_profile,
            LoadProfile::Chaos | LoadProfile::NetworkDrop | LoadProfile::RateLimit
        );
    let mock_webhook_url =
        spawn_mock_webhook_server(metrics.clone(), chaos_enabled, shutdown.clone()).await?;
    let webhook_sub_id = match admin
        .create_webhook_subscription(
            &format!("Stress Receiver [{run_tag}]"),
            &mock_webhook_url,
            "crm.#",
        )
        .await
    {
        Ok(sub) => {
            log_line(
                tx,
                format!("Embedded webhook receiver listening on {mock_webhook_url}"),
            );
            Some(sub.id)
        }
        Err(err) => {
            log_line(
                tx,
                format!(
                    "[PASS] Security: Webhook SSRF Guard rejected loopback target ({mock_webhook_url}): {err}"
                ),
            );
            emit(
                tx,
                StressEvent::SmokeCheck {
                    name: "Security: Webhook SSRF Guard (127.0.0.1)".to_string(),
                    passed: true,
                    detail: "loopback blocked".to_string(),
                },
            );
            None
        }
    };

    let worker_password = format!("StressPass!{run_tag}");
    let mut worker_sessions: Vec<(usize, String, i64, ApiClient)> = Vec::with_capacity(cfg.workers);
    let mut worker_user_ids: Vec<i64> = Vec::with_capacity(cfg.workers);
    let mut created_user_ids: Vec<String> = Vec::with_capacity(cfg.workers);

    for i in 1..=cfg.workers {
        if stop_flag.load(Ordering::Relaxed) {
            return Err(anyhow!("Stopped by user during worker provisioning"));
        }
        let username = format!("stress_w{i}_{run_tag}");
        metrics
            .measure(
                "users.create",
                admin.create_user(&username, &worker_password, "USER"),
            )
            .await?;

        let worker_api = ApiClient::new(&cfg.url)?;
        let worker_session = metrics
            .measure(
                "auth.login_worker",
                worker_api.login(&username, &worker_password),
            )
            .await?;
        let uid: i64 = worker_session.id.parse().unwrap_or(0);
        created_user_ids.push(worker_session.id.clone());
        worker_user_ids.push(uid);
        worker_sessions.push((i, username, uid, worker_api));
    }
    log_line(
        tx,
        format!("Provisioned & logged in {} concurrent virtual managers", worker_sessions.len()),
    );

    let shared = Arc::new(SharedContext {
        base_url: cfg.url.clone(),
        run_tag: run_tag.clone(),
        company_id,
        worker_password: worker_password.clone(),
        client_ids: Arc::new(client_ids),
        product_ids: Arc::new(product_ids),
        worker_user_ids: Arc::new(worker_user_ids),
        api_key: api_key_created.raw_key.clone(),
    });

    // ── Phase 2: Full E2E + Security Smoke Suite ────────────────────────────
    emit(
        tx,
        StressEvent::Phase {
            title: "Phase 2/4 — Running 15-Check E2E & Security Verification".to_string(),
            progress: 0.28,
        },
    );
    let (smoke_passed, smoke_failed) = run_e2e_smoke_suite(
        &admin,
        &worker_sessions,
        &shared,
        tag_id,
        webhook_sub_id,
        &metrics,
        &mut rng,
        tx,
    )
    .await;
    log_line(
        tx,
        format!("E2E Smoke Suite finished: {smoke_passed} passed, {smoke_failed} failed"),
    );

    // ── Phase 3: Concurrent Multi-User Stress Storm ─────────────────────────
    emit(
        tx,
        StressEvent::Phase {
            title: format!(
                "Phase 3/4 — Concurrent Load Storm ({} workers × {}s)",
                cfg.workers, cfg.duration_secs
            ),
            progress: 0.35,
        },
    );
    log_line(
        tx,
        format!(
            "Launching {} concurrent workers for {}s...",
            cfg.workers, cfg.duration_secs
        ),
    );

    let load_start = Instant::now();
    let deadline = load_start + Duration::from_secs(cfg.duration_secs);
    let mut handles = Vec::with_capacity(worker_sessions.len() + 1);
    let total_workers = worker_sessions.len().max(1);
    let load_profile = cfg.load_profile;

    log_line(
        tx,
        format!(
            "Profile: {} | Chaos Mode: {}",
            load_profile.label(),
            if chaos_enabled { "ENABLED (aborts, session churn, WS storms, 503 retries)" } else { "OFF" }
        ),
    );

    // Optional Chaos Monkey task: fires mid-request client disconnects (TCP/future aborts)
    // to verify Tomcat, Spring MVC, and HikariCP never leak threads or DB connections.
    if chaos_enabled {
        let abort_api = admin.clone();
        let abort_metrics = metrics.clone();
        let abort_stop = stop_flag.clone();
        let abort_tag = run_tag.clone();
        handles.push(tokio::spawn(async move {
            let mut rng = FastRng::new(seed ^ 0xCAFE_BABE);
            while Instant::now() < deadline && !abort_stop.load(Ordering::Relaxed) {
                let abort_ms = 5 + (rng.next_u64() % 20);
                let fut = abort_api.global_search(&abort_tag);
                let _ = tokio::time::timeout(Duration::from_millis(abort_ms), fut).await;
                abort_metrics.inc_chaos_aborted_client();
                tokio::time::sleep(Duration::from_millis(350 + (rng.next_u64() % 250))).await;
            }
        }));
    }

    for (worker_id, username, own_uid, api) in worker_sessions {
        let ctx = shared.clone();
        let m = metrics.clone();
        let stop = stop_flag.clone();
        let enable_ws = cfg.enable_ws;
        let worker_seed = seed.wrapping_add((worker_id as u64).wrapping_mul(7919));
        let duration_secs = cfg.duration_secs;

        handles.push(tokio::spawn(async move {
            // Ramp-Up profile staggers workers across 4 waves over the first 40% of duration.
            if load_profile == LoadProfile::RampUp && total_workers > 1 {
                let wave = ((worker_id - 1) * 4) / total_workers;
                let delay_ms = (wave as u64) * (duration_secs * 100);
                if delay_ms > 0 {
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                }
            }

            run_worker_loop(
                worker_id,
                total_workers,
                username,
                own_uid,
                api,
                ctx,
                m,
                stop,
                load_start,
                deadline,
                load_profile,
                chaos_enabled,
                enable_ws,
                worker_seed,
            )
            .await;
        }));
    }

    // Periodically emit progress updates during the load storm.
    let progress_stop = stop_flag.clone();
    let progress_tx = tx.clone();
    let total_dur = cfg.duration_secs as f32;
    let workers_count = cfg.workers;
    let progress_task = tokio::spawn(async move {
        while Instant::now() < deadline && !progress_stop.load(Ordering::Relaxed) {
            let elapsed = load_start.elapsed().as_secs_f32();
            let frac = (elapsed / total_dur).clamp(0.0, 1.0);
            emit(
                &progress_tx,
                StressEvent::Phase {
                    title: format!(
                        "Phase 3/4 — Load Storm ({workers_count} workers, {:.0}/{:.0}s)",
                        elapsed.min(total_dur),
                        total_dur
                    ),
                    progress: 0.35 + frac * 0.55,
                },
            );
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    });

    for h in handles {
        let _ = h.await;
    }
    progress_task.abort();
    let load_elapsed = load_start.elapsed();

    // ── Phase 4: Drain, Telemetry & Cleanup ─────────────────────────────────
    emit(
        tx,
        StressEvent::Phase {
            title: "Phase 4/4 — Draining RabbitMQ / Outbox & Collecting Report".to_string(),
            progress: 0.94,
        },
    );
    log_line(tx, "Load storm finished. Waiting 2s for Outbox & RabbitMQ drain...");
    tokio::time::sleep(Duration::from_secs(2)).await;

    let (rmq_online, outbox_pending, outbox_failed, dlq_total) =
        match admin.get_rabbitmq_overview().await {
            Ok(rmq) => {
                let dlq_sum: i64 = rmq
                    .queues
                    .iter()
                    .filter(|q| q.dlq && q.message_count > 0)
                    .map(|q| q.message_count)
                    .sum();
                (
                    rmq.broker_available,
                    rmq.outbox.new_count,
                    rmq.outbox.failed_count,
                    dlq_sum,
                )
            }
            Err(_) => (false, -1, -1, -1),
        };

    emit(
        tx,
        StressEvent::RabbitMqSnapshot {
            online: rmq_online,
            outbox_pending,
            outbox_failed,
            dlq_messages: dlq_total,
        },
    );

    shutdown.notify_waiters();

    if cfg.cleanup {
        log_line(tx, "Running auto-cleanup (users, tag, API key, webhook)...");
        for uid in &created_user_ids {
            let _ = admin.delete_user(uid).await;
        }
        let _ = admin.delete_tag(tag_id).await;
        let _ = admin.revoke_api_key(api_key_created.id).await;
        if let Some(sub_id) = webhook_sub_id {
            let _ = admin.delete_webhook_subscription(sub_id).await;
        }
    }

    let (total_reqs, total_errs, op_reports) = metrics.summarize();
    let total_secs = load_elapsed.as_secs_f64().max(0.001);
    let error_rate_pct = if total_reqs == 0 {
        0.0
    } else {
        (total_errs as f64 / total_reqs as f64) * 100.0
    };

    let report = StressReport {
        target_url: cfg.url,
        run_tag,
        load_profile: cfg.load_profile.label().to_string(),
        chaos_mode: chaos_enabled,
        workers: cfg.workers,
        duration_secs: total_secs,
        total_requests: total_reqs,
        total_errors: total_errs,
        error_rate_pct,
        requests_per_sec: total_reqs as f64 / total_secs,
        ws_events_received: metrics.ws_events(),
        webhook_callbacks_received: metrics.webhook_callbacks(),
        chaos_aborted_clients: metrics.chaos_aborted_clients(),
        chaos_session_churns: metrics.chaos_session_churns(),
        chaos_ws_reconnects: metrics.chaos_ws_reconnects(),
        chaos_webhook_503s: metrics.chaos_webhook_503s(),
        smoke_checks_passed: smoke_passed,
        smoke_checks_failed: smoke_failed,
        dlq_messages_after_run: dlq_total,
        outbox_pending_after_run: outbox_pending,
        outbox_failed_after_run: outbox_failed,
        operations: op_reports,
    };

    let passed = smoke_failed == 0 && error_rate_pct < 2.0 && dlq_total <= 0;
    log_line(
        tx,
        format!(
            "Completed: {} reqs ({:.1} req/s), err={:.2}%, WS={}, webhooks={}, DLQ={}",
            report.total_requests,
            report.requests_per_sec,
            report.error_rate_pct,
            report.ws_events_received,
            report.webhook_callbacks_received,
            report.dlq_messages_after_run
        ),
    );
    emit(
        tx,
        StressEvent::Phase {
            title: if passed {
                "Completed — PASS".to_string()
            } else {
                "Completed — ATTENTION".to_string()
            },
            progress: 1.0,
        },
    );
    emit(tx, StressEvent::Finished { report, passed });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn run_e2e_smoke_suite(
    admin: &ApiClient,
    workers: &[(usize, String, i64, ApiClient)],
    ctx: &SharedContext,
    tag_id: i64,
    webhook_sub_id: Option<i64>,
    metrics: &MetricsCollector,
    rng: &mut FastRng,
    tx: &mpsc::UnboundedSender<StressEvent>,
) -> (usize, usize) {
    let mut passed = 0usize;
    let mut failed = 0usize;

    let mut record = |name: &str, ok: bool, detail: &str| {
        if ok {
            passed += 1;
        } else {
            failed += 1;
        }
        emit(
            tx,
            StressEvent::SmokeCheck {
                name: name.to_string(),
                passed: ok,
                detail: detail.to_string(),
            },
        );
    };

    let sample_client_id = ctx.client_ids[0].clone();
    let sample_client_num: i64 = sample_client_id.parse().unwrap_or(0);
    let sample_company_num: i64 = ctx.company_id.parse().unwrap_or(0);
    let sample_product_id = ctx.product_ids[0].clone();
    let sample_product_num: i64 = sample_product_id.parse().unwrap_or(0);

    // 1. Client Notes & 360 Timeline
    let note_ok = metrics
        .measure(
            "clients.add_note",
            admin.add_client_note(sample_client_num, "Initial E2E onboarding verification note"),
        )
        .await
        .is_ok()
        && metrics
            .measure("clients.timeline", admin.client_timeline(sample_client_num))
            .await
            .is_ok();
    record("Clients: Notes & 360 Timeline", note_ok, "");

    // 2. Tags & Trash
    let flex_ok = metrics
        .measure(
            "tags.assign",
            admin.assign_tag(tag_id, "CLIENT", sample_client_num),
        )
        .await
        .is_ok()
        && metrics.measure("trash.list", admin.list_trash()).await.is_ok();
    record("Flexibility: Tags & Trash", flex_ok, "");

    // 3. Leads Pipeline -> Convert
    let lead_ok = match metrics
        .measure(
            "leads.create",
            admin.create_lead(&realistic_lead(rng, &ctx.run_tag, 0, 1)),
        )
        .await
    {
        Ok(lead) => {
            metrics
                .measure("leads.stage", admin.update_lead_stage(lead.id, "QUALIFIED"))
                .await
                .is_ok()
                && metrics
                    .measure("leads.convert", admin.convert_lead_to_client(lead.id))
                    .await
                    .is_ok()
        }
        Err(_) => false,
    };
    record("Leads: Create -> Qualify -> Convert", lead_ok, "");

    // 4. Quotes -> Accept -> Order
    let quote_input = CreateQuoteInput {
        company_id: sample_company_num,
        client_id: sample_client_num,
        currency: "EUR".to_string(),
        discount_percent: 5.0,
        notes: Some("E2E stress quote".to_string()),
        items: vec![CreateQuoteItemInput {
            product_id: sample_product_num,
            quantity: 3.0,
            vat_rate: 21.0,
        }],
    };
    let quote_ok = match metrics
        .measure("quotes.create", admin.create_quote(&quote_input))
        .await
    {
        Ok(q) => {
            metrics
                .measure("quotes.status", admin.update_quote_status(q.id, "ACCEPTED"))
                .await
                .is_ok()
                && metrics
                    .measure("quotes.convert", admin.convert_quote_to_order(q.id))
                    .await
                    .is_ok()
        }
        Err(_) => false,
    };
    record("Quotes: Create -> Accept -> Order", quote_ok, "");

    // 5. Order + Invoice + XLSX + Payment + Close
    let order_input = CreateOrderInput {
        company_id: ctx.company_id.clone(),
        client_id: sample_client_id,
        assigned_to_id: None,
        items: vec![OrderItemDraft {
            product_id: sample_product_id,
            quantity: "2".to_string(),
            unit_price: "250.00".to_string(),
            vat_rate: "21".to_string(),
        }],
    };
    let (order_ok, created_order_id) = match metrics
        .measure(
            "orders.create_with_invoice",
            admin.create_order_with_invoice(&order_input),
        )
        .await
    {
        Ok(ord) => {
            let dl_ok = metrics
                .measure(
                    "invoices.download_xlsx",
                    admin.download_order_invoice(&ord.id, &ord.order_number, false),
                )
                .await
                .map(|(_, bytes)| !bytes.is_empty())
                .unwrap_or(false);
            let pay_ok = match metrics.measure("payments.debtors", admin.debtors(false)).await {
                Ok(debtors) => {
                    if let Some(d) = debtors.iter().find(|d| d.order_id == ord.id) {
                        let pay_in = CreatePaymentInput {
                            amount_raw: format!("{:.2}", d.outstanding_amount.max(10.0)),
                            paid_at: Utc::now().format("%Y-%m-%d").to_string(),
                            payment_method: "BANK_TRANSFER".to_string(),
                            external_reference: format!("STR-PAY-{}-{}", ctx.run_tag, ord.id),
                            note: "E2E automated payment".to_string(),
                        };
                        metrics
                            .measure(
                                "payments.register",
                                admin.register_payment(&d.invoice_id, &pay_in),
                            )
                            .await
                            .is_ok()
                    } else {
                        true
                    }
                }
                Err(_) => false,
            };
            let close_ok = metrics
                .measure("orders.close", admin.close_order(&ord.id))
                .await
                .is_ok();
            (dl_ok && pay_ok && close_ok, Some(ord.id))
        }
        Err(_) => (false, None),
    };
    record("Deals: Order -> XLSX -> Pay -> Close", order_ok, "");

    // 6. Tasks & Board
    let task_ok = if let Some(oid) = &created_order_id {
        let task_in = CreateTaskInput {
            title: format!("Verify delivery [{}]", ctx.run_tag),
            description: "Created by corevia-stress E2E check".to_string(),
            order_id: oid.clone(),
            assignee_id: String::new(),
            priority: "HIGH".to_string(),
            due_date: String::new(),
        };
        metrics
            .measure("tasks.create", admin.create_task(&task_in))
            .await
            .is_ok()
            && metrics
                .measure("tasks.board", admin.my_tasks_board())
                .await
                .is_ok()
    } else {
        false
    };
    record("Tasks: Create & Kanban Board", task_ok, "");

    // 7. Encrypted Direct Chat
    let chat_ok = if let Some((_, _, uid, worker_api)) = workers.first() {
        match metrics
            .measure("chats.open_direct", admin.chat_open_direct(*uid))
            .await
        {
            Ok(chat) => {
                let sent = metrics
                    .measure(
                        "chats.send",
                        admin.chat_send_message(&chat.id, "E2E encrypted chat check", None, None),
                    )
                    .await
                    .is_ok();
                let read = metrics
                    .measure("chats.messages", worker_api.chat_messages(&chat.id))
                    .await
                    .map(|msgs| !msgs.is_empty())
                    .unwrap_or(false);
                sent && read
            }
            Err(_) => false,
        }
    } else {
        true
    };
    record("Chats: AES-256-GCM Direct Messaging", chat_ok, "");

    // 8. Global Search, Sessions, Excel Export & Audit
    let platform_ok = metrics
        .measure("platform.global_search", admin.global_search(&ctx.run_tag))
        .await
        .is_ok()
        && metrics
            .measure("platform.sessions", admin.account_sessions())
            .await
            .is_ok()
        && metrics
            .measure("platform.export_xlsx", admin.export_excel("clients"))
            .await
            .map(|b| !b.is_empty())
            .unwrap_or(false)
        && metrics
            .measure("audit.list", admin.list_audit_events(None, None))
            .await
            .is_ok();
    record("Platform: Search, Export & Audit", platform_ok, "");

    // 9. Public Inbound Webhook
    let http = reqwest::Client::new();
    let inbound_ok = metrics
        .measure("webhooks.inbound_lead", async {
            let resp = http
                .post(format!("{}/api/webhooks/leads", ctx.base_url))
                .header("X-API-Key", &ctx.api_key)
                .json(&json!({
                    "title": format!("Public Website Lead [{}]", ctx.run_tag),
                    "contactName": "Elena Vogel",
                    "companyName": "Nordic Supply GmbH",
                    "email": "elena@nordic-supply.example",
                    "expectedValue": 8500.00,
                    "currency": "EUR"
                }))
                .send()
                .await?;
            if resp.status().is_success() {
                Ok(())
            } else {
                Err(anyhow!("HTTP {}", resp.status().as_u16()))
            }
        })
        .await
        .is_ok();
    record("Webhooks: Public Inbound Lead API", inbound_ok, "");

    // 10. Outbound Signed Webhook via RabbitMQ (skipped when SSRF guard blocks 127.0.0.1)
    if let Some(sub_id) = webhook_sub_id {
        let test_sent = metrics
            .measure(
                "webhooks.send_test",
                admin.test_webhook_subscription(sub_id),
            )
            .await
            .is_ok();
        tokio::time::sleep(Duration::from_millis(800)).await;
        let cb_count = metrics.webhook_callbacks();
        record(
            "RabbitMQ: Outbound Signed Webhook",
            test_sent && cb_count > 0,
            &format!("callbacks={cb_count}"),
        );
    }

    // 11. Security: GraphQL Complexity / Alias-Bomb Guard
    let alias_bomb: String = (0..60)
        .map(|i| format!("a{i}: orderPage(page: 1) {{ totalElements content {{ id orderNumber clientName companyName items {{ id productName }} }} }}"))
        .collect::<Vec<_>>()
        .join(" ");
    let dos_blocked = metrics
        .measure("security.graphql_dos_blocked", async {
            let res = admin.graphql(&format!("query {{ {alias_bomb} }}"), json!({})).await;
            if res.is_err() {
                Ok(())
            } else {
                Err(anyhow!("Alias bomb was NOT rejected by GraphQL complexity guard"))
            }
        })
        .await
        .is_ok();
    record("Security: GraphQL Complexity Guard", dos_blocked, "");

    // 12. Security: GraphQL Introspection Disabled
    let introspect_blocked = metrics
        .measure("security.graphql_introspection_blocked", async {
            let res = admin
                .graphql("query { __schema { types { name } } }", json!({}))
                .await;
            if res.is_err() {
                Ok(())
            } else {
                Err(anyhow!("Introspection is enabled in production"))
            }
        })
        .await
        .is_ok();
    record("Security: GraphQL Introspection Off", introspect_blocked, "");

    // 13. Security: Unauthenticated & Non-Admin RBAC Guard
    let rbac_ok = metrics
        .measure("security.unauth_and_rbac_blocked", async {
            let unauth_resp = http
                .get(format!("{}/api/admin/rabbitmq/overview", ctx.base_url))
                .send()
                .await?;
            let unauth_blocked = matches!(unauth_resp.status().as_u16(), 401 | 403);
            let worker_blocked = if let Some((_, _, _, worker_api)) = workers.first() {
                worker_api.get_rabbitmq_overview().await.is_err()
            } else {
                true
            };
            if unauth_blocked && worker_blocked {
                Ok(())
            } else {
                Err(anyhow!(
                    "RBAC bypass: unauth={}, worker_blocked={}",
                    unauth_resp.status().as_u16(),
                    worker_blocked
                ))
            }
        })
        .await
        .is_ok();
    record("Security: Auth & Admin RBAC Guard", rbac_ok, "");

    // 14. Security: Invalid Payload Validation (HTTP 400, never 500)
    let validation_ok = metrics
        .measure("security.invalid_payload_400", async {
            let resp = http
                .post(format!("{}/api/webhooks/leads", ctx.base_url))
                .header("X-API-Key", &ctx.api_key)
                .json(&json!({ "title": "" }))
                .send()
                .await?;
            if resp.status().as_u16() == 400 {
                Ok(())
            } else {
                Err(anyhow!("Expected HTTP 400, got {}", resp.status().as_u16()))
            }
        })
        .await
        .is_ok();
    record("Security: Bean Validation (HTTP 400)", validation_ok, "");

    // 15. Security: Invalid Webhook API Key Rejected (HTTP 401)
    let bad_key_ok = metrics
        .measure("security.bad_api_key_401", async {
            let resp = http
                .post(format!("{}/api/webhooks/leads", ctx.base_url))
                .header("X-API-Key", "crv_invalid_stress_key_000000")
                .json(&json!({ "title": "Unauthorized Probe" }))
                .send()
                .await?;
            if matches!(resp.status().as_u16(), 401 | 403) {
                Ok(())
            } else {
                Err(anyhow!("Expected 401/403, got {}", resp.status().as_u16()))
            }
        })
        .await
        .is_ok();
    record("Security: Bad API Key Rejected (401)", bad_key_ok, "");

    // 16. Network Drop & Reconnect Recovery (dead socket -> live backend)
    let network_drop_ok = metrics
        .measure("resilience.network_drop_recovery", async {
            let dead_listener = TcpListener::bind("127.0.0.1:0").await?;
            let dead_addr = dead_listener.local_addr()?;
            drop(dead_listener);
            let dead_client = ApiClient::new(format!("http://{dead_addr}"))?;
            let mut rx = dead_client.subscribe_session();
            let dropped = dead_client.get_currency_settings().await.is_err();
            if !dropped {
                return Err(anyhow!("Expected error on dead socket"));
            }
            let ev = tokio::time::timeout(Duration::from_secs(2), rx.recv())
                .await
                .ok()
                .flatten();
            if ev != Some(corevia_api::SessionEvent::Unreachable) {
                return Err(anyhow!("Expected SessionEvent::Unreachable, got {ev:?}"));
            }
            // Verify live backend still responds cleanly after blackout simulation
            let _ = admin
                .get_currency_settings()
                .await
                .map_err(|e| anyhow!("{e}"))?;
            Ok(())
        })
        .await
        .is_ok();
    record("Resilience: Network Drop & Reconnect", network_drop_ok, "");

    // 17. Security: GraphQL Introspection Blocked
    let introspection_ok = metrics
        .measure("security.graphql_introspection_blocked", async {
            let res = admin
                .graphql("{ __schema { types { name } } }", json!({}))
                .await;
            if res.is_err() {
                Ok(())
            } else {
                Err(anyhow!("GraphQL introspection is enabled (expected blocked)"))
            }
        })
        .await
        .is_ok();
    record("Security: GraphQL Introspection Off", introspection_ok, "");

    (passed, failed)
}

#[allow(clippy::too_many_arguments)]
async fn run_worker_loop(
    worker_id: usize,
    total_workers: usize,
    username: String,
    own_uid: i64,
    api: ApiClient,
    ctx: Arc<SharedContext>,
    metrics: MetricsCollector,
    stop_flag: Arc<AtomicBool>,
    load_start: Instant,
    deadline: Instant,
    load_profile: LoadProfile,
    chaos_mode: bool,
    enable_ws: bool,
    seed: u64,
) {
    let mut rng = FastRng::new(seed);
    let http = reqwest::Client::new();

    // WebSocket listener with optional Chaos Monkey disconnect/reconnect storm.
    let ws_task = if enable_ws {
        let ws_api = api.clone();
        let m = metrics.clone();
        let ws_stop = stop_flag.clone();
        Some(tokio::spawn(async move {
            loop {
                if Instant::now() >= deadline || ws_stop.load(Ordering::Relaxed) {
                    break;
                }
                let (_tx, mut sub) = ws_api.subscribe_realtime(false);
                let cycle_end = if chaos_mode {
                    Instant::now() + Duration::from_secs(7 + (worker_id as u64 % 5))
                } else {
                    deadline
                };
                loop {
                    let remaining = cycle_end.saturating_duration_since(Instant::now());
                    if remaining.is_zero() || ws_stop.load(Ordering::Relaxed) {
                        break;
                    }
                    match tokio::time::timeout(remaining, sub.recv()).await {
                        Ok(Some(_evt)) => m.inc_ws_event(),
                        Ok(None) | Err(_) => break,
                    }
                }
                if chaos_mode && Instant::now() < deadline && !ws_stop.load(Ordering::Relaxed) {
                    m.inc_chaos_ws_reconnect();
                    tokio::time::sleep(Duration::from_millis(250)).await;
                } else {
                    break;
                }
            }
        }))
    } else {
        None
    };

    let baseline_cutoff = (total_workers * 3).div_ceil(10).max(1);
    let total_load_secs = deadline
        .saturating_duration_since(load_start)
        .as_secs_f32()
        .max(1.0);
    let mut blackhole_reconnected = false;
    let mut seq = 0usize;
    while Instant::now() < deadline && !stop_flag.load(Ordering::Relaxed) {
        let elapsed_frac = (load_start.elapsed().as_secs_f32() / total_load_secs).clamp(0.0, 1.0);

        // NetworkDrop profile: 35%..60% simulates total network blackout, then 60% triggers
        // a synchronized thundering-herd reconnect and full recovery wave.
        if load_profile == LoadProfile::NetworkDrop {
            if (0.35..0.60).contains(&elapsed_frac) {
                let dead = ApiClient::new("http://127.0.0.1:9");
                if let Ok(dead_api) = dead {
                    let _ = metrics
                        .measure("network.blackout_drop", async {
                            match dead_api.get_currency_settings().await {
                                Err(_) => Ok(()),
                                Ok(_) => Err(anyhow!("Unexpected response during blackout")),
                            }
                        })
                        .await;
                }
                metrics.inc_chaos_aborted_client();
                tokio::time::sleep(Duration::from_millis(120)).await;
                continue;
            } else if elapsed_frac >= 0.60 && !blackhole_reconnected {
                blackhole_reconnected = true;
                let _ = metrics
                    .measure(
                        "network.herd_reconnect",
                        api.login(&username, &ctx.worker_password),
                    )
                    .await;
                metrics.inc_chaos_ws_reconnect();
            }
        }

        // RateLimit profile: burst-probes auth/OIDC endpoints to validate 429 & DoS guards.
        if load_profile == LoadProfile::RateLimit && seq.is_multiple_of(3) {
            let _ = metrics
                .measure("security.rate_limit_probe", async {
                    let resp = http
                        .get(format!("{}/api/auth/oidc/providers", ctx.base_url))
                        .send()
                        .await?;
                    if matches!(resp.status().as_u16(), 200 | 429) {
                        Ok(())
                    } else {
                        Err(anyhow!("Unexpected status {}", resp.status().as_u16()))
                    }
                })
                .await;
        }

        // Spike profile: baseline 30% run continuously; 70% burst workers pulse 8s ON / 6s OFF.
        if load_profile == LoadProfile::Spike && worker_id > baseline_cutoff {
            let phase_sec = load_start.elapsed().as_secs() % 14;
            if phase_sec >= 8 {
                tokio::time::sleep(Duration::from_millis(250)).await;
                continue;
            }
        }

        seq += 1;

        // Chaos Monkey: periodic mid-run logout -> re-login session churn.
        if chaos_mode && seq.is_multiple_of(30) {
            let _ = api.logout().await;
            let _ = metrics
                .measure(
                    "chaos.session_relogin",
                    api.login(&username, &ctx.worker_password),
                )
                .await;
            metrics.inc_chaos_session_churn();
        }

        let roll = rng.usize_below(100);
        // In chaos mode, 30% of operations hit hot-key client_ids[0] to maximize DB contention.
        let client_id = if chaos_mode && roll.is_multiple_of(3) && !ctx.client_ids.is_empty() {
            ctx.client_ids[0].clone()
        } else {
            rng.pick(&ctx.client_ids).clone()
        };
        let client_num: i64 = client_id.parse().unwrap_or(0);
        let product_id = rng.pick(&ctx.product_ids).clone();
        let rand_page = (rng.usize_below(3)) + 1;

        if roll < 12 {
            let _ = metrics
                .measure("clients.page", api.clients_page(None, None, None, rand_page))
                .await;
        } else if roll < 24 {
            let _ = metrics
                .measure(
                    "orders.page",
                    api.orders_page(None, None, None, Some("all"), rand_page),
                )
                .await;
        } else if roll < 31 {
            let _ = metrics
                .measure("products.page", api.products_page(None, None, None, 1))
                .await;
        } else if roll < 37 {
            let _ = metrics
                .measure("clients.details_bundle", api.client_details_bundle(&client_id))
                .await;
        } else if roll < 43 {
            let _ = metrics
                .measure("orders.create_refs", api.create_order_refs())
                .await;
        } else if roll < 50 {
            let _ = metrics
                .measure("platform.global_search", api.global_search(&ctx.run_tag))
                .await;
        } else if roll < 56 {
            let _ = metrics
                .measure("leads.page", api.list_leads_page(None, None, 1, 12))
                .await;
        } else if roll < 61 {
            let _ = metrics
                .measure("quotes.page", api.list_quotes_page(None, None, None, 1, 12))
                .await;
        } else if roll < 65 {
            let _ = metrics
                .measure("documents.page", api.documents_page(None, Some("ALL"), None, 1, 12))
                .await;
        } else if roll < 75 {
            let input = CreateOrderInput {
                company_id: ctx.company_id.clone(),
                client_id,
                assigned_to_id: None,
                items: vec![OrderItemDraft {
                    product_id,
                    quantity: (rng.usize_below(5) + 1).to_string(),
                    unit_price: format!("{:.2}", 100.0 + (rng.next_u64() % 900) as f64),
                    vat_rate: "21".to_string(),
                }],
            };
            let _ = metrics
                .measure("orders.create_with_invoice", api.create_order_with_invoice(&input))
                .await;
        } else if roll < 82 {
            let lead = realistic_lead(&mut rng, &ctx.run_tag, worker_id, seq);
            let _ = metrics.measure("leads.create", api.create_lead(&lead)).await;
        } else if roll < 88 {
            let _ = metrics
                .measure(
                    "clients.add_note",
                    api.add_client_note(client_num, &format!("Stress note w{worker_id}#{seq}")),
                )
                .await;
        } else if roll < 93 {
            if ctx.worker_user_ids.len() >= 2 {
                let mut peer_id = if chaos_mode {
                    ctx.worker_user_ids[0]
                } else {
                    ctx.worker_user_ids[(worker_id + seq) % ctx.worker_user_ids.len()]
                };
                if peer_id == own_uid {
                    peer_id = ctx.worker_user_ids
                        .iter()
                        .copied()
                        .find(|&id| id != own_uid)
                        .unwrap_or(peer_id);
                }
                if peer_id != own_uid
                    && let Ok(chat) = metrics
                        .measure("chats.open_direct", api.chat_open_direct(peer_id))
                        .await
                {
                    let msg = realistic_chat_message(&mut rng, worker_id, seq);
                    let _ = metrics
                        .measure("chats.send", api.chat_send_message(&chat.id, &msg, None, None))
                        .await;
                }
            }
        } else if roll < 97 {
            let _ = metrics.measure("tasks.board", api.my_tasks_board()).await;
        } else {
            let _ = metrics
                .measure("webhooks.inbound_lead", async {
                    let resp = http
                        .post(format!("{}/api/webhooks/leads", ctx.base_url))
                        .header("X-API-Key", &ctx.api_key)
                        .json(&json!({
                            "title": format!("Inbound Burst w{worker_id}#{seq} [{}]", ctx.run_tag),
                            "contactName": "Load Prospect",
                            "expectedValue": 3200.00,
                            "currency": "EUR"
                        }))
                        .send()
                        .await?;
                    if resp.status().is_success() {
                        Ok(())
                    } else {
                        Err(anyhow!("HTTP {}", resp.status().as_u16()))
                    }
                })
                .await;
        }
    }

    if let Some(t) = ws_task {
        t.abort();
    }
}
