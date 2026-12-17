//! `push.notify` delivery against a real Postgres (TEST_DATABASE_URL), in an
//! isolated schema with a copy of `device_tokens` (the real table is created
//! by the Laravel migrations in apps/admin).

use std::sync::Arc;

use serde_json::json;
use sqlx::postgres::PgPoolOptions;
use sqlx::{Executor, PgPool};
use uuid::Uuid;
use worker::outbox::{self, Ctx, Job, Outcome};
use worker::push::{RecordingSender, SendOutcome};

async fn isolated_pool() -> Option<PgPool> {
    let url = std::env::var("TEST_DATABASE_URL").ok()?;
    let schema = format!("worker_push_{}", Uuid::new_v4().simple());
    let setup = format!(
        "CREATE SCHEMA {schema};
         CREATE TABLE {schema}.device_tokens (
             id uuid PRIMARY KEY DEFAULT uuidv7(),
             user_id uuid NOT NULL,
             token varchar(4096) NOT NULL UNIQUE,
             platform varchar(16) NOT NULL DEFAULT 'android'
         );"
    );
    let admin = PgPool::connect(&url).await.expect("connect");
    admin
        .execute(sqlx::raw_sql(sqlx::AssertSqlSafe(setup)))
        .await
        .expect("setup schema");
    admin.close().await;
    let search_path = format!("SET search_path TO {schema}");
    Some(
        PgPoolOptions::new()
            .max_connections(2)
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
            .expect("connect isolated"),
    )
}

async fn add_device(db: &PgPool, user: Uuid, token: &str) {
    sqlx::query("INSERT INTO device_tokens (user_id, token) VALUES ($1, $2)")
        .bind(user)
        .bind(token)
        .execute(db)
        .await
        .unwrap();
}

async fn tokens(db: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT token FROM device_tokens ORDER BY token")
        .fetch_all(db)
        .await
        .unwrap()
}

fn job(payload: serde_json::Value) -> Job {
    Job {
        id: Uuid::now_v7(),
        kind: "push.notify".into(),
        payload,
        attempts: 1,
        max_attempts: 10,
    }
}

fn payload(users: &[Uuid]) -> serde_json::Value {
    json!({
        "items": users.iter().map(|u| json!({
            "user_id": u,
            "title": "Presensi Matematika",
            "body": "Hadir · Senin, 14 Desember 2026 · Kelas X-1",
            "data": {"session_id": "s-1", "count": 2},
        })).collect::<Vec<_>>()
    })
}

async fn run(db: &PgPool, sender: Arc<RecordingSender>, payload: serde_json::Value) -> Outcome {
    let ctx = Ctx {
        db: db.clone(),
        push: sender,
        objects: Arc::new(worker::storage::DisabledWriter),
    };
    outbox::handle(&ctx, &job(payload)).await
}

#[tokio::test]
async fn sends_one_message_per_device() {
    let Some(db) = isolated_pool().await else {
        eprintln!("skipped: TEST_DATABASE_URL not set");
        return;
    };
    let (sari, tono, other) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    add_device(&db, sari, "sari-phone").await;
    add_device(&db, sari, "sari-tablet").await;
    add_device(&db, tono, "tono-phone").await;
    add_device(&db, other, "not-a-recipient").await;
    let sender = Arc::new(RecordingSender::default());

    assert_eq!(
        run(&db, sender.clone(), payload(&[sari, tono])).await,
        Outcome::Done
    );

    let sent = sender.sent();
    let mut to: Vec<&str> = sent.iter().map(|m| m.token.as_str()).collect();
    to.sort();
    assert_eq!(to, ["sari-phone", "sari-tablet", "tono-phone"]);
    assert_eq!(sent[0].title, "Presensi Matematika");
    assert_eq!(sent[0].data["session_id"], "s-1");
    assert_eq!(sent[0].data["count"], "2", "FCM data values are strings");
}

#[tokio::test]
async fn invalid_tokens_are_deleted() {
    let Some(db) = isolated_pool().await else {
        eprintln!("skipped: TEST_DATABASE_URL not set");
        return;
    };
    let sari = Uuid::now_v7();
    add_device(&db, sari, "stale").await;
    add_device(&db, sari, "fresh").await;
    let sender = Arc::new(RecordingSender::default());
    sender.script("stale", SendOutcome::InvalidToken);

    assert_eq!(run(&db, sender, payload(&[sari])).await, Outcome::Done);
    assert_eq!(tokens(&db).await, ["fresh"]);
}

#[tokio::test]
async fn retries_only_when_every_send_failed_transiently() {
    let Some(db) = isolated_pool().await else {
        eprintln!("skipped: TEST_DATABASE_URL not set");
        return;
    };
    let sari = Uuid::now_v7();
    add_device(&db, sari, "one").await;
    add_device(&db, sari, "two").await;

    let outage = Arc::new(RecordingSender::default());
    outage.script("one", SendOutcome::Transient("503".into()));
    outage.script("two", SendOutcome::Transient("503".into()));
    assert!(matches!(
        run(&db, outage, payload(&[sari])).await,
        Outcome::Retry(_)
    ));

    let partial = Arc::new(RecordingSender::default());
    partial.script("one", SendOutcome::Transient("timeout".into()));
    assert_eq!(run(&db, partial, payload(&[sari])).await, Outcome::Done);
    assert_eq!(
        tokens(&db).await,
        ["one", "two"],
        "transient failures keep tokens"
    );
}

#[tokio::test]
async fn no_devices_is_done_and_bad_payload_is_dead() {
    let Some(db) = isolated_pool().await else {
        eprintln!("skipped: TEST_DATABASE_URL not set");
        return;
    };
    let sender = Arc::new(RecordingSender::default());
    assert_eq!(
        run(&db, sender.clone(), payload(&[Uuid::now_v7()])).await,
        Outcome::Done
    );
    assert!(sender.sent().is_empty());
    assert!(matches!(
        run(&db, sender, json!({"user_ids": "nope"})).await,
        Outcome::Dead(_)
    ));
}
