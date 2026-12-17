//! Assignments: creation with attachments, visibility per role,
//! submissions, grading and notifications — scoped to the token's school.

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

/// School A: class X-1 (homeroom Budi) with Sari and Tono; Rina teaches MTK
/// in X-1. Dewi is in X-2. School B has its own teacher and class subject.
struct Fx {
    a: Uuid,
    math: Uuid,
    admin: String,
    rina: String,
    budi: String,
    sari: String,
    sari_id: Uuid,
    tono: String,
    tono_id: Uuid,
    dewi: String,
    parent: String,
    teacher_b: String,
    math_b: Uuid,
}

async fn fixture(env: &TestEnv) -> Fx {
    let a = env.seed_school("SMA Tugas A").await;
    let b = env.seed_school("SMA Tugas B").await;
    let mut ids = Vec::new();
    for (school, name, role) in [
        (a, "Admin A", SchoolRole::SchoolAdmin),
        (a, "Rina", SchoolRole::Teacher),
        (a, "Budi", SchoolRole::Teacher),
        (a, "Sari", SchoolRole::Student),
        (a, "Tono", SchoolRole::Student),
        (a, "Dewi", SchoolRole::Student),
        (a, "Ortu", SchoolRole::Parent),
        (b, "Guru B", SchoolRole::Teacher),
    ] {
        let (id, _) = env.seed_user(name, true).await;
        env.add_membership(school, id, role.as_str(), "active")
            .await;
        ids.push((id, school, role));
    }
    let tok = |i: usize| token(env, ids[i].0, ids[i].1, vec![ids[i].2]);
    let year_a = env.seed_academic_year(a, "2026/2027", true).await;
    let year_b = env.seed_academic_year(b, "2026/2027", true).await;
    let x1 = env.seed_class(a, year_a, "X-1", Some(ids[2].0)).await;
    let x2 = env.seed_class(a, year_a, "X-2", None).await;
    env.enroll(a, x1, ids[3].0).await;
    env.enroll(a, x1, ids[4].0).await;
    env.enroll(a, x2, ids[5].0).await;
    let mtk = env.seed_subject(a, "MTK", "Matematika").await;
    let math = env.seed_class_subject(a, x1, mtk, Some(ids[1].0)).await;
    env.seed_class_subject(a, x2, mtk, None).await;
    let xb = env.seed_class(b, year_b, "X-1", None).await;
    let mtk_b = env.seed_subject(b, "MTK", "Matematika").await;
    let math_b = env.seed_class_subject(b, xb, mtk_b, Some(ids[7].0)).await;
    Fx {
        a,
        math,
        admin: tok(0),
        rina: tok(1),
        budi: tok(2),
        sari: tok(3),
        sari_id: ids[3].0,
        tono: tok(4),
        tono_id: ids[4].0,
        dewi: tok(5),
        parent: tok(6),
        teacher_b: tok(7),
        math_b,
    }
}

