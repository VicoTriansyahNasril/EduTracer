//! Periodic housekeeping, run by one worker at a time (Postgres advisory
//! lock):
//!
//! - delete objects queued in `storage_deletions` (filled by triggers when
//!   attachments are deleted or a report card PDF is replaced);
//! - expire uploads that were never attached (their rows are deleted, the
//!   trigger queues the object);
//! - purge finished outbox jobs, old refresh tokens and old read
//!   notifications;
//! - send due-date reminders ([`crate::reminders`]).
//!
//! Every step is bounded by a batch size and returns what it did.

use std::time::Duration;

use anyhow::Result;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::storage::{ObjectWriter, WriteError};

/// Advisory lock key (`hashtext('edutracer.maintenance')` is computed in SQL).
const LOCK_NAME: &str = "edutracer.maintenance";

/// How long rows are kept.
#[derive(Debug, Clone)]
pub struct Retention {
    pub unattached_uploads: Duration,
    pub done_jobs: Duration,
    pub dead_jobs: Duration,
    pub refresh_tokens: Duration,
    pub read_notifications: Duration,
}

const DAY: u64 = 86_400;

impl Default for Retention {
    fn default() -> Self {
        Self {
            unattached_uploads: Duration::from_secs(DAY),
            done_jobs: Duration::from_secs(14 * DAY),
            dead_jobs: Duration::from_secs(60 * DAY),
            refresh_tokens: Duration::from_secs(30 * DAY),
            read_notifications: Duration::from_secs(180 * DAY),
        }
    }
}

/// Maintenance settings.
#[derive(Debug, Clone)]
pub struct Settings {
    pub retention: Retention,
    /// Rows handled per step and run.
    pub batch: i64,
    /// Reminder lead time before `due_at`.
    pub reminder_lead: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            retention: Retention::default(),
            batch: 500,
            reminder_lead: Duration::from_secs(DAY),
        }
    }
}

/// What one run did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    pub objects_deleted: u64,
    pub objects_failed: u64,
    pub uploads_expired: u64,
    pub jobs_purged: u64,
    pub tokens_purged: u64,
    pub notifications_purged: u64,
    pub reminders_sent: u64,
}

fn secs(d: Duration) -> f64 {
    d.as_secs_f64()
}

/// Retry delay for a failed deletion: 1 min · 2^attempts, at most a day.
pub fn retry_delay(attempts: i32) -> Duration {
    let exp = attempts.clamp(0, 12) as u32;
    Duration::from_secs((60u64 << exp).min(DAY))
}

/// Deletes up to `batch` due objects; failed ones are retried later.
/// Returns `(deleted, failed)`.
pub async fn drain_deletions(
    db: &PgPool,
    objects: &dyn ObjectWriter,
    batch: i64,
) -> Result<(u64, u64)> {
    #[derive(FromRow)]
    struct Row {
        id: Uuid,
        object_key: String,
        attempts: i32,
    }
    let mut tx = db.begin().await?;
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, object_key, attempts FROM storage_deletions
         WHERE run_after <= now() ORDER BY run_after LIMIT $1 FOR UPDATE SKIP LOCKED",
    )
    .bind(batch)
    .fetch_all(&mut *tx)
    .await?;
    let (mut deleted, mut failed) = (0, 0);
    for row in rows {
        match objects.delete(&row.object_key).await {
            Ok(()) => {
                sqlx::query("DELETE FROM storage_deletions WHERE id = $1")
                    .bind(row.id)
                    .execute(&mut *tx)
                    .await?;
                deleted += 1;
            }
            Err(err) => {
                let message = match &err {
                    WriteError::Transient(m) | WriteError::Permanent(m) => m.clone(),
                };
                tracing::warn!(key = %row.object_key, error = %message, "object deletion failed");
                sqlx::query(
                    "UPDATE storage_deletions SET attempts = attempts + 1, last_error = $2,
                            run_after = now() + make_interval(secs => $3)
                     WHERE id = $1",
                )
                .bind(row.id)
                .bind(message)
                .bind(secs(retry_delay(row.attempts + 1)))
                .execute(&mut *tx)
                .await?;
                failed += 1;
            }
        }
    }
    tx.commit().await?;
    Ok((deleted, failed))
}

