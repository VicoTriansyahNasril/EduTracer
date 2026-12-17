//! Attendance: sessions, manual records, QR scanning, closing, recaps —
//! scoped to the token's school and to what each role may do.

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

/// School A: class X-1 (homeroom Budi) with students Sari and Tono; Rina
/// teaches MTK in X-1 with a slot today. Dewi is in X-2. School B mirrors a
/// class with its own teacher and student.
struct Fx {
    a: Uuid,
    b: Uuid,
    x1: Uuid,
    math: Uuid,
    slot: Uuid,
    admin: String,
    rina: String,
    rina_id: Uuid,
    budi: String,
    sari: String,
    sari_id: Uuid,
    tono_id: Uuid,
    dewi: String,
    dewi_id: Uuid,
    parent: String,
    teacher_b: String,
    math_b: Uuid,
}

async fn today_isodow(env: &TestEnv) -> i16 {
    sqlx::query_scalar("SELECT extract(isodow FROM now() AT TIME ZONE 'Asia/Jakarta')::int2")
        .fetch_one(&env.owner)
        .await
        .unwrap()
}

async fn fixture(env: &TestEnv) -> Fx {
    let a = env.seed_school("SMA Presensi A").await;
    let b = env.seed_school("SMA Presensi B").await;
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
        (b, "Siswa B", SchoolRole::Student),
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
    let class_b = env.seed_class(b, year_b, "X-1", None).await;
    let mtk = env.seed_subject(a, "MTK", "Matematika").await;
    let mtk_b = env.seed_subject(b, "MTK", "Matematika").await;
    let math = env.seed_class_subject(a, x1, mtk, Some(ids[1].0)).await;
    env.seed_class_subject(a, x2, mtk, Some(ids[2].0)).await;
    let math_b = env
        .seed_class_subject(b, class_b, mtk_b, Some(ids[7].0))
        .await;
    let day = today_isodow(env).await;
    let slot = env.seed_slot(a, math, day, "00:00", "23:59").await;
    env.enroll(a, x1, ids[3].0).await;
    env.enroll(a, x1, ids[4].0).await;
    env.enroll(a, x2, ids[5].0).await;
    env.enroll(b, class_b, ids[8].0).await;

    Fx {
        a,
        b,
        x1,
        math,
        slot,
        admin: tok(0),
        rina: tok(1),
        rina_id: ids[1].0,
        budi: tok(2),
        sari: tok(3),
        sari_id: ids[3].0,
        tono_id: ids[4].0,
        dewi: tok(5),
        dewi_id: ids[5].0,
        parent: tok(6),
        teacher_b: tok(7),
        math_b,
    }
}

async fn open(env: &TestEnv, tok: &str, body: Value) -> (StatusCode, Value) {
    let (status, _, json) = env
        .request(
            Method::POST,
            "/v1/attendance/sessions",
            Some(tok),
            Some(body),
        )
        .await;
    (status, json)
}

async fn open_slot(env: &TestEnv, fx: &Fx, method: &str) -> Uuid {
    let (status, body) = open(
        env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "schedule_id": fx.slot, "method": method}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["session"]["id"].as_str().unwrap().parse().unwrap()
}

async fn put_records(
    env: &TestEnv,
    tok: &str,
    session: Uuid,
    records: Value,
) -> (StatusCode, Value) {
    let (status, _, json) = env
        .request(
            Method::PUT,
            &format!("/v1/attendance/sessions/{session}/records"),
            Some(tok),
            Some(json!({ "records": records })),
        )
        .await;
    (status, json)
}

async fn qr(env: &TestEnv, tok: &str, session: Uuid) -> (StatusCode, Value) {
    let (status, _, json) = env
        .request(
            Method::GET,
            &format!("/v1/attendance/sessions/{session}/qr"),
            Some(tok),
            None,
        )
        .await;
    (status, json)
}

async fn scan(env: &TestEnv, tok: &str, qr_token: &str) -> (StatusCode, Value) {
    let (status, _, json) = env
        .request(
            Method::POST,
            "/v1/attendance/scan",
            Some(tok),
            Some(json!({ "token": qr_token })),
        )
        .await;
    (status, json)
}

