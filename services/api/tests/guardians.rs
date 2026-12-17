//! Parents link children with single-use invite codes and list them.

mod common;

use std::time::Duration;

use api::error::PROBLEM_BASE;
use axum::http::{Method, StatusCode};
use common::TestEnv;
use domain::SchoolRole;
use serde_json::{Value, json};
use uuid::Uuid;

fn token(env: &TestEnv, user: Uuid, school: Uuid, roles: Vec<SchoolRole>) -> String {
    env.state
        .jwt
        .issue(user, Some(school), roles, Duration::from_secs(300))
        .unwrap()
}

fn problem(body: &Value, slug: &str) {
    assert_eq!(body["type"], format!("{PROBLEM_BASE}{slug}"), "{body}");
}

struct Fx {
    school: Uuid,
    student: Uuid,
    parent: Uuid,
    parent_tok: String,
}

async fn fixture(env: &TestEnv) -> Fx {
    let school = env.seed_school("SMA Ortu").await;
    let (student, _) = env.seed_user("Sari", true).await;
    env.add_membership(school, student, "student", "active")
        .await;
    let (parent, _) = env.seed_user("Ibu Sari", true).await;
    env.add_membership(school, parent, "parent", "active").await;
    let year = env.seed_academic_year(school, "2026/2027", true).await;
    let class = env.seed_class(school, year, "X-1", None).await;
    env.enroll(school, class, student).await;
    Fx {
        school,
        student,
        parent,
        parent_tok: token(env, parent, school, vec![SchoolRole::Parent]),
    }
}

fn code(tag: &str) -> String {
    format!("{tag}{}", &Uuid::new_v4().simple().to_string()[..4]).to_uppercase()
}

async fn link(env: &TestEnv, tok: &str, code: &str) -> (StatusCode, Value) {
    let (s, _, b) = env
        .request(
            Method::POST,
            "/v1/guardianships",
            Some(tok),
            Some(json!({"code": code})),
        )
        .await;
    (s, b)
}

#[tokio::test]
async fn parent_links_a_child_once_with_a_code() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let c = code("ABCD");
    env.seed_invite(fx.school, fx.student, &c, 24).await;

    let messy = format!(" {}-{} ", c[..4].to_lowercase(), &c[4..]);
    let (status, body) = link(&env, &fx.parent_tok, &messy).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["id"], fx.student.to_string());
    assert_eq!(body["name"], "Sari");
    assert_eq!(body["relationship"], "mother");
    assert_eq!(body["class"]["name"], "X-1");

    let (status, body) = link(&env, &fx.parent_tok, &c).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "used codes are rejected");
    problem(&body, "invalid-invite-code");

    let (status, _, body) = env
        .request(Method::GET, "/v1/me/children", Some(&fx.parent_tok), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().unwrap().len(), 1);
    let used_by: Option<Uuid> =
        sqlx::query_scalar("SELECT used_by FROM guardian_invites WHERE student_id = $1")
            .bind(fx.student)
            .fetch_one(&env.owner)
            .await
            .unwrap();
    assert_eq!(used_by, Some(fx.parent));
}

#[tokio::test]
async fn bad_codes_are_all_the_same_error() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let expired = code("EXPI");
    env.seed_invite(fx.school, fx.student, &expired, -1).await;
    let revoked = code("REVO");
    let id = env.seed_invite(fx.school, fx.student, &revoked, 24).await;
    sqlx::query("UPDATE guardian_invites SET revoked_at = now() WHERE id = $1")
        .bind(id)
        .execute(&env.owner)
        .await
        .unwrap();
    let other = fixture(&env).await;
    let foreign = code("FORE");
    env.seed_invite(other.school, other.student, &foreign, 24)
        .await;
    let inactive = code("INAC");
    env.seed_invite(fx.school, fx.student, &inactive, 24).await;

    for c in [
        expired.as_str(),
        revoked.as_str(),
        foreign.as_str(),
        "ZZZZ-ZZZZ",
    ] {
        let (status, body) = link(&env, &fx.parent_tok, c).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{c}: {body}");
        problem(&body, "invalid-invite-code");
    }

    sqlx::query("UPDATE school_memberships SET status = 'suspended' WHERE user_id = $1")
        .bind(fx.student)
        .execute(&env.owner)
        .await
        .unwrap();
    let (status, _) = link(&env, &fx.parent_tok, &inactive).await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "inactive students cannot be linked"
    );
}

#[tokio::test]
async fn only_parents_link_and_list() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let c = code("ROLE");
    env.seed_invite(fx.school, fx.student, &c, 24).await;
    let (teacher, _) = env.seed_user("Guru", true).await;
    env.add_membership(fx.school, teacher, "teacher", "active")
        .await;
    let tok = token(&env, teacher, fx.school, vec![SchoolRole::Teacher]);

    let (status, body) = link(&env, &tok, &c).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    problem(&body, "insufficient-role");
    let (status, _, _) = env
        .request(Method::GET, "/v1/me/children", Some(&tok), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_new_code_reactivates_a_revoked_link() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    env.link_guardian(fx.school, fx.parent, fx.student).await;
    sqlx::query("UPDATE guardianships SET status = 'revoked' WHERE parent_id = $1")
        .bind(fx.parent)
        .execute(&env.owner)
        .await
        .unwrap();
    let (_, _, body) = env
        .request(Method::GET, "/v1/me/children", Some(&fx.parent_tok), None)
        .await;
    assert_eq!(body, json!([]), "revoked links are hidden");

    let c = code("AGAI");
    env.seed_invite(fx.school, fx.student, &c, 24).await;
    let (status, body) = link(&env, &fx.parent_tok, &c).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, relationship): (String, String) =
        sqlx::query_as("SELECT status, relationship FROM guardianships WHERE parent_id = $1")
            .bind(fx.parent)
            .fetch_one(&env.owner)
            .await
            .unwrap();
    assert_eq!(
        (status.as_str(), relationship.as_str()),
        ("active", "mother")
    );
}

#[tokio::test]
async fn repeated_wrong_codes_are_throttled() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    for _ in 0..10 {
        let (status, _) = link(&env, &fx.parent_tok, "WRON-GCOD").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let c = code("LATE");
    env.seed_invite(fx.school, fx.student, &c, 24).await;
    let (status, body) = link(&env, &fx.parent_tok, &c).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
}
