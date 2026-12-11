//! Concurrent latency histogram and throughput metrics collector for `corevia-stress`.

use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Aggregated statistics for a single named operation (e.g. `orders.create_with_invoice`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationReport {
    pub operation: String,
    pub total: u64,
    pub ok: u64,
    pub errors: u64,
    pub error_rate_pct: f64,
    pub min_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
    pub sample_error: Option<String>,
}

/// Complete stress test report serialized to stdout and optionally written to JSON.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StressReport {
    pub target_url: String,
    pub run_tag: String,
    pub load_profile: String,
    pub chaos_mode: bool,
    pub workers: usize,
    pub duration_secs: f64,
    pub total_requests: u64,
    pub total_errors: u64,
    pub error_rate_pct: f64,
    pub requests_per_sec: f64,
    pub ws_events_received: u64,
    pub webhook_callbacks_received: u64,
    pub chaos_aborted_clients: u64,
    pub chaos_session_churns: u64,
    pub chaos_ws_reconnects: u64,
    pub chaos_webhook_503s: u64,
    pub smoke_checks_passed: usize,
    pub smoke_checks_failed: usize,
    pub dlq_messages_after_run: i64,
    pub outbox_pending_after_run: i64,
    pub outbox_failed_after_run: i64,
    pub operations: Vec<OperationReport>,
}

#[derive(Default)]
struct OpBucket {
    ok: u64,
    errors: u64,
    latencies_ms: Vec<f64>,
    sample_error: Option<String>,
}

/// Thread-safe collector shared across all concurrent stress workers.
#[derive(Clone, Default)]
pub struct MetricsCollector {
    buckets: Arc<Mutex<BTreeMap<String, OpBucket>>>,
    ws_events: Arc<AtomicU64>,
    webhook_callbacks: Arc<AtomicU64>,
    chaos_aborted_clients: Arc<AtomicU64>,
    chaos_session_churns: Arc<AtomicU64>,
    chaos_ws_reconnects: Arc<AtomicU64>,
    chaos_webhook_503s: Arc<AtomicU64>,
}

impl MetricsCollector {
    pub fn new() -> Self {
        Self::default()
    }

    /// Executes an async operation, recording its latency and success/error outcome under `op_name`.
    pub async fn measure<T, E, Fut>(&self, op_name: &str, fut: Fut) -> Result<T, E>
    where
        E: std::fmt::Display,
        Fut: Future<Output = Result<T, E>>,
    {
        let start = Instant::now();
        let res = fut.await;
        let elapsed = start.elapsed();
        match &res {
            Ok(_) => self.record_ok(op_name, elapsed),
            Err(err) => self.record_err(op_name, elapsed, &err.to_string()),
        }
        res
    }

    fn record(&self, op_name: &str, elapsed: Duration, error: Option<&str>) {
        let ms = elapsed.as_secs_f64() * 1000.0;
        let mut guard = self.buckets.lock().expect("metrics mutex poisoned");
        let b = guard.entry(op_name.to_string()).or_default();
        b.latencies_ms.push(ms);
        match error {
            None => b.ok += 1,
            Some(err) => {
                b.errors += 1;
                if b.sample_error.is_none() {
                    b.sample_error = Some(err.chars().take(180).collect());
                }
            }
        }
    }

    pub fn record_ok(&self, op_name: &str, elapsed: Duration) {
        self.record(op_name, elapsed, None);
    }

    pub fn record_err(&self, op_name: &str, elapsed: Duration, error: &str) {
        self.record(op_name, elapsed, Some(error));
    }

