//! Cross-school isolation through tenant-scoped endpoints.

mod common;

use std::time::Duration;

use api::error::PROBLEM_BASE;
use axum::http::{Method, StatusCode};
use common::TestEnv;
use domain::SchoolRole;
use serde_json::Value;
use uuid::Uuid;

fn token(env: &TestEnv, user: Uuid, school: Option<Uuid>, roles: Vec<SchoolRole>) -> String {
    env.state
        .jwt
        .issue(user, school, roles, Duration::from_secs(300))
        .unwrap()
}

struct Fixture {
    a: Uuid,
    b: Uuid,
    teacher_a: Uuid,
    student_a: Uuid,
    teacher_b: Uuid,
}

async fn fixture(env: &TestEnv) -> Fixture {
    let a = env.seed_school("SMA Isolasi A").await;
    let b = env.seed_school("SMA Isolasi B").await;
    let (teacher_a, _) = env.seed_user("Guru A", true).await;
    let (student_a, _) = env.seed_user("Siswa A", true).await;
    let (teacher_b, _) = env.seed_user("Guru B", true).await;
    env.add_membership(a, teacher_a, "teacher", "active").await;
    env.add_membership(a, student_a, "student", "active").await;
    env.add_membership(b, teacher_b, "teacher", "active").await;
    Fixture {
        a,
        b,
        teacher_a,
        student_a,
        teacher_b,
    }
}

fn ids(body: &Value) -> Vec<String> {
    body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["user_id"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn own_school_is_visible() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.teacher_a, Some(f.a), vec![SchoolRole::Teacher]);

    let (status, _, body) = env
        .request(Method::GET, &format!("/v1/schools/{}", f.a), Some(&t), None)
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["name"], "SMA Isolasi A");
    assert_eq!(body["timezone"], "Asia/Jakarta");
}

#[tokio::test]
async fn school_from_other_tenant_is_not_found() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.teacher_a, Some(f.a), vec![SchoolRole::Teacher]);

    let (status, _, _) = env
        .request(Method::GET, &format!("/v1/schools/{}", f.b), Some(&t), None)
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn forged_token_for_foreign_school_sees_nothing() {
    // A token claiming school B for a user who is not a member there (e.g. a
    // stale or tampered claim) must not reveal B's members: RLS filters by
    // the school setting AND the users policy only exposes members.
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.teacher_a, Some(f.b), vec![SchoolRole::Teacher]);

    let (status, _, body) = env
        .request(Method::GET, "/v1/school/members", Some(&t), None)
        .await;

    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["type"], format!("{PROBLEM_BASE}not-a-member"));
}

#[tokio::test]
async fn member_list_contains_only_current_school() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.teacher_a, Some(f.a), vec![SchoolRole::Teacher]);

    let (status, _, body) = env
        .request(Method::GET, "/v1/school/members", Some(&t), None)
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let ids = ids(&body);
    assert!(ids.contains(&f.teacher_a.to_string()));
    assert!(ids.contains(&f.student_a.to_string()));
    assert!(!ids.contains(&f.teacher_b.to_string()));
    assert_eq!(ids.len(), 2);
}

#[tokio::test]
async fn member_list_filters_by_role() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.teacher_a, Some(f.a), vec![SchoolRole::Teacher]);

    let (_, _, body) = env
        .request(
            Method::GET,
            "/v1/school/members?role=student",
            Some(&t),
            None,
        )
        .await;

    assert_eq!(ids(&body), vec![f.student_a.to_string()]);
    assert_eq!(body["items"][0]["roles"], serde_json::json!(["student"]));
}

#[tokio::test]
async fn student_cannot_list_members() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.student_a, Some(f.a), vec![SchoolRole::Student]);

    let (status, _, body) = env
        .request(Method::GET, "/v1/school/members", Some(&t), None)
        .await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["type"], format!("{PROBLEM_BASE}insufficient-role"));
}

#[tokio::test]
async fn role_in_token_is_rechecked_against_the_database() {
    // Token says teacher, but the membership was suspended after issuance.
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    sqlx::query("UPDATE school_memberships SET status = 'suspended' WHERE user_id = $1")
        .bind(f.teacher_a)
        .execute(&env.owner)
        .await
        .unwrap();
    let t = token(&env, f.teacher_a, Some(f.a), vec![SchoolRole::Teacher]);

    let (status, _, _) = env
        .request(Method::GET, "/v1/school/members", Some(&t), None)
        .await;

    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn members_endpoint_requires_selected_school() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.teacher_a, None, vec![]);

    let (status, _, body) = env
        .request(Method::GET, "/v1/school/members", Some(&t), None)
        .await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["type"], format!("{PROBLEM_BASE}school-not-selected"));
}

#[tokio::test]
async fn member_list_paginates() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let (extra, _) = env.seed_user("Siswa Tambahan", true).await;
    env.add_membership(f.a, extra, "student", "active").await;
    let t = token(&env, f.teacher_a, Some(f.a), vec![SchoolRole::Teacher]);

    let (_, _, first) = env
        .request(Method::GET, "/v1/school/members?limit=2", Some(&t), None)
        .await;
    let cursor = first["next_cursor"]
        .as_str()
        .expect("next_cursor")
        .to_owned();
    let (_, _, second) = env
        .request(
            Method::GET,
            &format!("/v1/school/members?limit=2&cursor={cursor}"),
            Some(&t),
            None,
        )
        .await;

    assert_eq!(ids(&first).len(), 2);
    assert_eq!(ids(&second).len(), 1);
    assert_eq!(second["next_cursor"], Value::Null);
    assert!(!ids(&second).iter().any(|id| ids(&first).contains(id)));
}

#[tokio::test]
async fn invalid_query_parameters_are_bad_requests() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.teacher_a, Some(f.a), vec![SchoolRole::Teacher]);

    let (status, headers, _) = env
        .request(
            Method::GET,
            "/v1/school/members?role=janitor",
            Some(&t),
            None,
        )
        .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(headers["content-type"], "application/problem+json");
}
