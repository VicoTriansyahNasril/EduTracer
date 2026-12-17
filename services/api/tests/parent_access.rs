//! Parents follow a linked child through the student endpoints with
//! `student_id`; unlinked or revoked parents get 404; guardians receive the
//! child's notifications.

mod common;

use std::time::Duration;

use api::error::PROBLEM_BASE;
use axum::http::{Method, StatusCode};
use common::TestEnv;
use domain::SchoolRole;
use serde_json::json;
use uuid::Uuid;

fn token(env: &TestEnv, user: Uuid, school: Uuid, roles: Vec<SchoolRole>) -> String {
    env.state
        .jwt
        .issue(user, Some(school), roles, Duration::from_secs(300))
        .unwrap()
}

struct Fx {
    sari: Uuid,
    tono: Uuid,
    parent: Uuid,
    parent_tok: String,
    stranger_tok: String,
    student_tok: String,
    teacher_tok: String,
    class_subject: Uuid,
    term: Uuid,
    assignment: Uuid,
}

async fn fixture(env: &TestEnv) -> Fx {
    let school = env.seed_school("SMA Ortu Akses").await;
    let mut users = Vec::new();
    for (name, role) in [
        ("Sari", "student"),
        ("Tono", "student"),
        ("Ibu Sari", "parent"),
        ("Orang Lain", "parent"),
        ("Rina", "teacher"),
    ] {
        let (id, _) = env.seed_user(name, true).await;
        env.add_membership(school, id, role, "active").await;
        users.push(id);
    }
    let (sari, tono, parent, stranger, rina) = (users[0], users[1], users[2], users[3], users[4]);
    env.link_guardian(school, parent, sari).await;
    let year = env.seed_academic_year(school, "2026/2027", true).await;
    let term = env
        .seed_term(school, year, "Ganjil", "2026-07-13", "2026-12-19")
        .await;
    let class = env.seed_class(school, year, "X-1", None).await;
    env.enroll(school, class, sari).await;
    env.enroll(school, class, tono).await;
    let subject = env.seed_subject(school, "MTK", "Matematika").await;
    let class_subject = env
        .seed_class_subject(school, class, subject, Some(rina))
        .await;
    env.seed_slot(school, class_subject, 1, "07:00", "08:30")
        .await;

    let session: Uuid = sqlx::query_scalar(
        "INSERT INTO attendance_sessions (school_id, class_subject_id, session_date, method, status,
                opened_at, late_after, closed_at, qr_secret)
         VALUES ($1, $2, '2026-12-14', 'manual', 'closed', now(), now(), now(), 'x') RETURNING id",
    )
    .bind(school)
    .bind(class_subject)
    .fetch_one(&env.owner)
    .await
    .unwrap();
    for (student, status) in [(sari, "sick"), (tono, "present")] {
        sqlx::query(
            "INSERT INTO attendance_records (school_id, session_id, student_id, status, source, recorded_at)
             VALUES ($1, $2, $3, $4, 'manual', now())",
        )
        .bind(school)
        .bind(session)
        .bind(student)
        .bind(status)
        .execute(&env.owner)
        .await
        .unwrap();
    }
    let assignment: Uuid = sqlx::query_scalar(
        "INSERT INTO assignments (school_id, class_subject_id, title, due_at, max_score, created_by)
         VALUES ($1, $2, 'Latihan', now() + interval '3 days', 100, $3) RETURNING id",
    )
    .bind(school)
    .bind(class_subject)
    .bind(rina)
    .fetch_one(&env.owner)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO submissions (school_id, assignment_id, student_id, status, note, submitted_at,
                score, graded_at, graded_by)
         VALUES ($1, $2, $3, 'graded', 'jawaban', now(), 90, now(), $4)",
    )
    .bind(school)
    .bind(assignment)
    .bind(sari)
    .bind(rina)
    .execute(&env.owner)
    .await
    .unwrap();
    let item: Uuid = sqlx::query_scalar(
        "INSERT INTO grade_items (school_id, class_subject_id, term_id, kind, title)
         VALUES ($1, $2, $3, 'midterm', 'UTS') RETURNING id",
    )
    .bind(school)
    .bind(class_subject)
    .bind(term)
    .fetch_one(&env.owner)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO grades (school_id, grade_item_id, student_id, score) VALUES ($1, $2, $3, 80)",
    )
    .bind(school)
    .bind(item)
    .bind(sari)
    .execute(&env.owner)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO report_cards (school_id, student_id, class_id, term_id, status, published_at, data)
         VALUES ($1, $2, $3, $4, 'published', now(), NULL)",
    )
    .bind(school)
    .bind(sari)
    .bind(class)
    .bind(term)
    .execute(&env.owner)
    .await
    .unwrap();

    for table in [
        "attendance_sessions",
        "attendance_records",
        "assignments",
        "submissions",
        "grade_items",
        "grades",
        "report_cards",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {table} SET created_at = now(), updated_at = now() WHERE school_id = $1"
        )))
        .bind(school)
        .execute(&env.owner)
        .await
        .unwrap();
    }

    Fx {
        sari,
        tono,
        parent,
        parent_tok: token(env, parent, school, vec![SchoolRole::Parent]),
        stranger_tok: token(env, stranger, school, vec![SchoolRole::Parent]),
        student_tok: token(env, sari, school, vec![SchoolRole::Student]),
        teacher_tok: token(env, rina, school, vec![SchoolRole::Teacher]),
        class_subject,
        term,
        assignment,
    }
}