    pub fn inc_ws_event(&self) {
        self.ws_events.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_webhook_callback(&self) {
        self.webhook_callbacks.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_chaos_aborted_client(&self) {
        self.chaos_aborted_clients.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_chaos_session_churn(&self) {
        self.chaos_session_churns.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_chaos_ws_reconnect(&self) {
        self.chaos_ws_reconnects.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_chaos_webhook_503(&self) {
        self.chaos_webhook_503s.fetch_add(1, Ordering::Relaxed);
    }

    pub fn ws_events(&self) -> u64 {
        self.ws_events.load(Ordering::Relaxed)
    }

    pub fn webhook_callbacks(&self) -> u64 {
        self.webhook_callbacks.load(Ordering::Relaxed)
    }

    pub fn chaos_aborted_clients(&self) -> u64 {
        self.chaos_aborted_clients.load(Ordering::Relaxed)
    }

    pub fn chaos_session_churns(&self) -> u64 {
        self.chaos_session_churns.load(Ordering::Relaxed)
    }

    pub fn chaos_ws_reconnects(&self) -> u64 {
        self.chaos_ws_reconnects.load(Ordering::Relaxed)
    }

    pub fn chaos_webhook_503s(&self) -> u64 {
        self.chaos_webhook_503s.load(Ordering::Relaxed)
    }

    pub fn chaos_total(&self) -> u64 {
        self.chaos_aborted_clients()
            + self.chaos_session_churns()
            + self.chaos_ws_reconnects()
            + self.chaos_webhook_503s()
    }

    /// Snapshots all collected operation buckets with computed latency percentiles.
    pub fn summarize(&self) -> (u64, u64, Vec<OperationReport>) {
        let guard = self.buckets.lock().expect("metrics mutex poisoned");
        let mut total_reqs = 0u64;
        let mut total_errs = 0u64;
        let mut reports = Vec::with_capacity(guard.len());

        for (op, bucket) in guard.iter() {
            let total = bucket.ok + bucket.errors;
            total_reqs += total;
            total_errs += bucket.errors;
            let mut sorted = bucket.latencies_ms.clone();
            sorted.sort_by(|a, b| a.total_cmp(b));

            let min_ms = sorted.first().copied().unwrap_or(0.0);
            let max_ms = sorted.last().copied().unwrap_or(0.0);
            let p50_ms = percentile(&sorted, 50.0);
            let p95_ms = percentile(&sorted, 95.0);
            let p99_ms = percentile(&sorted, 99.0);
            let error_rate_pct = if total == 0 {
                0.0
            } else {
                (bucket.errors as f64 / total as f64) * 100.0
            };

            reports.push(OperationReport {
                operation: op.clone(),
                total,
                ok: bucket.ok,
                errors: bucket.errors,
                error_rate_pct,
                min_ms,
                p50_ms,
                p95_ms,
                p99_ms,
                max_ms,
                sample_error: bucket.sample_error.clone(),
            });
        }

        (total_reqs, total_errs, reports)
    }
}

/// Computes the nearest-rank percentile `p` (`0.0..=100.0`) from a pre-sorted slice.
pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = ((p / 100.0) * (sorted.len() as f64)).ceil() as usize;
    let idx = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[idx]
}

/// Prints a formatted ASCII summary table of `report` to stdout.
#[allow(dead_code)]
pub fn print_report(report: &StressReport) {
    println!("\n==========================================================================================");
    println!("  COREVIA STRESS TEST REPORT  [{}]", report.run_tag);
    println!("==========================================================================================");
    println!("  Target URL        : {}", report.target_url);
    println!("  Concurrent Workers: {}", report.workers);
    println!("  Load Duration     : {:.2} s", report.duration_secs);
    println!(
        "  Total Requests    : {}  ({:.1} req/s)",
        report.total_requests, report.requests_per_sec
    );
    println!(
        "  Errors            : {}  ({:.2}%)",
        report.total_errors, report.error_rate_pct
    );
    println!(
        "  E2E Smoke Checks  : {} passed, {} failed",
        report.smoke_checks_passed, report.smoke_checks_failed
    );
    println!("  WebSocket Events  : {}", report.ws_events_received);
    println!("  Webhook Callbacks : {}", report.webhook_callbacks_received);
    println!(
        "  RabbitMQ Post-Run : outbox_pending={}, outbox_failed={}, dlq_messages={}",
        report.outbox_pending_after_run,
        report.outbox_failed_after_run,
        report.dlq_messages_after_run
    );
    println!("------------------------------------------------------------------------------------------");
    println!(
        "  {:<32} {:>6} {:>6} {:>7} {:>8} {:>8} {:>8} {:>8}",
        "OPERATION", "TOTAL", "ERR", "ERR%", "p50 ms", "p95 ms", "p99 ms", "MAX ms"
    );
    println!("------------------------------------------------------------------------------------------");
    for op in &report.operations {
        println!(
            "  {:<32} {:>6} {:>6} {:>6.1}% {:>8.1} {:>8.1} {:>8.1} {:>8.1}",
            op.operation,
            op.total,
            op.errors,
            op.error_rate_pct,
            op.p50_ms,
            op.p95_ms,
            op.p99_ms,
            op.max_ms
        );
        if let Some(err) = &op.sample_error {
            println!("      └─ sample error: {err}");
        }
    }
    println!("==========================================================================================\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_percentiles_and_error_rates() {
        let collector = MetricsCollector::new();
        for ms in [10u64, 20, 30, 40, 50, 60, 70, 80, 90, 100] {
            collector.record_ok("clients.list", Duration::from_millis(ms));
        }
        collector.record_err("clients.list", Duration::from_millis(250), "timeout");

        let (total, errs, reports) = collector.summarize();
        assert_eq!(total, 11);
        assert_eq!(errs, 1);
        assert_eq!(reports.len(), 1);
        let r = &reports[0];
        assert_eq!(r.ok, 10);
        assert_eq!(r.errors, 1);
        assert!(r.p50_ms >= 50.0 && r.p50_ms <= 60.0);
        assert!(r.p95_ms >= 100.0);
        assert_eq!(r.sample_error.as_deref(), Some("timeout"));
    }
}
