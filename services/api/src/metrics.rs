//! Request metrics in the Prometheus text format, kept in memory per process.
//!
//! Labels use the matched route template (`/v1/assignments/{id}`), never the
//! raw path, so ids do not reach the metrics store; unknown paths are
//! grouped as `unmatched`. `GET /metrics` needs `METRICS_TOKEN` as a bearer
//! token and is hidden (404) when it is not configured.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Mutex;
use std::time::Instant;

use axum::extract::{MatchedPath, Request, State};
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{HeaderMap, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};

use crate::error::ApiError;
use crate::state::AppState;

/// Histogram buckets in seconds.
const BUCKETS: [f64; 10] = [0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0];

#[derive(Default)]
struct Series {
    count: u64,
    sum: f64,
    /// Cumulative counts per bucket of [`BUCKETS`].
    buckets: [u64; BUCKETS.len()],
}

/// `(method, route, status)` → counters.
#[derive(Default)]
pub struct Metrics {
    series: Mutex<BTreeMap<(String, String, u16), Series>>,
}

impl Metrics {
    pub fn observe(&self, method: &Method, route: &str, status: u16, seconds: f64) {
        let mut series = self.series.lock().unwrap_or_else(|p| p.into_inner());
        let s = series
            .entry((method.as_str().to_owned(), route.to_owned(), status))
            .or_default();
        s.count += 1;
        s.sum += seconds;
        for (i, le) in BUCKETS.iter().enumerate() {
            if seconds <= *le {
                s.buckets[i] += 1;
            }
        }
    }

    /// Prometheus text exposition (format 0.0.4).
    pub fn render(&self, pool: Option<(u32, usize)>) -> String {
        let series = self.series.lock().unwrap_or_else(|p| p.into_inner());
        let mut out = String::new();
        out.push_str(
            "# HELP edutracer_http_requests_total HTTP requests by route template and status.\n",
        );
        out.push_str("# TYPE edutracer_http_requests_total counter\n");
        for ((method, route, status), s) in series.iter() {
            let _ = writeln!(
                out,
                "edutracer_http_requests_total{{method=\"{method}\",route=\"{route}\",status=\"{status}\"}} {}",
                s.count
            );
        }
        out.push_str("# HELP edutracer_http_request_duration_seconds Request latency.\n");
        out.push_str("# TYPE edutracer_http_request_duration_seconds histogram\n");
        // Latency is aggregated over statuses.
        let mut by_route: BTreeMap<(&str, &str), Series> = BTreeMap::new();
        for ((method, route, _), s) in series.iter() {
            let agg = by_route.entry((method, route)).or_default();
            agg.count += s.count;
            agg.sum += s.sum;
            for (a, b) in agg.buckets.iter_mut().zip(s.buckets) {
                *a += b;
            }
        }
        for ((method, route), s) in &by_route {
            let labels = format!("method=\"{method}\",route=\"{route}\"");
            for (le, n) in BUCKETS.iter().zip(s.buckets) {
                let _ = writeln!(
                    out,
                    "edutracer_http_request_duration_seconds_bucket{{{labels},le=\"{le}\"}} {n}"
                );
            }
            let _ = writeln!(
                out,
                "edutracer_http_request_duration_seconds_bucket{{{labels},le=\"+Inf\"}} {}",
                s.count
            );
            let _ = writeln!(
                out,
                "edutracer_http_request_duration_seconds_sum{{{labels}}} {}",
                s.sum
            );
            let _ = writeln!(
                out,
                "edutracer_http_request_duration_seconds_count{{{labels}}} {}",
                s.count
            );
        }
        if let Some((size, idle)) = pool {
            out.push_str("# HELP edutracer_db_pool_connections Database pool connections.\n");
            out.push_str("# TYPE edutracer_db_pool_connections gauge\n");
            let _ = writeln!(
                out,
                "edutracer_db_pool_connections{{state=\"open\"}} {size}"
            );
            let _ = writeln!(
                out,
                "edutracer_db_pool_connections{{state=\"idle\"}} {idle}"
            );
        }
        out
    }
}

/// Middleware: records method, route template, status and latency.
pub async fn track(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "unmatched".to_owned(), |p| p.as_str().to_owned());
    let started = Instant::now();
    let res = next.run(req).await;
    state.metrics.observe(
        &method,
        &route,
        res.status().as_u16(),
        started.elapsed().as_secs_f64(),
    );
    res
}

/// `GET /metrics` (outside `/v1`, not in the OpenAPI document).
pub async fn handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(expected) = state.config.metrics_token.as_deref() else {
        return ApiError::NotFound.into_response();
    };
    let given = headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or_default();
    if !same_secret(given, expected) {
        return ApiError::Unauthorized("invalid-token").into_response();
    }
    let pool = Some((state.db.size(), state.db.num_idle()));
    (
        [(CONTENT_TYPE, "text/plain; version=0.0.4; charset=utf-8")],
        state.metrics.render(pool),
    )
        .into_response()
}

/// Constant-time comparison of the SHA-256 digests (length is not leaked).
fn same_secret(given: &str, expected: &str) -> bool {
    let (a, b) = (Sha256::digest(given), Sha256::digest(expected));
    a.iter()
        .zip(b.iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_counters_and_cumulative_buckets() {
        let m = Metrics::default();
        m.observe(&Method::GET, "/v1/x/{id}", 200, 0.02);
        m.observe(&Method::GET, "/v1/x/{id}", 404, 0.3);
        let text = m.render(None);
        assert!(text.contains(
            "edutracer_http_requests_total{method=\"GET\",route=\"/v1/x/{id}\",status=\"200\"} 1"
        ));
        assert!(text.contains(
            "edutracer_http_request_duration_seconds_bucket{method=\"GET\",route=\"/v1/x/{id}\",le=\"0.025\"} 1"
        ));
        assert!(text.contains(
            "edutracer_http_request_duration_seconds_bucket{method=\"GET\",route=\"/v1/x/{id}\",le=\"0.5\"} 2"
        ));
        assert!(text.contains(
            "edutracer_http_request_duration_seconds_count{method=\"GET\",route=\"/v1/x/{id}\"} 2"
        ));
    }

    #[test]
    fn secrets_compare_exactly() {
        assert!(same_secret("abc", "abc"));
        assert!(!same_secret("abd", "abc"));
        assert!(!same_secret("", "abc"));
    }
}
