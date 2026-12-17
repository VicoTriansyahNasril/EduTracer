//! The signed-in user's notification history in the selected school, and
//! push device registration. RLS limits `user_notifications` to the user's
//! own rows in the current school and `device_tokens` to the user's own.

use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use chrono::{DateTime, Utc};
use domain::DevicePlatform;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::auth::extract::{AuthUser, SchoolUser};
use crate::db;
use crate::error::{ApiError, ApiJson, ApiQuery, Problem};
use crate::notifications::Notification;
use crate::routes::school::current_roles;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/notifications", get(list))
        .route("/notifications/read-all", post(read_all))
        .route("/notifications/{id}/read", post(read_one))
        .route("/devices", post(register_device))
        .route("/devices/unregister", post(unregister_device))
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct NotificationsQuery {
    /// Only unread notifications.
    pub unread: Option<bool>,
    /// Page size (1–100, default 50).
    pub limit: Option<i64>,
    /// `next_cursor` from the previous page.
    pub cursor: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NotificationPage {
    pub items: Vec<Notification>,
    pub next_cursor: Option<Uuid>,
    /// Unread notifications in this school (all pages).
    pub unread_count: i64,
}

/// The caller's notifications in the selected school, newest first.
#[utoipa::path(get, path = "/v1/notifications", tag = "notifications",
    security(("bearer" = [])),
    params(NotificationsQuery),
    responses(
        (status = 200, description = "One page of notifications", body = NotificationPage),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
    ))]
pub async fn list(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiQuery(query): ApiQuery<NotificationsQuery>,
) -> Result<Json<NotificationPage>, ApiError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    current_roles(&mut tx).await?;

    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        kind: String,
        title: String,
        body: String,
        data: serde_json::Value,
        read_at: Option<DateTime<Utc>>,
        created_at: DateTime<Utc>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, kind, title, body, data, read_at, created_at FROM user_notifications
         WHERE user_id = app_current_user() AND school_id = app_current_school()
           AND (NOT $1 OR read_at IS NULL)
           AND ($2::uuid IS NULL OR id < $2)
         ORDER BY id DESC
         LIMIT $3",
    )
    .bind(query.unread.unwrap_or(false))
    .bind(query.cursor)
    .bind(limit + 1)
    .fetch_all(&mut *tx)
    .await?;
    let unread_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM user_notifications
         WHERE user_id = app_current_user() AND school_id = app_current_school() AND read_at IS NULL",
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    let has_more = rows.len() as i64 > limit;
    let items: Vec<Notification> = rows
        .into_iter()
        .take(limit as usize)
        .map(|r| Notification {
            id: r.id,
            kind: r.kind,
            title: r.title,
            body: r.body,
            data: r.data,
            read_at: r.read_at,
            created_at: r.created_at,
        })
        .collect();
    let next_cursor = if has_more {
        items.last().map(|n| n.id)
    } else {
        None
    };
    Ok(Json(NotificationPage {
        items,
        next_cursor,
        unread_count,
    }))
}

/// Marks one notification read (idempotent).
#[utoipa::path(post, path = "/v1/notifications/{id}/read", tag = "notifications",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Notification id")),
    responses(
        (status = 204, description = "Marked read"),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
        (status = 404, description = "Not one of the caller's notifications", body = Problem),
    ))]
pub async fn read_one(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    current_roles(&mut tx).await?;
    let found: Option<Uuid> = sqlx::query_scalar(
        "UPDATE user_notifications SET read_at = coalesce(read_at, now())
         WHERE id = $1 AND user_id = app_current_user() AND school_id = app_current_school()
         RETURNING id",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    found
        .map(|_| StatusCode::NO_CONTENT)
        .ok_or(ApiError::NotFound)
}

/// Marks every notification of the caller in this school read.
#[utoipa::path(post, path = "/v1/notifications/read-all", tag = "notifications",
    security(("bearer" = [])),
    responses(
        (status = 204, description = "All marked read"),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
    ))]
pub async fn read_all(
    State(state): State<AppState>,
    user: SchoolUser,
) -> Result<StatusCode, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    current_roles(&mut tx).await?;
    sqlx::query(
        "UPDATE user_notifications SET read_at = now()
         WHERE user_id = app_current_user() AND school_id = app_current_school() AND read_at IS NULL",
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DeviceRequest {
    /// FCM registration token (1–4096 characters).
    pub token: String,
    pub platform: DevicePlatform,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UnregisterDeviceRequest {
    pub token: String,
}

fn valid_token(token: &str) -> Result<&str, ApiError> {
    let token = token.trim();
    if token.is_empty() || token.len() > 4096 {
        return Err(ApiError::BadRequest(
            "token must be 1 to 4096 characters".into(),
        ));
    }
    Ok(token)
}

/// Registers the device's push token for the signed-in user (a token used
/// by another account before is moved to this one). Pushes of every school
/// the user belongs to go to this device.
#[utoipa::path(post, path = "/v1/devices", tag = "notifications",
    security(("bearer" = [])),
    request_body = DeviceRequest,
    responses(
        (status = 204, description = "Registered"),
        (status = 400, description = "bad-request", body = Problem),
        (status = 401, description = "missing-token | invalid-token", body = Problem),
    ))]
pub async fn register_device(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(req): ApiJson<DeviceRequest>,
) -> Result<StatusCode, ApiError> {
    let token = valid_token(&req.token)?;
    let mut tx = db::scoped(&state.db, Some(user.user_id), user.school_id).await?;
    sqlx::query("SELECT register_device_token($1, $2)")
        .bind(token)
        .bind(req.platform.as_str())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Removes the device's push token (call before logging out).
#[utoipa::path(post, path = "/v1/devices/unregister", tag = "notifications",
    security(("bearer" = [])),
    request_body = UnregisterDeviceRequest,
    responses(
        (status = 204, description = "Removed (or was not registered to this user)"),
        (status = 400, description = "bad-request", body = Problem),
        (status = 401, description = "missing-token | invalid-token", body = Problem),
    ))]
pub async fn unregister_device(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(req): ApiJson<UnregisterDeviceRequest>,
) -> Result<StatusCode, ApiError> {
    let token = valid_token(&req.token)?;
    let mut tx = db::scoped(&state.db, Some(user.user_id), user.school_id).await?;
    sqlx::query("DELETE FROM device_tokens WHERE token = $1")
        .bind(token)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
