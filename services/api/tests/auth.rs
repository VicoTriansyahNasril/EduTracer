//! Login, refresh rotation, school switching, logout and /me.

mod common;

use api::error::PROBLEM_BASE;
use axum::http::{Method, StatusCode};
use common::{PASSWORD, TestEnv};
use serde_json::{Value, json};
use uuid::Uuid;

fn problem(slug: &str) -> String {
    format!("{PROBLEM_BASE}{slug}")
}

async fn login(
    env: &TestEnv,
    email: &str,
    password: &str,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    env.request(
        Method::POST,
        "/v1/auth/login",
        None,
        Some(json!({ "email": email, "password": password })),
    )
    .await
}

/// A teacher in one school; returns (school, user, email).
async fn teacher(env: &TestEnv) -> (Uuid, Uuid, String) {
    let school = env.seed_school("SMA Satu").await;
    let (user, email) = env.seed_user("Bu Guru", true).await;
    env.add_membership(school, user, "teacher", "active").await;
    (school, user, email)
}

#[tokio::test]
async fn login_with_single_school_selects_it() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (school, user, email) = teacher(&env).await;

    let (status, _, body) = login(&env, &email, PASSWORD).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["token_type"], "Bearer");
    assert_eq!(body["expires_in"], 900);
    assert_eq!(body["active_school_id"], school.to_string());
    assert_eq!(body["roles"], json!(["teacher"]));
    assert_eq!(body["memberships"][0]["school_name"], "SMA Satu");
    let claims = env
        .state
        .jwt
        .verify(body["access_token"].as_str().unwrap())
        .unwrap();
    assert_eq!((claims.sub, claims.sid), (user, Some(school)));
    assert_eq!(body["refresh_token"].as_str().unwrap().len(), 43);
}

#[tokio::test]
async fn login_with_two_schools_requires_choice() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (_, user, email) = teacher(&env).await;
    let other = env.seed_school("SMP Dua").await;
    env.add_membership(other, user, "parent", "active").await;

    let (status, _, body) = login(&env, &email, PASSWORD).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["active_school_id"], Value::Null);
    assert_eq!(body["roles"], json!([]));
    assert_eq!(body["memberships"].as_array().unwrap().len(), 2);
    let claims = env
        .state
        .jwt
        .verify(body["access_token"].as_str().unwrap())
        .unwrap();
    assert_eq!(claims.sid, None);
}

#[tokio::test]
async fn login_normalizes_email() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (_, _, email) = teacher(&env).await;

    let messy = format!("  {}  ", email.to_uppercase());
    let (status, _, body) = login(&env, &messy, PASSWORD).await;

    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn login_wrong_password_is_401_and_does_not_reveal_email() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (_, _, email) = teacher(&env).await;

    let (s1, _, wrong_password) = login(&env, &email, "salah-total").await;
    // A fresh address per run: the login limiter counts failures per email
    // in Redis across test runs.
    let unknown = format!("tidak.ada.{}@sekolah.test", Uuid::new_v4().simple());
    let (s2, _, unknown_email) = login(&env, &unknown, PASSWORD).await;

    assert_eq!(
        (s1, s2),
        (StatusCode::UNAUTHORIZED, StatusCode::UNAUTHORIZED)
    );
    assert_eq!(wrong_password, unknown_email);
    assert_eq!(wrong_password["type"], problem("invalid-credentials"));
}

#[tokio::test]
async fn login_rejects_user_without_active_membership() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let school = env.seed_school("SMA Tiga").await;
    let (user, email) = env.seed_user("Pak Mantan", true).await;
    env.add_membership(school, user, "teacher", "suspended")
        .await;

    let (status, _, body) = login(&env, &email, PASSWORD).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["type"], problem("no-active-membership"));
}

#[tokio::test]
async fn login_ignores_inactive_schools() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (school, _, email) = teacher(&env).await;
    sqlx::query("UPDATE schools SET is_active = false WHERE id = $1")
        .bind(school)
        .execute(&env.owner)
        .await
        .unwrap();

    let (status, _, body) = login(&env, &email, PASSWORD).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["type"], problem("no-active-membership"));
}

