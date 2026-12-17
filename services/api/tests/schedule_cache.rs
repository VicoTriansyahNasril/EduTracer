//! Weekly schedules served from Redis under the school's cache version.

mod common;

use std::time::Duration;

use axum::http::{Method, StatusCode};
use common::TestEnv;
use domain::SchoolRole;
use serde_json::Value;
use uuid::Uuid;

fn token(env: &TestEnv, user: Uuid, school: Uuid, roles: Vec<SchoolRole>) -> String {
    env.state
        .jwt
        .issue(user, Some(school), roles, Duration::from_secs(300))
        .unwrap()
}

struct Fx {
    school: Uuid,
    x1: Uuid,
    x1_math: Uuid,
    rina: String,
    sari: String,
    dewi: String,
    parent: String,
    sari_id: Uuid,
}

/// Rina teaches MTK in X-1 (Senin 07:00) and X-2 (Selasa 07:00); Sari is
/// in X-1, Dewi in X-2; a parent is linked to Sari.
async fn fixture(env: &TestEnv) -> Fx {
    let school = env.seed_school("SMA Cache").await;
    let mut ids = Vec::new();
    for (name, role) in [
        ("Rina", "teacher"),
        ("Sari", "student"),
        ("Dewi", "student"),
        ("Ortu Sari", "parent"),
    ] {
        let (id, _) = env.seed_user(name, true).await;
        env.add_membership(school, id, role, "active").await;
        ids.push(id);
    }
    let [rina, sari, dewi, parent] = ids[..] else {
        unreachable!()
    };
    let year = env.seed_academic_year(school, "2026/2027", true).await;
    let x1 = env.seed_class(school, year, "X-1", None).await;
    let x2 = env.seed_class(school, year, "X-2", None).await;
    let math = env.seed_subject(school, "MTK", "Matematika").await;
    let x1_math = env.seed_class_subject(school, x1, math, Some(rina)).await;
    let x2_math = env.seed_class_subject(school, x2, math, Some(rina)).await;
    env.seed_slot(school, x1_math, 1, "07:00", "08:30").await;
    env.seed_slot(school, x2_math, 2, "07:00", "08:30").await;
    env.enroll(school, x1, sari).await;
    env.enroll(school, x2, dewi).await;
    env.link_guardian(school, parent, sari).await;
    Fx {
        school,
        x1,
        x1_math,
        rina: token(env, rina, school, vec![SchoolRole::Teacher]),
        sari: token(env, sari, school, vec![SchoolRole::Student]),
        dewi: token(env, dewi, school, vec![SchoolRole::Student]),
        parent: token(env, parent, school, vec![SchoolRole::Parent]),
        sari_id: sari,
    }
}

async fn get(env: &TestEnv, path: &str, tok: &str) -> Value {
    let (status, _, body) = env.request(Method::GET, path, Some(tok), None).await;
    assert_eq!(status, StatusCode::OK, "{path}: {body}");
    body
}

/// `(class name, room)` of each slot in a weekly schedule.
fn slots(body: &Value) -> Vec<(String, Option<String>)> {
    body["slots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["class"]["name"].as_str().unwrap().to_owned(),
                s["room"].as_str().map(str::to_owned),
            )
        })
        .collect()
}

/// Changes every room of the school without moving the cache version, as if
/// the cache were the only source.
async fn change_rooms_behind_the_cache(env: &TestEnv, school: Uuid, room: &str) {
    let mut tx = env.owner.begin().await.unwrap();
    let version: i64 =
        sqlx::query_scalar("SELECT schedule FROM cache_versions WHERE school_id = $1")
            .bind(school)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    sqlx::query("UPDATE schedules SET room = $2 WHERE school_id = $1")
        .bind(school)
        .bind(room)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE cache_versions SET schedule = $2 WHERE school_id = $1")
        .bind(school)
        .bind(version)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn schedules_are_cached_until_the_school_version_moves() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let class_path = format!("/v1/classes/{}/schedule", fx.x1);

    let class = get(&env, &class_path, &fx.rina).await;
    assert_eq!(class.as_array().unwrap().len(), 1);
    assert_eq!(class[0]["room"], Value::Null);
    let teacher = get(&env, "/v1/schedule", &fx.rina).await;
    assert_eq!(slots(&teacher).len(), 2);
    let sari = get(&env, "/v1/schedule", &fx.sari).await;
    assert_eq!(slots(&sari), vec![("X-1".to_owned(), None)]);

    let mut redis = env
        .state
        .redis
        .get_multiplexed_async_connection()
        .await
        .unwrap();
    let keys: Vec<String> = redis::cmd("KEYS")
        .arg(format!("edutracer:schedule:{}:*", fx.school))
        .query_async(&mut redis)
        .await
        .unwrap();
    assert_eq!(keys.len(), 3, "{keys:?}");

    // Served from Redis: a change that does not move the version is invisible.
    change_rooms_behind_the_cache(&env, fx.school, "R-1").await;
    assert_eq!(
        get(&env, &class_path, &fx.rina).await[0]["room"],
        Value::Null
    );
    assert_eq!(
        slots(&get(&env, "/v1/schedule", &fx.sari).await),
        vec![("X-1".to_owned(), None)]
    );

    // Personal schedules are keyed per student, also when a parent asks.
    assert_eq!(
        slots(&get(&env, "/v1/schedule", &fx.dewi).await),
        vec![("X-2".to_owned(), Some("R-1".to_owned()))]
    );
    let child = get(
        &env,
        &format!("/v1/schedule?student_id={}", fx.sari_id),
        &fx.parent,
    )
    .await;
    assert_eq!(slots(&child), vec![("X-1".to_owned(), None)]);

    // Any write to the academic tables (here a new slot) moves the version.
    env.seed_slot(fx.school, fx.x1_math, 3, "10:00", "11:00")
        .await;
    let class = get(&env, &class_path, &fx.rina).await;
    assert_eq!(class.as_array().unwrap().len(), 2);
    assert_eq!(class[0]["room"], "R-1");
    assert_eq!(slots(&get(&env, "/v1/schedule", &fx.sari).await).len(), 2);
    assert_eq!(slots(&get(&env, "/v1/schedule", &fx.rina).await).len(), 3);
}

#[tokio::test]
async fn redis_outage_falls_back_to_the_database() {
    let Some(env) = TestEnv::with_config(|c| c.redis_url = "redis://127.0.0.1:1/0".into()).await
    else {
        return;
    };
    let fx = fixture(&env).await;
    let class = get(&env, &format!("/v1/classes/{}/schedule", fx.x1), &fx.rina).await;
    assert_eq!(class.as_array().unwrap().len(), 1);
    assert_eq!(slots(&get(&env, "/v1/schedule", &fx.sari).await).len(), 1);
}