async fn upload(env: &TestEnv, tok: &str, purpose: &str) -> String {
    let (status, _, body) = env
        .request(
            Method::POST,
            "/v1/uploads",
            Some(tok),
            Some(json!({"purpose": purpose, "filename": "berkas.pdf", "content_type": "application/pdf", "size_bytes": 100})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["attachment"]["id"].as_str().unwrap().to_owned()
}

fn due_in(days: i64) -> String {
    (chrono::Utc::now() + chrono::Duration::days(days)).to_rfc3339()
}

async fn create(env: &TestEnv, tok: &str, cs: Uuid, files: Vec<String>) -> (StatusCode, Value) {
    let (status, _, body) = env
        .request(
            Method::POST,
            "/v1/assignments",
            Some(tok),
            Some(json!({
                "class_subject_id": cs, "title": "  Latihan Bab 1 ", "description": "Kerjakan nomor 1-10",
                "due_at": due_in(7), "max_score": 100, "attachment_ids": files,
            })),
        )
        .await;
    (status, body)
}

async fn create_ok(env: &TestEnv, fx: &Fx) -> String {
    let (status, body) = create(env, &fx.rina, fx.math, vec![]).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["assignment"]["id"].as_str().unwrap().to_owned()
}

async fn count(env: &TestEnv, sql: &'static str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(&env.owner)
        .await
        .unwrap()
}

#[tokio::test]
async fn teacher_lists_own_class_subjects() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let (status, _, body) = env
        .request(Method::GET, "/v1/me/class-subjects", Some(&fx.rina), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let items = body.as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], fx.math.to_string());
    assert_eq!(items[0]["class"]["name"], "X-1");
    assert_eq!(items[0]["subject"]["name"], "Matematika");

    let (_, _, body) = env
        .request(Method::GET, "/v1/me/class-subjects", Some(&fx.admin), None)
        .await;
    assert_eq!(body.as_array().unwrap().len(), 2);
    let (_, _, body) = env
        .request(Method::GET, "/v1/me/class-subjects", Some(&fx.budi), None)
        .await;
    assert_eq!(body.as_array().unwrap().len(), 0);
    let (status, _, _) = env
        .request(Method::GET, "/v1/me/class-subjects", Some(&fx.sari), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn teacher_creates_assignment_with_attachment_and_students_are_notified() {
    let Some(env) = TestEnv::with_storage().await else {
        return;
    };
    let fx = fixture(&env).await;
    let file = upload(&env, &fx.rina, "assignment").await;
    let (status, body) = create(&env, &fx.rina, fx.math, vec![file.clone()]).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["assignment"]["title"], "Latihan Bab 1");
    assert_eq!(body["assignment"]["class"]["name"], "X-1");
    assert_eq!(body["assignment"]["allow_late"], true);
    assert_eq!(body["can_manage"], true);
    assert_eq!(body["attachments"][0]["id"], file);
    assert_eq!(body["counts"]["students"], 2);
    assert_eq!(body["counts"]["submitted"], 0);
    let id: Uuid = body["assignment"]["id"].as_str().unwrap().parse().unwrap();

    let notes: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT user_id, kind, title FROM user_notifications WHERE data->>'assignment_id' = $1 ORDER BY user_id",
    )
    .bind(id.to_string())
    .fetch_all(&env.owner)
    .await
    .unwrap();
    let mut expected = vec![fx.sari_id, fx.tono_id];
    expected.sort();
    assert_eq!(notes.iter().map(|n| n.0).collect::<Vec<_>>(), expected);
    assert!(
        notes
            .iter()
            .all(|n| n.1 == "assignment.created" && n.2 == "Tugas baru Matematika")
    );
    assert_eq!(
        count(
            &env,
            "SELECT count(*) FROM outbox_jobs WHERE school_id = $1 AND kind = 'push.notify'",
            fx.a
        )
        .await,
        1
    );

    // The students see the file.
    let (status, _, _) = env
        .request(
            Method::GET,
            &format!("/v1/attachments/{file}/download"),
            Some(&fx.sari),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = env
        .request(
            Method::GET,
            &format!("/v1/attachments/{file}/download"),
            Some(&fx.dewi),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn create_checks_target_role_and_input() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let (status, _) = create(&env, &fx.rina, fx.math_b, vec![]).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "other school's class subject"
    );
    let (status, _) = create(&env, &fx.teacher_b, fx.math, vec![]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = create(&env, &fx.budi, fx.math, vec![]).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    problem(&body, "insufficient-role");
    let (status, _) = create(&env, &fx.sari, fx.math, vec![]).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = create(&env, &fx.admin, fx.math, vec![]).await;
    assert_eq!(status, StatusCode::CREATED);

    for (body, slug) in [
        (
            json!({"class_subject_id": fx.math, "title": "x", "due_at": due_in(-1)}),
            "due-in-past",
        ),
        (
            json!({"class_subject_id": fx.math, "title": " ", "due_at": due_in(1)}),
            "bad-request",
        ),
        (
            json!({"class_subject_id": fx.math, "title": "x", "due_at": due_in(1), "max_score": 0}),
            "bad-request",
        ),
        (
            json!({"class_subject_id": fx.math, "title": "x", "due_at": due_in(1),
                "attachment_ids": (0..11).map(|_| Uuid::now_v7()).collect::<Vec<_>>()}),
            "too-many-attachments",
        ),
    ] {
        let (status, _, res) = env
            .request(Method::POST, "/v1/assignments", Some(&fx.rina), Some(body))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{res}");
        problem(&res, slug);
    }
}

#[tokio::test]
async fn foreign_or_attached_uploads_are_rejected() {
    let Some(env) = TestEnv::with_storage().await else {
        return;
    };
    let fx = fixture(&env).await;
    let admins = upload(&env, &fx.admin, "assignment").await;
    let student_file = upload(&env, &fx.sari, "submission").await;
    let mine = upload(&env, &fx.rina, "assignment").await;
    for files in [
        vec![admins.clone()],
        vec![student_file.clone()],
        vec![Uuid::now_v7().to_string()],
        vec![mine.clone(), admins],
    ] {
        let (status, body) = create(&env, &fx.rina, fx.math, files).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        problem(&body, "invalid-attachment");
    }
    let before = count(
        &env,
        "SELECT count(*) FROM assignments WHERE school_id = $1",
        fx.a,
    )
    .await;
    assert_eq!(before, 0, "rejected creates leave nothing behind");

    let (status, _) = create(&env, &fx.rina, fx.math, vec![mine.clone()]).await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, body) = create(&env, &fx.rina, fx.math, vec![mine]).await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "already attached elsewhere"
    );
    problem(&body, "invalid-attachment");
}