#[tokio::test]
async fn login_rejects_disabled_user() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let school = env.seed_school("SMA Empat").await;
    let (user, email) = env.seed_user("Pak Nonaktif", false).await;
    env.add_membership(school, user, "teacher", "active").await;

    let (status, _, body) = login(&env, &email, PASSWORD).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["type"], problem("account-disabled"));
}

#[tokio::test]
async fn login_rejects_malformed_body() {
    let Some(env) = TestEnv::new().await else {
        return;
    };

    let (status, _, _) = env
        .request(
            Method::POST,
            "/v1/auth/login",
            None,
            Some(json!({ "email": "x" })),
        )
        .await;

    assert!(status.is_client_error());
}

#[tokio::test]
async fn login_is_rate_limited_after_five_failures() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (_, _, email) = teacher(&env).await;

    for _ in 0..5 {
        let (status, _, _) = login(&env, &email, "salah").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, headers, body) = login(&env, &email, PASSWORD).await;

    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert!(headers.contains_key("retry-after"));
}

#[tokio::test]
async fn successful_login_clears_failed_attempts() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (_, _, email) = teacher(&env).await;

    for _ in 0..4 {
        login(&env, &email, "salah").await;
    }
    assert_eq!(login(&env, &email, PASSWORD).await.0, StatusCode::OK);
    for _ in 0..4 {
        login(&env, &email, "salah").await;
    }
    assert_eq!(login(&env, &email, PASSWORD).await.0, StatusCode::OK);
}

async fn refresh(env: &TestEnv, token: &str) -> (StatusCode, Value) {
    let (s, _, b) = env
        .request(
            Method::POST,
            "/v1/auth/refresh",
            None,
            Some(json!({ "refresh_token": token })),
        )
        .await;
    (s, b)
}

#[tokio::test]
async fn refresh_rotates_tokens() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (school, _, email) = teacher(&env).await;
    let (_, _, session) = login(&env, &email, PASSWORD).await;
    let r1 = session["refresh_token"].as_str().unwrap();

    let (status, body) = refresh(&env, r1).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_ne!(body["refresh_token"], session["refresh_token"]);
    assert_eq!(body["active_school_id"], school.to_string());
}

#[tokio::test]
async fn refresh_reuse_revokes_family() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (_, _, email) = teacher(&env).await;
    let (_, _, session) = login(&env, &email, PASSWORD).await;
    let r1 = session["refresh_token"].as_str().unwrap().to_owned();
    let (_, rotated) = refresh(&env, &r1).await;
    let r2 = rotated["refresh_token"].as_str().unwrap().to_owned();

    let (reuse, _) = refresh(&env, &r1).await;
    let (after, _) = refresh(&env, &r2).await;

    assert_eq!(reuse, StatusCode::UNAUTHORIZED);
    assert_eq!(
        after,
        StatusCode::UNAUTHORIZED,
        "the whole family must be revoked"
    );
}

#[tokio::test]
async fn refresh_rejects_unknown_token() {
    let Some(env) = TestEnv::new().await else {
        return;
    };

    let (status, body) = refresh(&env, "tidak-dikenal").await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["type"], problem("invalid-refresh-token"));
}

#[tokio::test]
async fn refresh_rejects_deactivated_user() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (_, user, email) = teacher(&env).await;
    let (_, _, session) = login(&env, &email, PASSWORD).await;
    sqlx::query("UPDATE users SET is_active = false WHERE id = $1")
        .bind(user)
        .execute(&env.owner)
        .await
        .unwrap();

    let (status, _) = refresh(&env, session["refresh_token"].as_str().unwrap()).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let open: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM refresh_tokens WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(user)
    .fetch_one(&env.owner)
    .await
    .unwrap();
    assert_eq!(open, 0);
}

#[tokio::test]
async fn refresh_drops_school_after_membership_is_suspended() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (school, user, email) = teacher(&env).await;
    let other = env.seed_school("SMP Lain").await;
    env.add_membership(other, user, "parent", "active").await;
    let (_, _, session) = login(&env, &email, PASSWORD).await;
    let (_, switched) = switch(&env, &session, school).await;
    sqlx::query(
        "UPDATE school_memberships SET status = 'suspended' WHERE school_id = $1 AND user_id = $2",
    )
    .bind(school)
    .bind(user)
    .execute(&env.owner)
    .await
    .unwrap();

    let (status, body) = refresh(&env, switched["refresh_token"].as_str().unwrap()).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["active_school_id"], other.to_string());
}