/// Deletes uploads never attached to anything within `older_than`.
pub async fn expire_unattached(db: &PgPool, older_than: Duration, batch: i64) -> Result<u64> {
    Ok(sqlx::query(
        "DELETE FROM attachments WHERE id IN (
             SELECT id FROM attachments
             WHERE assignment_id IS NULL AND submission_id IS NULL AND leave_request_id IS NULL
               AND created_at < now() - make_interval(secs => $1)
             ORDER BY created_at LIMIT $2)",
    )
    .bind(secs(older_than))
    .bind(batch)
    .execute(db)
    .await?
    .rows_affected())
}

/// Purges old finished jobs, refresh tokens and read notifications.
/// Returns `(jobs, tokens, notifications)`.
pub async fn purge(db: &PgPool, r: &Retention, batch: i64) -> Result<(u64, u64, u64)> {
    let jobs = sqlx::query(
        "DELETE FROM outbox_jobs WHERE id IN (
             SELECT id FROM outbox_jobs
             WHERE (status = 'done' AND updated_at < now() - make_interval(secs => $1))
                OR (status = 'dead' AND updated_at < now() - make_interval(secs => $2))
             LIMIT $3)",
    )
    .bind(secs(r.done_jobs))
    .bind(secs(r.dead_jobs))
    .bind(batch)
    .execute(db)
    .await?
    .rows_affected();
    let tokens = sqlx::query(
        "DELETE FROM refresh_tokens WHERE id IN (
             SELECT id FROM refresh_tokens
             WHERE COALESCE(revoked_at, expires_at) < now() - make_interval(secs => $1)
               AND (revoked_at IS NOT NULL OR expires_at < now())
             LIMIT $2)",
    )
    .bind(secs(r.refresh_tokens))
    .bind(batch)
    .execute(db)
    .await?
    .rows_affected();
    let notifications = sqlx::query(
        "DELETE FROM user_notifications WHERE id IN (
             SELECT id FROM user_notifications
             WHERE read_at IS NOT NULL AND read_at < now() - make_interval(secs => $1)
             LIMIT $2)",
    )
    .bind(secs(r.read_notifications))
    .bind(batch)
    .execute(db)
    .await?
    .rows_affected();
    Ok((jobs, tokens, notifications))
}

/// Runs every step if no other worker holds the maintenance lock; `None`
/// when another instance is running it.
pub async fn run(
    db: &PgPool,
    objects: &dyn ObjectWriter,
    settings: &Settings,
) -> Result<Option<Report>> {
    let mut lock_conn = db.acquire().await?;
    let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock(hashtext($1))")
        .bind(LOCK_NAME)
        .fetch_one(&mut *lock_conn)
        .await?;
    if !locked {
        return Ok(None);
    }
    let result = steps(db, objects, settings).await;
    sqlx::query("SELECT pg_advisory_unlock(hashtext($1))")
        .bind(LOCK_NAME)
        .execute(&mut *lock_conn)
        .await?;
    result.map(Some)
}

async fn steps(db: &PgPool, objects: &dyn ObjectWriter, s: &Settings) -> Result<Report> {
    let uploads_expired = expire_unattached(db, s.retention.unattached_uploads, s.batch).await?;
    let (objects_deleted, objects_failed) = drain_deletions(db, objects, s.batch).await?;
    let (jobs_purged, tokens_purged, notifications_purged) =
        purge(db, &s.retention, s.batch).await?;
    let reminders_sent = crate::reminders::send_due(db, s.reminder_lead, s.batch).await?;
    Ok(Report {
        objects_deleted,
        objects_failed,
        uploads_expired,
        jobs_purged,
        tokens_purged,
        notifications_purged,
        reminders_sent,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_delay_grows_and_caps_at_a_day() {
        assert_eq!(retry_delay(0), Duration::from_secs(60));
        assert_eq!(retry_delay(1), Duration::from_secs(120));
        assert_eq!(retry_delay(30), Duration::from_secs(DAY));
    }
}
