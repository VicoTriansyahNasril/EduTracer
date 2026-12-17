//! `report_card.render` against the real Laravel-migrated database
//! (TEST_DATABASE_URL, owner role) with an in-memory object writer. Every
//! test seeds its own school, so tests can share the database.

use std::sync::Arc;

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;
use worker::outbox::{self, Ctx, Job, Outcome};
use worker::push::LogSender;
use worker::storage::{MemoryWriter, WriteError};

async fn pool() -> Option<PgPool> {
    let url = std::env::var("TEST_DATABASE_URL").ok()?;
    Some(PgPool::connect(&url).await.expect("connect"))
}

fn suffix() -> String {
    Uuid::new_v4().simple().to_string()[..12].to_owned()
}

async fn scalar(db: &PgPool, sql: &'static str, binds: &[Uuid]) -> Uuid {
    let mut q = sqlx::query_scalar(sql);
    for b in binds {
        q = q.bind(*b);
    }
    q.fetch_one(db).await.unwrap()
}

/// A school with class X-1 (homeroom Budi), students Sari and Tono, MTK
/// (Rina) and IPA (no teacher), term Ganjil; Sari has two scored MTK items
/// (86.67 weighted), an unscored one, and attendance records in and out of
/// the term. A second school has its own items to prove isolation.
struct Fx {
    school: Uuid,
    sari: Uuid,
    class: Uuid,
    term: Uuid,
}

async fn user(db: &PgPool, name: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO users (name, email, password) VALUES ($1, $2, 'x') RETURNING id",
    )
    .bind(name)
    .bind(format!("{}.{}@sekolah.test", name.to_lowercase(), suffix()))
    .fetch_one(db)
    .await
    .unwrap()
}

async fn fixture(db: &PgPool) -> Fx {
    let school: Uuid = sqlx::query_scalar(
        "INSERT INTO schools (name, slug) VALUES ('SMA Rapot Worker', $1) RETURNING id",
    )
    .bind(format!("rapot-{}", suffix()))
    .fetch_one(db)
    .await
    .unwrap();
    let sari = user(db, "Sari").await;
    let tono = user(db, "Tono").await;
    let rina = user(db, "Rina").await;
    let budi = user(db, "Budi").await;
    let year = scalar(
        db,
        "INSERT INTO academic_years (school_id, name, starts_on, ends_on, is_active)
         VALUES ($1, '2026/2027', '2026-07-13', '2027-06-30', true) RETURNING id",
        &[school],
    )
    .await;
    let term = scalar(
        db,
        "INSERT INTO terms (school_id, academic_year_id, name, starts_on, ends_on)
         VALUES ($1, $2, 'Ganjil', '2026-07-13', '2026-12-19') RETURNING id",
        &[school, year],
    )
    .await;
    let class = scalar(
        db,
        "INSERT INTO classes (school_id, academic_year_id, name, grade_level, homeroom_teacher_id)
         VALUES ($1, $2, 'X-1', 10, $3) RETURNING id",
        &[school, year, budi],
    )
    .await;
    for s in [sari, tono] {
        sqlx::query(
            "INSERT INTO class_enrollments (school_id, academic_year_id, class_id, student_id) VALUES ($1, $2, $3, $4)",
        )
        .bind(school)
        .bind(year)
        .bind(class)
        .bind(s)
        .execute(db)
        .await
        .unwrap();
    }
    let mtk = scalar(
        db,
        "INSERT INTO subjects (school_id, code, name) VALUES ($1, 'MTK', 'Matematika') RETURNING id",
        &[school],
    )
    .await;
    let ipa = scalar(
        db,
        "INSERT INTO subjects (school_id, code, name) VALUES ($1, 'IPA', 'IPA') RETURNING id",
        &[school],
    )
    .await;
    let math = scalar(
        db,
        "INSERT INTO class_subjects (school_id, class_id, subject_id, teacher_id) VALUES ($1, $2, $3, $4) RETURNING id",
        &[school, class, mtk, rina],
    )
    .await;
    scalar(
        db,
        "INSERT INTO class_subjects (school_id, class_id, subject_id) VALUES ($1, $2, $3) RETURNING id",
        &[school, class, ipa],
    )
    .await;
    for (title, weight, max, score) in [
        ("Kuis", 1_i16, 10, Some(8)),
        ("UTS", 2, 50, Some(45)),
        ("UAS", 3, 100, None),
    ] {
        let item: Uuid = sqlx::query_scalar(
            "INSERT INTO grade_items (school_id, class_subject_id, term_id, kind, title, weight, max_score)
             VALUES ($1, $2, $3, 'quiz', $4, $5, $6) RETURNING id",
        )
        .bind(school)
        .bind(math)
        .bind(term)
        .bind(title)
        .bind(weight)
        .bind(max)
        .fetch_one(db)
        .await
        .unwrap();
        if let Some(score) = score {
            sqlx::query("INSERT INTO grades (school_id, grade_item_id, student_id, score) VALUES ($1, $2, $3, $4)")
                .bind(school)
                .bind(item)
                .bind(sari)
                .bind(score)
                .execute(db)
                .await
                .unwrap();
        }
    }
    for (date, status) in [
        ("2026-12-14", "present"),
        ("2026-12-15", "present"),
        ("2026-12-16", "sick"),
        ("2027-01-05", "absent"),
    ] {
        let session: Uuid = sqlx::query_scalar(
            "INSERT INTO attendance_sessions (school_id, class_subject_id, session_date, method, status, closed_at, late_after, qr_secret)
             VALUES ($1, $2, $3::date, 'manual', 'closed', now(), now(), decode('00', 'hex')) RETURNING id",
        )
        .bind(school)
        .bind(math)
        .bind(date)
        .fetch_one(db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO attendance_records (school_id, session_id, student_id, status, source, recorded_at)
             VALUES ($1, $2, $3, $4, 'manual', now())",
        )
        .bind(school)
        .bind(session)
        .bind(sari)
        .bind(status)
        .execute(db)
        .await
        .unwrap();
    }
    Fx {
        school,
        sari,
        class,
        term,
    }
}

