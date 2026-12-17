//! Shared harness for database-backed integration tests.
//!
//! Needs three env vars (set by `just test-rust` and CI):
//! - `TEST_DATABASE_URL`      owner connection to a Laravel-migrated database (seeding)
//! - `TEST_API_DATABASE_URL`  same database as the restricted API role (RLS applies)
//! - `TEST_REDIS_URL`
//!
//! Tests share one database and run in parallel, so every seeded email and
//! slug carries a random suffix; nothing is truncated.
#![allow(dead_code)]

use std::net::SocketAddr;
use std::sync::OnceLock;

use api::config::Config;
use api::state::AppState;
use axum::Router;
use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

pub const PRIVATE_KEY: &str = include_str!("../fixtures/jwt-test-private.pem");
pub const PUBLIC_KEY: &str = include_str!("../fixtures/jwt-test-public.pem");
pub const PASSWORD: &str = "rahasia-123";

pub struct TestEnv {
    pub owner: PgPool,
    pub state: AppState,
    pub app: Router,
}

impl TestEnv {
    /// `None` (test should return early) when the env vars are not set.
    pub async fn new() -> Option<Self> {
        Self::with_config(|_| {}).await
    }

    pub async fn with_config(tweak: impl FnOnce(&mut Config)) -> Option<Self> {
        let (Ok(owner_url), Ok(api_url), Ok(redis_url)) = (
            std::env::var("TEST_DATABASE_URL"),
            std::env::var("TEST_API_DATABASE_URL"),
            std::env::var("TEST_REDIS_URL"),
        ) else {
            eprintln!(
                "skipped: TEST_DATABASE_URL / TEST_API_DATABASE_URL / TEST_REDIS_URL not set"
            );
            return None;
        };
        let mut config =
            Config::with_defaults(api_url, redis_url, PRIVATE_KEY.into(), PUBLIC_KEY.into());
        tweak(&mut config);
        let owner = PgPool::connect(&owner_url).await.expect("owner connection");
        let state = AppState::from_config(config).expect("state");
        let app = api::app(state.clone())
            .layer(MockConnectInfo(SocketAddr::from(([127, 0, 0, 1], 40_000))));
        Some(Self { owner, state, app })
    }

    pub async fn seed_school(&self, name: &str) -> Uuid {
        sqlx::query_scalar("INSERT INTO schools (name, slug) VALUES ($1, $2) RETURNING id")
            .bind(name)
            .bind(format!("{}-{}", slug(name), suffix()))
            .fetch_one(&self.owner)
            .await
            .expect("seed school")
    }

    /// Creates a user with [`PASSWORD`]; returns `(id, email)`.
    pub async fn seed_user(&self, name: &str, active: bool) -> (Uuid, String) {
        let email = format!("{}.{}@sekolah.test", slug(name), suffix());
        let id = sqlx::query_scalar(
            "INSERT INTO users (name, email, password, is_active) VALUES ($1, $2, $3, $4) RETURNING id",
        )
        .bind(name)
        .bind(&email)
        .bind(password_hash())
        .bind(active)
        .fetch_one(&self.owner)
        .await
        .expect("seed user");
        (id, email)
    }

    pub async fn add_membership(&self, school: Uuid, user: Uuid, role: &str, status: &str) {
        sqlx::query(
            "INSERT INTO school_memberships (school_id, user_id, role, status) VALUES ($1, $2, $3, $4)",
        )
        .bind(school)
        .bind(user)
        .bind(role)
        .bind(status)
        .execute(&self.owner)
        .await
        .expect("seed membership");
    }

    pub async fn request(
        &self,
        method: Method,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, HeaderMap, Value) {
        let mut req = Request::builder().method(method).uri(uri);
        if let Some(t) = token {
            req = req.header("authorization", format!("Bearer {t}"));
        }
        let req = match body {
            Some(b) => req
                .header("content-type", "application/json")
                .body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, headers, json)
    }
}

/// Argon2id hash of [`PASSWORD`], computed once (hashing costs ~100 ms).
fn password_hash() -> &'static str {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(|| api::auth::password::hash(PASSWORD).expect("hash"))
}

fn suffix() -> String {
    Uuid::new_v4().simple().to_string()[..12].to_owned()
}

fn slug(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}