fn roster_status(detail: &Value, student: Uuid) -> Value {
    detail["roster"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["student"]["id"] == json!(student))
        .map(|e| e["record"].clone())
        .unwrap_or(Value::Null)
}

async fn count(env: &TestEnv, sql: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
        .bind(id)
        .fetch_one(&env.owner)
        .await
        .unwrap()
}

#[tokio::test]
async fn teacher_opens_manual_session_for_today_slot() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let (status, body) = open(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "schedule_id": fx.slot, "method": "manual"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let s = &body["session"];
    assert_eq!(s["status"], "open");
    assert_eq!(s["method"], "manual");
    assert_eq!(s["can_manage"], true);
    assert_eq!(s["class"]["name"], "X-1");
    assert_eq!(s["subject"]["code"], "MTK");
    assert_eq!(s["opened_by"]["id"], json!(fx.rina_id));
    let names: Vec<&str> = body["roster"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["student"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Sari", "Tono"]);
    assert!(body["roster"][0]["record"].is_null());
}

#[tokio::test]
async fn opening_twice_returns_same_session() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let id = open_slot(&env, &fx, "manual").await;
    let (status, body) = open(
        &env,
        &fx.admin,
        json!({"class_subject_id": fx.math, "schedule_id": fx.slot, "method": "qr"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["session"]["id"], json!(id));
    assert_eq!(
        body["session"]["method"], "manual",
        "the existing session wins"
    );

    // Another (ad hoc) session while this one is open is a conflict.
    let (status, body) = open(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "method": "manual"}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    problem(&body, "session-already-open");
}

#[tokio::test]
async fn open_session_for_other_school_class_subject_is_not_found() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let (status, _) = open(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math_b, "method": "manual"}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn teacher_cannot_open_session_for_untaught_subject() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    for tok in [&fx.budi, &fx.sari, &fx.parent] {
        let (status, body) = open(
            &env,
            tok,
            json!({"class_subject_id": fx.math, "method": "manual"}),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        problem(&body, "insufficient-role");
    }
}

#[tokio::test]
async fn slot_weekday_and_date_are_validated() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let today: chrono::NaiveDate =
        sqlx::query_scalar("SELECT (now() AT TIME ZONE 'Asia/Jakarta')::date")
            .fetch_one(&env.owner)
            .await
            .unwrap();
    let yesterday = today - chrono::Days::new(1);
    let tomorrow = today + chrono::Days::new(1);

    let (status, body) = open(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "schedule_id": fx.slot, "date": yesterday, "method": "manual"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&body, "weekday-mismatch");

    let (status, body) = open(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "date": tomorrow, "method": "manual"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&body, "future-date");

    // A past ad hoc session is fine (backfill).
    let (status, body) = open(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "date": yesterday, "method": "manual"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["session"]["date"], json!(yesterday));
}

#[tokio::test]
async fn teacher_records_statuses_and_roster_shows_them() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let session = open_slot(&env, &fx, "manual").await;
    let (status, body) = put_records(
        &env,
        &fx.rina,
        session,
        json!([
            {"student_id": fx.sari_id, "status": "present"},
            {"student_id": fx.tono_id, "status": "sick", "note": "Demam"},
        ]),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let sari = roster_status(&body, fx.sari_id);
    assert_eq!(sari["status"], "present");
    assert_eq!(sari["source"], "manual");
    let tono = roster_status(&body, fx.tono_id);
    assert_eq!(tono["status"], "sick");
    assert_eq!(tono["note"], "Demam");
}

#[tokio::test]
async fn records_for_unenrolled_students_are_rejected() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let session = open_slot(&env, &fx, "manual").await;
    let (status, body) = put_records(
        &env,
        &fx.rina,
        session,
        json!([
            {"student_id": fx.sari_id, "status": "present"},
            {"student_id": fx.dewi_id, "status": "present"},
        ]),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&body, "not-enrolled");
    assert_eq!(
        count(
            &env,
            "SELECT count(*) FROM attendance_records WHERE session_id = $1",
            session
        )
        .await,
        0,
        "nothing is written"
    );

    let (status, body) = put_records(
        &env,
        &fx.rina,
        session,
        json!([
            {"student_id": fx.sari_id, "status": "present"},
            {"student_id": fx.sari_id, "status": "late"},
        ]),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&body, "duplicate-student");

    let (status, _) = put_records(&env, &fx.rina, session, json!([])).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn recording_queues_one_push_job_and_notifications() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let session = open_slot(&env, &fx, "manual").await;
    let (status, _) = put_records(
        &env,
        &fx.rina,
        session,
        json!([
            {"student_id": fx.sari_id, "status": "present"},
            {"student_id": fx.tono_id, "status": "absent"},
        ]),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let jobs: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM outbox_jobs WHERE school_id = $1 AND kind = 'push.notify'",
    )
    .bind(fx.a)
    .fetch_all(&env.owner)
    .await
    .unwrap();
    assert_eq!(jobs.len(), 1, "one job per request");
    let items = jobs[0]["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    let sari = items
        .iter()
        .find(|i| i["user_id"] == json!(fx.sari_id))
        .unwrap();
    assert_eq!(sari["title"], "Presensi Matematika");
    assert!(
        sari["body"].as_str().unwrap().starts_with("Hadir · "),
        "{sari}"
    );
    assert_eq!(sari["data"]["school_id"], json!(fx.a));
    assert_eq!(sari["data"]["session_id"], json!(session));

    let (kind, school): (String, Uuid) =
        sqlx::query_as("SELECT kind, school_id FROM user_notifications WHERE user_id = $1")
            .bind(fx.sari_id)
            .fetch_one(&env.owner)
            .await
            .unwrap();
    assert_eq!((kind.as_str(), school), ("attendance.recorded", fx.a));
}

#[tokio::test]
async fn unchanged_status_does_not_notify() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let session = open_slot(&env, &fx, "manual").await;
    let records = json!([{"student_id": fx.sari_id, "status": "present"}]);
    put_records(&env, &fx.rina, session, records.clone()).await;
    let (status, _) = put_records(&env, &fx.rina, session, records).await;
    assert_eq!(status, StatusCode::OK);
    put_records(
        &env,
        &fx.rina,
        session,
        json!([{"student_id": fx.sari_id, "status": "present", "note": "Datang tepat waktu"}]),
    )
    .await;

    let sql = "SELECT count(*) FROM user_notifications WHERE user_id = $1";
    assert_eq!(count(&env, sql, fx.sari_id).await, 1);
    let sql = "SELECT count(*) FROM outbox_jobs WHERE school_id = $1";
    assert_eq!(count(&env, sql, fx.a).await, 1);

    put_records(
        &env,
        &fx.rina,
        session,
        json!([{"student_id": fx.sari_id, "status": "late"}]),
    )
    .await;
    let sql = "SELECT count(*) FROM user_notifications WHERE user_id = $1";
    assert_eq!(count(&env, sql, fx.sari_id).await, 2);
}

#[tokio::test]
async fn close_marks_unrecorded_students_absent() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let session = open_slot(&env, &fx, "manual").await;
    put_records(
        &env,
        &fx.rina,
        session,
        json!([{"student_id": fx.sari_id, "status": "present"}]),
    )
    .await;
    let uri = format!("/v1/attendance/sessions/{session}/close");
    let (status, _, body) = env.request(Method::POST, &uri, Some(&fx.rina), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["session"]["status"], "closed");
    assert!(body["session"]["closed_at"].is_string());
    assert_eq!(roster_status(&body, fx.sari_id)["status"], "present");
    let tono = roster_status(&body, fx.tono_id);
    assert_eq!(tono["status"], "absent");
    assert_eq!(tono["source"], "system");

    // Idempotent; corrections stay possible after closing.
    let (status, _, _) = env.request(Method::POST, &uri, Some(&fx.rina), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = put_records(
        &env,
        &fx.rina,
        session,
        json!([{"student_id": fx.tono_id, "status": "sick"}]),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(roster_status(&body, fx.tono_id)["status"], "sick");
}

#[tokio::test]
async fn closing_without_marking_absent_leaves_gaps() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let session = open_slot(&env, &fx, "manual").await;
    let uri = format!("/v1/attendance/sessions/{session}/close?mark_absent=false");
    let (status, _, body) = env.request(Method::POST, &uri, Some(&fx.rina), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(roster_status(&body, fx.tono_id).is_null());
}

#[tokio::test]
async fn qr_scan_records_present_then_is_idempotent() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let session = open_slot(&env, &fx, "qr").await;
    // The fixture slot starts at 00:00, so its late_after has passed already.
    sqlx::query(
        "UPDATE attendance_sessions SET late_after = now() + interval '1 hour' WHERE id = $1",
    )
    .bind(session)
    .execute(&env.owner)
    .await
    .unwrap();
    let (status, body) = qr(&env, &fx.rina, session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let refresh = body["refresh_after_secs"].as_i64().unwrap();
    assert!((1..=30).contains(&refresh));
    let qr_token = body["token"].as_str().unwrap().to_owned();

    let (status, body) = scan(&env, &fx.sari, &qr_token).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["created"], true);
    assert_eq!(body["record"]["status"], "present");
    assert_eq!(body["record"]["source"], "qr");
    assert_eq!(body["session"]["can_manage"], false);

    let (status, body) = scan(&env, &fx.sari, &qr_token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["created"], false);
    let sql = "SELECT count(*) FROM user_notifications WHERE user_id = $1";
    assert_eq!(count(&env, sql, fx.sari_id).await, 1);

    // A manual status set by the teacher is never overwritten by a scan.
    put_records(
        &env,
        &fx.rina,
        session,
        json!([{"student_id": fx.tono_id, "status": "sick"}]),
    )
    .await;
    let tono_tok = token(&env, fx.tono_id, fx.a, vec![SchoolRole::Student]);
    let (status, body) = scan(&env, &tono_tok, &qr_token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["record"]["status"], "sick");
}

#[tokio::test]
async fn qr_scan_after_late_after_is_late() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let session = open_slot(&env, &fx, "qr").await;
    sqlx::query(
        "UPDATE attendance_sessions SET late_after = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(session)
    .execute(&env.owner)
    .await
    .unwrap();
    let (_, body) = qr(&env, &fx.rina, session).await;
    let (status, body) = scan(&env, &fx.sari, body["token"].as_str().unwrap()).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["record"]["status"], "late");
}