async fn card(db: &PgPool, fx: &Fx, note: Option<&str>) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO report_cards (school_id, student_id, class_id, term_id, homeroom_note)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(fx.school)
    .bind(fx.sari)
    .bind(fx.class)
    .bind(fx.term)
    .bind(note)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn publish(db: &PgPool, id: Uuid) {
    sqlx::query("UPDATE report_cards SET status = 'published', published_at = now() WHERE id = $1")
        .bind(id)
        .execute(db)
        .await
        .unwrap();
}

fn ctx(db: &PgPool, objects: Arc<MemoryWriter>) -> Ctx {
    Ctx {
        db: db.clone(),
        push: Arc::new(LogSender),
        objects,
    }
}

fn job(id: Uuid, refresh: bool) -> Job {
    Job {
        id: Uuid::now_v7(),
        kind: "report_card.render".into(),
        payload: json!({"report_card_id": id, "refresh": refresh}),
        attempts: 1,
        max_attempts: 10,
    }
}

#[derive(Debug, sqlx::FromRow)]
struct Card {
    version: i32,
    pdf_key: Option<String>,
    data: Option<Value>,
    render_error: Option<String>,
    notified_at: Option<chrono::DateTime<chrono::Utc>>,
}

async fn load(db: &PgPool, id: Uuid) -> Card {
    sqlx::query_as(
        "SELECT version, pdf_key, data, render_error, notified_at FROM report_cards WHERE id = $1",
    )
    .bind(id)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn notifications(db: &PgPool, school: Uuid) -> (i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM user_notifications WHERE school_id = $1 AND kind = 'report_card.published'),
                (SELECT count(*) FROM outbox_jobs WHERE school_id = $1 AND kind = 'push.notify')",
    )
    .bind(school)
    .fetch_one(db)
    .await
    .unwrap()
}

