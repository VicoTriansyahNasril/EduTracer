//! Attachment uploads: validation, roles, presigned URLs and download
//! visibility of unattached files.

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
    teacher: String,
    teacher_id: Uuid,
    student: String,
    student_id: Uuid,
    other_student: String,
    other_school_teacher: String,
}

async fn fixture(env: &TestEnv) -> Fx {
    let school = env.seed_school("SMA Unggah").await;
    let other = env.seed_school("SMA Lain").await;
    let mut ids = Vec::new();
    for (s, name, role) in [
        (school, "Guru Unggah", SchoolRole::Teacher),
        (school, "Siswa Unggah", SchoolRole::Student),
        (school, "Siswa Kedua", SchoolRole::Student),
        (other, "Guru Lain", SchoolRole::Teacher),
    ] {
        let (id, _) = env.seed_user(name, true).await;
        env.add_membership(s, id, role.as_str(), "active").await;
        ids.push((id, s, role));
    }
    let tok = |i: usize| token(env, ids[i].0, ids[i].1, vec![ids[i].2]);
    Fx {
        school,
        teacher: tok(0),
        teacher_id: ids[0].0,
        student: tok(1),
        student_id: ids[1].0,
        other_student: tok(2),
        other_school_teacher: tok(3),
    }
}

fn upload(purpose: &str, name: &str, content_type: &str, size: i64) -> Value {
    json!({"purpose": purpose, "filename": name, "content_type": content_type, "size_bytes": size})
}

