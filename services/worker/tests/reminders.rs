//! Due-date reminders against the real Laravel-migrated database
//! (TEST_DATABASE_URL, owner role). `send_due` scans every school, so the
//! test seeds its own school and asserts only on its rows; it is a single
//! test because a concurrent `send_due` could hold (skip-lock) its rows.

use std::time::Duration;

use sqlx::PgPool;
use uuid::Uuid;
use worker::reminders;

const LEAD: Duration = Duration::from_secs(24 * 3600);

async fn pool() -> Option<PgPool> {
    let url = std::env::var("TEST_DATABASE_URL").ok()?;
    Some(PgPool::connect(&url).await.expect("connect"))
}

fn suffix() -> String {
    Uuid::new_v4().simple().to_string()[..12].to_owned()
}

async fn user(db: &PgPool, name: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO users (name, email, password, is_active) VALUES ($1, $2, 'x', true) RETURNING id",
    )
    .bind(name)
    .bind(format!("u.{}@ingat.test", suffix()))
    .fetch_one(db)
    .await
    .unwrap()
}

struct Fx {
    school: Uuid,
    class_subject: Uuid,
    /// Enrolled, has not submitted.
    sari: Uuid,
    /// Enrolled, already submitted.
    budi: Uuid,
    /// Sari's active guardian.
    ibu: Uuid,
    /// Sari's revoked guardian.
    ayah: Uuid,
}

async fn fixture(db: &PgPool) -> Fx {
    let school: Uuid = sqlx::query_scalar(
        "INSERT INTO schools (name, slug, timezone) VALUES ('SMA Ingat', $1, 'Asia/Jakarta') RETURNING id",
    )
    .bind(format!("ingat-{}", suffix()))
    .fetch_one(db)
    .await
    .unwrap();
    let (year, class): (Uuid, Uuid) = sqlx::query_as(
        "WITH y AS (INSERT INTO academic_years (school_id, name, starts_on, ends_on, is_active)
                    VALUES ($1, '2026/2027', '2026-07-13', '2027-06-30', true) RETURNING id)
         INSERT INTO classes (school_id, academic_year_id, name, grade_level)
         SELECT $1, y.id, 'X-1', 10 FROM y RETURNING academic_year_id, id",
    )
    .bind(school)
    .fetch_one(db)
    .await
    .unwrap();
    let class_subject: Uuid = sqlx::query_scalar(
        "WITH s AS (INSERT INTO subjects (school_id, code, name) VALUES ($1, 'MTK', 'Matematika') RETURNING id)
         INSERT INTO class_subjects (school_id, class_id, subject_id) SELECT $1, $2, s.id FROM s RETURNING id",
    )
    .bind(school)
    .bind(class)
    .fetch_one(db)
    .await
    .unwrap();
    let sari = user(db, "Sari").await;
    let budi = user(db, "Budi").await;
    for student in [sari, budi] {
        sqlx::query(
            "INSERT INTO class_enrollments (school_id, academic_year_id, class_id, student_id) VALUES ($1, $2, $3, $4)",
        )
        .bind(school)
        .bind(year)
        .bind(class)
        .bind(student)
        .execute(db)
        .await
        .unwrap();
    }
    let ibu = user(db, "Ibu").await;
    let ayah = user(db, "Ayah").await;
    for (parent, link) in [(ibu, "active"), (ayah, "revoked")] {
        sqlx::query(
            "INSERT INTO school_memberships (school_id, user_id, role, status) VALUES ($1, $2, 'parent', 'active')",
        )
        .bind(school)
        .bind(parent)
        .execute(db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO guardianships (school_id, parent_id, student_id, relationship, status)
             VALUES ($1, $2, $3, 'mother', $4)",
        )
        .bind(school)
        .bind(parent)
        .bind(sari)
        .bind(link)
        .execute(db)
        .await
        .unwrap();
    }
    Fx {
        school,
        class_subject,
        sari,
        budi,
        ibu,
        ayah,
    }
}

/// An assignment due `hours` from now (negative = past).
async fn assignment(db: &PgPool, fx: &Fx, title: &str, hours: i32) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO assignments (school_id, class_subject_id, title, due_at, max_score)
         VALUES ($1, $2, $3, now() + make_interval(hours => $4), 100) RETURNING id",
    )
    .bind(fx.school)
    .bind(fx.class_subject)
    .bind(title)
    .bind(hours)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn recipients(db: &PgPool, assignment: Uuid) -> Vec<Uuid> {
    let mut users: Vec<Uuid> = sqlx::query_scalar(
        "SELECT user_id FROM user_notifications
         WHERE kind = 'assignment.due_soon' AND data->>'assignment_id' = $1::text",
    )
    .bind(assignment)
    .fetch_all(db)
    .await
    .unwrap();
    users.sort();
    users
}