#[tokio::test]
async fn draft_render_computes_snapshot_and_stores_pdf() {
    let Some(db) = pool().await else {
        eprintln!("skipped: TEST_DATABASE_URL not set");
        return;
    };
    let fx = fixture(&db).await;
    let id = card(&db, &fx, Some("Rajin (dan) teliti — terus belajar.")).await;
    let objects = Arc::new(MemoryWriter::default());

    let outcome = outbox::handle(&ctx(&db, objects.clone()), &job(id, false)).await;
    assert_eq!(outcome, Outcome::Done);

    let c = load(&db, id).await;
    let key = format!("{}/report_card/{id}/v1.pdf", fx.school);
    assert_eq!(c.version, 1);
    assert_eq!(c.pdf_key.as_deref(), Some(key.as_str()));
    let data = c.data.unwrap();
    assert_eq!(data["student_name"], "Sari");
    assert_eq!(data["class_name"], "X-1");
    assert_eq!(data["homeroom_teacher"], "Budi");
    assert_eq!(data["term_name"], "Ganjil");
    assert_eq!(data["subjects"].as_array().unwrap().len(), 2);
    let math = data["subjects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["code"] == "MTK")
        .unwrap();
    assert_eq!(math["average"], 86.67);
    assert_eq!(math["items"], 2);
    assert_eq!(math["teacher"], "Rina");
    assert_eq!(data["average"], 86.67, "IPA has no scores");
    assert_eq!(data["attendance"]["present"], 2);
    assert_eq!(data["attendance"]["sick"], 1);
    assert_eq!(data["attendance"]["absent"], 0, "outside the term");

    let (content_type, bytes) = objects
        .objects
        .lock()
        .unwrap()
        .get(&key)
        .cloned()
        .expect("uploaded under the card's school");
    assert_eq!(content_type, "application/pdf");
    assert!(bytes.starts_with(b"%PDF-1.4"));
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("(DRAF)"));
    assert!(text.contains("Rajin \\(dan\\) teliti \\227 terus belajar."));
    assert_eq!(
        notifications(&db, fx.school).await,
        (0, 0),
        "drafts are silent"
    );
}

#[tokio::test]
async fn published_card_notifies_once_and_keeps_its_snapshot() {
    let Some(db) = pool().await else {
        eprintln!("skipped: TEST_DATABASE_URL not set");
        return;
    };
    let fx = fixture(&db).await;
    let id = card(&db, &fx, None).await;
    publish(&db, id).await;
    let objects = Arc::new(MemoryWriter::default());
    let ctx = ctx(&db, objects.clone());

    assert_eq!(outbox::handle(&ctx, &job(id, true)).await, Outcome::Done);
    let first = load(&db, id).await;
    assert!(first.notified_at.is_some());
    assert_eq!(notifications(&db, fx.school).await, (1, 1));
    let (user, body): (Uuid, String) = sqlx::query_as(
        "SELECT user_id, body FROM user_notifications WHERE school_id = $1 AND kind = 'report_card.published'",
    )
    .bind(fx.school)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(user, fx.sari);
    assert_eq!(body, "Rapot Ganjil kelas X-1 sudah bisa diunduh.");
    let pdf = objects
        .objects
        .lock()
        .unwrap()
        .get(first.pdf_key.as_deref().unwrap())
        .unwrap()
        .1
        .clone();
    assert!(!String::from_utf8_lossy(&pdf).contains("(DRAF)"));

    // A new score after publishing does not change the frozen snapshot.
    sqlx::query("UPDATE grades SET score = 0 WHERE student_id = $1")
        .bind(fx.sari)
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(outbox::handle(&ctx, &job(id, false)).await, Outcome::Done);
    let second = load(&db, id).await;
    assert_eq!(second.version, 2);
    assert_eq!(second.data.unwrap()["average"], 86.67);
    assert_eq!(notifications(&db, fx.school).await, (1, 1), "notified once");
}

