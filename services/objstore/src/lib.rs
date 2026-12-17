//! S3-compatible object storage shared by the API and the worker
//! (design §5.6).
//!
//! File bytes never pass through the API: it validates type and size, stores
//! the metadata and the object key, and hands out short-lived presigned URLs
//! for the client to upload (`PUT`) or download (`GET`) directly. The worker
//! presigns its own uploads (report card PDFs) the same way.
//! [`ObjectStore`] hides the provider; [`s3::S3Presigner`] works with any
//! S3-compatible store, [`DisabledStore`] is used when no store is configured.

pub mod s3;

use std::collections::BTreeMap;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Serialize;

pub use s3::{S3Config, S3Presigner};

/// An HTTP request the client sends straight to the object store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct PresignedRequest {
    /// `PUT` (upload) or `GET` (download).
    pub method: String,
    pub url: String,
    /// Headers the request must carry with exactly these values (they are
    /// signed). Never send the API's `Authorization` header to the store.
    pub headers: BTreeMap<String, String>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum StorageError {
    #[error("object storage is not configured")]
    NotConfigured,
}

/// Issues presigned URLs for objects of one bucket.
pub trait ObjectStore: Send + Sync + 'static {
    /// Upload of exactly `size` bytes of `content_type` to `key`.
    fn presign_put(
        &self,
        key: &str,
        content_type: &str,
        size: u64,
        ttl: Duration,
        now: DateTime<Utc>,
    ) -> Result<PresignedRequest, StorageError>;

    /// Download of `key`, saved by browsers as `filename`.
    fn presign_get(
        &self,
        key: &str,
        filename: &str,
        ttl: Duration,
        now: DateTime<Utc>,
    ) -> Result<PresignedRequest, StorageError>;
}

/// Used when `S3_ENDPOINT` is not set: every presign fails, so file
/// endpoints answer `503 storage-not-configured` and the rest of the API
/// works.
#[derive(Debug, Clone, Copy, Default)]
pub struct DisabledStore;

impl ObjectStore for DisabledStore {
    fn presign_put(
        &self,
        _: &str,
        _: &str,
        _: u64,
        _: Duration,
        _: DateTime<Utc>,
    ) -> Result<PresignedRequest, StorageError> {
        Err(StorageError::NotConfigured)
    }

    fn presign_get(
        &self,
        _: &str,
        _: &str,
        _: Duration,
        _: DateTime<Utc>,
    ) -> Result<PresignedRequest, StorageError> {
        Err(StorageError::NotConfigured)
    }
}

/// Content types accepted for attachments (documents, images, archives).
pub const ALLOWED_CONTENT_TYPES: &[&str] = &[
    "application/pdf",
    "image/jpeg",
    "image/png",
    "image/webp",
    "image/heic",
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    "text/plain",
    "application/zip",
];

/// The allowed content type `raw` names (case-insensitive, parameters
/// dropped), or `None`.
pub fn allowed_content_type(raw: &str) -> Option<&'static str> {
    let base = raw
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    ALLOWED_CONTENT_TYPES.iter().copied().find(|t| *t == base)
}

/// Longest stored file name in characters.
pub const MAX_FILENAME_CHARS: usize = 255;

/// A display file name: the last path component, control characters
/// removed, trimmed, at most [`MAX_FILENAME_CHARS`]. `None` when nothing
/// usable is left (empty, `.`/`..`).
pub fn clean_filename(raw: &str) -> Option<String> {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = last
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_FILENAME_CHARS)
        .collect();
    let cleaned = cleaned.trim().to_owned();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        None
    } else {
        Some(cleaned)
    }
}

/// `attachment` disposition keeping the original (UTF-8) name, with an ASCII
/// fallback for old clients (RFC 6266 / RFC 5987).
pub fn content_disposition(filename: &str) -> String {
    let ascii: String = filename
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && c != '"' && c != '\\' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!(
        "attachment; filename=\"{ascii}\"; filename*=UTF-8''{}",
        s3::uri_encode(filename, true)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_allowlisted_content_types() {
        assert_eq!(
            allowed_content_type("Application/PDF; charset=binary"),
            Some("application/pdf")
        );
        assert_eq!(allowed_content_type("image/png"), Some("image/png"));
        for bad in ["text/html", "image/svg+xml", "application/x-msdownload", ""] {
            assert_eq!(allowed_content_type(bad), None, "{bad}");
        }
    }

    #[test]
    fn cleans_file_names() {
        assert_eq!(clean_filename("tugas.pdf").as_deref(), Some("tugas.pdf"));
        assert_eq!(
            clean_filename("../../etc/passwd").as_deref(),
            Some("passwd")
        );
        assert_eq!(
            clean_filename("C:\\Users\\sari\\Esai Akhir.docx").as_deref(),
            Some("Esai Akhir.docx")
        );
        assert_eq!(
            clean_filename("  a\u{0}b\nc.txt ").as_deref(),
            Some("abc.txt")
        );
        assert_eq!(clean_filename("dir/"), None);
        assert_eq!(clean_filename(".."), None);
        assert_eq!(clean_filename("   "), None);
        assert_eq!(
            clean_filename(&"é".repeat(300)).map(|s| s.chars().count()),
            Some(MAX_FILENAME_CHARS)
        );
    }

    #[test]
    fn disposition_keeps_utf8_name_and_escapes_quotes() {
        assert_eq!(
            content_disposition("Laporan \"Akhir\" é.pdf"),
            "attachment; filename=\"Laporan _Akhir_ _.pdf\"; filename*=UTF-8''Laporan%20%22Akhir%22%20%C3%A9.pdf"
        );
    }

    #[test]
    fn disabled_store_refuses() {
        let now = Utc::now();
        let ttl = Duration::from_secs(60);
        assert_eq!(
            DisabledStore.presign_put("k", "image/png", 1, ttl, now),
            Err(StorageError::NotConfigured)
        );
        assert_eq!(
            DisabledStore.presign_get("k", "a", ttl, now),
            Err(StorageError::NotConfigured)
        );
    }
}
