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
        let mut config = {
            let (private, public) = api::auth::jwt::generate_pem_pair().unwrap();
            Config::with_defaults(api_url, redis_url, private, public)
        };
        tweak(&mut config);
        let owner = PgPool::connect(&owner_url).await.expect("owner connection");
        let state = AppState::from_config(config).expect("state");
        let app = api::app(state.clone())
            .layer(MockConnectInfo(SocketAddr::from(([127, 0, 0, 1], 40_000))));
        Some(Self { owner, state, app })
    }

    /// Like [`TestEnv::new`] with presigning against a fake S3 endpoint
    /// (placeholder credentials; nothing is contacted).
    pub async fn with_storage() -> Option<Self> {
        Self::with_config(|c| {
            c.storage = Some(api::storage::S3Config {
                endpoint: "http://s3.test:9000".into(),
                region: "us-east-1".into(),
                bucket: "edutracer-test".into(),
                access_key: "change-me".into(),
                secret_key: "change-me-too".into(),
            });
            c.upload_max_bytes = 5 * 1024 * 1024;
        })
        .await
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

    /// Academic year (dates of a 2026/2027 school year unless given).
    pub async fn seed_academic_year(&self, school: Uuid, name: &str, active: bool) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO academic_years (school_id, name, starts_on, ends_on, is_active, created_at, updated_at)
             VALUES ($1, $2, '2026-07-13', '2027-06-30', $3, now(), now()) RETURNING id",
        )
        .bind(school)
        .bind(name)
        .bind(active)
        .fetch_one(&self.owner)
        .await
        .expect("seed academic year")
    }

    pub async fn seed_term(
        &self,
        school: Uuid,
        year: Uuid,
        name: &str,
        starts_on: &str,
        ends_on: &str,
    ) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO terms (school_id, academic_year_id, name, starts_on, ends_on, created_at, updated_at)
             VALUES ($1, $2, $3, $4::date, $5::date, now(), now()) RETURNING id",
        )
        .bind(school)
        .bind(year)
        .bind(name)
        .bind(starts_on)
        .bind(ends_on)
        .fetch_one(&self.owner)
        .await
        .expect("seed term")
    }

    pub async fn seed_class(
        &self,
        school: Uuid,
        year: Uuid,
        name: &str,
        homeroom: Option<Uuid>,
    ) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO classes (school_id, academic_year_id, name, grade_level, homeroom_teacher_id, created_at, updated_at)
             VALUES ($1, $2, $3, 10, $4, now(), now()) RETURNING id",
        )
        .bind(school)
        .bind(year)
        .bind(name)
        .bind(homeroom)
        .fetch_one(&self.owner)
        .await
        .expect("seed class")
    }

    pub async fn seed_subject(&self, school: Uuid, code: &str, name: &str) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO subjects (school_id, code, name, created_at, updated_at)
             VALUES ($1, $2, $3, now(), now()) RETURNING id",
        )
        .bind(school)
        .bind(code)
        .bind(name)
        .fetch_one(&self.owner)
        .await
        .expect("seed subject")
    }

    /// Teaching assignment (pengampu) of `subject` in `class`.
    pub async fn seed_class_subject(
        &self,
        school: Uuid,
        class: Uuid,
        subject: Uuid,
        teacher: Option<Uuid>,
    ) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO class_subjects (school_id, class_id, subject_id, teacher_id, created_at, updated_at)
             VALUES ($1, $2, $3, $4, now(), now()) RETURNING id",
        )
        .bind(school)
        .bind(class)
        .bind(subject)
        .bind(teacher)
        .fetch_one(&self.owner)
        .await
        .expect("seed class subject")
    }

    /// Weekly slot; times as `HH:MM`.
    pub async fn seed_slot(
        &self,
        school: Uuid,
        class_subject: Uuid,
        day: i16,
        starts_at: &str,
        ends_at: &str,
    ) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO schedules (school_id, class_subject_id, day_of_week, starts_at, ends_at, created_at, updated_at)
             VALUES ($1, $2, $3, $4::time, $5::time, now(), now()) RETURNING id",
        )
        .bind(school)
        .bind(class_subject)
        .bind(day)
        .bind(starts_at)
        .bind(ends_at)
        .fetch_one(&self.owner)
        .await
        .expect("seed slot")
    }

    pub async fn enroll(&self, school: Uuid, class: Uuid, student: Uuid) {
        sqlx::query(
            "INSERT INTO class_enrollments (school_id, class_id, academic_year_id, student_id, created_at, updated_at)
             SELECT $1, c.id, c.academic_year_id, $3, now(), now() FROM classes c WHERE c.id = $2",
        )
        .bind(school)
        .bind(class)
        .bind(student)
        .execute(&self.owner)
        .await
        .expect("enroll student");
    }

    /// An invite code for `student`; `expires_in_hours` may be negative.
    pub async fn seed_invite(
        &self,
        school: Uuid,
        student: Uuid,
        code: &str,
        expires_in_hours: i64,
    ) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO guardian_invites (school_id, student_id, relationship, code_hash, expires_at,
                                           created_at, updated_at)
             VALUES ($1, $2, 'mother', $3, now() + make_interval(hours => $4::int), now(), now())
             RETURNING id",
        )
        .bind(school)
        .bind(student)
        .bind(api::guardians::hash_code(code))
        .bind(expires_in_hours as i32)
        .fetch_one(&self.owner)
        .await
        .expect("seed invite")
    }

    /// An active guardianship `parent` → `student`.
    pub async fn link_guardian(&self, school: Uuid, parent: Uuid, student: Uuid) {
        sqlx::query(
            "INSERT INTO guardianships (school_id, parent_id, student_id, relationship, created_at, updated_at)
             VALUES ($1, $2, $3, 'father', now(), now())",
        )
        .bind(school)
        .bind(parent)
        .bind(student)
        .execute(&self.owner)
        .await
        .expect("link guardian");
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
