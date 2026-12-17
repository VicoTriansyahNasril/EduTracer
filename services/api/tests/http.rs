use std::time::Duration;

use api::config::Config;
use api::state::AppState;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;

const TEST_PRIVATE_KEY: &str = include_str!("fixtures/jwt-test-private.pem");
const TEST_PUBLIC_KEY: &str = include_str!("fixtures/jwt-test-public.pem");

/// State pointing at unreachable dependencies (port 1), so no services are needed.
fn offline_app() -> axum::Router {
    let config = Config::with_defaults(
        "postgres://nobody:nothing@127.0.0.1:1/none".into(),
        "redis://127.0.0.1:1".into(),
        TEST_PRIVATE_KEY.into(),
        TEST_PUBLIC_KEY.into(),
    );
    let db = PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(300))
        .connect_lazy(&config.database_url)
        .unwrap();
    let redis = redis::Client::open(config.redis_url.as_str()).unwrap();
    api::app(AppState { db, redis }, &config)
}

async fn get(
    app: axum::Router,
    uri: &str,
) -> (StatusCode, axum::http::HeaderMap, serde_json::Value) {
    let res = app
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, headers, json)
}

#[tokio::test]
async fn health_is_ok_without_dependencies() {
    let (status, headers, body) = get(offline_app(), "/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert!(headers.contains_key("x-request-id"));
}

#[tokio::test]
async fn ready_reports_unavailable_dependencies() {
    let (status, _, body) = get(offline_app(), "/ready").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["database"], "down");
    assert_eq!(body["redis"], "down");
}

#[tokio::test]
async fn unknown_routes_return_problem_json() {
    let (status, headers, body) = get(offline_app(), "/nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(headers["content-type"], "application/problem+json");
    assert_eq!(body["status"], 404);
}

#[tokio::test]
async fn v1_root_describes_the_api() {
    let (status, _, body) = get(offline_app(), "/v1").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["name"], "edutracer-api");
}

/// Runs only when TEST_DATABASE_URL and TEST_REDIS_URL are set (CI, `just test`).
#[tokio::test]
async fn ready_is_ok_with_real_dependencies() {
    let (Ok(db_url), Ok(redis_url)) = (
        std::env::var("TEST_DATABASE_URL"),
        std::env::var("TEST_REDIS_URL"),
    ) else {
        eprintln!("skipped: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return;
    };
    let config = Config::with_defaults(
        db_url,
        redis_url,
        TEST_PRIVATE_KEY.into(),
        TEST_PUBLIC_KEY.into(),
    );
    let db = PgPoolOptions::new()
        .connect_lazy(&config.database_url)
        .unwrap();
    let redis = redis::Client::open(config.redis_url.as_str()).unwrap();
    let app = api::app(AppState { db, redis }, &config);

    let (status, _, body) = get(app, "/ready").await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[test]
fn committed_openapi_contract_is_up_to_date() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../contracts/openapi.json");
    let committed = std::fs::read_to_string(path).unwrap_or_default();
    assert_eq!(
        committed.trim_end(),
        api::openapi::openapi_json().trim_end(),
        "contracts/openapi.json is stale: run `just gen-api`"
    );
}
