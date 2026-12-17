use std::time::Duration;

use anyhow::{Context, Result};
use sqlx::PgPool;
use sqlx::postgres::{PgListener, PgPoolOptions};
use tracing_subscriber::EnvFilter;
use worker::outbox;

struct Config {
    database_url: String,
    batch_size: i64,
    poll_interval: Duration,
    stale_after: Duration,
}

impl Config {
    fn from_env() -> Result<Self> {
        let num = |key: &str, default: u64| -> Result<u64> {
            std::env::var(key)
                .unwrap_or_else(|_| default.to_string())
                .parse()
                .with_context(|| format!("{key} must be a number"))
        };
        Ok(Self {
            database_url: std::env::var("DATABASE_URL").context("DATABASE_URL is required")?,
            batch_size: num("WORKER_BATCH_SIZE", 20)? as i64,
            poll_interval: Duration::from_secs(num("WORKER_POLL_SECS", 5)?),
            stale_after: Duration::from_secs(num("WORKER_STALE_SECS", 600)?),
        })
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,worker=debug".into()),
        )
        .init();

    let config = Config::from_env()?;
    let db = PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(5))
        .connect_lazy(&config.database_url)
        .context("invalid DATABASE_URL")?;

    tracing::info!("edutracer worker started");
    tokio::select! {
        res = run(&db, &config) => res?,
        () = shutdown_signal() => tracing::info!("shutdown signal received"),
    }
    db.close().await;
    tracing::info!("edutracer worker stopped");
    Ok(())
}

/// Main loop: wake on NOTIFY or every poll interval, drain due jobs.
/// Database errors are logged and retried; the loop never exits on its own.
async fn run(db: &PgPool, config: &Config) -> Result<()> {
    let mut listener: Option<PgListener> = None;
    loop {
        if listener.is_none() {
            listener = connect_listener(db).await;
        }

        match outbox::reclaim_stale(db, config.stale_after).await {
            Ok(n) if n > 0 => tracing::warn!(count = n, "reclaimed stale jobs"),
            Ok(_) => {}
            Err(err) => tracing::warn!(error = %err, "reclaim failed"),
        }
        drain(db, config.batch_size).await;

        // Sleep until a NOTIFY arrives or the poll interval passes.
        if let Some(l) = listener.as_mut() {
            if let Ok(Err(err)) = tokio::time::timeout(config.poll_interval, l.recv()).await {
                tracing::warn!(error = %err, "listener lost; reconnecting");
                listener = None;
            }
        } else {
            tokio::time::sleep(config.poll_interval).await;
        }
    }
}

async fn connect_listener(db: &PgPool) -> Option<PgListener> {
    let mut l = match PgListener::connect_with(db).await {
        Ok(l) => l,
        Err(err) => {
            tracing::warn!(error = %err, "cannot connect listener; polling only");
            return None;
        }
    };
    match l.listen(domain::OUTBOX_CHANNEL).await {
        Ok(()) => Some(l),
        Err(err) => {
            tracing::warn!(error = %err, "LISTEN failed; polling only");
            None
        }
    }
}

async fn drain(db: &PgPool, batch_size: i64) {
    loop {
        let jobs = match outbox::claim(db, batch_size).await {
            Ok(jobs) => jobs,
            Err(err) => {
                tracing::warn!(error = %err, "claim failed");
                return;
            }
        };
        if jobs.is_empty() {
            return;
        }
        for job in &jobs {
            let outcome = outbox::handle(job).await;
            tracing::info!(job_id = %job.id, kind = %job.kind, attempt = job.attempts, ?outcome, "job handled");
            if let Err(err) = outbox::finish(db, job, &outcome).await {
                tracing::error!(job_id = %job.id, error = %err, "cannot persist job outcome");
            }
        }
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c().await.ok();
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
