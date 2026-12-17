//! Security headers, body limit, write limiter and `/metrics`.

mod common;

use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use common::TestEnv;
use domain::SchoolRole;
use http_body_util::BodyExt;
use serde_json::json;
use tower::ServiceExt;
use uuid::Uuid;

fn token(env: &TestEnv, user: Uuid, school: Uuid, roles: Vec<SchoolRole>) -> String {
    env.state
        .jwt
        .issue(user, Some(school), roles, Duration::from_secs(300))
        .unwrap()
}

/// `(status, headers, body text)` of a raw request.
async fn raw(
    env: &TestEnv,
    method: Method,
    uri: &str,
    auth: Option<&str>,
    body: Option<String>,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(a) = auth {
        req = req.header("authorization", a);
    }
    let req = match body {
        Some(b) => req
            .header("content-type", "application/json")
            .body(Body::from(b)),
        None => req.body(Body::empty()),
    }
    .unwrap();
    let res = env.app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        headers,
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

#[tokio::test]
async fn every_response_carries_security_headers() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    for (uri, no_store) in [("/health", false), ("/v1", true), ("/v1/tidak-ada", true)] {
        let (_, headers, _) = raw(&env, Method::GET, uri, None, None).await;
        assert_eq!(headers["x-content-type-options"], "nosniff", "{uri}");
        assert_eq!(headers["x-frame-options"], "DENY", "{uri}");
        assert_eq!(headers["referrer-policy"], "no-referrer", "{uri}");
        assert_eq!(
            headers.get("cache-control").map(|v| v.to_str().unwrap()),
            no_store.then_some("no-store"),
            "{uri}"
        );
    }
}

#[tokio::test]
async fn json_bodies_over_64_kib_are_rejected() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let body = |len: usize| {
        let skeleton = json!({"email": "", "password": "x"}).to_string();
        json!({"email": "a".repeat(len - skeleton.len()), "password": "x"}).to_string()
    };
    let (status, headers, text) = raw(
        &env,
        Method::POST,
        "/v1/auth/login",
        None,
        Some(body(64 * 1024 + 1)),
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{text}");
    assert_eq!(headers["content-type"], "application/problem+json");
    assert!(text.contains("payload-too-large"), "{text}");

    let (status, _, _) = raw(
        &env,
        Method::POST,
        "/v1/auth/login",
        None,
        Some(body(64 * 1024)),
    )
    .await;
    assert_ne!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn upload_tickets_are_limited_per_user() {
    let Some(env) = TestEnv::with_config(|c| {
        c.storage = Some(api::storage::S3Config {
            endpoint: "http://s3.test:9000".into(),
            region: "us-east-1".into(),
            bucket: "edutracer-test".into(),
            access_key: "change-me".into(),
            secret_key: "change-me-too".into(),
        });
        c.write_limits.uploads = 3;
    })
    .await
    else {
        return;
    };
    let school = env.seed_school("SMA Batas").await;
    let mut tokens = Vec::new();
    for name in ["Rina", "Budi"] {
        let (id, _) = env.seed_user(name, true).await;
        env.add_membership(school, id, "teacher", "active").await;
        tokens.push(token(&env, id, school, vec![SchoolRole::Teacher]));
    }
    let ticket = |tok: String| {
        let env = &env;
        async move {
            env.request(
                Method::POST,
                "/v1/uploads",
                Some(&tok),
                Some(json!({"purpose": "assignment", "filename": "soal.pdf",
                            "content_type": "application/pdf", "size_bytes": 100})),
            )
            .await
        }
    };
    for _ in 0..3 {
        let (status, _, body) = ticket(tokens[0].clone()).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let (status, headers, body) = ticket(tokens[0].clone()).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert_eq!(
        body["type"],
        format!("{}too-many-requests", api::error::PROBLEM_BASE)
    );
    let retry: u64 = headers["retry-after"].to_str().unwrap().parse().unwrap();
    assert!((1..=600).contains(&retry), "{retry}");

    // Other users and reads are not affected.
    assert_eq!(ticket(tokens[1].clone()).await.0, StatusCode::CREATED);
    assert_eq!(
        env.request(Method::GET, "/v1/me", Some(&tokens[0]), None)
            .await
            .0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn metrics_are_hidden_without_a_token_and_use_route_templates() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    assert_eq!(
        raw(&env, Method::GET, "/metrics", None, None).await.0,
        StatusCode::NOT_FOUND
    );

    let Some(env) =
        TestEnv::with_config(|c| c.metrics_token = Some("change-me-metrics".into())).await
    else {
        return;
    };
    let id = Uuid::now_v7();
    raw(
        &env,
        Method::GET,
        &format!("/v1/assignments/{id}"),
        None,
        None,
    )
    .await;
    raw(&env, Method::GET, "/v1/tidak-ada", None, None).await;
    for auth in [None, Some("Bearer salah")] {
        assert_eq!(
            raw(&env, Method::GET, "/metrics", auth, None).await.0,
            StatusCode::UNAUTHORIZED
        );
    }
    let (status, headers, text) = raw(
        &env,
        Method::GET,
        "/metrics",
        Some("Bearer change-me-metrics"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/plain")
    );
    assert!(
        text.contains(
            r#"edutracer_http_requests_total{method="GET",route="/v1/assignments/{id}",status="401"} 1"#
        ),
        "{text}"
    );
    assert!(
        text.contains(r#"route="unmatched""#),
        "unknown paths are grouped: {text}"
    );
    assert!(text.contains("edutracer_http_request_duration_seconds_bucket"));
    assert!(!text.contains(&id.to_string()), "no ids in labels");
    assert!(!text.contains("tidak-ada"));
}
