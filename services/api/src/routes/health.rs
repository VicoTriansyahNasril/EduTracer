use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Serialize;
use utoipa::ToSchema;

use crate::state::AppState;

const CHECK_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Serialize, ToSchema)]
pub struct Health {
    pub status: &'static str,
    pub version: &'static str,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Readiness {
    pub status: &'static str,
    pub database: &'static str,
    pub redis: &'static str,
}

/// Liveness: the process is up. Does not touch dependencies.
#[utoipa::path(get, path = "/health", tag = "system",
    responses((status = 200, description = "Process is alive", body = Health)))]
pub async fn health() -> Json<Health> {
    Json(Health {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
    })
}

/// Readiness: database and Redis are reachable.
#[utoipa::path(get, path = "/ready", tag = "system",
    responses(
        (status = 200, description = "All dependencies reachable", body = Readiness),
        (status = 503, description = "A dependency is unreachable", body = Readiness)
    ))]
pub async fn ready(State(state): State<AppState>) -> (StatusCode, Json<Readiness>) {
    let (db_ok, redis_ok) = tokio::join!(check_db(&state), check_redis(&state));
    let all_ok = db_ok && redis_ok;
    let body = Readiness {
        status: if all_ok { "ok" } else { "unavailable" },
        database: if db_ok { "ok" } else { "down" },
        redis: if redis_ok { "ok" } else { "down" },
    };
    let code = if all_ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (code, Json(body))
}

async fn check_db(state: &AppState) -> bool {
    let query = sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(&state.db);
    matches!(tokio::time::timeout(CHECK_TIMEOUT, query).await, Ok(Ok(1)))
}

async fn check_redis(state: &AppState) -> bool {
    let ping = async {
        let mut conn = state.redis.get_multiplexed_async_connection().await?;
        redis::cmd("PING").query_async::<String>(&mut conn).await
    };
    matches!(tokio::time::timeout(CHECK_TIMEOUT, ping).await, Ok(Ok(ref s)) if s == "PONG")
}
