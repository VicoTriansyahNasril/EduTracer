//! Report cards: students read their own published cards and download the
//! PDF through a presigned URL; drafts and other students' cards are 404.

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

struct Fx {
    school: Uuid,
    sari: String,
    tono: String,
    teacher: String,
    parent: String,
    published: Uuid,
    draft: Uuid,
    tono_card: Uuid,
    pending: Uuid,
}

async fn card(
    env: &TestEnv,
    school: Uuid,
    student: Uuid,
    class: Uuid,
    term: Uuid,
    published: bool,
    pdf: bool,
) -> Uuid {
    let snapshot = json!({
        "school_name": "SMA Rapot", "student_name": "Sari", "class_name": "X-1",
        "academic_year": "2026/2027", "term_name": "Ganjil",
        "term_starts_on": "2026-07-13", "term_ends_on": "2026-12-19",
        "homeroom_teacher": "Budi",
        "subjects": [{"code": "MTK", "name": "Matematika", "teacher": "Rina", "average": 86.67, "items": 2}],
        "average": 86.67,
        "attendance": {"present": 40, "late": 2, "sick": 1, "excused": 0, "absent": 1},
        "homeroom_note": "Pertahankan.", "generated_at": "2026-12-17T08:00:00Z",
    });
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO report_cards (school_id, student_id, class_id, term_id, status, published_at, data,
                version, pdf_key, rendered_at, created_at, updated_at)
         VALUES ($1, $2, $3, $4, CASE WHEN $5 THEN 'published' ELSE 'draft' END,
                 CASE WHEN $5 THEN now() END, $6, 1, NULL, now(), now(), now())
         RETURNING id",
    )
    .bind(school)
    .bind(student)
    .bind(class)
    .bind(term)
    .bind(published)
    .bind(snapshot)
    .fetch_one(&env.owner)
    .await
    .unwrap();
    if pdf {
        sqlx::query("UPDATE report_cards SET pdf_key = $2 WHERE id = $1")
            .bind(id)
            .bind(format!("{school}/report_card/{id}/v1.pdf"))
            .execute(&env.owner)
            .await
            .unwrap();
    }
    id
}

async fn fixture(env: &TestEnv) -> Fx {
    let school = env.seed_school("SMA Rapot").await;
    let mut ids = Vec::new();
    for (name, role) in [
        ("Sari", SchoolRole::Student),
        ("Tono", SchoolRole::Student),
        ("Rina", SchoolRole::Teacher),
        ("Ortu", SchoolRole::Parent),
    ] {
        let (id, _) = env.seed_user(name, true).await;
        env.add_membership(school, id, role.as_str(), "active")
            .await;
        ids.push((id, role));
    }
    let tok = |i: usize| token(env, ids[i].0, school, vec![ids[i].1]);
    let year = env.seed_academic_year(school, "2026/2027", true).await;
    let ganjil = env
        .seed_term(school, year, "Ganjil", "2026-07-13", "2026-12-19")
        .await;
    let genap = env
        .seed_term(school, year, "Genap", "2027-01-04", "2027-06-30")
        .await;
    let class = env.seed_class(school, year, "X-1", None).await;
    env.enroll(school, class, ids[0].0).await;
    env.enroll(school, class, ids[1].0).await;
    let published = card(env, school, ids[0].0, class, ganjil, true, true).await;
    let draft = card(env, school, ids[0].0, class, genap, false, true).await;
    let tono_card = card(env, school, ids[1].0, class, ganjil, true, true).await;
    let pending = card(env, school, ids[1].0, class, genap, true, false).await;
    Fx {
        school,
        sari: tok(0),
        tono: tok(1),
        teacher: tok(2),
        parent: tok(3),
        published,
        draft,
        tono_card,
        pending,
    }
}

fn problem(body: &Value, slug: &str) {
    assert_eq!(body["type"], format!("{PROBLEM_BASE}{slug}"), "{body}");
}

#[tokio::test]
async fn student_lists_and_reads_only_own_published_cards() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let (status, _, body) = env
        .request(Method::GET, "/v1/report-cards", Some(&fx.sari), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let items = body.as_array().unwrap();
    assert_eq!(items.len(), 1, "drafts are hidden");
    assert_eq!(items[0]["id"], fx.published.to_string());
    assert_eq!(items[0]["term"]["name"], "Ganjil");
    assert_eq!(items[0]["class"]["name"], "X-1");
    assert_eq!(items[0]["status"], "published");
    assert_eq!(items[0]["pdf_ready"], true);
    assert_eq!(items[0]["data"]["average"], 86.67);
    assert_eq!(items[0]["data"]["subjects"][0]["name"], "Matematika");
    assert!(items[0].get("pdf_key").is_none());

    let (status, _, body) = env
        .request(
            Method::GET,
            &format!("/v1/report-cards/{}", fx.published),
            Some(&fx.sari),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["attendance"]["present"], 40);

    for id in [fx.draft, fx.tono_card] {
        let (status, _, _) = env
            .request(
                Method::GET,
                &format!("/v1/report-cards/{id}"),
                Some(&fx.sari),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (_, _, tono) = env
        .request(Method::GET, "/v1/report-cards", Some(&fx.tono), None)
        .await;
    assert_eq!(tono.as_array().unwrap().len(), 2);
    assert_eq!(tono[0]["term"]["name"], "Genap", "newest term first");
    assert_eq!(tono[0]["pdf_ready"], false);
}

#[tokio::test]
async fn staff_and_parents_have_no_report_card_list_yet() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    for tok in [&fx.teacher, &fx.parent] {
        let (status, _, body) = env
            .request(Method::GET, "/v1/report-cards", Some(tok), None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        problem(&body, "insufficient-role");
        let (status, _, _) = env
            .request(
                Method::GET,
                &format!("/v1/report-cards/{}", fx.published),
                Some(tok),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn download_presigns_the_stored_pdf() {
    let Some(env) = TestEnv::with_storage().await else {
        return;
    };
    let fx = fixture(&env).await;
    let (status, _, body) = env
        .request(
            Method::GET,
            &format!("/v1/report-cards/{}/download", fx.published),
            Some(&fx.sari),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["method"], "GET");
    let url = body["url"].as_str().unwrap();
    assert!(
        url.starts_with(&format!(
            "http://s3.test:9000/edutracer-test/{}/report_card/{}/v1.pdf?",
            fx.school, fx.published
        )),
        "{url}"
    );
    assert!(url.contains("rapot-sari-ganjil.pdf"), "{url}");
    assert!(!url.contains("change-me-too"));

    let (status, _, body) = env
        .request(
            Method::GET,
            &format!("/v1/report-cards/{}/download", fx.pending),
            Some(&fx.tono),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    problem(&body, "pdf-not-ready");
    let (status, _, _) = env
        .request(
            Method::GET,
            &format!("/v1/report-cards/{}/download", fx.draft),
            Some(&fx.sari),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn download_needs_configured_storage() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let (status, _, body) = env
        .request(
            Method::GET,
            &format!("/v1/report-cards/{}/download", fx.published),
            Some(&fx.sari),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    problem(&body, "storage-not-configured");
}
