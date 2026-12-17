//! Announcements written by the admin panel are read by audience.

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

/// Published `minutes_ago` minutes ago (`None` = draft).
async fn seed(
    env: &TestEnv,
    school: Uuid,
    audience: &str,
    title: &str,
    minutes_ago: Option<i32>,
    author: Option<Uuid>,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO announcements (school_id, audience, title, body, published_at, created_by,
                                    created_at, updated_at)
         VALUES ($1, $2, $3, $4, now() - make_interval(mins => $5), $6, now(), now()) RETURNING id",
    )
    .bind(school)
    .bind(audience)
    .bind(title)
    .bind(format!("Isi {title}. {}", "Panjang ".repeat(60)))
    .bind(minutes_ago)
    .bind(author)
    .fetch_one(&env.owner)
    .await
    .unwrap()
}

fn titles(body: &Value) -> Vec<String> {
    body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["title"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn audiences_see_their_announcements_newest_first() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let school = env.seed_school("SMA Pengumuman").await;
    let mut toks = Vec::new();
    let mut ids = Vec::new();
    for (name, role) in [
        ("Admin", SchoolRole::SchoolAdmin),
        ("Guru", SchoolRole::Teacher),
        ("Siswa", SchoolRole::Student),
        ("Ortu", SchoolRole::Parent),
    ] {
        let (id, _) = env.seed_user(name, true).await;
        env.add_membership(school, id, role.as_str(), "active")
            .await;
        toks.push(token(&env, id, school, vec![role]));
        ids.push(id);
    }
    let admin = ids[0];
    // Published order differs from insertion order on purpose.
    seed(&env, school, "all", "Libur", Some(10), Some(admin)).await;
    seed(&env, school, "parents", "Rapat", Some(30), Some(admin)).await;
    seed(&env, school, "students", "Lomba", Some(5), None).await;
    seed(&env, school, "teachers", "Briefing", Some(20), None).await;
    seed(&env, school, "all", "Draf", None, None).await;
    let other = env.seed_school("SMA Lain").await;
    seed(&env, other, "all", "Sekolah Lain", Some(1), None).await;

    let expected = [
        vec!["Lomba", "Libur", "Briefing", "Rapat"],
        vec!["Libur", "Briefing"],
        vec!["Lomba", "Libur"],
        vec!["Libur", "Rapat"],
    ];
    for (tok, want) in toks.iter().zip(expected) {
        let (status, _, body) = env
            .request(Method::GET, "/v1/announcements", Some(tok), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(titles(&body), want);
    }

    // Cursor pages follow publication time.
    let (_, _, page) = env
        .request(
            Method::GET,
            "/v1/announcements?limit=2",
            Some(&toks[0]),
            None,
        )
        .await;
    assert_eq!(titles(&page), vec!["Lomba", "Libur"]);
    assert!(
        page["items"][0]["excerpt"]
            .as_str()
            .unwrap()
            .chars()
            .count()
            <= 201
    );
    assert!(page["items"][0].get("body").is_none());
    let cursor = page["next_cursor"].as_str().unwrap().to_owned();
    let (_, _, next) = env
        .request(
            Method::GET,
            &format!("/v1/announcements?limit=2&cursor={cursor}"),
            Some(&toks[0]),
            None,
        )
        .await;
    assert_eq!(titles(&next), vec!["Briefing", "Rapat"]);
    assert!(next["next_cursor"].is_null());
}

#[tokio::test]
async fn detail_respects_audience_school_and_drafts() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let school = env.seed_school("SMA Detail").await;
    let (parent, _) = env.seed_user("Ortu", true).await;
    env.add_membership(school, parent, "parent", "active").await;
    let (author, _) = env.seed_user("Kepala Sekolah", true).await;
    env.add_membership(school, author, "school_admin", "active")
        .await;
    let tok = token(&env, parent, school, vec![SchoolRole::Parent]);
    let rapat = seed(&env, school, "parents", "Rapat", Some(1), Some(author)).await;
    let briefing = seed(&env, school, "teachers", "Briefing", Some(1), None).await;
    let draft = seed(&env, school, "all", "Draf", None, None).await;
    let other = env.seed_school("SMA Lain").await;
    let foreign = seed(&env, other, "all", "Lain", Some(1), None).await;

    let (status, _, body) = env
        .request(
            Method::GET,
            &format!("/v1/announcements/{rapat}"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["title"], "Rapat");
    assert_eq!(body["audience"], "parents");
    assert!(body["body"].as_str().unwrap().starts_with("Isi Rapat."));
    assert_eq!(body["author"]["name"], "Kepala Sekolah");
    for id in [briefing, draft, foreign, Uuid::now_v7()] {
        let (status, _, _) = env
            .request(
                Method::GET,
                &format!("/v1/announcements/{id}"),
                Some(&tok),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{id}");
    }
}
