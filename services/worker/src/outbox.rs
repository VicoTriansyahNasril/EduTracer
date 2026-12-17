use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use domain::{OutboxStatus, job_kind};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::push::{self, PushSender};
use crate::report_card;
use crate::storage::ObjectWriter;

/// A claimed job.
#[derive(Debug, FromRow)]
pub struct Job {
    pub id: Uuid,
    pub kind: String,
    pub payload: serde_json::Value,
    pub attempts: i32,
    pub max_attempts: i32,
}

/// Outcome of handling one job.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Transient failure: retry later with backoff.
    Retry(String),
    /// Permanent failure: never retry.
    Dead(String),
}

/// Claims up to `limit` due jobs and marks them `running`.
pub async fn claim(db: &PgPool, limit: i64) -> Result<Vec<Job>> {
    let jobs = sqlx::query_as::<_, Job>(
        r#"
        UPDATE outbox_jobs AS j
           SET status = 'running', locked_at = now(), attempts = j.attempts + 1, updated_at = now()
          FROM (
                SELECT id FROM outbox_jobs
                 WHERE status = 'pending' AND run_after <= now()
                 ORDER BY run_after
                 LIMIT $1
                 FOR UPDATE SKIP LOCKED
               ) AS due
         WHERE j.id = due.id
        RETURNING j.id, j.kind, j.payload, j.attempts, j.max_attempts
        "#,
    )
    .bind(limit)
    .fetch_all(db)
    .await?;
    Ok(jobs)
}

/// Returns jobs stuck in `running` (e.g. a worker crashed) to `pending`.
pub async fn reclaim_stale(db: &PgPool, older_than: Duration) -> Result<u64> {
    let secs = older_than.as_secs_f64();
    let res = sqlx::query(
        "UPDATE outbox_jobs SET status = 'pending', locked_at = NULL, updated_at = now()
          WHERE status = 'running' AND locked_at < now() - make_interval(secs => $1)",
    )
    .bind(secs)
    .execute(db)
    .await?;
    Ok(res.rows_affected())
}

/// Persists the outcome of a job.
pub async fn finish(db: &PgPool, job: &Job, outcome: &Outcome) -> Result<()> {
    match outcome {
        Outcome::Done => {
            sqlx::query("UPDATE outbox_jobs SET status = $2, locked_at = NULL, last_error = NULL, updated_at = now() WHERE id = $1")
                .bind(job.id)
                .bind(OutboxStatus::Done.as_str())
                .execute(db)
                .await?;
        }
        Outcome::Retry(err) if job.attempts < job.max_attempts => {
            let delay = backoff(job.attempts);
            sqlx::query(
                "UPDATE outbox_jobs SET status = $2, locked_at = NULL, last_error = $3,
                        run_after = now() + make_interval(secs => $4), updated_at = now()
                  WHERE id = $1",
            )
            .bind(job.id)
            .bind(OutboxStatus::Pending.as_str())
            .bind(err)
            .bind(delay.as_secs_f64())
            .execute(db)
            .await?;
        }
        Outcome::Retry(err) | Outcome::Dead(err) => {
            sqlx::query("UPDATE outbox_jobs SET status = $2, locked_at = NULL, last_error = $3, updated_at = now() WHERE id = $1")
                .bind(job.id)
                .bind(OutboxStatus::Dead.as_str())
                .bind(err)
                .execute(db)
                .await?;
        }
    }
    Ok(())
}

/// Exponential backoff: 2^attempt seconds, capped at one hour.
pub fn backoff(attempt: i32) -> Duration {
    let exp = attempt.clamp(0, 12) as u32;
    Duration::from_secs((1u64 << exp).min(3600))
}

/// What job handlers need: the database (owner role), the push sender and
/// object storage.
#[derive(Clone)]
pub struct Ctx {
    pub db: PgPool,
    pub push: Arc<dyn PushSender>,
    pub objects: Arc<dyn ObjectWriter>,
}

/// Routes a job to its handler.
pub async fn handle(ctx: &Ctx, job: &Job) -> Outcome {
    match job.kind.as_str() {
        job_kind::NOOP => Outcome::Done,
        job_kind::PUSH_NOTIFY => push::deliver(&ctx.db, ctx.push.as_ref(), &job.payload).await,
        job_kind::REPORT_CARD_RENDER => {
            report_card::render(&ctx.db, ctx.objects.as_ref(), &job.payload).await
        }
        other => Outcome::Dead(format!("no handler for job kind `{other}`")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_exponentially_and_caps() {
        assert_eq!(backoff(1), Duration::from_secs(2));
        assert_eq!(backoff(3), Duration::from_secs(8));
        assert_eq!(backoff(30), Duration::from_secs(3600));
        assert_eq!(backoff(-5), Duration::from_secs(1));
    }
}
