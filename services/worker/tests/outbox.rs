//! Integration tests against a real Postgres. Run only when TEST_DATABASE_URL is set.
//! Each test uses its own schema containing a copy of the outbox table
//! (the real table is created by the Laravel migrations in apps/admin).

use sqlx::postgres::PgPoolOptions;
use sqlx::{Executor, PgPool};
use std::sync::Arc;

use worker::outbox::{self, Ctx, Outcome};
use worker::push::LogSender;

async fn isolated_pool() -> Option<PgPool> {
    let url = std::env::var("TEST_DATABASE_URL").ok()?;
    let schema = format!("worker_test_{}", uuid::Uuid::new_v4().simple());
    let setup = format!(
        "CREATE SCHEMA {schema};
         CREATE TABLE {schema}.outbox_jobs (
             id uuid PRIMARY KEY DEFAULT uuidv7(),
             school_id uuid,
             kind varchar(64) NOT NULL,
             payload jsonb NOT NULL DEFAULT '{{}}',
             status varchar(16) NOT NULL DEFAULT 'pending',
             attempts integer NOT NULL DEFAULT 0,
             max_attempts integer NOT NULL DEFAULT 10,
             run_after timestamptz NOT NULL DEFAULT now(),
             locked_at timestamptz,
             last_error text,
             created_at timestamptz, updated_at timestamptz
         );"
    );
    let admin = PgPool::connect(&url).await.expect("connect");
    admin
        .execute(sqlx::raw_sql(sqlx::AssertSqlSafe(setup)))
        .await
        .expect("setup schema");
    admin.close().await;

    let search_path = format!("SET search_path TO {schema}");
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .after_connect(move |conn, _| {
            let sql = search_path.clone();
            Box::pin(async move {
                conn.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(sql)))
                    .await?;
                Ok(())
            })
        })
        .connect(&url)
        .await
        .expect("connect isolated");
    Some(pool)
}

fn ctx(db: &PgPool) -> Ctx {
    Ctx {
        db: db.clone(),
        push: Arc::new(LogSender),
        objects: Arc::new(worker::storage::DisabledWriter),
    }
}

#[tokio::test]
async fn claims_due_jobs_once_and_marks_them_done() {
    let Some(db) = isolated_pool().await else {
        eprintln!("skipped: TEST_DATABASE_URL not set");
        return;
    };
    sqlx::query("INSERT INTO outbox_jobs (kind) VALUES ('noop'), ('noop')")
        .execute(&db)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO outbox_jobs (kind, run_after) VALUES ('noop', now() + interval '1 hour')",
    )
    .execute(&db)
    .await
    .unwrap();

    let jobs = outbox::claim(&db, 10).await.unwrap();
    assert_eq!(jobs.len(), 2, "future jobs must not be claimed");
    assert!(
        outbox::claim(&db, 10).await.unwrap().is_empty(),
        "claimed jobs are locked"
    );

    for job in &jobs {
        let outcome = outbox::handle(&ctx(&db), job).await;
        assert_eq!(outcome, Outcome::Done);
        outbox::finish(&db, job, &outcome).await.unwrap();
    }
    let done: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox_jobs WHERE status = 'done'")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(done, 2);
}

#[tokio::test]
async fn unknown_kinds_go_dead_and_retries_back_off() {
    let Some(db) = isolated_pool().await else {
        eprintln!("skipped: TEST_DATABASE_URL not set");
        return;
    };
    sqlx::query("INSERT INTO outbox_jobs (kind) VALUES ('mystery'), ('flaky')")
        .execute(&db)
        .await
        .unwrap();
    let jobs = outbox::claim(&db, 10).await.unwrap();
    for job in &jobs {
        let outcome = if job.kind == "flaky" {
            Outcome::Retry("temporary".into())
        } else {
            outbox::handle(&ctx(&db), job).await
        };
        outbox::finish(&db, job, &outcome).await.unwrap();
    }
    let rows: Vec<(String, String, bool)> =
        sqlx::query_as("SELECT kind, status, run_after > now() FROM outbox_jobs ORDER BY kind")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(
        rows,
        vec![
            ("flaky".into(), "pending".into(), true),
            ("mystery".into(), "dead".into(), false),
        ]
    );
}
