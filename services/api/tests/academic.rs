//! Academic read endpoints: active year, classes, schedules — scoped to the
//! token's school and to what each role may see.

mod common;

use std::time::Duration;

use api::error::PROBLEM_BASE;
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

/// School A: active year 2026/2027 (+ old 2025/2026), classes X-1 (homeroom
/// Rina) and X-2, subjects MTK/FIS, teacher Rina teaches MTK in X-1 and X-2,
/// Budi teaches FIS in X-1, student Sari in X-1. School B mirrors part of it.
struct Fixture {
    a: Uuid,
    b: Uuid,
    year_a: Uuid,
    old_year_a: Uuid,
    x1: Uuid,
    x2: Uuid,
    x3: Uuid,
    class_b: Uuid,
    admin: Uuid,
    rina: Uuid,
    budi: Uuid,
    sari: Uuid,
    parent: Uuid,
    teacher_student: Uuid,
    year_b: Uuid,
    slot_x1_math: Uuid,
    slot_x1_physics: Uuid,
    slot_x2_math: Uuid,
    slot_old_year: Uuid,
    slot_b: Uuid,
}

async fn fixture(env: &TestEnv) -> Fixture {
    let a = env.seed_school("SMA Akademik A").await;
    let b = env.seed_school("SMA Akademik B").await;
    let mut users = Vec::new();
    for (school, name, roles) in [
        (a, "Admin A", vec!["school_admin"]),
        (a, "Rina", vec!["teacher"]),
        (a, "Budi", vec!["teacher"]),
        (a, "Sari", vec!["student"]),
        (a, "Ortu Sari", vec!["parent"]),
        (a, "Guru Siswa", vec!["teacher", "student"]),
        (b, "Guru B", vec!["teacher"]),
    ] {
        let (id, _) = env.seed_user(name, true).await;
        for role in roles {
            env.add_membership(school, id, role, "active").await;
        }
        users.push(id);
    }
    let [admin, rina, budi, sari, parent, teacher_student, teacher_b] = users[..] else {
        unreachable!()
    };

    let old_year_a = env.seed_academic_year(a, "2025/2026", false).await;
    let year_a = env.seed_academic_year(a, "2026/2027", true).await;
    env.seed_term(a, year_a, "Ganjil", "2026-07-13", "2026-12-19")
        .await;
    env.seed_term(a, year_a, "Genap", "2027-01-04", "2027-06-30")
        .await;
    let year_b = env.seed_academic_year(b, "2026/2027", true).await;

    let x1 = env.seed_class(a, year_a, "X-1", Some(rina)).await;
    let x2 = env.seed_class(a, year_a, "X-2", None).await;
    let x3 = env.seed_class(a, year_a, "X-3", None).await;
    let old_class = env.seed_class(a, old_year_a, "IX-1", None).await;
    let class_b = env.seed_class(b, year_b, "X-1", None).await;

    let math = env.seed_subject(a, "MTK", "Matematika").await;
    let physics = env.seed_subject(a, "FIS", "Fisika").await;
    let math_b = env.seed_subject(b, "MTK", "Matematika").await;

    let x1_math = env.seed_class_subject(a, x1, math, Some(rina)).await;
    let x1_physics = env.seed_class_subject(a, x1, physics, Some(budi)).await;
    let x2_math = env.seed_class_subject(a, x2, math, Some(rina)).await;
    let x3_math = env
        .seed_class_subject(a, x3, math, Some(teacher_student))
        .await;
    let old_math = env.seed_class_subject(a, old_class, math, Some(rina)).await;
    let b_math = env
        .seed_class_subject(b, class_b, math_b, Some(teacher_b))
        .await;

    let slot_x1_math = env.seed_slot(a, x1_math, 1, "07:00", "08:30").await;
    let slot_x1_physics = env.seed_slot(a, x1_physics, 1, "08:30", "10:00").await;
    let slot_x2_math = env.seed_slot(a, x2_math, 2, "07:00", "08:30").await;
    env.seed_slot(a, x3_math, 3, "07:00", "08:00").await;
    let slot_old_year = env.seed_slot(a, old_math, 4, "07:00", "08:00").await;
    let slot_b = env.seed_slot(b, b_math, 1, "07:00", "08:00").await;

    env.enroll(a, x1, sari).await;
    env.enroll(a, x2, teacher_student).await;

    Fixture {
        a,
        b,
        year_a,
        old_year_a,
        x1,
        x2,
        x3,
        class_b,
        admin,
        rina,
        budi,
        sari,
        parent,
        teacher_student,
        year_b,
        slot_x1_math,
        slot_x1_physics,
        slot_x2_math,
        slot_old_year,
        slot_b,
    }
}

fn ids(items: &Value) -> Vec<String> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_owned())
        .collect()
}

fn s(id: Uuid) -> String {
    id.to_string()
}