async fn switch(env: &TestEnv, session: &Value, school: Uuid) -> (StatusCode, Value) {
    let (s, _, b) = env
        .request(
            Method::POST,
            "/v1/auth/switch-school",
            session["access_token"].as_str(),
            Some(json!({
                "school_id": school,
                "refresh_token": session["refresh_token"],
            })),
        )
        .await;
    (s, b)
}

#[tokio::test]
async fn switch_school_to_member_school() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (_, user, email) = teacher(&env).await;
    let other = env.seed_school("SMP Dua").await;
    env.add_membership(other, user, "parent", "active").await;
    let (_, _, session) = login(&env, &email, PASSWORD).await;

    let (status, body) = switch(&env, &session, other).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["active_school_id"], other.to_string());
    assert_eq!(body["roles"], json!(["parent"]));
    let claims = env
        .state
        .jwt
        .verify(body["access_token"].as_str().unwrap())
        .unwrap();
    assert_eq!(claims.sid, Some(other));
    // The refresh token was rotated: the old one is no longer valid.
    assert_eq!(
        refresh(&env, session["refresh_token"].as_str().unwrap())
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn switch_school_to_foreign_school_is_403() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (_, _, email) = teacher(&env).await;
    let foreign = env.seed_school("SMA Asing").await;
    let (_, _, session) = login(&env, &email, PASSWORD).await;

    let (status, body) = switch(&env, &session, foreign).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["type"], problem("not-a-member"));
}

#[tokio::test]
async fn switch_school_with_someone_elses_refresh_token_is_401() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (school, _, email) = teacher(&env).await;
    let (_, _, other_email) = teacher(&env).await;
    let (_, _, mine) = login(&env, &email, PASSWORD).await;
    let (_, _, theirs) = login(&env, &other_email, PASSWORD).await;

    let mixed =
        json!({ "access_token": mine["access_token"], "refresh_token": theirs["refresh_token"] });
    let (status, _) = switch(&env, &mixed, school).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn logout_revokes_refresh_token() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (_, _, email) = teacher(&env).await;
    let (_, _, session) = login(&env, &email, PASSWORD).await;

    let (status, _, _) = env
        .request(
            Method::POST,
            "/v1/auth/logout",
            None,
            Some(json!({ "refresh_token": session["refresh_token"] })),
        )
        .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        refresh(&env, session["refresh_token"].as_str().unwrap())
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn logout_with_unknown_token_is_still_204() {
    let Some(env) = TestEnv::new().await else {
        return;
    };

    let (status, _, _) = env
        .request(
            Method::POST,
            "/v1/auth/logout",
            None,
            Some(json!({ "refresh_token": "x" })),
        )
        .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn me_returns_profile_and_memberships() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (school, user, email) = teacher(&env).await;
    let (_, _, session) = login(&env, &email, PASSWORD).await;

    let (status, _, body) = env
        .request(
            Method::GET,
            "/v1/me",
            session["access_token"].as_str(),
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["id"], user.to_string());
    assert_eq!(body["email"], email);
    assert_eq!(body["name"], "Bu Guru");
    assert_eq!(body["active_school_id"], school.to_string());
    assert_eq!(body["roles"], json!(["teacher"]));
    assert_eq!(body["memberships"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn me_requires_a_valid_token() {
    let Some(env) = TestEnv::new().await else {
        return;
    };

    let (missing, headers, body) = env.request(Method::GET, "/v1/me", None, None).await;
    let (garbage, _, _) = env.request(Method::GET, "/v1/me", Some("abc"), None).await;

    assert_eq!(
        (missing, garbage),
        (StatusCode::UNAUTHORIZED, StatusCode::UNAUTHORIZED)
    );
    assert_eq!(headers["content-type"], "application/problem+json");
    assert_eq!(body["type"], problem("missing-token"));
}