fn child_paths(fx: &Fx, student: Uuid) -> Vec<String> {
    vec![
        format!("/v1/schedule?student_id={student}"),
        format!("/v1/attendance/me/records?student_id={student}"),
        format!("/v1/attendance/me/recap?student_id={student}"),
        format!("/v1/assignments?student_id={student}"),
        format!("/v1/assignments/{}?student_id={student}", fx.assignment),
        format!("/v1/me/grades?student_id={student}"),
        format!("/v1/report-cards?student_id={student}"),
    ]
}

#[tokio::test]
async fn linked_parent_reads_the_child_through_every_student_endpoint() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let mut bodies = Vec::new();
    for path in child_paths(&fx, fx.sari) {
        let (status, _, body) = env
            .request(Method::GET, &path, Some(&fx.parent_tok), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{path}: {body}");
        bodies.push(body);
    }
    assert_eq!(bodies[0]["slots"].as_array().unwrap().len(), 1, "schedule");
    assert_eq!(
        bodies[1]["items"][0]["record"]["status"], "sick",
        "own records only"
    );
    assert_eq!(bodies[1]["items"].as_array().unwrap().len(), 1);
    assert_eq!(bodies[2]["counts"]["sick"], 1);
    let summary = &bodies[3]["items"][0];
    assert_eq!(summary["my_submission"]["score"], 90, "{summary}");
    assert_eq!(summary["can_manage"], false);
    assert_eq!(bodies[4]["my_submission"]["score"], 90);
    assert_eq!(bodies[4]["can_manage"], false);
    assert_eq!(bodies[5]["average"], 80.0);
    assert_eq!(bodies[6].as_array().unwrap().len(), 1);

    let (status, _, body) = env
        .request(Method::GET, "/v1/report-cards", Some(&fx.parent_tok), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let card = body[0]["id"].as_str().unwrap().to_owned();
    let (status, _, _) = env
        .request(
            Method::GET,
            &format!("/v1/report-cards/{card}"),
            Some(&fx.parent_tok),
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "parents read the child's published card"
    );
}

#[tokio::test]
async fn other_children_and_revoked_links_are_not_found() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    for (tok, student, why) in [
        (&fx.parent_tok, fx.tono, "not my child"),
        (&fx.stranger_tok, fx.sari, "unlinked parent"),
        (&fx.teacher_tok, fx.sari, "teacher"),
        (&fx.student_tok, fx.tono, "classmate"),
    ] {
        for path in child_paths(&fx, student) {
            let (status, _, body) = env.request(Method::GET, &path, Some(tok), None).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{why} {path}: {body}");
        }
    }

    sqlx::query("UPDATE guardianships SET status = 'revoked' WHERE parent_id = $1")
        .bind(fx.parent)
        .execute(&env.owner)
        .await
        .unwrap();
    for path in child_paths(&fx, fx.sari) {
        let (status, _, _) = env
            .request(Method::GET, &path, Some(&fx.parent_tok), None)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "revoked: {path}");
    }
}

#[tokio::test]
async fn students_and_staff_behave_as_before() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let own = format!("/v1/me/grades?student_id={}", fx.sari);
    let (status, _, _) = env
        .request(Method::GET, &own, Some(&fx.student_tok), None)
        .await;
    assert_eq!(status, StatusCode::OK, "a student may name themselves");
    let (status, _, body) = env
        .request(
            Method::GET,
            "/v1/attendance/me/records",
            Some(&fx.parent_tok),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "parents must name a child");
    assert_eq!(body["type"], format!("{PROBLEM_BASE}insufficient-role"));
    let (status, _, body) = env
        .request(Method::GET, "/v1/schedule", Some(&fx.teacher_tok), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["role"], "teacher");
}

#[tokio::test]
async fn guardians_receive_the_childs_notifications() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let (status, _, body) = env
        .request(
            Method::POST,
            "/v1/grade-items",
            Some(&fx.teacher_tok),
            Some(json!({"class_subject_id": fx.class_subject, "term_id": fx.term, "kind": "quiz", "title": "Kuis"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let item = body["item"]["id"].as_str().unwrap().to_owned();
    let (status, _, _) = env
        .request(
            Method::PUT,
            &format!("/v1/grade-items/{item}/grades"),
            Some(&fx.teacher_tok),
            Some(json!({"grades": [{"student_id": fx.sari, "score": 70}, {"student_id": fx.tono, "score": 60}]})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (_, _, body) = env
        .request(Method::GET, "/v1/notifications", Some(&fx.parent_tok), None)
        .await;
    let items = body["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "only the linked child's grade: {body}");
    assert_eq!(items[0]["kind"], "grade.recorded");
    assert_eq!(items[0]["data"]["student_id"], fx.sari.to_string());
    let (_, _, body) = env
        .request(
            Method::GET,
            "/v1/notifications",
            Some(&fx.stranger_tok),
            None,
        )
        .await;
    assert_eq!(body["items"], json!([]));
}
