//! School announcements (written and published in the admin panel).
//!
//! The API only reads published announcements whose audience includes one
//! of the caller's roles (`all`, or `parents` / `students` / `teachers`);
//! school admins see every published announcement. Others get `404`.

use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use domain::{AnnouncementAudience, SchoolRole};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::auth::extract::SchoolUser;
use crate::db::{self, Tx};
use crate::error::{ApiError, ApiQuery, Problem};
use crate::routes::academic::PersonRef;
use crate::routes::school::current_roles;
use crate::state::AppState;

/// Characters of the body shown in lists.
const EXCERPT: usize = 200;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/announcements", get(list))
        .route("/announcements/{id}", get(detail))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AnnouncementSummary {
    pub id: Uuid,
    pub audience: AnnouncementAudience,
    pub title: String,
    /// The start of the body (whitespace collapsed, at most 200 characters
    /// plus an ellipsis).
    pub excerpt: String,
    pub published_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Announcement {
    pub id: Uuid,
    pub audience: AnnouncementAudience,
    pub title: String,
    pub body: String,
    pub published_at: DateTime<Utc>,
    pub author: Option<PersonRef>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AnnouncementPage {
    pub items: Vec<AnnouncementSummary>,
    pub next_cursor: Option<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct AnnouncementsQuery {
    /// Page size (1–100, default 20).
    pub limit: Option<i64>,
    /// `next_cursor` from the previous page.
    pub cursor: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    audience: String,
    title: String,
    body: String,
    published_at: DateTime<Utc>,
    author_id: Option<Uuid>,
    author_name: Option<String>,
}

impl Row {
    fn audience(&self) -> Result<AnnouncementAudience, ApiError> {
        self.audience
            .parse()
            .map_err(|e: domain::UnknownValue| ApiError::Internal(e.into()))
    }
}

fn excerpt(body: &str) -> String {
    let flat = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= EXCERPT {
        flat
    } else {
        let cut: String = flat.chars().take(EXCERPT).collect();
        format!("{}…", cut.trim_end())
    }
}

/// Audiences the caller belongs to; `None` = every audience (school admin).
async fn audiences(tx: &mut Tx) -> Result<Option<Vec<&'static str>>, ApiError> {
    let roles = current_roles(tx).await?;
    if roles.contains(&SchoolRole::SchoolAdmin) {
        return Ok(None);
    }
    let mut out = vec![AnnouncementAudience::All.as_str()];
    for role in roles {
        out.push(match role {
            SchoolRole::Parent => AnnouncementAudience::Parents.as_str(),
            SchoolRole::Student => AnnouncementAudience::Students.as_str(),
            SchoolRole::Teacher => AnnouncementAudience::Teachers.as_str(),
            SchoolRole::SchoolAdmin => continue,
        });
    }
    Ok(Some(out))
}

/// `$1` = audiences (`NULL` = all).
const SELECT: &str = "SELECT a.id, a.audience, a.title, a.body, a.published_at,
        u.id AS author_id, u.name AS author_name
     FROM announcements a
     LEFT JOIN users u ON u.id = a.created_by
     WHERE a.published_at IS NOT NULL AND a.published_at <= now()
       AND ($1::text[] IS NULL OR a.audience = ANY($1))";

/// Published announcements for the caller, newest first.
#[utoipa::path(get, path = "/v1/announcements", tag = "announcements",
    security(("bearer" = [])),
    params(AnnouncementsQuery),
    responses(
        (status = 200, description = "One page of announcements", body = AnnouncementPage),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
    ))]
pub async fn list(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiQuery(query): ApiQuery<AnnouncementsQuery>,
) -> Result<Json<AnnouncementPage>, ApiError> {
    let limit = query.limit.unwrap_or(20).clamp(1, 100);
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let audiences = audiences(&mut tx).await?;
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT}
           AND ($2::uuid IS NULL OR (a.published_at, a.id) <
                (SELECT c.published_at, c.id FROM announcements c WHERE c.id = $2))
         ORDER BY a.published_at DESC, a.id DESC
         LIMIT $3"
    )))
    .bind(audiences)
    .bind(query.cursor)
    .bind(limit + 1)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let has_more = rows.len() as i64 > limit;
    let items = rows
        .into_iter()
        .take(limit as usize)
        .map(|r| {
            Ok(AnnouncementSummary {
                audience: r.audience()?,
                excerpt: excerpt(&r.body),
                id: r.id,
                title: r.title,
                published_at: r.published_at,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    let next_cursor = if has_more {
        items.last().map(|a| a.id)
    } else {
        None
    };
    Ok(Json(AnnouncementPage { items, next_cursor }))
}

/// One published announcement for the caller's audience.
#[utoipa::path(get, path = "/v1/announcements/{id}", tag = "announcements",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Announcement id")),
    responses(
        (status = 200, description = "Announcement", body = Announcement),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
        (status = 404, description = "Not found, not published or not for the caller", body = Problem),
    ))]
pub async fn detail(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Announcement>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let audiences = audiences(&mut tx).await?;
    let row: Row = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} AND a.id = $2")))
        .bind(audiences)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok(Json(Announcement {
        audience: row.audience()?,
        id: row.id,
        title: row.title,
        body: row.body,
        published_at: row.published_at,
        author: row
            .author_id
            .zip(row.author_name)
            .map(|(id, name)| PersonRef { id, name }),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excerpts_collapse_whitespace_and_cut() {
        assert_eq!(excerpt("  Halo\n\n  semua "), "Halo semua");
        let long = "kata ".repeat(100);
        let e = excerpt(&long);
        assert!(e.ends_with('…'));
        assert!(e.chars().count() <= EXCERPT + 1);
    }
}
