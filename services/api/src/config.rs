use std::net::SocketAddr;
use std::time::Duration;

use anyhow::{Context, Result};

/// Runtime configuration, read from environment variables only.
#[derive(Debug, Clone)]
pub struct Config {
    pub addr: SocketAddr,
    pub database_url: String,
    pub redis_url: String,
    pub db_max_connections: u32,
    pub request_timeout: Duration,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        Ok(Self {
            addr: env_or("API_ADDR", "0.0.0.0:8100")
                .parse()
                .context("API_ADDR must be host:port")?,
            database_url: std::env::var("DATABASE_URL").context("DATABASE_URL is required")?,
            redis_url: std::env::var("REDIS_URL").context("REDIS_URL is required")?,
            db_max_connections: env_or("DB_MAX_CONNECTIONS", "20")
                .parse()
                .context("DB_MAX_CONNECTIONS must be a number")?,
            request_timeout: Duration::from_secs(
                env_or("REQUEST_TIMEOUT_SECS", "15")
                    .parse()
                    .context("REQUEST_TIMEOUT_SECS must be a number")?,
            ),
        })
    }
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_owned())
}