#[tokio::test]
async fn teacher_gets_presigned_put_for_assignment_file() {
    let Some(env) = TestEnv::with_storage().await else {
        return;
    };
    let fx = fixture(&env).await;

    let (status, _, body) = env
        .request(
            Method::POST,
            "/v1/uploads",
            Some(&fx.teacher),
            Some(upload(
                "assignment",
                "../Soal Bab 1.pdf",
                "application/PDF",
                2048,
            )),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let attachment = &body["attachment"];
    assert_eq!(attachment["purpose"], "assignment");
    assert_eq!(attachment["filename"], "Soal Bab 1.pdf");
    assert_eq!(attachment["content_type"], "application/pdf");
    assert_eq!(attachment["size_bytes"], 2048);
    let id: Uuid = attachment["id"].as_str().unwrap().parse().unwrap();

    let put = &body["upload"];
    assert_eq!(put["method"], "PUT");
    assert_eq!(put["headers"]["content-type"], "application/pdf");
    assert_eq!(put["headers"]["content-length"], "2048");
    let url = put["url"].as_str().unwrap();
    let expected_path = format!(
        "http://s3.test:9000/edutracer-test/{}/assignment/{id}?",
        fx.school
    );
    assert!(url.starts_with(&expected_path), "{url}");
    assert!(url.contains("X-Amz-Signature="));
    assert!(!url.contains("change-me-too"), "secret must never leak");

    let (key, uploader, attached): (String, Uuid, Option<Uuid>) = sqlx::query_as(
        "SELECT object_key, uploaded_by, assignment_id FROM attachments WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&env.owner)
    .await
    .unwrap();
    assert_eq!(key, format!("{}/assignment/{id}", fx.school));
    assert_eq!(uploader, fx.teacher_id);
    assert_eq!(attached, None);
}

#[tokio::test]
async fn upload_purpose_follows_role() {
    let Some(env) = TestEnv::with_storage().await else {
        return;
    };
    let fx = fixture(&env).await;

    let (status, _, body) = env
        .request(
            Method::POST,
            "/v1/uploads",
            Some(&fx.student),
            Some(upload("assignment", "a.pdf", "application/pdf", 10)),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    problem(&body, "insufficient-role");

    let (status, _, body) = env
        .request(
            Method::POST,
            "/v1/uploads",
            Some(&fx.teacher),
            Some(upload("submission", "a.pdf", "application/pdf", 10)),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    problem(&body, "insufficient-role");

    let (status, _, body) = env
        .request(
            Method::POST,
            "/v1/uploads",
            Some(&fx.student),
            Some(upload("submission", "jawaban.jpg", "image/jpeg", 10)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (owner,): (Uuid,) = sqlx::query_as("SELECT uploaded_by FROM attachments WHERE id = $1")
        .bind(
            body["attachment"]["id"]
                .as_str()
                .unwrap()
                .parse::<Uuid>()
                .unwrap(),
        )
        .fetch_one(&env.owner)
        .await
        .unwrap();
    assert_eq!(owner, fx.student_id);
}

#[tokio::test]
async fn upload_rejects_bad_type_size_and_name() {
    let Some(env) = TestEnv::with_storage().await else {
        return;
    };
    let fx = fixture(&env).await;
    for (body, status, slug) in [
        (
            upload("assignment", "x.html", "text/html", 10),
            StatusCode::BAD_REQUEST,
            "unsupported-file-type",
        ),
        (
            upload("assignment", "x.svg", "image/svg+xml", 10),
            StatusCode::BAD_REQUEST,
            "unsupported-file-type",
        ),
        (
            upload(
                "assignment",
                "x.pdf",
                "application/pdf",
                5 * 1024 * 1024 + 1,
            ),
            StatusCode::BAD_REQUEST,
            "file-too-large",
        ),
        (
            upload("assignment", "x.pdf", "application/pdf", 0),
            StatusCode::BAD_REQUEST,
            "bad-request",
        ),
        (
            upload("assignment", "x.pdf", "application/pdf", -5),
            StatusCode::BAD_REQUEST,
            "bad-request",
        ),
        (
            upload("assignment", "../", "application/pdf", 10),
            StatusCode::BAD_REQUEST,
            "invalid-filename",
        ),
        (
            upload("assignment", "   ", "application/pdf", 10),
            StatusCode::BAD_REQUEST,
            "invalid-filename",
        ),
        (
            json!({"purpose": "avatar", "filename": "a.png", "content_type": "image/png", "size_bytes": 1}),
            StatusCode::BAD_REQUEST,
            "bad-request",
        ),
    ] {
        let (got, _, res) = env
            .request(
                Method::POST,
                "/v1/uploads",
                Some(&fx.teacher),
                Some(body.clone()),
            )
            .await;
        assert_eq!(got, status, "{body} -> {res}");
        problem(&res, slug);
    }
    let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM attachments WHERE school_id = $1")
        .bind(fx.school)
        .fetch_one(&env.owner)
        .await
        .unwrap();
    assert_eq!(count, 0, "nothing recorded for rejected uploads");
}

#[tokio::test]
async fn uploads_need_configured_storage() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let (status, _, body) = env
        .request(
            Method::POST,
            "/v1/uploads",
            Some(&fx.teacher),
            Some(upload("assignment", "a.pdf", "application/pdf", 10)),
        )
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    problem(&body, "storage-not-configured");
    let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM attachments WHERE school_id = $1")
        .bind(fx.school)
        .fetch_one(&env.owner)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn uploader_can_download_unattached_file_others_cannot() {
    let Some(env) = TestEnv::with_storage().await else {
        return;
    };
    let fx = fixture(&env).await;
    let (_, _, body) = env
        .request(
            Method::POST,
            "/v1/uploads",
            Some(&fx.student),
            Some(upload(
                "submission",
                "Esai Akhir.docx",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
                99,
            )),
        )
        .await;
    let id = body["attachment"]["id"].as_str().unwrap().to_owned();
    let path = format!("/v1/attachments/{id}/download");

    let (status, _, get) = env
        .request(Method::GET, &path, Some(&fx.student), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{get}");
    assert_eq!(get["method"], "GET");
    let url = get["url"].as_str().unwrap();
    assert!(
        url.contains("response-content-disposition=attachment"),
        "{url}"
    );
    assert!(url.contains("Esai%2520Akhir.docx"), "{url}");

    for other in [&fx.other_student, &fx.teacher, &fx.other_school_teacher] {
        let (status, _, _) = env.request(Method::GET, &path, Some(other), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, _, _) = env
        .request(
            Method::GET,
            &format!("/v1/attachments/{}/download", Uuid::now_v7()),
            Some(&fx.student),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let _ = fx.teacher_id;
}