#[tokio::test]
async fn active_year_returns_terms() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.sari, f.a, vec![SchoolRole::Student]);

    let (status, _, body) = env
        .request(Method::GET, "/v1/academic-years/active", Some(&t), None)
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["id"], s(f.year_a));
    assert_eq!(body["name"], "2026/2027");
    assert_eq!(body["starts_on"], "2026-07-13");
    let terms: Vec<&str> = body["terms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(terms, ["Ganjil", "Genap"]);
}

#[tokio::test]
async fn active_year_missing_is_not_found() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let school = env.seed_school("SMA Tanpa Tahun").await;
    let (teacher, _) = env.seed_user("Guru Baru", true).await;
    env.add_membership(school, teacher, "teacher", "active")
        .await;
    env.seed_academic_year(school, "2025/2026", false).await;
    let t = token(&env, teacher, school, vec![SchoolRole::Teacher]);

    let (status, _, body) = env
        .request(Method::GET, "/v1/academic-years/active", Some(&t), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

    let (status, _, body) = env
        .request(Method::GET, "/v1/schedule", Some(&t), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["academic_year_id"], Value::Null);
    assert_eq!(body["slots"], serde_json::json!([]));
}

#[tokio::test]
async fn teacher_schedule_lists_only_own_slots() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.rina, f.a, vec![SchoolRole::Teacher]);

    let (status, _, body) = env
        .request(Method::GET, "/v1/schedule?as=teacher", Some(&t), None)
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["role"], "teacher");
    assert_eq!(body["academic_year_id"], s(f.year_a));
    assert_eq!(
        ids(&body["slots"]),
        [s(f.slot_x1_math), s(f.slot_x2_math)],
        "ordered by day then start; Budi's physics slot excluded"
    );
    let first = &body["slots"][0];
    assert_eq!(first["day_of_week"], 1);
    assert_eq!(first["starts_at"], "07:00:00");
    assert_eq!(first["ends_at"], "08:30:00");
    assert_eq!(first["class"]["name"], "X-1");
    assert_eq!(first["subject"]["code"], "MTK");
    assert_eq!(first["teacher"]["id"], s(f.rina));
    let class_subject: Uuid =
        sqlx::query_scalar("SELECT class_subject_id FROM schedules WHERE id = $1")
            .bind(f.slot_x1_math)
            .fetch_one(&env.owner)
            .await
            .unwrap();
    assert_eq!(first["class_subject_id"], s(class_subject));
}

#[tokio::test]
async fn student_schedule_lists_own_class_slots() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.sari, f.a, vec![SchoolRole::Student]);

    let (status, _, body) = env
        .request(Method::GET, "/v1/schedule", Some(&t), None)
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["role"], "student");
    assert_eq!(
        ids(&body["slots"]),
        [s(f.slot_x1_math), s(f.slot_x1_physics)]
    );
    assert_eq!(body["slots"][1]["teacher"]["id"], s(f.budi));
}

#[tokio::test]
async fn schedule_ignores_inactive_years() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.rina, f.a, vec![SchoolRole::Teacher]);

    let (_, _, body) = env
        .request(Method::GET, "/v1/schedule", Some(&t), None)
        .await;

    assert!(!ids(&body["slots"]).contains(&s(f.slot_old_year)));
    assert!(!ids(&body["slots"]).contains(&s(f.slot_b)));
}

#[tokio::test]
async fn schedule_as_role_not_held_is_forbidden() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let student = token(&env, f.sari, f.a, vec![SchoolRole::Student]);
    let parent = token(&env, f.parent, f.a, vec![SchoolRole::Parent]);

    let (status, _, body) = env
        .request(Method::GET, "/v1/schedule?as=teacher", Some(&student), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["type"], format!("{PROBLEM_BASE}insufficient-role"));

    let (status, _, _) = env
        .request(Method::GET, "/v1/schedule", Some(&parent), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _, _) = env
        .request(Method::GET, "/v1/schedule?as=parent", Some(&student), None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn teacher_and_student_roles_are_not_mixed() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(
        &env,
        f.teacher_student,
        f.a,
        vec![SchoolRole::Teacher, SchoolRole::Student],
    );

    let (_, _, teaching) = env
        .request(Method::GET, "/v1/schedule?as=teacher", Some(&t), None)
        .await;
    let (_, _, learning) = env
        .request(Method::GET, "/v1/schedule?as=student", Some(&t), None)
        .await;

    assert_eq!(teaching["role"], "teacher");
    assert_eq!(teaching["slots"].as_array().unwrap().len(), 1);
    assert_eq!(teaching["slots"][0]["class"]["id"], s(f.x3));
    assert_eq!(learning["role"], "student");
    assert_eq!(ids(&learning["slots"]), [s(f.slot_x2_math)]);
}

#[tokio::test]
async fn parent_cannot_list_classes() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.parent, f.a, vec![SchoolRole::Parent]);

    let (status, _, body) = env
        .request(Method::GET, "/v1/classes", Some(&t), None)
        .await;

    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["type"], format!("{PROBLEM_BASE}insufficient-role"));
}

