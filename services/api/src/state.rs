use std::sync::Arc;

use sqlx::PgPool;

use crate::auth::jwt::JwtKeys;
use crate::config::Config;
use crate::realtime::Realtime;

/// Shared application state, cheap to clone.
#[derive(Clone)]
pub struct AppState {
    /// Pool connected as the restricted API role (member of `app_api`): RLS applies.
    pub db: PgPool,
    pub redis: redis::Client,
    pub realtime: Realtime,
    pub jwt: Arc<JwtKeys>,
    pub config: Arc<Config>,
}

impl AppState {
    /// Builds state from config; the database pool is lazy so the process starts
    /// even while Postgres is booting (`/ready` reports the real state).
    pub fn from_config(config: Config) -> anyhow::Result<Self> {
        use anyhow::Context;
        let db = sqlx::postgres::PgPoolOptions::new()
            .max_connections(config.db_max_connections)
            .acquire_timeout(std::time::Duration::from_secs(5))
            .connect_lazy(&config.database_url)
            .context("invalid DATABASE_URL")?;
        let redis = redis::Client::open(config.redis_url.as_str()).context("invalid REDIS_URL")?;
        let jwt = JwtKeys::from_pem(&config.jwt_private_key_pem, &config.jwt_public_key_pem)?;
        Ok(Self {
            db,
            realtime: Realtime::new(redis.clone()),
            redis,
            jwt: Arc::new(jwt),
            config: Arc::new(config),
        })
    }
}
