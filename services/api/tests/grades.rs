//! Grades: grade items per class subject and term, bulk score entry with
//! notifications, import from assignments, and the student's own view —
//! scoped to the token's school.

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

/// School A (active year with terms Ganjil and Genap): class X-1 (homeroom
/// Budi) with Sari and Tono; Rina teaches MTK and Budi nothing in X-1; IPA
/// in X-1 has no teacher. Dewi is in X-2. An inactive year has its own
/// term. School B has its own teacher, class subject and term.
struct Fx {
    a: Uuid,
    math: Uuid,
    science: Uuid,
    ganjil: Uuid,
    genap: Uuid,
    old_term: Uuid,
    admin: String,
    rina: String,
    budi: String,
    sari: String,
    sari_id: Uuid,
    tono: String,
    tono_id: Uuid,
    dewi_id: Uuid,
    parent: String,
    teacher_b: String,
    math_b: Uuid,
    term_b: Uuid,
}

async fn fixture(env: &TestEnv) -> Fx {
    let a = env.seed_school("SMA Nilai A").await;
    let b = env.seed_school("SMA Nilai B").await;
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
    let old_year = env.seed_academic_year(a, "2025/2026", false).await;
    let year_b = env.seed_academic_year(b, "2026/2027", true).await;
    let ganjil = env
        .seed_term(a, year_a, "Ganjil", "2026-07-13", "2026-12-19")
        .await;
    let genap = env
        .seed_term(a, year_a, "Genap", "2027-01-04", "2027-06-30")
        .await;
    let old_term = env
        .seed_term(a, old_year, "Ganjil", "2026-07-13", "2026-12-19")
        .await;
    let term_b = env
        .seed_term(b, year_b, "Ganjil", "2026-07-13", "2026-12-19")
        .await;
    let x1 = env.seed_class(a, year_a, "X-1", Some(ids[2].0)).await;
    let x2 = env.seed_class(a, year_a, "X-2", None).await;
    env.enroll(a, x1, ids[3].0).await;
    env.enroll(a, x1, ids[4].0).await;
    env.enroll(a, x2, ids[5].0).await;
    let mtk = env.seed_subject(a, "MTK", "Matematika").await;
    let ipa = env.seed_subject(a, "IPA", "IPA").await;
    let math = env.seed_class_subject(a, x1, mtk, Some(ids[1].0)).await;
    let science = env.seed_class_subject(a, x1, ipa, None).await;
    env.seed_class_subject(a, x2, mtk, Some(ids[1].0)).await;
    let xb = env.seed_class(b, year_b, "X-1", None).await;
    let mtk_b = env.seed_subject(b, "MTK", "Matematika").await;
    let math_b = env.seed_class_subject(b, xb, mtk_b, Some(ids[7].0)).await;
    Fx {
        a,
        math,
        science,
        ganjil,
        genap,
        old_term,
        admin: tok(0),
        rina: tok(1),
        budi: tok(2),
        sari: tok(3),
        sari_id: ids[3].0,
        tono: tok(4),
        tono_id: ids[4].0,
        dewi_id: ids[5].0,
        parent: tok(6),
        teacher_b: tok(7),
        math_b,
        term_b,
    }
}

async fn create(env: &TestEnv, tok: &str, body: Value) -> (StatusCode, Value) {
    let (status, _, body) = env
        .request(Method::POST, "/v1/grade-items", Some(tok), Some(body))
        .await;
    (status, body)
}

async fn create_ok(env: &TestEnv, tok: &str, body: Value) -> String {
    let (status, body) = create(env, tok, body).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["item"]["id"].as_str().unwrap().to_owned()
}

async fn save(env: &TestEnv, tok: &str, item: &str, grades: Value) -> (StatusCode, Value) {
    let (status, _, body) = env
        .request(
            Method::PUT,
            &format!("/v1/grade-items/{item}/grades"),
            Some(tok),
            Some(json!({ "grades": grades })),
        )
        .await;
    (status, body)
}

fn score_of(body: &Value, student: Uuid) -> Value {
    body["roster"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["student"]["id"] == student.to_string())
        .map(|e| e["score"].clone())
        .unwrap_or(Value::Null)
}

