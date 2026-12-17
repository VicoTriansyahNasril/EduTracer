//! Tenant-scoped database access.
//!
//! Every query that touches tenant data runs inside a transaction opened by
//! [`scoped`], which sets `app.user_id` / `app.school_id` for that transaction
//! only (`set_config(..., true)` = `SET LOCAL`). PostgreSQL Row-Level Security
//! policies on the `app_api` role read these settings, so a pooled connection
//! can never carry one request's tenant into another.

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

pub type Tx = Transaction<'static, Postgres>;

pub async fn scoped(
    pool: &PgPool,
    user: Option<Uuid>,
    school: Option<Uuid>,
) -> Result<Tx, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "SELECT set_config('app.user_id', $1, true), set_config('app.school_id', $2, true)",
    )
    .bind(user.map(|u| u.to_string()).unwrap_or_default())
    .bind(school.map(|s| s.to_string()).unwrap_or_default())
    .execute(&mut *tx)
    .await?;
    Ok(tx)
}