#[tokio::test]
async fn missing_cards_and_bad_payloads_do_not_retry() {
    let Some(db) = pool().await else {
        eprintln!("skipped: TEST_DATABASE_URL not set");
        return;
    };
    let ctx = ctx(&db, Arc::new(MemoryWriter::default()));
    assert_eq!(
        outbox::handle(&ctx, &job(Uuid::now_v7(), false)).await,
        Outcome::Done
    );
    let mut bad = job(Uuid::now_v7(), false);
    bad.payload = json!({"report_card_id": "nope"});
    assert!(matches!(outbox::handle(&ctx, &bad).await, Outcome::Dead(_)));
}

#[tokio::test]
async fn storage_failures_leave_the_card_untouched() {
    let Some(db) = pool().await else {
        eprintln!("skipped: TEST_DATABASE_URL not set");
        return;
    };
    let fx = fixture(&db).await;
    let id = card(&db, &fx, None).await;
    let objects = Arc::new(MemoryWriter::default());
    let ctx = ctx(&db, objects.clone());

    *objects.fail_with.lock().unwrap() = Some(WriteError::Transient("503".into()));
    assert!(matches!(
        outbox::handle(&ctx, &job(id, false)).await,
        Outcome::Retry(_)
    ));
    let c = load(&db, id).await;
    assert_eq!((c.version, c.pdf_key, c.render_error), (0, None, None));

    *objects.fail_with.lock().unwrap() = Some(WriteError::Permanent("not configured".into()));
    assert!(matches!(
        outbox::handle(&ctx, &job(id, false)).await,
        Outcome::Dead(_)
    ));
    let c = load(&db, id).await;
    assert_eq!(c.version, 0);
    assert_eq!(c.render_error.as_deref(), Some("not configured"));

    *objects.fail_with.lock().unwrap() = None;
    assert_eq!(outbox::handle(&ctx, &job(id, false)).await, Outcome::Done);
    let c = load(&db, id).await;
    assert_eq!((c.version, c.render_error), (1, None));
}

#[tokio::test]
async fn published_card_also_notifies_active_guardians() {
    let Some(db) = pool().await else {
        eprintln!("skipped: TEST_DATABASE_URL not set");
        return;
    };
    let fx = fixture(&db).await;
    let mut parents = Vec::new();
    for (name, membership, link) in [
        ("Ibu", "active", "active"),
        ("Ayah", "active", "revoked"),
        ("Wali", "suspended", "active"),
    ] {
        let parent = user(&db, name).await;
        sqlx::query(
            "INSERT INTO school_memberships (school_id, user_id, role, status) VALUES ($1, $2, 'parent', $3)",
        )
        .bind(fx.school)
        .bind(parent)
        .bind(membership)
        .execute(&db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO guardianships (school_id, parent_id, student_id, relationship, status)
             VALUES ($1, $2, $3, 'guardian', $4)",
        )
        .bind(fx.school)
        .bind(parent)
        .bind(fx.sari)
        .bind(link)
        .execute(&db)
        .await
        .unwrap();
        parents.push(parent);
    }
    let id = card(&db, &fx, None).await;
    publish(&db, id).await;
    let ctx = ctx(&db, Arc::new(MemoryWriter::default()));
    assert_eq!(outbox::handle(&ctx, &job(id, true)).await, Outcome::Done);

    let mut users: Vec<Uuid> = sqlx::query_scalar(
        "SELECT user_id FROM user_notifications WHERE school_id = $1 AND kind = 'report_card.published'",
    )
    .bind(fx.school)
    .fetch_all(&db)
    .await
    .unwrap();
    users.sort();
    let mut expected = vec![fx.sari, parents[0]];
    expected.sort();
    assert_eq!(users, expected, "student and the active guardian only");
    assert_eq!(notifications(&db, fx.school).await.1, 1, "one push job");
}
