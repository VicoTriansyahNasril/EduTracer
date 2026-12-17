//! In-app notification history (`user_notifications`).
//!
//! Rows are written in the same transaction as the change they describe.
//! `app_api` may insert rows for any user of the current school but only
//! reads its own, so ids and timestamps are generated here instead of using
//! `RETURNING` (which would require reading other users' rows).

use chrono::{DateTime, Utc};
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use domain::{PushItem, PushNotify, job_kind};
use serde_json::json;

use crate::db::Tx;
use crate::error::ApiError;
use crate::realtime::{Event, kind};

/// One entry of a user's notification history.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Notification {
    pub id: Uuid,
    /// E.g. `attendance.recorded`.
    pub kind: String,
    pub title: String,
    pub body: String,
    /// Kind-specific fields (e.g. `session_id`, `status`).
    #[schema(value_type = Object)]
    pub data: serde_json::Value,
    pub read_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// A notification to create for `user_id` in the current school.
#[derive(Debug, Clone)]
pub struct NewNotification {
    pub user_id: Uuid,
    pub kind: &'static str,
    pub title: String,
    pub body: String,
    pub data: serde_json::Map<String, serde_json::Value>,
}

/// Inserts the notifications; returns `(recipient, notification)` pairs.
pub async fn insert(
    tx: &mut Tx,
    items: Vec<NewNotification>,
) -> Result<Vec<(Uuid, Notification)>, ApiError> {
    if items.is_empty() {
        return Ok(vec![]);
    }
    let now = Utc::now();
    let created: Vec<(Uuid, Notification)> = items
        .into_iter()
        .map(|n| {
            (
                n.user_id,
                Notification {
                    id: Uuid::now_v7(),
                    kind: n.kind.to_owned(),
                    title: n.title,
                    body: n.body,
                    data: serde_json::Value::Object(n.data),
                    read_at: None,
                    created_at: now,
                },
            )
        })
        .collect();

    let ids: Vec<Uuid> = created.iter().map(|(_, n)| n.id).collect();
    let users: Vec<Uuid> = created.iter().map(|(u, _)| *u).collect();
    let kinds: Vec<&str> = created.iter().map(|(_, n)| n.kind.as_str()).collect();
    let titles: Vec<&str> = created.iter().map(|(_, n)| n.title.as_str()).collect();
    let bodies: Vec<&str> = created.iter().map(|(_, n)| n.body.as_str()).collect();
    let data: Vec<serde_json::Value> = created.iter().map(|(_, n)| n.data.clone()).collect();
    sqlx::query(
        "INSERT INTO user_notifications (id, school_id, user_id, kind, title, body, data, created_at)
         SELECT x.id, app_current_school(), x.user_id, x.kind, x.title, x.body, x.data, $7
         FROM unnest($1::uuid[], $2::uuid[], $3::text[], $4::text[], $5::text[], $6::jsonb[])
              AS x(id, user_id, kind, title, body, data)",
    )
    .bind(&ids)
    .bind(&users)
    .bind(&kinds)
    .bind(&titles)
    .bind(&bodies)
    .bind(&data)
    .bind(now)
    .execute(&mut **tx)
    .await?;
    Ok(created)
}

/// Inserts the notifications and one `push.notify` outbox job (same
/// transaction); returns the realtime events to publish after commit.
pub async fn queue(
    tx: &mut Tx,
    school_id: Uuid,
    items: Vec<NewNotification>,
) -> Result<Vec<Event>, ApiError> {
    let created = insert(tx, items).await?;
    if created.is_empty() {
        return Ok(vec![]);
    }
    let payload = PushNotify {
        items: created
            .iter()
            .map(|(user_id, n)| {
                let mut data = n.data.as_object().cloned().unwrap_or_default();
                data.insert("kind".into(), json!(n.kind));
                data.insert("notification_id".into(), json!(n.id));
                data.insert("school_id".into(), json!(school_id));
                PushItem {
                    user_id: *user_id,
                    title: n.title.clone(),
                    body: n.body.clone(),
                    data,
                }
            })
            .collect(),
    };
    sqlx::query(
        "INSERT INTO outbox_jobs (school_id, kind, payload, created_at, updated_at)
         VALUES (app_current_school(), $1, $2, now(), now())",
    )
    .bind(job_kind::PUSH_NOTIFY)
    .bind(serde_json::to_value(&payload).map_err(|e| ApiError::Internal(e.into()))?)
    .execute(&mut **tx)
    .await?;
    created
        .into_iter()
        .map(|(user_id, n)| {
            Ok(Event {
                kind: kind::NOTIFICATION_CREATED,
                school_id,
                user_id,
                data: serde_json::to_value(&n).map_err(|e| ApiError::Internal(e.into()))?,
            })
        })
        .collect()
}
