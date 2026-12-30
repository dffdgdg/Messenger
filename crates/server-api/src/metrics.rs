//! Lock-free, zero-dependency Prometheus metrics exposition (`text/plain; version=0.0.4`).

use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;

use crate::state::AppState;

/// Standard HTTP latency buckets in seconds (Prometheus exposition format).
const DURATION_BUCKETS_SECS: &[f64] = &[0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0];
const DURATION_BUCKETS_MICROS: &[u64] = &[
    5_000, 10_000, 25_000, 50_000, 100_000, 250_000, 500_000, 1_000_000, 2_500_000, 5_000_000,
];

#[derive(Debug)]
struct Inner {
    started_at: Instant,
    ws_active: AtomicI64,
    ws_total: AtomicU64,
    http_2xx: AtomicU64,
    http_3xx: AtomicU64,
    http_4xx: AtomicU64,
    http_5xx: AtomicU64,
    http_other: AtomicU64,
    http_duration_count: AtomicU64,
    http_duration_sum_micros: AtomicU64,
    http_duration_buckets: [AtomicU64; 10],
}

impl Default for Inner {
    fn default() -> Self {
        Self {
            started_at: Instant::now(),
            ws_active: AtomicI64::new(0),
            ws_total: AtomicU64::new(0),
            http_2xx: AtomicU64::new(0),
            http_3xx: AtomicU64::new(0),
            http_4xx: AtomicU64::new(0),
            http_5xx: AtomicU64::new(0),
            http_other: AtomicU64::new(0),
            http_duration_count: AtomicU64::new(0),
            http_duration_sum_micros: AtomicU64::new(0),
            http_duration_buckets: std::array::from_fn(|_| AtomicU64::new(0)),
        }
    }
}

/// Shared process-wide metrics collector wired into `AppState`.
#[derive(Debug, Clone, Default)]
pub struct ServerMetrics {
    inner: Arc<Inner>,
}

/// RAII guard guaranteeing `messenger_ws_active_connections` is decremented on every exit path.
#[derive(Debug)]
pub struct WsConnGuard {
    metrics: ServerMetrics,
}

impl Drop for WsConnGuard {
    fn drop(&mut self) {
        self.metrics.inner.ws_active.fetch_sub(1, Ordering::Relaxed);
    }
}

impl ServerMetrics {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks a newly subscribed WebSocket connection active until the returned guard drops.
    #[must_use]
    pub fn track_ws_connection(&self) -> WsConnGuard {
        self.inner.ws_active.fetch_add(1, Ordering::Relaxed);
        self.inner.ws_total.fetch_add(1, Ordering::Relaxed);
        WsConnGuard {
            metrics: self.clone(),
        }
    }

    pub fn record_http_request(&self, status_code: u16, elapsed: Duration) {
        match status_code {
            200..=299 => self.inner.http_2xx.fetch_add(1, Ordering::Relaxed),
            300..=399 => self.inner.http_3xx.fetch_add(1, Ordering::Relaxed),
            400..=499 => self.inner.http_4xx.fetch_add(1, Ordering::Relaxed),
            500..=599 => self.inner.http_5xx.fetch_add(1, Ordering::Relaxed),
            _ => self.inner.http_other.fetch_add(1, Ordering::Relaxed),
        };

        let micros = u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX);
        self.inner
            .http_duration_count
            .fetch_add(1, Ordering::Relaxed);
        self.inner
            .http_duration_sum_micros
            .fetch_add(micros, Ordering::Relaxed);
        for (idx, &bound) in DURATION_BUCKETS_MICROS.iter().enumerate() {
            if micros <= bound {
                self.inner.http_duration_buckets[idx].fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    fn write_http_metrics(&self, out: &mut String) {
        let c2 = self.inner.http_2xx.load(Ordering::Relaxed);
        let c3 = self.inner.http_3xx.load(Ordering::Relaxed);
        let c4 = self.inner.http_4xx.load(Ordering::Relaxed);
        let c5 = self.inner.http_5xx.load(Ordering::Relaxed);
        let c_other = self.inner.http_other.load(Ordering::Relaxed);
        let errors_total = c4.saturating_add(c5);
        let dur_count = self.inner.http_duration_count.load(Ordering::Relaxed);
        #[expect(
            clippy::cast_precision_loss,
            reason = "Prometheus histogram _sum is defined as IEEE-754 float seconds"
        )]
        let dur_sum = self.inner.http_duration_sum_micros.load(Ordering::Relaxed) as f64 / 1e6;

        let _ = writeln!(
            out,
            "# HELP messenger_http_requests_total Total HTTP requests by status class.\n\
             # TYPE messenger_http_requests_total counter\n\
             messenger_http_requests_total{{status_class=\"2xx\"}} {c2}\n\
             messenger_http_requests_total{{status_class=\"3xx\"}} {c3}\n\
             messenger_http_requests_total{{status_class=\"4xx\"}} {c4}\n\
             messenger_http_requests_total{{status_class=\"5xx\"}} {c5}\n\
             messenger_http_requests_total{{status_class=\"other\"}} {c_other}\n\
             # HELP messenger_http_errors_total Total HTTP 4xx and 5xx responses.\n\
             # TYPE messenger_http_errors_total counter\n\
             messenger_http_errors_total {errors_total}\n\
             # HELP messenger_http_request_duration_seconds HTTP request latency in seconds.\n\
             # TYPE messenger_http_request_duration_seconds histogram"
        );
        for (idx, bound) in DURATION_BUCKETS_SECS.iter().enumerate() {
            let count = self.inner.http_duration_buckets[idx].load(Ordering::Relaxed);
            let _ = writeln!(
                out,
                "messenger_http_request_duration_seconds_bucket{{le=\"{bound}\"}} {count}"
            );
        }
        let _ = writeln!(
            out,
            "messenger_http_request_duration_seconds_bucket{{le=\"+Inf\"}} {dur_count}\n\
             messenger_http_request_duration_seconds_sum {dur_sum:.6}\n\
             messenger_http_request_duration_seconds_count {dur_count}"
        );
    }

