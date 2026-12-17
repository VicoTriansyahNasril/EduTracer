use std::net::SocketAddr;
use std::time::Duration;

use anyhow::{Context, Result};

use crate::storage::S3Config;

/// Runtime configuration, read from environment variables only.
#[derive(Debug, Clone)]
pub struct Config {
    pub addr: SocketAddr,
    pub database_url: String,
    pub redis_url: String,
    pub db_max_connections: u32,
    pub request_timeout: Duration,
    /// ES256 private key (PKCS#8 PEM); `\n` escapes allowed.
    pub jwt_private_key_pem: String,
    /// ES256 public key (PEM); `\n` escapes allowed.
    pub jwt_public_key_pem: String,
    pub access_ttl: Duration,
    pub refresh_ttl: Duration,
    /// Trusted reverse proxies in front of the API (0 = use the socket address).
    pub proxy_hops: usize,
    pub login_max_failures: u32,
    pub login_window: Duration,
    /// QR scans later than the slot start (or the opening time) plus this are `late`.
    pub attendance_late_minutes: i32,
    /// S3-compatible object storage; `None` (no `S3_ENDPOINT`) disables uploads.
    pub storage: Option<S3Config>,
    /// Largest accepted attachment in bytes.
    pub upload_max_bytes: u64,
    /// Validity of presigned upload/download URLs.
    pub upload_url_ttl: Duration,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        Ok(Self {
            addr: env_or("API_ADDR", "0.0.0.0:8100")
                .parse()
                .context("API_ADDR must be host:port")?,
            database_url: required("DATABASE_URL")?,
            redis_url: required("REDIS_URL")?,
            db_max_connections: num("DB_MAX_CONNECTIONS", 20)?,
            request_timeout: Duration::from_secs(num("REQUEST_TIMEOUT_SECS", 15)?),
            jwt_private_key_pem: required("JWT_PRIVATE_KEY")?,
            jwt_public_key_pem: required("JWT_PUBLIC_KEY")?,
            access_ttl: Duration::from_secs(num("ACCESS_TOKEN_TTL_SECS", 900)?),
            refresh_ttl: Duration::from_secs(num::<u64>("REFRESH_TOKEN_TTL_DAYS", 30)? * 86_400),
            proxy_hops: num("PROXY_HOPS", 0)?,
            login_max_failures: num("LOGIN_MAX_FAILURES", 5)?,
            login_window: Duration::from_secs(num("LOGIN_WINDOW_SECS", 900)?),
            attendance_late_minutes: num("ATTENDANCE_LATE_MINUTES", 15)?,
            storage: storage_from_env()?,
            upload_max_bytes: num("UPLOAD_MAX_BYTES", DEFAULT_UPLOAD_MAX_BYTES)?,
            upload_url_ttl: Duration::from_secs(num("UPLOAD_URL_TTL_SECS", 900)?),
        })
    }

    /// Defaults for everything except connections and keys (used by tests and tools).
    pub fn with_defaults(
        database_url: String,
        redis_url: String,
        jwt_private_key_pem: String,
        jwt_public_key_pem: String,
    ) -> Self {
        Self {
            addr: "127.0.0.1:0".parse().expect("valid address"),
            database_url,
            redis_url,
            db_max_connections: 5,
            request_timeout: Duration::from_secs(15),
            jwt_private_key_pem,
            jwt_public_key_pem,
            access_ttl: Duration::from_secs(900),
            refresh_ttl: Duration::from_secs(30 * 86_400),
            proxy_hops: 0,
            login_max_failures: 5,
            login_window: Duration::from_secs(900),
            attendance_late_minutes: 15,
            storage: None,
            upload_max_bytes: DEFAULT_UPLOAD_MAX_BYTES,
            upload_url_ttl: Duration::from_secs(900),
        }
    }
}

/// 20 MiB.
pub const DEFAULT_UPLOAD_MAX_BYTES: u64 = 20 * 1024 * 1024;

/// `S3_ENDPOINT` switches storage on; the bucket, region and keys are then
/// required (region defaults to `us-east-1`, bucket to `edutracer`).
fn storage_from_env() -> Result<Option<S3Config>> {
    let Some(endpoint) = std::env::var("S3_ENDPOINT")
        .ok()
        .filter(|v| !v.trim().is_empty())
    else {
        return Ok(None);
    };
    Ok(Some(S3Config {
        endpoint,
        region: env_or("S3_REGION", "us-east-1"),
        bucket: env_or("S3_BUCKET", "edutracer"),
        access_key: required("S3_ACCESS_KEY")?,
        secret_key: required("S3_SECRET_KEY")?,
    }))
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_owned())
}

fn required(key: &str) -> Result<String> {
    std::env::var(key)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .with_context(|| format!("{key} is required"))
}

fn num<T: std::str::FromStr>(key: &str, default: T) -> Result<T> {
    match std::env::var(key) {
        Ok(v) if !v.trim().is_empty() => v
            .trim()
            .parse()
            .map_err(|_| anyhow::anyhow!("{key} must be a number")),
        _ => Ok(default),
    }
}