async fn reminded(db: &PgPool, assignment: Uuid) -> bool {
    sqlx::query_scalar("SELECT reminded_at IS NOT NULL FROM assignments WHERE id = $1")
        .bind(assignment)
        .fetch_one(db)
        .await
        .unwrap()
}

async fn push_jobs(db: &PgPool, school: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM outbox_jobs WHERE school_id = $1 AND kind = 'push.notify'
         AND payload::text LIKE '%assignment.due_soon%'",
    )
    .bind(school)
    .fetch_one(db)
    .await
    .unwrap()
}

#[tokio::test]
async fn students_without_submission_and_guardians_are_reminded_once() {
    let Some(db) = pool().await else {
        eprintln!("skipped: TEST_DATABASE_URL not set");
        return;
    };
    let fx = fixture(&db).await;
    let soon = assignment(&db, &fx, "Latihan bab 3", 5).await;
    let past = assignment(&db, &fx, "Sudah lewat", -2).await;
    let far = assignment(&db, &fx, "Minggu depan", 72).await;
    sqlx::query(
        "INSERT INTO submissions (school_id, assignment_id, student_id) VALUES ($1, $2, $3)",
    )
    .bind(fx.school)
    .bind(soon)
    .bind(fx.budi)
    .execute(&db)
    .await
    .unwrap();

    let done = assignment(&db, &fx, "Selesai semua", 3).await;
    for student in [fx.sari, fx.budi] {
        sqlx::query(
            "INSERT INTO submissions (school_id, assignment_id, student_id) VALUES ($1, $2, $3)",
        )
        .bind(fx.school)
        .bind(done)
        .bind(student)
        .execute(&db)
        .await
        .unwrap();
    }

    reminders::send_due(&db, LEAD, 10_000).await.unwrap();

    let mut expected = vec![fx.sari, fx.ibu];
    expected.sort();
    assert_eq!(recipients(&db, soon).await, expected);
    assert!(!recipients(&db, soon).await.contains(&fx.budi));
    assert!(!recipients(&db, soon).await.contains(&fx.ayah));
    assert!(recipients(&db, past).await.is_empty());
    assert!(recipients(&db, far).await.is_empty());
    assert!(recipients(&db, done).await.is_empty(), "everyone submitted");
    assert!(
        reminded(&db, done).await,
        "marked so it is not scanned again"
    );
    assert_eq!(push_jobs(&db, fx.school).await, 1);

    let (title, body, student): (String, String, String) = sqlx::query_as(
        "SELECT title, body, data->>'student_id' FROM user_notifications
         WHERE kind = 'assignment.due_soon' AND user_id = $1",
    )
    .bind(fx.ibu)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(title, "Tenggat tugas Matematika");
    assert!(body.starts_with("Latihan bab 3 · Tenggat "), "{body}");
    assert_eq!(student, fx.sari.to_string());

    assert!(reminded(&db, soon).await);

    // A rerun sends nothing new for this school.
    reminders::send_due(&db, LEAD, 10_000).await.unwrap();
    assert_eq!(recipients(&db, soon).await.len(), 2);
    assert_eq!(push_jobs(&db, fx.school).await, 1);

    // Moving the due date (the API clears reminded_at) reminds again.
    sqlx::query("UPDATE assignments SET due_at = now() + interval '10 hours', reminded_at = NULL WHERE id = $1")
        .bind(soon)
        .execute(&db)
        .await
        .unwrap();
    reminders::send_due(&db, LEAD, 10_000).await.unwrap();
    assert_eq!(recipients(&db, soon).await.len(), 4);
    assert_eq!(push_jobs(&db, fx.school).await, 2);
}

#[test]
fn due_labels_are_indonesian() {
    let at = chrono::NaiveDate::from_ymd_opt(2026, 12, 14)
        .unwrap()
        .and_hms_opt(23, 59, 0)
        .unwrap();
    assert_eq!(reminders::due_label(at), "Senin, 14 Desember 2026 23.59");
}