    #[must_use]
    pub fn render_prometheus(
        &self,
        active_calls: Option<i64>,
        audio_rooms: usize,
        audio_peers: usize,
    ) -> String {
        let mut out = String::with_capacity(1600);
        let uptime = self.inner.started_at.elapsed().as_secs_f64();
        let ws_active = self.inner.ws_active.load(Ordering::Relaxed).max(0);
        let ws_total = self.inner.ws_total.load(Ordering::Relaxed);

        let _ = writeln!(
            out,
            "# HELP messenger_process_uptime_seconds Server process uptime in seconds.\n\
             # TYPE messenger_process_uptime_seconds gauge\n\
             messenger_process_uptime_seconds {uptime:.3}\n\
             # HELP messenger_ws_active_connections Currently open /ws/v1 connections.\n\
             # TYPE messenger_ws_active_connections gauge\n\
             messenger_ws_active_connections {ws_active}\n\
             # HELP messenger_ws_connections_total Total accepted /ws/v1 connections.\n\
             # TYPE messenger_ws_connections_total counter\n\
             messenger_ws_connections_total {ws_total}"
        );
        if let Some(calls) = active_calls {
            let _ = writeln!(
                out,
                "# HELP messenger_calls_active_total Active calls recorded in call_history.\n\
                 # TYPE messenger_calls_active_total gauge\n\
                 messenger_calls_active_total {}",
                calls.max(0)
            );
        }
        let _ = writeln!(
            out,
            "# HELP messenger_calls_audio_rooms Active in-process call audio relay rooms.\n\
             # TYPE messenger_calls_audio_rooms gauge\n\
             messenger_calls_audio_rooms {audio_rooms}\n\
             # HELP messenger_calls_audio_peers Connected call audio relay WebSocket peers.\n\
             # TYPE messenger_calls_audio_peers gauge\n\
             messenger_calls_audio_peers {audio_peers}"
        );
        self.write_http_metrics(&mut out);
        out
    }
}

/// Axum middleware recording request status classes and latency (excluding WS upgrades & probes).
pub async fn http_metrics_middleware(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    let skip =
        path.starts_with("/ws/") || path == "/metrics" || path == "/health" || path == "/readyz";
    if skip {
        return next.run(req).await;
    }

    let start = Instant::now();
    let response = next.run(req).await;
    state
        .metrics
        .record_http_request(response.status().as_u16(), start.elapsed());
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_prometheus_counters_gauges_and_histogram() {
        let metrics = ServerMetrics::new();
        {
            let _guard = metrics.track_ws_connection();
            metrics.record_http_request(200, Duration::from_millis(12));
            metrics.record_http_request(404, Duration::from_millis(30));
            metrics.record_http_request(500, Duration::from_millis(120));
            let text = metrics.render_prometheus(Some(2), 1, 3);
            assert!(text.contains("messenger_ws_active_connections 1\n"));
            assert!(text.contains("messenger_ws_connections_total 1\n"));
            assert!(text.contains("messenger_calls_active_total 2\n"));
            assert!(text.contains("messenger_calls_audio_rooms 1\n"));
            assert!(text.contains("messenger_calls_audio_peers 3\n"));
            assert!(text.contains("messenger_http_requests_total{status_class=\"2xx\"} 1\n"));
            assert!(text.contains("messenger_http_requests_total{status_class=\"4xx\"} 1\n"));
            assert!(text.contains("messenger_http_requests_total{status_class=\"5xx\"} 1\n"));
            assert!(text.contains("messenger_http_errors_total 2\n"));
            assert!(text.contains("messenger_http_request_duration_seconds_count 3\n"));
        }
        let after_drop = metrics.render_prometheus(None, 0, 0);
        assert!(after_drop.contains("messenger_ws_active_connections 0\n"));
        assert!(!after_drop.contains("messenger_calls_active_total"));
    }
}