#[tokio::test]
async fn visibility_follows_roles() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let id = create_ok(&env, &fx).await;
    let path = format!("/v1/assignments/{id}");

    for (tok, expected) in [
        (&fx.rina, 1),
        (&fx.budi, 1),
        (&fx.admin, 1),
        (&fx.sari, 1),
        (&fx.dewi, 0),
    ] {
        let (status, _, body) = env
            .request(Method::GET, "/v1/assignments", Some(tok), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["items"].as_array().unwrap().len(), expected, "{body}");
    }
    let (_, _, body) = env
        .request(Method::GET, "/v1/assignments", Some(&fx.sari), None)
        .await;
    assert_eq!(body["items"][0]["can_manage"], false);
    assert!(body["items"][0]["counts"].is_null());
    assert!(body["items"][0]["my_submission"].is_null());
    let (_, _, body) = env
        .request(Method::GET, "/v1/assignments", Some(&fx.budi), None)
        .await;
    assert_eq!(body["items"][0]["can_manage"], false);
    assert_eq!(body["items"][0]["counts"]["students"], 2);

    let (status, _, body) = env
        .request(Method::GET, "/v1/assignments", Some(&fx.parent), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    problem(&body, "insufficient-role");
    for tok in [&fx.parent, &fx.dewi, &fx.teacher_b] {
        let (status, _, _) = env.request(Method::GET, &path, Some(tok), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, _, body) = env.request(Method::GET, &path, Some(&fx.budi), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (body["can_manage"].clone(), body["can_review"].clone()),
        (json!(false), json!(true))
    );
    let (_, _, body) = env
        .request(Method::GET, "/v1/assignments", Some(&fx.teacher_b), None)
        .await;
    assert_eq!(body["items"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn student_submits_and_resubmits_until_graded() {
    let Some(env) = TestEnv::with_storage().await else {
        return;
    };
    let fx = fixture(&env).await;
    let id = create_ok(&env, &fx).await;
    let path = format!("/v1/assignments/{id}/submission");

    let (status, _, body) = env
        .request(
            Method::PUT,
            &path,
            Some(&fx.sari),
            Some(json!({"note": "  "})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&body, "empty-submission");

    let first = upload(&env, &fx.sari, "submission").await;
    let (status, _, body) = env
        .request(
            Method::PUT,
            &path,
            Some(&fx.sari),
            Some(json!({"note": "Jawaban saya", "attachment_ids": [first]})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["status"], "submitted");
    assert_eq!(body["is_late"], false);
    assert_eq!(body["student"]["name"], "Sari");
    assert_eq!(body["attachments"][0]["id"], first);
    let submission = body["id"].as_str().unwrap().to_owned();

    // Tono cannot use Sari's file; Sari can replace hers.
    let (status, _, _) = env
        .request(
            Method::PUT,
            &path,
            Some(&fx.tono),
            Some(json!({"attachment_ids": [first]})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let second = upload(&env, &fx.sari, "submission").await;
    let (status, _, body) = env
        .request(
            Method::PUT,
            &path,
            Some(&fx.sari),
            Some(json!({"attachment_ids": [second]})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["id"], submission);
    assert!(body["note"].is_null());
    assert_eq!(body["attachments"].as_array().unwrap().len(), 1);
    assert_eq!(body["attachments"][0]["id"], second);
    let gone: i64 = sqlx::query_scalar("SELECT count(*) FROM attachments WHERE id = $1::uuid")
        .bind(&first)
        .fetch_one(&env.owner)
        .await
        .unwrap();
    assert_eq!(gone, 0, "replaced file row removed");

    let (_, _, detail) = env
        .request(
            Method::GET,
            &format!("/v1/assignments/{id}"),
            Some(&fx.sari),
            None,
        )
        .await;
    assert_eq!(detail["my_submission"]["id"], submission);
    let (_, _, list) = env
        .request(Method::GET, "/v1/assignments", Some(&fx.sari), None)
        .await;
    assert_eq!(list["items"][0]["my_submission"]["status"], "submitted");

    let (status, _, _) = env
        .request(
            Method::PUT,
            &format!("/v1/submissions/{submission}/grade"),
            Some(&fx.rina),
            Some(json!({"score": 90})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, body) = env
        .request(
            Method::PUT,
            &path,
            Some(&fx.sari),
            Some(json!({"note": "revisi"})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    problem(&body, "already-graded");
}

#[tokio::test]
async fn late_submission_flags_or_rejects() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let id = create_ok(&env, &fx).await;
    sqlx::query("UPDATE assignments SET due_at = now() - interval '1 hour' WHERE id = $1::uuid")
        .bind(&id)
        .execute(&env.owner)
        .await
        .unwrap();
    let path = format!("/v1/assignments/{id}/submission");
    let (status, _, body) = env
        .request(
            Method::PUT,
            &path,
            Some(&fx.sari),
            Some(json!({"note": "maaf telat"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["is_late"], true);

    sqlx::query("UPDATE assignments SET allow_late = false WHERE id = $1::uuid")
        .bind(&id)
        .execute(&env.owner)
        .await
        .unwrap();
    let (status, _, body) = env
        .request(
            Method::PUT,
            &path,
            Some(&fx.tono),
            Some(json!({"note": "x"})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    problem(&body, "past-due");
}

#[tokio::test]
async fn only_enrolled_students_submit() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let id = create_ok(&env, &fx).await;
    let path = format!("/v1/assignments/{id}/submission");
    let body = Some(json!({"note": "x"}));
    let (status, _, _) = env
        .request(Method::PUT, &path, Some(&fx.dewi), body.clone())
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, res) = env
        .request(Method::PUT, &path, Some(&fx.rina), body.clone())
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    problem(&res, "insufficient-role");
    let (status, _, _) = env
        .request(Method::PUT, &path, Some(&fx.parent), body)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn teacher_sees_roster_and_grades_with_notification() {
    let Some(env) = TestEnv::with_storage().await else {
        return;
    };
    let fx = fixture(&env).await;
    let id = create_ok(&env, &fx).await;
    let file = upload(&env, &fx.sari, "submission").await;
    let (_, _, sub) = env
        .request(
            Method::PUT,
            &format!("/v1/assignments/{id}/submission"),
            Some(&fx.sari),
            Some(json!({"attachment_ids": [file]})),
        )
        .await;
    let submission = sub["id"].as_str().unwrap().to_owned();

    let (status, _, roster) = env
        .request(
            Method::GET,
            &format!("/v1/assignments/{id}/submissions"),
            Some(&fx.rina),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{roster}");
    let roster = roster.as_array().unwrap();
    assert_eq!(roster.len(), 2);
    assert_eq!(roster[0]["student"]["name"], "Sari");
    assert_eq!(roster[0]["submission"]["attachments"][0]["id"], file);
    assert!(roster[1]["submission"].is_null());

    // Teachers can download the student's file; other students cannot.
    let dl = format!("/v1/attachments/{file}/download");
    assert_eq!(
        env.request(Method::GET, &dl, Some(&fx.rina), None).await.0,
        StatusCode::OK
    );
    assert_eq!(
        env.request(Method::GET, &dl, Some(&fx.budi), None).await.0,
        StatusCode::OK
    );
    assert_eq!(
        env.request(Method::GET, &dl, Some(&fx.tono), None).await.0,
        StatusCode::NOT_FOUND
    );

    let grade = format!("/v1/submissions/{submission}/grade");
    for score in [-1, 101] {
        let (status, _, body) = env
            .request(
                Method::PUT,
                &grade,
                Some(&fx.rina),
                Some(json!({"score": score})),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        problem(&body, "score-out-of-range");
    }
    let (status, _, body) = env
        .request(
            Method::PUT,
            &grade,
            Some(&fx.budi),
            Some(json!({"score": 80})),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "homeroom reviews but does not grade"
    );
    problem(&body, "insufficient-role");
    assert_eq!(
        env.request(
            Method::PUT,
            &grade,
            Some(&fx.tono),
            Some(json!({"score": 80}))
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        env.request(
            Method::PUT,
            &grade,
            Some(&fx.teacher_b),
            Some(json!({"score": 80}))
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );

    let jobs_before = count(
        &env,
        "SELECT count(*) FROM outbox_jobs WHERE school_id = $1",
        fx.a,
    )
    .await;
    let (status, _, body) = env
        .request(
            Method::PUT,
            &grade,
            Some(&fx.rina),
            Some(json!({"score": 88, "feedback": " Bagus "})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "graded");
    assert_eq!(body["score"], 88);
    assert_eq!(body["feedback"], "Bagus");
    assert_eq!(body["graded_by"]["name"], "Rina");
    assert_eq!(
        count(
            &env,
            "SELECT count(*) FROM outbox_jobs WHERE school_id = $1",
            fx.a
        )
        .await,
        jobs_before + 1
    );
    let (kind, text): (String, String) = sqlx::query_as(
        "SELECT kind, body FROM user_notifications WHERE user_id = $1 AND kind = 'assignment.graded'",
    )
    .bind(fx.sari_id)
    .fetch_one(&env.owner)
    .await
    .unwrap();
    assert_eq!(kind, "assignment.graded");
    assert_eq!(text, "Latihan Bab 1 · Nilai 88/100");

    let (status, _, body) = env
        .request(
            Method::GET,
            &format!("/v1/submissions/{submission}"),
            Some(&fx.sari),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["score"], 88);
    assert_eq!(
        env.request(
            Method::GET,
            &format!("/v1/submissions/{submission}"),
            Some(&fx.tono),
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        env.request(
            Method::GET,
            &format!("/v1/assignments/{id}/submissions"),
            Some(&fx.sari),
            None
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );

    // Regrading is allowed; max_score cannot drop below an existing score.
    let (status, _, _) = env
        .request(
            Method::PUT,
            &grade,
            Some(&fx.admin),
            Some(json!({"score": 95})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, body) = env
        .request(
            Method::PUT,
            &format!("/v1/assignments/{id}"),
            Some(&fx.rina),
            Some(json!({"title": "Latihan", "due_at": due_in(3), "max_score": 90})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    problem(&body, "score-above-max");
}

#[tokio::test]
async fn update_replaces_attachments_and_delete_needs_no_submissions() {
    let Some(env) = TestEnv::with_storage().await else {
        return;
    };
    let fx = fixture(&env).await;
    let a = upload(&env, &fx.rina, "assignment").await;
    let (_, body) = create(&env, &fx.rina, fx.math, vec![a.clone()]).await;
    let id = body["assignment"]["id"].as_str().unwrap().to_owned();
    let path = format!("/v1/assignments/{id}");

    // Without attachment_ids the files stay; the admin may keep the teacher's file.
    let (status, _, body) = env
        .request(
            Method::PUT,
            &path,
            Some(&fx.admin),
            Some(json!({"title": "Diubah", "due_at": due_in(2)})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["assignment"]["title"], "Diubah");
    assert_eq!(body["attachments"].as_array().unwrap().len(), 1);
    let b = upload(&env, &fx.rina, "assignment").await;
    let (status, _, body) = env
        .request(
            Method::PUT,
            &path,
            Some(&fx.rina),
            Some(json!({"title": "Diubah", "due_at": due_in(2), "attachment_ids": [a, b]})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["attachments"].as_array().unwrap().len(), 2);
    let (_, _, body) = env
        .request(
            Method::PUT,
            &path,
            Some(&fx.rina),
            Some(json!({"title": "Diubah", "due_at": due_in(2), "attachment_ids": [b]})),
        )
        .await;
    assert_eq!(body["attachments"].as_array().unwrap().len(), 1);

    let edit = Some(json!({"title": "x", "due_at": due_in(2)}));
    assert_eq!(
        env.request(Method::PUT, &path, Some(&fx.budi), edit.clone())
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        env.request(Method::PUT, &path, Some(&fx.sari), edit)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        env.request(Method::DELETE, &path, Some(&fx.sari), None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );

    env.request(
        Method::PUT,
        &format!("{path}/submission"),
        Some(&fx.sari),
        Some(json!({"note": "x"})),
    )
    .await;
    let (status, _, body) = env
        .request(Method::DELETE, &path, Some(&fx.rina), None)
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    problem(&body, "has-submissions");

    let other = create_ok(&env, &fx).await;
    let (status, _, _) = env
        .request(
            Method::DELETE,
            &format!("/v1/assignments/{other}"),
            Some(&fx.rina),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        env.request(
            Method::GET,
            &format!("/v1/assignments/{other}"),
            Some(&fx.rina),
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let _ = fx.tono;
}

#[tokio::test]
async fn moving_the_due_date_clears_the_reminder() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let id: Uuid = create_ok(&env, &fx).await.parse().unwrap();
    let path = format!("/v1/assignments/{id}");
    let reminded = |env: &TestEnv| {
        let owner = env.owner.clone();
        async move {
            sqlx::query_scalar::<_, bool>(
                "SELECT reminded_at IS NOT NULL FROM assignments WHERE id = $1",
            )
            .bind(id)
            .fetch_one(&owner)
            .await
            .unwrap()
        }
    };
    let mark = "UPDATE assignments SET reminded_at = now() WHERE id = $1 RETURNING 1::bigint";
    count(&env, mark, id).await;
    let (_, _, body) = env.request(Method::GET, &path, Some(&fx.rina), None).await;
    let due = body["assignment"]["due_at"].as_str().unwrap().to_owned();

    // Same due date (title edit): the reminder stays sent.
    let (status, _, body) = env
        .request(
            Method::PUT,
            &path,
            Some(&fx.rina),
            Some(json!({"title": "Judul baru", "due_at": due})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(reminded(&env).await);

    // A new due date: the worker reminds again.
    let (status, _, body) = env
        .request(
            Method::PUT,
            &path,
            Some(&fx.rina),
            Some(json!({"title": "Judul baru", "due_at": due_in(3)})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!reminded(&env).await);
}