async fn grade_notes(env: &TestEnv, school: Uuid) -> Vec<(Uuid, String)> {
    sqlx::query_as(
        "SELECT user_id, body FROM user_notifications
         WHERE school_id = $1 AND kind = 'grade.recorded' ORDER BY created_at, user_id",
    )
    .bind(school)
    .fetch_all(&env.owner)
    .await
    .unwrap()
}

async fn push_jobs(env: &TestEnv, school: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM outbox_jobs WHERE school_id = $1 AND kind = 'push.notify'",
    )
    .bind(school)
    .fetch_one(&env.owner)
    .await
    .unwrap()
}

#[tokio::test]
async fn teacher_creates_items_and_enters_scores_with_notifications() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let (status, body) = create(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "term_id": fx.ganjil, "kind": "midterm",
               "title": "  UTS Ganjil ", "weight": 3, "max_score": 50}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["item"]["title"], "UTS Ganjil");
    assert_eq!(body["item"]["kind"], "midterm");
    assert_eq!(body["item"]["weight"], 3);
    assert_eq!(body["item"]["max_score"], 50);
    assert_eq!(body["item"]["student_count"], 2);
    assert_eq!(body["item"]["graded_count"], 0);
    assert_eq!(body["item"]["class"]["name"], "X-1");
    assert_eq!(body["can_manage"], true);
    let roster: Vec<&str> = body["roster"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["student"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(roster, ["Sari", "Tono"]);
    let item = body["item"]["id"].as_str().unwrap().to_owned();

    let (status, body) = save(
        &env,
        &fx.rina,
        &item,
        json!([{"student_id": fx.sari_id, "score": 45}, {"student_id": fx.tono_id, "score": 30}]),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(score_of(&body, fx.sari_id), 45);
    assert_eq!(score_of(&body, fx.tono_id), 30);
    assert_eq!(body["item"]["graded_count"], 2);

    let notes = grade_notes(&env, fx.a).await;
    assert_eq!(notes.len(), 2);
    assert!(
        notes
            .iter()
            .any(|(u, b)| *u == fx.sari_id && b == "UTS Ganjil (UTS) · Nilai 45/50")
    );
    assert_eq!(push_jobs(&env, fx.a).await, 1, "one push job per request");

    let (status, _, list) = env
        .request(
            Method::GET,
            &format!(
                "/v1/grade-items?class_subject_id={}&term_id={}",
                fx.math, fx.ganjil
            ),
            Some(&fx.rina),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["graded_count"], 2);
    let (_, _, other_term) = env
        .request(
            Method::GET,
            &format!(
                "/v1/grade-items?class_subject_id={}&term_id={}",
                fx.math, fx.genap
            ),
            Some(&fx.admin),
            None,
        )
        .await;
    assert_eq!(other_term.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn create_rejects_foreign_untaught_and_wrong_term() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let body = |cs: Uuid, term: Uuid| json!({"class_subject_id": cs, "term_id": term, "kind": "quiz", "title": "Kuis"});
    let (status, _) = create(&env, &fx.rina, body(fx.math_b, fx.ganjil)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "other school class subject");
    let (status, res) = create(&env, &fx.budi, body(fx.math, fx.ganjil)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    problem(&res, "insufficient-role");
    let (status, _) = create(&env, &fx.sari, body(fx.math, fx.ganjil)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, res) = create(&env, &fx.rina, body(fx.math, fx.old_term)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&res, "term-mismatch");
    let (status, res) = create(&env, &fx.rina, body(fx.math, fx.term_b)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&res, "term-mismatch");
    let (status, res) = create(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "term_id": fx.ganjil, "kind": "quiz", "title": "x", "weight": 101}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&res, "bad-request");
    let (status, _) = create(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "term_id": fx.ganjil, "kind": "exam", "title": "x"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "unknown kind");
    // The admin may create for any class subject, also one without a teacher.
    create_ok(&env, &fx.admin, body(fx.science, fx.ganjil)).await;
    let (status, _) = create(&env, &fx.teacher_b, body(fx.math_b, fx.term_b)).await;
    assert_eq!(status, StatusCode::CREATED);
}

#[tokio::test]
async fn scores_for_unenrolled_or_out_of_range_are_rejected_atomically() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let item = create_ok(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "term_id": fx.ganjil, "kind": "quiz", "title": "Kuis 1"}),
    )
    .await;
    let (status, body) = save(
        &env,
        &fx.rina,
        &item,
        json!([{"student_id": fx.sari_id, "score": 90}, {"student_id": fx.dewi_id, "score": 80}]),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&body, "not-enrolled");
    let (status, body) = save(
        &env,
        &fx.rina,
        &item,
        json!([{"student_id": fx.sari_id, "score": 90}, {"student_id": fx.tono_id, "score": 101}]),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&body, "score-out-of-range");
    let (status, _) = save(
        &env,
        &fx.rina,
        &item,
        json!([{"student_id": fx.sari_id, "score": -1}]),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = save(
        &env,
        &fx.rina,
        &item,
        json!([{"student_id": fx.sari_id, "score": 1}, {"student_id": fx.sari_id, "score": 2}]),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "duplicate student");

    let written: i64 = sqlx::query_scalar("SELECT count(*) FROM grades WHERE grade_item_id = $1")
        .bind(item.parse::<Uuid>().unwrap())
        .fetch_one(&env.owner)
        .await
        .unwrap();
    assert_eq!(written, 0);
    assert!(grade_notes(&env, fx.a).await.is_empty());
}

#[tokio::test]
async fn clearing_a_score_and_resaving_same_value_is_silent() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let item = create_ok(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "term_id": fx.ganjil, "kind": "quiz", "title": "Kuis 1"}),
    )
    .await;
    save(
        &env,
        &fx.rina,
        &item,
        json!([{"student_id": fx.sari_id, "score": 70}]),
    )
    .await;
    assert_eq!(grade_notes(&env, fx.a).await.len(), 1);

    let (status, body) = save(
        &env,
        &fx.rina,
        &item,
        json!([{"student_id": fx.sari_id, "score": 70}, {"student_id": fx.tono_id, "score": null}]),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        grade_notes(&env, fx.a).await.len(),
        1,
        "unchanged is silent"
    );
    assert_eq!(push_jobs(&env, fx.a).await, 1);

    let (_, body) = save(
        &env,
        &fx.rina,
        &item,
        json!([{"student_id": fx.sari_id, "score": null}]),
    )
    .await;
    assert_eq!(score_of(&body, fx.sari_id), Value::Null);
    assert_eq!(body["item"]["graded_count"], 0);
    assert_eq!(grade_notes(&env, fx.a).await.len(), 1, "clearing is silent");

    let (_, body) = save(
        &env,
        &fx.rina,
        &item,
        json!([{"student_id": fx.sari_id, "score": 75}]),
    )
    .await;
    assert_eq!(score_of(&body, fx.sari_id), 75);
    assert_eq!(grade_notes(&env, fx.a).await.len(), 2);
}

