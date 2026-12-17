//! Notification history (own rows in the selected school only) and push
//! device registration.

mod common;

use std::time::Duration;

use axum::http::{Method, StatusCode};
use common::TestEnv;
use domain::SchoolRole;
use serde_json::json;
use uuid::Uuid;

fn token(env: &TestEnv, user: Uuid, school: Option<Uuid>, roles: Vec<SchoolRole>) -> String {
    env.state
        .jwt
        .issue(user, school, roles, Duration::from_secs(300))
        .unwrap()
}

async fn notify(env: &TestEnv, school: Uuid, user: Uuid, title: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO user_notifications (school_id, user_id, kind, title, body)
         VALUES ($1, $2, 'attendance.recorded', $3, 'Hadir') RETURNING id",
    )
    .bind(school)
    .bind(user)
    .bind(title)
    .fetch_one(&env.owner)
    .await
    .unwrap()
}

#[tokio::test]
async fn notifications_are_scoped_to_user_and_school() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let a = env.seed_school("SMA Notif A").await;
    let b = env.seed_school("SMA Notif B").await;
    let (sari, _) = env.seed_user("Sari", true).await;
    let (tono, _) = env.seed_user("Tono", true).await;
    env.add_membership(a, sari, "student", "active").await;
    env.add_membership(b, sari, "student", "active").await;
    env.add_membership(a, tono, "student", "active").await;
    let first = notify(&env, a, sari, "Satu").await;
    let second = notify(&env, a, sari, "Dua").await;
    notify(&env, b, sari, "Sekolah B").await;
    notify(&env, a, tono, "Milik Tono").await;
    let tok = token(&env, sari, Some(a), vec![SchoolRole::Student]);

    let (status, _, body) = env
        .request(Method::GET, "/v1/notifications?limit=1", Some(&tok), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["unread_count"], 2);
    assert_eq!(body["items"][0]["id"], json!(second), "newest first");
    let cursor = body["next_cursor"].as_str().unwrap().to_owned();
    let (_, _, body) = env
        .request(
            Method::GET,
            &format!("/v1/notifications?limit=1&cursor={cursor}"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(body["items"][0]["id"], json!(first));
    assert!(body["next_cursor"].is_null());

    let (status, _, _) = env
        .request(
            Method::POST,
            &format!("/v1/notifications/{first}/read"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, _, body) = env
        .request(
            Method::GET,
            "/v1/notifications?unread=true",
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(body["unread_count"], 1);
    assert_eq!(body["items"].as_array().unwrap().len(), 1);
    assert_eq!(body["items"][0]["title"], "Dua");

    // Another user's notification looks like it does not exist.
    let tonos: Uuid = sqlx::query_scalar("SELECT id FROM user_notifications WHERE user_id = $1")
        .bind(tono)
        .fetch_one(&env.owner)
        .await
        .unwrap();
    let (status, _, _) = env
        .request(
            Method::POST,
            &format!("/v1/notifications/{tonos}/read"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _, _) = env
        .request(Method::POST, "/v1/notifications/read-all", Some(&tok), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let unread: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM user_notifications WHERE user_id = $1 AND read_at IS NULL",
    )
    .bind(sari)
    .fetch_one(&env.owner)
    .await
    .unwrap();
    assert_eq!(unread, 1, "school B's notification stays unread");
}

#[tokio::test]
async fn devices_register_move_and_unregister() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (first, _) = env.seed_user("Pengguna Satu", true).await;
    let (second, _) = env.seed_user("Pengguna Dua", true).await;
    let device = format!("fcm-test-token-{}", Uuid::new_v4().simple());
    let owner_of = |token: String| {
        let pool = env.owner.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>("SELECT user_id FROM device_tokens WHERE token = $1")
                .bind(token)
                .fetch_optional(&pool)
                .await
                .unwrap()
        }
    };
    let first_tok = token(&env, first, None, vec![]);
    let second_tok = token(&env, second, None, vec![]);

    let body = json!({"token": device, "platform": "android"});
    let (status, _, _) = env
        .request(
            Method::POST,
            "/v1/devices",
            Some(&first_tok),
            Some(body.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(owner_of(device.clone()).await, Some(first));

    let (status, _, _) = env
        .request(Method::POST, "/v1/devices", Some(&second_tok), Some(body))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        owner_of(device.clone()).await,
        Some(second),
        "moved to the new account"
    );

    // The previous owner cannot remove it any more.
    let unregister = json!({"token": device});
    env.request(
        Method::POST,
        "/v1/devices/unregister",
        Some(&first_tok),
        Some(unregister.clone()),
    )
    .await;
    assert_eq!(owner_of(device.clone()).await, Some(second));
    let (status, _, _) = env
        .request(
            Method::POST,
            "/v1/devices/unregister",
            Some(&second_tok),
            Some(unregister),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(owner_of(device.clone()).await, None);

    let (status, _, _) = env
        .request(
            Method::POST,
            "/v1/devices",
            Some(&first_tok),
            Some(json!({"token": "", "platform": "android"})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = env
        .request(
            Method::POST,
            "/v1/devices",
            Some(&first_tok),
            Some(json!({"token": "x", "platform": "symbian"})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = env
        .request(
            Method::POST,
            "/v1/devices",
            None,
            Some(json!({"token": "x", "platform": "ios"})),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
