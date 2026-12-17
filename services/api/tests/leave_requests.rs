//! Leave requests (surat izin): students and linked parents submit, the
//! homeroom teacher or a school admin reviews, approval marks absences.

mod common;

use std::time::Duration;

use api::error::PROBLEM_BASE;
use axum::http::{Method, StatusCode};
use chrono::NaiveDate;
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
    today: NaiveDate,
    class_subject: Uuid,
    sari: Uuid,
    tono: Uuid,
    ibu: Uuid,
    wali: Uuid,
    sari_tok: String,
    tono_tok: String,
    ibu_tok: String,
    stranger_tok: String,
    wali_tok: String,
    guru_tok: String,
    admin_tok: String,
}

async fn fixture(env: &TestEnv) -> Fx {
    let school = env.seed_school("SMA Izin").await;
    let mut users = Vec::new();
    for (name, role) in [
        ("Sari", "student"),
        ("Tono", "student"),
        ("Ibu Sari", "parent"),
        ("Orang Lain", "parent"),
        ("Wali Kelas", "teacher"),
        ("Guru Lain", "teacher"),
        ("Admin", "school_admin"),
    ] {
        let (id, _) = env.seed_user(name, true).await;
        env.add_membership(school, id, role, "active").await;
        users.push(id);
    }
    let [sari, tono, ibu, stranger, wali, guru, admin] = users[..] else {
        unreachable!()
    };
    env.link_guardian(school, ibu, sari).await;
    let year = env.seed_academic_year(school, "2026/2027", true).await;
    let x1 = env.seed_class(school, year, "X-1", Some(wali)).await;
    let x2 = env.seed_class(school, year, "X-2", None).await;
    env.enroll(school, x1, sari).await;
    env.enroll(school, x2, tono).await;
    let subject = env.seed_subject(school, "MTK", "Matematika").await;
    let class_subject = env
        .seed_class_subject(school, x1, subject, Some(guru))
        .await;
    let today: NaiveDate =
        sqlx::query_scalar("SELECT (now() AT TIME ZONE timezone)::date FROM schools WHERE id = $1")
            .bind(school)
            .fetch_one(&env.owner)
            .await
            .unwrap();
    Fx {
        school,
        today,
        class_subject,
        sari,
        tono,
        ibu,
        wali,
        sari_tok: token(env, sari, school, vec![SchoolRole::Student]),
        tono_tok: token(env, tono, school, vec![SchoolRole::Student]),
        ibu_tok: token(env, ibu, school, vec![SchoolRole::Parent]),
        stranger_tok: token(env, stranger, school, vec![SchoolRole::Parent]),
        wali_tok: token(env, wali, school, vec![SchoolRole::Teacher]),
        guru_tok: token(env, guru, school, vec![SchoolRole::Teacher]),
        admin_tok: token(env, admin, school, vec![SchoolRole::SchoolAdmin]),
    }
}

fn day(fx: &Fx, offset: i64) -> String {
    (fx.today + chrono::Duration::days(offset)).to_string()
}

async fn submit(env: &TestEnv, tok: &str, body: Value) -> (StatusCode, Value) {
    let (s, _, b) = env
        .request(Method::POST, "/v1/leave-requests", Some(tok), Some(body))
        .await;
    (s, b)
}

fn sick(fx: &Fx, student: Option<Uuid>) -> Value {
    let mut body = json!({
        "kind": "sick", "starts_on": day(fx, -1), "ends_on": day(fx, 0),
        "reason": "  Demam tinggi  ",
    });
    if let Some(s) = student {
        body["student_id"] = json!(s);
    }
    body
}

