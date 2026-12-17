//! Object uploads from the worker (report card PDFs), behind
//! [`ObjectWriter`].
//!
//! [`S3Writer`] presigns a PUT with the shared `objstore` SigV4 presigner
//! (signing content type and length) and sends it with `reqwest`; the S3
//! secret never leaves the presigner and is never logged. Without storage
//! settings the [`DisabledWriter`] fails permanently with a clear message.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::time::Duration;

use chrono::Utc;
use objstore::{ObjectStore, S3Config, S3Presigner};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WriteError {
    /// Worth retrying (timeouts, 5xx, 429).
    #[error("transient storage error: {0}")]
    Transient(String),
    /// Retrying will not help (not configured, 4xx).
    #[error("storage error: {0}")]
    Permanent(String),
}

pub type WriteFuture<'a> = Pin<Box<dyn Future<Output = Result<(), WriteError>> + Send + 'a>>;

/// Stores and removes objects (S3-compatible storage in production).
pub trait ObjectWriter: Send + Sync {
    fn put<'a>(&'a self, key: &'a str, content_type: &'a str, bytes: Vec<u8>) -> WriteFuture<'a>;

    /// Removes `key`; a missing object is not an error.
    fn delete<'a>(&'a self, key: &'a str) -> WriteFuture<'a>;
}

fn classify(status: reqwest::StatusCode) -> Result<(), WriteError> {
    if status.is_success() {
        Ok(())
    } else if status.is_server_error() || status.as_u16() == 429 {
        Err(WriteError::Transient(format!("store answered {status}")))
    } else {
        Err(WriteError::Permanent(format!("store answered {status}")))
    }
}

/// Used when no storage is configured.
#[derive(Debug, Default, Clone, Copy)]
pub struct DisabledWriter;

const NOT_CONFIGURED: &str = "object storage is not configured (set S3_ENDPOINT or \
     S3_INTERNAL_ENDPOINT, S3_ACCESS_KEY and S3_SECRET_KEY)";

impl ObjectWriter for DisabledWriter {
    fn put<'a>(&'a self, _: &'a str, _: &'a str, _: Vec<u8>) -> WriteFuture<'a> {
        Box::pin(async { Err(WriteError::Permanent(NOT_CONFIGURED.into())) })
    }

    fn delete<'a>(&'a self, _: &'a str) -> WriteFuture<'a> {
        Box::pin(async { Err(WriteError::Permanent(NOT_CONFIGURED.into())) })
    }
}

/// Uploads with presigned PUT requests.
pub struct S3Writer {
    presigner: S3Presigner,
    http: reqwest::Client,
}

impl S3Writer {
    pub fn new(config: S3Config) -> anyhow::Result<Self> {
        Ok(Self {
            presigner: S3Presigner::new(config)?,
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .connect_timeout(Duration::from_secs(5))
                .build()?,
        })
    }
}

impl ObjectWriter for S3Writer {
    fn put<'a>(&'a self, key: &'a str, content_type: &'a str, bytes: Vec<u8>) -> WriteFuture<'a> {
        Box::pin(async move {
            let req = self
                .presigner
                .presign_put(
                    key,
                    content_type,
                    bytes.len() as u64,
                    Duration::from_secs(300),
                    Utc::now(),
                )
                .map_err(|e| WriteError::Permanent(e.to_string()))?;
            let mut builder = self.http.put(&req.url);
            for (name, value) in &req.headers {
                builder = builder.header(name, value);
            }
            let res = builder
                .body(bytes)
                .send()
                .await
                .map_err(|e| WriteError::Transient(e.without_url().to_string()))?;
            classify(res.status())
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> WriteFuture<'a> {
        Box::pin(async move {
            let req = self
                .presigner
                .presign_delete(key, Duration::from_secs(300), Utc::now());
            let res = self
                .http
                .delete(&req.url)
                .send()
                .await
                .map_err(|e| WriteError::Transient(e.without_url().to_string()))?;
            if res.status() == reqwest::StatusCode::NOT_FOUND {
                return Ok(());
            }
            classify(res.status())
        })
    }
}

/// Keeps objects in memory; failures can be scripted. For tests.
#[derive(Debug, Default)]
pub struct MemoryWriter {
    pub objects: Mutex<HashMap<String, (String, Vec<u8>)>>,
    pub fail_with: Mutex<Option<WriteError>>,
    /// Keys passed to `delete`, in order.
    pub deleted: Mutex<Vec<String>>,
}

impl ObjectWriter for MemoryWriter {
    fn put<'a>(&'a self, key: &'a str, content_type: &'a str, bytes: Vec<u8>) -> WriteFuture<'a> {
        Box::pin(async move {
            if let Some(err) = self.fail_with.lock().expect("lock").clone() {
                return Err(err);
            }
            self.objects
                .lock()
                .expect("lock")
                .insert(key.to_owned(), (content_type.to_owned(), bytes));
            Ok(())
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> WriteFuture<'a> {
        Box::pin(async move {
            if let Some(err) = self.fail_with.lock().expect("lock").clone() {
                return Err(err);
            }
            self.objects.lock().expect("lock").remove(key);
            self.deleted.lock().expect("lock").push(key.to_owned());
            Ok(())
        })
    }
}

/// Storage settings from the environment: `S3_INTERNAL_ENDPOINT` (how the
/// worker reaches the store, e.g. `http://s3:9000` in compose) or
/// `S3_ENDPOINT`; then `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY`,
/// `S3_SECRET_KEY`. `None` without an endpoint.
pub fn config_from_env() -> anyhow::Result<Option<S3Config>> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let Some(endpoint) = var("S3_INTERNAL_ENDPOINT").or_else(|| var("S3_ENDPOINT")) else {
        return Ok(None);
    };
    Ok(Some(S3Config {
        endpoint,
        region: var("S3_REGION").unwrap_or_else(|| "us-east-1".into()),
        bucket: var("S3_BUCKET").unwrap_or_else(|| "edutracer".into()),
        access_key: var("S3_ACCESS_KEY")
            .ok_or_else(|| anyhow::anyhow!("S3_ACCESS_KEY is required with an S3 endpoint"))?,
        secret_key: var("S3_SECRET_KEY")
            .ok_or_else(|| anyhow::anyhow!("S3_SECRET_KEY is required with an S3 endpoint"))?,
    }))
}
