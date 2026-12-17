//! Maintenance against the real Laravel-migrated database (TEST_DATABASE_URL,
//! owner role). Steps act on the whole database, so each test seeds its own
//! rows and asserts only on them; steps that other tests could disturb run
//! inside one test.

use std::time::Duration;

use sqlx::PgPool;
use uuid::Uuid;
use worker::maintenance::{self, Retention, Settings};
use worker::storage::{MemoryWriter, WriteError};

async fn pool() -> Option<PgPool> {
    let url = std::env::var("TEST_DATABASE_URL").ok()?;
    Some(PgPool::connect(&url).await.expect("connect"))
}

fn suffix() -> String {
    Uuid::new_v4().simple().to_string()[..12].to_owned()
}

async fn school(db: &PgPool) -> Uuid {
    sqlx::query_scalar("INSERT INTO schools (name, slug) VALUES ('SMA Rawat', $1) RETURNING id")
        .bind(format!("rawat-{}", suffix()))
        .fetch_one(db)
        .await
        .unwrap()
}

async fn user(db: &PgPool) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO users (name, email, password, is_active) VALUES ('U', $1, 'x', true) RETURNING id",
    )
    .bind(format!("u.{}@rawat.test", suffix()))
    .fetch_one(db)
    .await
    .unwrap()
}

/// An assignment of a fresh class subject in `school`.
async fn assignment(db: &PgPool, school: Uuid) -> Uuid {
    sqlx::query_scalar(
        "WITH y AS (INSERT INTO academic_years (school_id, name, starts_on, ends_on, is_active)
                    VALUES ($1, '2026/2027', '2026-07-13', '2027-06-30', true) RETURNING id),
              c AS (INSERT INTO classes (school_id, academic_year_id, name, grade_level)
                    SELECT $1, y.id, 'X-1', 10 FROM y RETURNING id),
              s AS (INSERT INTO subjects (school_id, code, name) VALUES ($1, 'MTK', 'Matematika') RETURNING id),
              cs AS (INSERT INTO class_subjects (school_id, class_id, subject_id)
                     SELECT $1, c.id, s.id FROM c, s RETURNING id)
         INSERT INTO assignments (school_id, class_subject_id, title, due_at, max_score)
         SELECT $1, cs.id, 'Latihan', now() + interval '3 days', 100 FROM cs RETURNING id",
    )
    .bind(school)
    .fetch_one(db)
    .await
    .unwrap()
}

/// An upload created `hours_ago`, optionally attached to `assignment`.
async fn upload(
    db: &PgPool,
    school: Uuid,
    uploader: Uuid,
    hours_ago: i32,
    assignment: Option<Uuid>,
) -> String {
    let key = format!("{school}/assignment/{}", Uuid::now_v7());
    sqlx::query(
        "INSERT INTO attachments (school_id, uploaded_by, purpose, object_key, filename, content_type,
                                  size_bytes, assignment_id, created_at, updated_at)
         VALUES ($1, $2, 'assignment', $3, 'a.pdf', 'application/pdf', 10, $4,
                 now() - make_interval(hours => $5), now())",
    )
    .bind(school)
    .bind(uploader)
    .bind(&key)
    .bind(assignment)
    .bind(hours_ago)
    .execute(db)
    .await
    .unwrap();
    key
}

async fn queued(db: &PgPool, key: &str) -> Option<(i32, Option<String>)> {
    sqlx::query_as("SELECT attempts, last_error FROM storage_deletions WHERE object_key = $1")
        .bind(key)
        .fetch_optional(db)
        .await
        .unwrap()
}

async fn exists(db: &PgPool, key: &str) -> bool {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM attachments WHERE object_key = $1)")
        .bind(key)
        .fetch_one(db)
        .await
        .unwrap()
}

#[tokio::test]
async fn orphaned_objects_are_deleted_and_failures_retried() {
    let Some(db) = pool().await else {
        eprintln!("skipped: TEST_DATABASE_URL not set");
        return;
    };
    let school = school(&db).await;
    let uploader = user(&db).await;
    let a = assignment(&db, school).await;
    let stale = upload(&db, school, uploader, 25, None).await;
    let fresh = upload(&db, school, uploader, 1, None).await;
    let attached = upload(&db, school, uploader, 48, Some(a)).await;

    let expired = maintenance::expire_unattached(&db, Duration::from_secs(24 * 3600), 10_000)
        .await
        .unwrap();
    assert!(expired >= 1);
    assert!(!exists(&db, &stale).await, "stale upload row removed");
    assert!(exists(&db, &fresh).await && exists(&db, &attached).await);
    assert!(
        queued(&db, &stale).await.is_some(),
        "trigger queued the object"
    );

    // A failing store keeps the row for a later retry.
    let store = MemoryWriter::default();
    *store.fail_with.lock().unwrap() = Some(WriteError::Transient("down".into()));
    maintenance::drain_deletions(&db, &store, 10_000)
        .await
        .unwrap();
    let (attempts, error) = queued(&db, &stale).await.expect("still queued");
    assert_eq!(attempts, 1);
    assert_eq!(error.as_deref(), Some("down"));
    let later: bool = sqlx::query_scalar(
        "SELECT run_after > now() + interval '1 minute' FROM storage_deletions WHERE object_key = $1",
    )
    .bind(&stale)
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(later, "retry is delayed");

    // Due again: the object (missing or not) is deleted and the row goes.
    sqlx::query("UPDATE storage_deletions SET run_after = now() WHERE object_key = $1")
        .bind(&stale)
        .execute(&db)
        .await
        .unwrap();
    let store = MemoryWriter::default();
    let (deleted, _) = maintenance::drain_deletions(&db, &store, 10_000)
        .await
        .unwrap();
    assert!(deleted >= 1);
    assert!(store.deleted.lock().unwrap().contains(&stale));
    assert!(!store.deleted.lock().unwrap().contains(&attached));
    assert!(queued(&db, &stale).await.is_none());

    // Deleting the assignment queues its attached file.
    sqlx::query("DELETE FROM assignments WHERE id = $1")
        .bind(a)
        .execute(&db)
        .await
        .unwrap();
    assert!(queued(&db, &attached).await.is_some());
}