#[tokio::test]
async fn forged_or_foreign_qr_is_rejected() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let session = open_slot(&env, &fx, "qr").await;

    let (status, body) = scan(&env, &fx.sari, "not-a-token").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&body, "invalid-qr");

    // Same session id, wrong secret.
    let forged =
        api::attendance::qr::issue(b"guessed secret", session, chrono::Utc::now().timestamp());
    let (status, body) = scan(&env, &fx.sari, &forged.token).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&body, "invalid-qr");

    // A genuine token of another school's session.
    let (status, body) = open(
        &env,
        &fx.teacher_b,
        json!({"class_subject_id": fx.math_b, "method": "qr"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let session_b: Uuid = body["session"]["id"].as_str().unwrap().parse().unwrap();
    let (_, body) = qr(&env, &fx.teacher_b, session_b).await;
    let (status, body) = scan(&env, &fx.sari, body["token"].as_str().unwrap()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&body, "invalid-qr");
    assert_eq!(
        count(
            &env,
            "SELECT count(*) FROM attendance_records WHERE school_id = $1",
            fx.b
        )
        .await,
        0
    );
}

#[tokio::test]
async fn qr_scan_by_unenrolled_student_is_forbidden() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let session = open_slot(&env, &fx, "qr").await;
    let (_, body) = qr(&env, &fx.rina, session).await;
    let qr_token = body["token"].as_str().unwrap().to_owned();
    let (status, body) = scan(&env, &fx.dewi, &qr_token).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    problem(&body, "not-enrolled");
    let (status, body) = scan(&env, &fx.rina, &qr_token).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    problem(&body, "insufficient-role");
}

#[tokio::test]
async fn qr_requires_an_open_qr_session() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let session = open_slot(&env, &fx, "qr").await;
    let (_, body) = qr(&env, &fx.rina, session).await;
    let qr_token = body["token"].as_str().unwrap().to_owned();
    let (status, _) = qr(&env, &fx.sari, session).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "students never see the QR");

    let uri = format!("/v1/attendance/sessions/{session}/close");
    env.request(Method::POST, &uri, Some(&fx.rina), None).await;
    let (status, body) = qr(&env, &fx.rina, session).await;
    assert_eq!(status, StatusCode::CONFLICT);
    problem(&body, "session-closed");
    let (status, body) = scan(&env, &fx.sari, &qr_token).await;
    assert_eq!(status, StatusCode::CONFLICT);
    problem(&body, "session-closed");

    let (status, body) = open(
        &env,
        &fx.rina,
        json!({"class_subject_id": fx.math, "method": "manual"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let manual: Uuid = body["session"]["id"].as_str().unwrap().parse().unwrap();
    let (status, body) = qr(&env, &fx.rina, manual).await;
    assert_eq!(status, StatusCode::CONFLICT);
    problem(&body, "not-qr-session");
}

#[tokio::test]
async fn student_sees_own_records_and_recap() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let session = open_slot(&env, &fx, "manual").await;
    put_records(
        &env,
        &fx.rina,
        session,
        json!([
            {"student_id": fx.sari_id, "status": "late"},
            {"student_id": fx.tono_id, "status": "present"},
        ]),
    )
    .await;

    let (status, _, body) = env
        .request(
            Method::GET,
            "/v1/attendance/me/records",
            Some(&fx.sari),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let items = body["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["record"]["status"], "late");
    assert_eq!(items[0]["subject"]["name"], "Matematika");
    assert_eq!(items[0]["class"]["name"], "X-1");
    assert!(body["next_cursor"].is_null());

    let (status, _, body) = env
        .request(Method::GET, "/v1/attendance/me/recap", Some(&fx.sari), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["counts"]["late"], 1);
    assert_eq!(body["counts"]["present"], 0);
    assert_eq!(body["counts"]["total"], 1);

    let (status, _, _) = env
        .request(
            Method::GET,
            "/v1/attendance/me/records",
            Some(&fx.rina),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn class_recap_is_scoped_to_teachers_and_admin() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let session = open_slot(&env, &fx, "manual").await;
    put_records(
        &env,
        &fx.rina,
        session,
        json!([{"student_id": fx.sari_id, "status": "present"}]),
    )
    .await;
    let uri = format!("/v1/classes/{}/attendance-recap", fx.x1);
    for tok in [&fx.admin, &fx.rina, &fx.budi] {
        let (status, _, body) = env.request(Method::GET, &uri, Some(tok), None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let students = body["students"].as_array().unwrap();
        assert_eq!(students.len(), 2);
        assert_eq!(students[0]["student"]["name"], "Sari");
        assert_eq!(students[0]["counts"]["present"], 1);
        assert_eq!(students[1]["counts"]["total"], 0);
    }
    for tok in [&fx.sari, &fx.parent, &fx.teacher_b] {
        let (status, _, _) = env.request(Method::GET, &uri, Some(tok), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, _, body) = env
        .request(
            Method::GET,
            &format!("{uri}?from=2026-12-10&to=2026-12-01"),
            Some(&fx.admin),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&body, "invalid-range");
}

#[tokio::test]
async fn homeroom_can_view_but_not_edit() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let session = open_slot(&env, &fx, "manual").await;
    let uri = format!("/v1/attendance/sessions/{session}");

    let (status, _, body) = env.request(Method::GET, &uri, Some(&fx.budi), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["session"]["can_manage"], false);
    let (status, body) = put_records(
        &env,
        &fx.budi,
        session,
        json!([{"student_id": fx.sari_id, "status": "present"}]),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    problem(&body, "insufficient-role");

    for tok in [&fx.sari, &fx.parent, &fx.teacher_b] {
        let (status, _, _) = env.request(Method::GET, &uri, Some(tok), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn session_list_is_scoped() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let session = open_slot(&env, &fx, "manual").await;

    for tok in [&fx.rina, &fx.admin, &fx.budi] {
        let (status, _, body) = env
            .request(Method::GET, "/v1/attendance/sessions", Some(tok), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["items"][0]["id"], json!(session));
    }
    let (status, _, body) = env
        .request(
            Method::GET,
            "/v1/attendance/sessions",
            Some(&fx.teacher_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["items"].as_array().unwrap().len(), 0);
    let (status, _, _) = env
        .request(
            Method::GET,
            "/v1/attendance/sessions?status=closed",
            Some(&fx.rina),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = env
        .request(
            Method::GET,
            "/v1/attendance/sessions",
            Some(&fx.parent),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