#[tokio::test]
async fn homeroom_reads_but_cannot_write() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let item = create_ok(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "term_id": fx.ganjil, "kind": "final", "title": "UAS"}),
    )
    .await;
    let (status, _, body) = env
        .request(
            Method::GET,
            &format!("/v1/grade-items/{item}"),
            Some(&fx.budi),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["can_manage"], false);
    let (status, _, _) = env
        .request(
            Method::GET,
            &format!("/v1/grade-items?class_subject_id={}", fx.math),
            Some(&fx.budi),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = save(
        &env,
        &fx.budi,
        &item,
        json!([{"student_id": fx.sari_id, "score": 70}]),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    problem(&body, "insufficient-role");
    let (status, _, _) = env
        .request(
            Method::DELETE,
            &format!("/v1/grade-items/{item}"),
            Some(&fx.budi),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn import_and_sync_from_assignment() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let assignment: Uuid = sqlx::query_scalar(
        "INSERT INTO assignments (school_id, class_subject_id, title, due_at, max_score, created_at, updated_at)
         VALUES ($1, $2, 'Latihan Bab 1', now() + interval '1 day', 20, now(), now()) RETURNING id",
    )
    .bind(fx.a)
    .bind(fx.math)
    .fetch_one(&env.owner)
    .await
    .unwrap();
    let submit = |student: Uuid, graded: Option<i32>| {
        let owner = env.owner.clone();
        async move {
            sqlx::query(
                "INSERT INTO submissions (school_id, assignment_id, student_id, status, score, graded_at, submitted_at, created_at, updated_at)
                 VALUES ($1, $2, $3, CASE WHEN $4::int IS NULL THEN 'submitted' ELSE 'graded' END, $4,
                         CASE WHEN $4::int IS NULL THEN NULL ELSE now() END, now(), now(), now())
                 ON CONFLICT (assignment_id, student_id) DO UPDATE SET status = EXCLUDED.status,
                     score = EXCLUDED.score, graded_at = EXCLUDED.graded_at",
            )
            .bind(fx.a)
            .bind(assignment)
            .bind(student)
            .bind(graded)
            .execute(&owner)
            .await
            .unwrap();
        }
    };
    submit(fx.sari_id, Some(18)).await;
    submit(fx.tono_id, None).await;

    let (status, body) = create(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "term_id": fx.ganjil, "kind": "assignment",
               "title": "Latihan Bab 1", "max_score": 100, "assignment_id": assignment}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["item"]["max_score"], 20, "copied from the assignment");
    assert_eq!(body["item"]["assignment_id"], assignment.to_string());
    assert_eq!(score_of(&body, fx.sari_id), 18);
    assert_eq!(score_of(&body, fx.tono_id), Value::Null);
    let item = body["item"]["id"].as_str().unwrap().to_owned();

    let (status, body) = create(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "term_id": fx.ganjil, "kind": "assignment",
               "title": "Lagi", "assignment_id": assignment}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    problem(&body, "assignment-already-linked");
    let (status, body) = create(
        &env,
        &fx.admin,
        json!({"class_subject_id": fx.science, "term_id": fx.ganjil, "kind": "assignment",
               "title": "Salah mapel", "assignment_id": assignment}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&body, "invalid-assignment");

    submit(fx.tono_id, Some(15)).await;
    submit(fx.sari_id, Some(19)).await;
    let (status, _, body) = env
        .request(
            Method::POST,
            &format!("/v1/grade-items/{item}/sync"),
            Some(&fx.rina),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(score_of(&body, fx.sari_id), 19);
    assert_eq!(score_of(&body, fx.tono_id), 15);

    let plain = create_ok(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "term_id": fx.ganjil, "kind": "quiz", "title": "Kuis"}),
    )
    .await;
    let (status, _, body) = env
        .request(
            Method::POST,
            &format!("/v1/grade-items/{plain}/sync"),
            Some(&fx.rina),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    problem(&body, "not-linked");
}

#[tokio::test]
async fn update_guards_max_score_and_delete_cascades() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let item = create_ok(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "term_id": fx.ganjil, "kind": "quiz", "title": "Kuis 1"}),
    )
    .await;
    save(
        &env,
        &fx.rina,
        &item,
        json!([{"student_id": fx.sari_id, "score": 80}]),
    )
    .await;
    let update = |max: i32| json!({"kind": "quiz", "title": "Kuis 1 (revisi)", "weight": 2, "max_score": max});
    let (status, _, body) = env
        .request(
            Method::PUT,
            &format!("/v1/grade-items/{item}"),
            Some(&fx.rina),
            Some(update(50)),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    problem(&body, "score-above-max");
    let (status, _, body) = env
        .request(
            Method::PUT,
            &format!("/v1/grade-items/{item}"),
            Some(&fx.rina),
            Some(update(80)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["item"]["title"], "Kuis 1 (revisi)");
    assert_eq!(body["item"]["weight"], 2);

    let (status, _, _) = env
        .request(
            Method::DELETE,
            &format!("/v1/grade-items/{item}"),
            Some(&fx.rina),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM grades WHERE grade_item_id = $1")
        .bind(item.parse::<Uuid>().unwrap())
        .fetch_one(&env.owner)
        .await
        .unwrap();
    assert_eq!(left, 0);
    let (status, _, _) = env
        .request(
            Method::GET,
            &format!("/v1/grade-items/{item}"),
            Some(&fx.rina),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn student_sees_own_grades_with_weighted_averages() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let quiz = create_ok(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "term_id": fx.ganjil, "kind": "quiz", "title": "Kuis", "max_score": 10}),
    )
    .await;
    let uts = create_ok(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "term_id": fx.ganjil, "kind": "midterm", "title": "UTS", "weight": 2, "max_score": 50}),
    )
    .await;
    let genap = create_ok(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "term_id": fx.genap, "kind": "quiz", "title": "Kuis Genap"}),
    )
    .await;
    save(
        &env,
        &fx.rina,
        &quiz,
        json!([{"student_id": fx.sari_id, "score": 8}, {"student_id": fx.tono_id, "score": 2}]),
    )
    .await;
    save(
        &env,
        &fx.rina,
        &uts,
        json!([{"student_id": fx.sari_id, "score": 45}]),
    )
    .await;
    save(
        &env,
        &fx.rina,
        &genap,
        json!([{"student_id": fx.sari_id, "score": 60}]),
    )
    .await;

    let (status, _, body) = env
        .request(
            Method::GET,
            &format!("/v1/me/grades?term_id={}", fx.ganjil),
            Some(&fx.sari),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["term"]["id"], fx.ganjil.to_string());
    assert_eq!(body["terms"].as_array().unwrap().len(), 2);
    let subjects = body["subjects"].as_array().unwrap();
    assert_eq!(subjects.len(), 2, "every subject of the class");
    let math = subjects
        .iter()
        .find(|s| s["subject"]["code"] == "MTK")
        .unwrap();
    // (1·8/10 + 2·45/50) / 3 · 100 = 86.67
    assert_eq!(math["average"], 86.67);
    assert_eq!(math["items"].as_array().unwrap().len(), 2);
    assert_eq!(math["teacher"]["name"], "Rina");
    let science = subjects
        .iter()
        .find(|s| s["subject"]["code"] == "IPA")
        .unwrap();
    assert_eq!(science["average"], Value::Null);
    assert_eq!(body["average"], 86.67);

    let (_, _, tono) = env
        .request(
            Method::GET,
            &format!("/v1/me/grades?term_id={}", fx.ganjil),
            Some(&fx.tono),
            None,
        )
        .await;
    let math = tono["subjects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["subject"]["code"] == "MTK")
        .unwrap()
        .clone();
    assert_eq!(math["average"], 20.0, "only the scored item counts");
    assert_eq!(math["items"][1]["score"], Value::Null);

    let (status, _, body) = env
        .request(
            Method::GET,
            &format!("/v1/me/grades?term_id={}", fx.term_b),
            Some(&fx.sari),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, _, body) = env
        .request(Method::GET, "/v1/me/grades", Some(&fx.sari), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["term"]["id"].is_string(), "a default term is chosen");
}