#[tokio::test]
async fn old_rows_are_purged_and_recent_ones_kept() {
    let Some(db) = pool().await else {
        eprintln!("skipped: TEST_DATABASE_URL not set");
        return;
    };
    let school = school(&db).await;
    let u = user(&db).await;
    let job = |status: &'static str, days: i32| {
        let db = db.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO outbox_jobs (school_id, kind, payload, status, created_at, updated_at)
                 VALUES ($1, 'noop', '{}', $2, now(), now() - make_interval(days => $3)) RETURNING id",
            )
            .bind(school)
            .bind(status)
            .bind(days)
            .fetch_one(&db)
            .await
            .unwrap()
        }
    };
    let old_done = job("done", 15).await;
    let new_done = job("done", 1).await;
    let old_dead = job("dead", 61).await;
    let new_dead = job("dead", 15).await;
    let pending = job("pending", 90).await;

    let token = |expires_days: i32, revoked_days: Option<i32>| {
        let db = db.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO refresh_tokens (user_id, family_id, token_hash, expires_at, revoked_at)
                 VALUES ($1, uuidv7(), decode(md5(random()::text), 'hex'),
                         now() + make_interval(days => $2),
                         now() - make_interval(days => $3)) RETURNING id",
            )
            .bind(u)
            .bind(expires_days)
            .bind(revoked_days)
            .fetch_one(&db)
            .await
            .unwrap()
        }
    };
    let long_expired = token(-31, None).await;
    let recently_expired = token(-2, None).await;
    let long_revoked = token(10, Some(31)).await;
    let live = token(10, None).await;

    let note = |read_days: Option<i32>| {
        let db = db.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO user_notifications (school_id, user_id, kind, title, body, data, read_at, created_at)
                 VALUES ($1, $2, 'x', 't', 'b', '{}', now() - make_interval(days => $3), now())
                 RETURNING id",
            )
            .bind(school)
            .bind(u)
            .bind(read_days)
            .fetch_one(&db)
            .await
            .unwrap()
        }
    };
    let old_read = note(Some(181)).await;
    let recent_read = note(Some(10)).await;
    let unread = note(None).await;

    maintenance::purge(&db, &Retention::default(), 100_000)
        .await
        .unwrap();

    let alive = |table: &'static str, ids: Vec<Uuid>| {
        let db = db.clone();
        async move {
            let found: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "SELECT id FROM {table} WHERE id = ANY($1) ORDER BY id"
            )))
            .bind(&ids)
            .fetch_all(&db)
            .await
            .unwrap();
            found
        }
    };
    let mut want = vec![new_done, new_dead, pending];
    want.sort();
    assert_eq!(
        alive(
            "outbox_jobs",
            vec![old_done, new_done, old_dead, new_dead, pending]
        )
        .await,
        want
    );
    let mut want = vec![recently_expired, live];
    want.sort();
    assert_eq!(
        alive(
            "refresh_tokens",
            vec![long_expired, recently_expired, long_revoked, live]
        )
        .await,
        want
    );
    let mut want = vec![recent_read, unread];
    want.sort();
    assert_eq!(
        alive("user_notifications", vec![old_read, recent_read, unread]).await,
        want
    );
}

#[tokio::test]
async fn only_one_runner_holds_the_maintenance_lock() {
    let Some(db) = pool().await else {
        eprintln!("skipped: TEST_DATABASE_URL not set");
        return;
    };
    let mut holder = db.acquire().await.unwrap();
    let got: bool =
        sqlx::query_scalar("SELECT pg_try_advisory_lock(hashtext('edutracer.maintenance'))")
            .fetch_one(&mut *holder)
            .await
            .unwrap();
    assert!(got);
    let store = MemoryWriter::default();
    // Batch 0: the steps touch no rows, so other tests are not disturbed.
    let settings = Settings {
        batch: 0,
        ..Settings::default()
    };
    assert!(
        maintenance::run(&db, &store, &settings)
            .await
            .unwrap()
            .is_none()
    );
    sqlx::query("SELECT pg_advisory_unlock(hashtext('edutracer.maintenance'))")
        .execute(&mut *holder)
        .await
        .unwrap();
    drop(holder);
    assert!(
        maintenance::run(&db, &store, &settings)
            .await
            .unwrap()
            .is_some()
    );
}