#[tokio::test]
async fn admin_classes_paginate() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.admin, f.a, vec![SchoolRole::SchoolAdmin]);

    let (status, _, page1) = env
        .request(Method::GET, "/v1/classes?limit=2", Some(&t), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{page1}");
    let cursor = page1["next_cursor"]
        .as_str()
        .expect("more pages")
        .to_owned();
    let (_, _, page2) = env
        .request(
            Method::GET,
            &format!("/v1/classes?limit=2&cursor={cursor}"),
            Some(&t),
            None,
        )
        .await;

    let mut all = ids(&page1["items"]);
    all.extend(ids(&page2["items"]));
    let mut expected = vec![s(f.x1), s(f.x2), s(f.x3)];
    expected.sort();
    assert_eq!(all, expected, "active year only, ordered by id");
    assert_eq!(page2["next_cursor"], Value::Null);

    let (_, _, old) = env
        .request(
            Method::GET,
            &format!("/v1/classes?academic_year_id={}", f.old_year_a),
            Some(&t),
            None,
        )
        .await;
    assert_eq!(old["items"].as_array().unwrap().len(), 1);
    assert_eq!(old["items"][0]["name"], "IX-1");
}

#[tokio::test]
async fn teacher_sees_only_taught_or_homeroom_classes() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let budi = token(&env, f.budi, f.a, vec![SchoolRole::Teacher]);
    let rina = token(&env, f.rina, f.a, vec![SchoolRole::Teacher]);

    let (_, _, body) = env
        .request(Method::GET, "/v1/classes", Some(&budi), None)
        .await;
    assert_eq!(ids(&body["items"]), [s(f.x1)]);
    assert_eq!(body["items"][0]["homeroom_teacher"]["id"], s(f.rina));

    let (_, _, body) = env
        .request(Method::GET, "/v1/classes", Some(&rina), None)
        .await;
    let mut expected = vec![s(f.x1), s(f.x2)];
    expected.sort();
    assert_eq!(ids(&body["items"]), expected);

    let (status, _, _) = env
        .request(
            Method::GET,
            &format!("/v1/classes/{}", f.x2),
            Some(&budi),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _, body) = env
        .request(
            Method::GET,
            &format!("/v1/classes/{}", f.x1),
            Some(&budi),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let codes: Vec<&str> = body["subjects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|cs| cs["subject"]["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["FIS", "MTK"], "ordered by subject name");
}

#[tokio::test]
async fn class_from_other_school_is_not_found() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let admin = token(&env, f.admin, f.a, vec![SchoolRole::SchoolAdmin]);

    for path in [
        format!("/v1/classes/{}", f.class_b),
        format!("/v1/classes/{}/schedule", f.class_b),
    ] {
        let (status, _, body) = env.request(Method::GET, &path, Some(&admin), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}: {body}");
    }

    // Asking for B's year id does not leak B's classes either.
    let (_, _, body) = env
        .request(
            Method::GET,
            &format!("/v1/classes?academic_year_id={}", f.year_b),
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(body["items"], serde_json::json!([]));
}

#[tokio::test]
async fn class_not_related_to_student_is_not_found() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.sari, f.a, vec![SchoolRole::Student]);

    let (status, _, _) = env
        .request(
            Method::GET,
            &format!("/v1/classes/{}", f.x2),
            Some(&t),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _, body) = env
        .request(
            Method::GET,
            &format!("/v1/classes/{}", f.x1),
            Some(&t),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn class_schedule_is_scoped() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let sari = token(&env, f.sari, f.a, vec![SchoolRole::Student]);

    let (status, _, body) = env
        .request(
            Method::GET,
            &format!("/v1/classes/{}/schedule", f.x1),
            Some(&sari),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(ids(&body), [s(f.slot_x1_math), s(f.slot_x1_physics)]);

    let (status, _, _) = env
        .request(
            Method::GET,
            &format!("/v1/classes/{}/schedule", f.x2),
            Some(&sari),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn suspended_member_loses_access() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;
    let t = token(&env, f.rina, f.a, vec![SchoolRole::Teacher]);
    sqlx::query("UPDATE school_memberships SET status = 'suspended' WHERE user_id = $1")
        .bind(f.rina)
        .execute(&env.owner)
        .await
        .unwrap();

    let (status, _, body) = env
        .request(Method::GET, "/v1/schedule", Some(&t), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["type"], format!("{PROBLEM_BASE}not-a-member"));
}

#[tokio::test]
async fn api_role_cannot_read_other_schools_academic_rows() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let f = fixture(&env).await;

    let mut tx = api::db::scoped(&env.state.db, Some(f.admin), Some(f.a))
        .await
        .unwrap();
    for table in [
        "academic_years",
        "terms",
        "classes",
        "class_enrollments",
        "subjects",
        "class_subjects",
        "schedules",
    ] {
        // Table names come from the fixed list above, not from input.
        let sql = format!("SELECT count(*) FROM {table} WHERE school_id = $1");
        let other: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.clone()))
            .bind(f.b)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        let own: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(f.a)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(other, 0, "{table} leaks school B rows");
        assert!(own > 0, "{table} hides school A rows");
    }
    tx.rollback().await.unwrap();
}