#[tokio::test]
async fn parent_and_other_school_have_no_access() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let item = create_ok(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "term_id": fx.ganjil, "kind": "quiz", "title": "Kuis"}),
    )
    .await;
    for (tok, path, expected) in [
        (
            &fx.parent,
            format!("/v1/grade-items?class_subject_id={}", fx.math),
            StatusCode::FORBIDDEN,
        ),
        (
            &fx.parent,
            format!("/v1/grade-items/{item}"),
            StatusCode::NOT_FOUND,
        ),
        (
            &fx.parent,
            "/v1/me/grades".to_owned(),
            StatusCode::FORBIDDEN,
        ),
        (
            &fx.sari,
            format!("/v1/grade-items/{item}"),
            StatusCode::NOT_FOUND,
        ),
        (
            &fx.sari,
            format!("/v1/grade-items?class_subject_id={}", fx.math),
            StatusCode::FORBIDDEN,
        ),
        (
            &fx.teacher_b,
            format!("/v1/grade-items/{item}"),
            StatusCode::NOT_FOUND,
        ),
        (
            &fx.teacher_b,
            format!("/v1/grade-items?class_subject_id={}", fx.math),
            StatusCode::NOT_FOUND,
        ),
        (&fx.rina, "/v1/me/grades".to_owned(), StatusCode::FORBIDDEN),
    ] {
        let (status, _, body) = env.request(Method::GET, &path, Some(tok), None).await;
        assert_eq!(status, expected, "{path}: {body}");
    }
    let (status, _) = save(
        &env,
        &fx.teacher_b,
        &item,
        json!([{"student_id": fx.sari_id, "score": 1}]),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
