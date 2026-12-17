//! Attachment uploads and downloads through presigned object-storage URLs.
//!
//! `POST /v1/uploads` validates the file (purpose, role, type, size, name),
//! records an unattached `attachments` row and returns a presigned `PUT`.
//! The client uploads straight to the store, then passes the attachment id
//! when it creates an assignment or submits. `GET /v1/attachments/{id}/download`
//! returns a presigned `GET` if the caller may see the file.

use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use chrono::{DateTime, Utc};
use domain::{AttachmentPurpose, SchoolRole};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::assignments::access;
use crate::auth::extract::SchoolUser;
use crate::db;
use crate::error::{ApiError, ApiJson, Problem};
use crate::routes::school::current_roles;
use crate::state::AppState;
use crate::storage::{self, PresignedRequest};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/uploads", post(create_upload))
        .route("/attachments/{id}/download", get(download))
}

/// A stored file (metadata only).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Attachment {
    pub id: Uuid,
    pub purpose: AttachmentPurpose,
    pub filename: String,
    pub content_type: String,
    pub size_bytes: i64,
    pub created_at: DateTime<Utc>,
}

/// An `attachments` row as selected by [`ATTACHMENT_COLUMNS`].
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AttachmentRow {
    pub id: Uuid,
    pub purpose: String,
    pub filename: String,
    pub content_type: String,
    pub size_bytes: i64,
    pub created_at: DateTime<Utc>,
}

impl AttachmentRow {
    pub fn into_attachment(self) -> Result<Attachment, ApiError> {
        Ok(Attachment {
            id: self.id,
            purpose: self
                .purpose
                .parse()
                .map_err(|e: domain::UnknownValue| ApiError::Internal(e.into()))?,
            filename: self.filename,
            content_type: self.content_type,
            size_bytes: self.size_bytes,
            created_at: self.created_at,
        })
    }
}

/// Columns selecting an [`AttachmentRow`] from table alias `f`.
pub const ATTACHMENT_COLUMNS: &str =
    "f.id, f.purpose, f.filename, f.content_type, f.size_bytes, f.created_at";

#[derive(Debug, Deserialize, ToSchema)]
pub struct UploadRequest {
    /// `assignment` (teachers, school admins), `submission` (students) or
    /// `leave_request` (students, parents).
    pub purpose: AttachmentPurpose,
    /// Display name; path components are dropped.
    pub filename: String,
    /// One of the allowed types (PDF, JPEG, PNG, WebP, HEIC, DOCX, XLSX,
    /// PPTX, plain text, ZIP).
    pub content_type: String,
    /// Exact size of the upload in bytes (1 – `UPLOAD_MAX_BYTES`).
    pub size_bytes: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct UploadTicket {
    /// Not attached yet; reference its id when creating an assignment or
    /// submitting.
    pub attachment: Attachment,
    /// Send the file bytes with this request (method, URL and headers as
    /// given) before it expires.
    pub upload: PresignedRequest,
}

/// Validates a file and returns a presigned upload URL for it.
#[utoipa::path(post, path = "/v1/uploads", tag = "files",
    security(("bearer" = [])),
    request_body = UploadRequest,
    responses(
        (status = 201, description = "Attachment recorded; upload the bytes with `upload`", body = UploadTicket),
        (status = 400, description = "unsupported-file-type | file-too-large | invalid-filename | bad-request", body = Problem),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 503, description = "storage-not-configured", body = Problem),
    ))]
pub async fn create_upload(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiJson(req): ApiJson<UploadRequest>,
) -> Result<(StatusCode, Json<UploadTicket>), ApiError> {
    let filename =
        storage::clean_filename(&req.filename).ok_or(ApiError::Rejected("invalid-filename"))?;
    let content_type = storage::allowed_content_type(&req.content_type)
        .ok_or(ApiError::Rejected("unsupported-file-type"))?;
    let size = u64::try_from(req.size_bytes)
        .ok()
        .filter(|s| *s > 0)
        .ok_or_else(|| ApiError::BadRequest("size_bytes must be positive".into()))?;
    if size > state.config.upload_max_bytes {
        return Err(ApiError::Rejected("file-too-large"));
    }

    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = current_roles(&mut tx).await?;
    let allowed = match req.purpose {
        AttachmentPurpose::Assignment => {
            roles.contains(&SchoolRole::SchoolAdmin) || roles.contains(&SchoolRole::Teacher)
        }
        AttachmentPurpose::Submission => roles.contains(&SchoolRole::Student),
        AttachmentPurpose::LeaveRequest => {
            roles.contains(&SchoolRole::Student) || roles.contains(&SchoolRole::Parent)
        }
    };
    if !allowed {
        return Err(ApiError::Forbidden("insufficient-role"));
    }

    // The key holds no user input: school, purpose and a fresh id.
    let id = Uuid::now_v7();
    let key = format!("{}/{}/{}", user.school_id, req.purpose.as_str(), id);
    let now = Utc::now();
    let upload =
        state
            .storage
            .presign_put(&key, content_type, size, state.config.upload_url_ttl, now)?;

    let attachment: AttachmentRow = sqlx::query_as(
        "INSERT INTO attachments AS f (id, school_id, uploaded_by, purpose, object_key, filename, content_type,
                size_bytes, created_at, updated_at)
         VALUES ($1, app_current_school(), app_current_user(), $2, $3, $4, $5, $6, now(), now())
         RETURNING f.id, f.purpose, f.filename, f.content_type, f.size_bytes, f.created_at",
    )
    .bind(id)
    .bind(req.purpose.as_str())
    .bind(&key)
    .bind(&filename)
    .bind(content_type)
    .bind(req.size_bytes)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(UploadTicket {
            attachment: attachment.into_attachment()?,
            upload,
        }),
    ))
}

/// A presigned download URL for an attachment the caller may see: their own
/// upload, a file of an assignment they can see, a submission file they
/// own or may review, or a file of a leave request they can see.
#[utoipa::path(get, path = "/v1/attachments/{id}/download", tag = "files",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Attachment id")),
    responses(
        (status = 200, description = "Presigned GET request", body = PresignedRequest),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
        (status = 404, description = "Attachment not found or not visible", body = Problem),
        (status = 503, description = "storage-not-configured", body = Problem),
    ))]
pub async fn download(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<Json<PresignedRequest>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let file: access::FileRow = sqlx::query_as(
        "SELECT id, uploaded_by, assignment_id, submission_id, leave_request_id, object_key, filename
         FROM attachments WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ApiError::NotFound)?;
    if !access::can_download(&mut tx, user.user_id, &file).await? {
        return Err(ApiError::NotFound);
    }
    tx.commit().await?;
    Ok(Json(state.storage.presign_get(
        &file.object_key,
        &file.filename,
        state.config.upload_url_ttl,
        Utc::now(),
    )?))
}