async fn upload(env: &TestEnv, tok: &str) -> String {
    let (status, _, body) = env
        .request(
            Method::POST,
            "/v1/uploads",
            Some(tok),
            Some(json!({"purpose": "leave_request", "filename": "surat.pdf",
                        "content_type": "application/pdf", "size_bytes": 100})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["attachment"]["id"].as_str().unwrap().to_owned()
}

async fn notifications(env: &TestEnv, user: Uuid, kind: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM user_notifications WHERE user_id = $1 AND kind = $2")
        .bind(user)
        .bind(kind)
        .fetch_one(&env.owner)
        .await
        .unwrap()
}

#[tokio::test]
async fn students_and_linked_parents_submit_others_cannot() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;

    let (status, body) = submit(&env, &fx.sari_tok, sick(&fx, None)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["request"]["student"]["id"], fx.sari.to_string());
    assert_eq!(body["request"]["requested_by"]["id"], fx.sari.to_string());
    assert_eq!(body["request"]["status"], "pending");
    assert_eq!(body["request"]["kind"], "sick");
    assert_eq!(body["request"]["reason"], "Demam tinggi");
    assert_eq!(body["request"]["days"], 2);
    assert_eq!(body["request"]["class"]["name"], "X-1");
    assert_eq!(body["request"]["can_cancel"], true);
    assert_eq!(body["request"]["can_review"], false);

    let (status, body) = submit(&env, &fx.ibu_tok, sick(&fx, Some(fx.sari))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["request"]["requested_by"]["id"], fx.ibu.to_string());

    // Parent for an unlinked student, student for someone else → 404.
    let (status, _) = submit(&env, &fx.ibu_tok, sick(&fx, Some(fx.tono))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = submit(&env, &fx.stranger_tok, sick(&fx, Some(fx.sari))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = submit(&env, &fx.tono_tok, sick(&fx, Some(fx.sari))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Parent without a child, teacher → 403.
    let (status, body) = submit(&env, &fx.ibu_tok, sick(&fx, None)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    problem(&body, "insufficient-role");
    let (status, _) = submit(&env, &fx.wali_tok, sick(&fx, None)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // The homeroom teacher hears about both requests.
    assert_eq!(notifications(&env, fx.wali, "leave.submitted").await, 2);
}

#[tokio::test]
async fn invalid_requests_are_rejected() {
    let Some(env) = TestEnv::with_storage().await else {
        return;
    };
    let fx = fixture(&env).await;
    let cases = [
        (
            json!({"kind": "sick", "starts_on": day(&fx, 1), "ends_on": day(&fx, 0), "reason": "x"}),
            "invalid-date-range",
        ),
        (
            json!({"kind": "sick", "starts_on": day(&fx, 0), "ends_on": day(&fx, 30), "reason": "x"}),
            "range-too-long",
        ),
        (
            json!({"kind": "excused", "starts_on": day(&fx, -31), "ends_on": day(&fx, -31), "reason": "x"}),
            "too-far-in-past",
        ),
        (
            json!({"kind": "other", "starts_on": day(&fx, 0), "ends_on": day(&fx, 0), "reason": "   "}),
            "bad-request",
        ),
        (
            json!({"kind": "other", "starts_on": day(&fx, 0), "ends_on": day(&fx, 0), "reason": "x",
                   "attachment_ids": (0..6).map(|_| Uuid::now_v7()).collect::<Vec<_>>()}),
            "too-many-attachments",
        ),
        (
            json!({"kind": "other", "starts_on": day(&fx, 0), "ends_on": day(&fx, 0), "reason": "x",
                   "attachment_ids": [Uuid::now_v7()]}),
            "invalid-attachment",
        ),
    ];
    for (body, slug) in cases {
        let (status, res) = submit(&env, &fx.sari_tok, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{slug}: {res}");
        problem(&res, slug);
    }
    // A 30-day range starting 30 days ago is the limit.
    let (status, body) = submit(
        &env,
        &fx.sari_tok,
        json!({"kind": "sick", "starts_on": day(&fx, -30), "ends_on": day(&fx, -1), "reason": "x"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    // Someone else's upload cannot be attached.
    let tono_file = upload(&env, &fx.tono_tok).await;
    let mut body = sick(&fx, None);
    body["attachment_ids"] = json!([tono_file]);
    let (status, res) = submit(&env, &fx.sari_tok, body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    problem(&res, "invalid-attachment");
    // Nothing was stored by the rejected requests.
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM leave_requests WHERE school_id = $1")
        .bind(fx.school)
        .fetch_one(&env.owner)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn attachments_are_visible_to_everyone_who_sees_the_request() {
    let Some(env) = TestEnv::with_storage().await else {
        return;
    };
    let fx = fixture(&env).await;
    let file = upload(&env, &fx.ibu_tok).await;
    let mut body = sick(&fx, Some(fx.sari));
    body["attachment_ids"] = json!([file]);
    let (status, res) = submit(&env, &fx.ibu_tok, body).await;
    assert_eq!(status, StatusCode::CREATED, "{res}");
    assert_eq!(res["attachments"][0]["id"], file);
    let id = res["request"]["id"].as_str().unwrap().to_owned();

    let (status, _, detail) = env
        .request(
            Method::GET,
            &format!("/v1/leave-requests/{id}"),
            Some(&fx.sari_tok),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["attachments"][0]["filename"], "surat.pdf");
    assert_eq!(
        detail["request"]["can_cancel"], false,
        "student did not request it"
    );

    let path = format!("/v1/attachments/{file}/download");
    for tok in [&fx.ibu_tok, &fx.sari_tok, &fx.wali_tok, &fx.admin_tok] {
        let (status, _, b) = env.request(Method::GET, &path, Some(tok), None).await;
        assert_eq!(status, StatusCode::OK, "{b}");
    }
    for tok in [&fx.tono_tok, &fx.guru_tok, &fx.stranger_tok] {
        let (status, _, _) = env.request(Method::GET, &path, Some(tok), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn lists_show_only_visible_requests() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let (_, a) = submit(&env, &fx.sari_tok, sick(&fx, None)).await;
    let (_, b) = submit(&env, &fx.tono_tok, sick(&fx, None)).await;
    let a = a["request"]["id"].as_str().unwrap().to_owned();
    let b = b["request"]["id"].as_str().unwrap().to_owned();

    let ids = |body: &Value| -> Vec<String> {
        body["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let list = |tok: String, query: &'static str| {
        let env = &env;
        async move {
            let (status, _, body) = env
                .request(
                    Method::GET,
                    &format!("/v1/leave-requests{query}"),
                    Some(&tok),
                    None,
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{body}");
            body
        }
    };
    assert_eq!(ids(&list(fx.sari_tok.clone(), "").await), vec![a.clone()]);
    assert_eq!(ids(&list(fx.ibu_tok.clone(), "").await), vec![a.clone()]);
    assert_eq!(ids(&list(fx.wali_tok.clone(), "").await), vec![a.clone()]);
    assert!(ids(&list(fx.guru_tok.clone(), "").await).is_empty());
    assert!(ids(&list(fx.stranger_tok.clone(), "").await).is_empty());
    assert_eq!(
        ids(&list(fx.admin_tok.clone(), "").await),
        vec![b.clone(), a.clone()]
    );
    assert!(
        ids(&list(fx.admin_tok.clone(), "?status=approved").await).is_empty(),
        "status filter"
    );
    let page = list(fx.admin_tok.clone(), "?limit=1").await;
    assert_eq!(ids(&page), vec![b.clone()]);
    let cursor = page["next_cursor"].as_str().unwrap().to_owned();
    let (_, _, next) = env
        .request(
            Method::GET,
            &format!("/v1/leave-requests?limit=1&cursor={cursor}"),
            Some(&fx.admin_tok),
            None,
        )
        .await;
    assert_eq!(ids(&next), vec![a.clone()]);
    assert!(next["next_cursor"].is_null());

    // Detail of an invisible request is 404; other schools never see it.
    let (status, _, _) = env
        .request(
            Method::GET,
            &format!("/v1/leave-requests/{a}"),
            Some(&fx.guru_tok),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let other = env.seed_school("SMA Lain").await;
    let (outsider, _) = env.seed_user("Admin Lain", true).await;
    env.add_membership(other, outsider, "school_admin", "active")
        .await;
    let tok = token(&env, outsider, other, vec![SchoolRole::SchoolAdmin]);
    let (status, _, _) = env
        .request(
            Method::GET,
            &format!("/v1/leave-requests/{a}"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(ids(&list(tok, "").await).is_empty());
}

async fn seed_record(env: &TestEnv, fx: &Fx, date: NaiveDate, status: &str) -> Uuid {
    let session: Uuid = sqlx::query_scalar(
        "INSERT INTO attendance_sessions (school_id, class_subject_id, session_date, method, status,
                opened_at, late_after, closed_at, qr_secret)
         VALUES ($1, $2, $3, 'manual', 'closed', now(), now(), now(), 'x') RETURNING id",
    )
    .bind(fx.school)
    .bind(fx.class_subject)
    .bind(date)
    .fetch_one(&env.owner)
    .await
    .unwrap();
    sqlx::query_scalar(
        "INSERT INTO attendance_records (school_id, session_id, student_id, status, source, recorded_at)
         VALUES ($1, $2, $3, $4, 'manual', now()) RETURNING id",
    )
    .bind(fx.school)
    .bind(session)
    .bind(fx.sari)
    .bind(status)
    .fetch_one(&env.owner)
    .await
    .unwrap()
}

async fn record(env: &TestEnv, id: Uuid) -> (String, String, Option<String>) {
    sqlx::query_as("SELECT status, source, note FROM attendance_records WHERE id = $1")
        .bind(id)
        .fetch_one(&env.owner)
        .await
        .unwrap()
}

async fn review(env: &TestEnv, tok: &str, id: &str, body: Value) -> (StatusCode, Value) {
    let (s, _, b) = env
        .request(
            Method::POST,
            &format!("/v1/leave-requests/{id}/review"),
            Some(tok),
            Some(body),
        )
        .await;
    (s, b)
}

#[tokio::test]
async fn homeroom_teacher_approves_and_absences_are_excused() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let (_, revoked_parent) = {
        let (id, _) = env.seed_user("Ayah Sari", true).await;
        env.add_membership(fx.school, id, "parent", "active").await;
        env.link_guardian(fx.school, id, fx.sari).await;
        sqlx::query("UPDATE guardianships SET status = 'revoked' WHERE parent_id = $1")
            .bind(id)
            .execute(&env.owner)
            .await
            .unwrap();
        ((), id)
    };
    let absent_in = seed_record(&env, &fx, fx.today - chrono::Duration::days(1), "absent").await;
    let present_in = seed_record(&env, &fx, fx.today, "present").await;
    let absent_out = seed_record(&env, &fx, fx.today - chrono::Duration::days(3), "absent").await;

    let (_, res) = submit(&env, &fx.ibu_tok, sick(&fx, Some(fx.sari))).await;
    let id = res["request"]["id"].as_str().unwrap().to_owned();

    let approve = json!({"decision": "approved", "note": "Semoga lekas sembuh"});
    // Requester, student, other teacher: not reviewers.
    let (status, body) = review(&env, &fx.ibu_tok, &id, approve.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    problem(&body, "insufficient-role");
    let (status, _) = review(&env, &fx.sari_tok, &id, approve.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = review(&env, &fx.guru_tok, &id, approve.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = review(&env, &fx.wali_tok, &id, json!({"decision": "pending"})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    let (status, body) = review(&env, &fx.wali_tok, &id, approve.clone()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["request"]["status"], "approved");
    assert_eq!(body["request"]["reviewed_by"]["id"], fx.wali.to_string());
    assert_eq!(body["request"]["review_note"], "Semoga lekas sembuh");
    assert!(body["request"]["reviewed_at"].is_string());

    assert_eq!(
        record(&env, absent_in).await,
        (
            "sick".to_owned(),
            "system".to_owned(),
            Some("Surat izin disetujui".to_owned())
        )
    );
    assert_eq!(record(&env, present_in).await.0, "present");
    assert_eq!(record(&env, absent_out).await.0, "absent");

    // Student and the active guardian are told once; the revoked one never.
    assert_eq!(notifications(&env, fx.sari, "leave.reviewed").await, 1);
    assert_eq!(notifications(&env, fx.ibu, "leave.reviewed").await, 1);
    assert_eq!(
        notifications(&env, revoked_parent, "leave.reviewed").await,
        0
    );

    let (status, body) = review(&env, &fx.admin_tok, &id, approve).await;
    assert_eq!(status, StatusCode::CONFLICT);
    problem(&body, "not-pending");
}

#[tokio::test]
async fn admin_rejects_excused_requests_without_touching_attendance() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let absent = seed_record(&env, &fx, fx.today, "absent").await;
    let (_, res) = submit(
        &env,
        &fx.sari_tok,
        json!({"kind": "excused", "starts_on": day(&fx, 0), "ends_on": day(&fx, 0), "reason": "Acara keluarga"}),
    )
    .await;
    let id = res["request"]["id"].as_str().unwrap().to_owned();
    let (status, body) = review(&env, &fx.admin_tok, &id, json!({"decision": "rejected"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["request"]["status"], "rejected");
    assert_eq!(record(&env, absent).await.0, "absent");
}

#[tokio::test]
async fn only_the_requester_cancels_pending_requests() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let (_, res) = submit(&env, &fx.ibu_tok, sick(&fx, Some(fx.sari))).await;
    let id = res["request"]["id"].as_str().unwrap().to_owned();
    let path = format!("/v1/leave-requests/{id}/cancel");

    let (status, _, body) = env
        .request(Method::POST, &path, Some(&fx.sari_tok), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    problem(&body, "not-requester");
    let (status, _, _) = env
        .request(Method::POST, &path, Some(&fx.stranger_tok), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _, body) = env
        .request(Method::POST, &path, Some(&fx.ibu_tok), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["request"]["status"], "cancelled");
    assert_eq!(body["request"]["can_cancel"], false);

    let (status, _, body) = env
        .request(Method::POST, &path, Some(&fx.ibu_tok), None)
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    problem(&body, "not-pending");
    let (status, body) = review(&env, &fx.wali_tok, &id, json!({"decision": "approved"})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    problem(&body, "not-pending");
}
