use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use sqlx::PgPool;
use sqlx::postgres::{PgListener, PgPoolOptions};
use tracing_subscriber::EnvFilter;
use worker::maintenance;
use worker::outbox::{self, Ctx};
use worker::push::{LogSender, PushSender};
use worker::storage::{DisabledWriter, ObjectWriter, S3Writer};

struct Config {
    database_url: String,
    batch_size: i64,
    poll_interval: Duration,
    stale_after: Duration,
    push: Arc<dyn PushSender>,
    objects: Arc<dyn ObjectWriter>,
    maintenance_every: Duration,
    maintenance: maintenance::Settings,
}

/// S3-compatible storage for report card PDFs; without settings rendering
/// jobs fail with a clear message (everything else works).
fn object_writer() -> Result<Arc<dyn ObjectWriter>> {
    match worker::storage::config_from_env()? {
        Some(config) => Ok(Arc::new(
            S3Writer::new(config).context("invalid S3 settings")?,
        )),
        None => {
            tracing::warn!("object storage not configured: report card PDFs cannot be stored");
            Ok(Arc::new(DisabledWriter))
        }
    }
}

/// `PUSH_PROVIDER=log` (default) or `fcm` (needs credentials; not implemented yet).
fn push_sender() -> Result<Arc<dyn PushSender>> {
    match std::env::var("PUSH_PROVIDER").as_deref().unwrap_or("log") {
        "log" | "" => Ok(Arc::new(LogSender)),
        "fcm" => anyhow::bail!(
            "PUSH_PROVIDER=fcm is not implemented yet: it needs FCM_PROJECT_ID and \
             GOOGLE_APPLICATION_CREDENTIALS (Firebase service account JSON); use PUSH_PROVIDER=log"
        ),
        other => anyhow::bail!("unknown PUSH_PROVIDER `{other}` (expected `log` or `fcm`)"),
    }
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
            maintenance_every: Duration::from_secs(num("WORKER_MAINTENANCE_SECS", 300)?),
            maintenance: {
                let days = |key: &str, default: u64| -> Result<Duration> {
                    Ok(Duration::from_secs(num(key, default)? * 86_400))
                };
                maintenance::Settings {
                    retention: maintenance::Retention {
                        unattached_uploads: Duration::from_secs(
                            num("UNATTACHED_UPLOAD_HOURS", 24)? * 3600,
                        ),
                        done_jobs: days("RETAIN_DONE_JOBS_DAYS", 14)?,
                        dead_jobs: days("RETAIN_DEAD_JOBS_DAYS", 60)?,
                        refresh_tokens: days("RETAIN_REFRESH_TOKENS_DAYS", 30)?,
                        read_notifications: days("RETAIN_READ_NOTIFICATIONS_DAYS", 180)?,
                    },
                    batch: num("MAINTENANCE_BATCH", 500)? as i64,
                    reminder_lead: Duration::from_secs(num("REMINDER_LEAD_HOURS", 24)? * 3600),
                }
            },
            push: push_sender()?,
            objects: object_writer()?,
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
    let ctx = Ctx {
        db: db.clone(),
        push: config.push.clone(),
        objects: config.objects.clone(),
    };
    tokio::select! {
        res = run(&ctx, &config) => res?,
        () = shutdown_signal() => tracing::info!("shutdown signal received"),
    }
    db.close().await;
    tracing::info!("edutracer worker stopped");
    Ok(())
}

/// Main loop: wake on NOTIFY or every poll interval, drain due jobs.
/// Database errors are logged and retried; the loop never exits on its own.
async fn run(ctx: &Ctx, config: &Config) -> Result<()> {
    let db = &ctx.db;
    let mut listener: Option<PgListener> = None;
    let mut last_maintenance: Option<std::time::Instant> = None;
    loop {
        if listener.is_none() {
            listener = connect_listener(db).await;
        }

        match outbox::reclaim_stale(db, config.stale_after).await {
            Ok(n) if n > 0 => tracing::warn!(count = n, "reclaimed stale jobs"),
            Ok(_) => {}
            Err(err) => tracing::warn!(error = %err, "reclaim failed"),
        }
        drain(ctx, config.batch_size).await;
        if last_maintenance.is_none_or(|t| t.elapsed() >= config.maintenance_every) {
            last_maintenance = Some(std::time::Instant::now());
            match maintenance::run(db, ctx.objects.as_ref(), &config.maintenance).await {
                Ok(Some(report)) => tracing::info!(?report, "maintenance done"),
                Ok(None) => tracing::debug!("maintenance running elsewhere"),
                Err(err) => tracing::warn!(error = %err, "maintenance failed"),
            }
        }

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

async fn drain(ctx: &Ctx, batch_size: i64) {
    let db = &ctx.db;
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
            let outcome = outbox::handle(ctx, job).await;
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
