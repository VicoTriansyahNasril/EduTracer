//! Tenant-scoped reads. Every query runs in `db::scoped` for the token's
//! school; RLS guarantees nothing from another school is returned, even if a
//! handler forgot a filter. Authorization uses roles re-read from the
//! database, so a suspended member loses access before their token expires.

use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::routing::get;
use domain::SchoolRole;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::auth::extract::{AuthUser, SchoolUser};
use crate::db::{self, Tx};
use crate::error::{ApiError, ApiQuery, Problem};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/schools/{id}", get(school))
        .route("/school/members", get(members))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct School {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub timezone: String,
}

/// A school the signed-in user belongs to.
#[utoipa::path(get, path = "/v1/schools/{id}", tag = "school",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "School id")),
    responses(
        (status = 200, description = "School", body = School),
        (status = 404, description = "Not found or not visible to this user", body = Problem),
    ))]
pub async fn school(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<School>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), user.school_id).await?;
    let row: Option<(Uuid, String, String, String)> =
        sqlx::query_as("SELECT id, name, slug, timezone FROM schools WHERE id = $1 AND is_active")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    tx.commit().await?;
    let (id, name, slug, timezone) = row.ok_or(ApiError::NotFound)?;
    Ok(Json(School {
        id,
        name,
        slug,
        timezone,
    }))
}

/// Active roles of `app.user_id` in `app.school_id`; `403 not-a-member` when none.
pub async fn current_roles(tx: &mut Tx) -> Result<Vec<SchoolRole>, ApiError> {
    let roles: Vec<String> = sqlx::query_scalar(
        "SELECT m.role::text FROM school_memberships m
         JOIN schools s ON s.id = m.school_id
         WHERE m.user_id = app_current_user() AND m.school_id = app_current_school()
           AND m.status = 'active' AND s.is_active
         ORDER BY m.role",
    )
    .fetch_all(&mut **tx)
    .await?;
    if roles.is_empty() {
        return Err(ApiError::Forbidden("not-a-member"));
    }
    roles
        .iter()
        .map(|r| {
            r.parse()
                .map_err(|e: domain::UnknownValue| ApiError::Internal(e.into()))
        })
        .collect()
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct MembersQuery {
    /// Only members with this role.
    pub role: Option<SchoolRole>,
    /// Page size (1–100, default 50).
    pub limit: Option<i64>,
    /// `next_cursor` from the previous page.
    pub cursor: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Member {
    pub user_id: Uuid,
    pub name: String,
    pub email: String,
    pub roles: Vec<SchoolRole>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MemberPage {
    pub items: Vec<Member>,
    pub next_cursor: Option<Uuid>,
}

/// Active members of the selected school (teachers and school admins only).
#[utoipa::path(get, path = "/v1/school/members", tag = "school",
    security(("bearer" = [])),
    params(MembersQuery),
    responses(
        (status = 200, description = "One page of members", body = MemberPage),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
    ))]
pub async fn members(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiQuery(query): ApiQuery<MembersQuery>,
) -> Result<Json<MemberPage>, ApiError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let fresh = SchoolUser {
        roles: current_roles(&mut tx).await?,
        ..user
    };
    fresh.require_any(&[SchoolRole::Teacher, SchoolRole::SchoolAdmin])?;

    let rows: Vec<(Uuid, String, String, Vec<String>)> = sqlx::query_as(
        "SELECT u.id, u.name, u.email, array_agg(m.role::text ORDER BY m.role)
         FROM school_memberships m
         JOIN users u ON u.id = m.user_id
         WHERE m.school_id = app_current_school() AND m.status = 'active'
           AND ($1::text IS NULL OR m.role = $1)
           AND ($2::uuid IS NULL OR u.id > $2)
         GROUP BY u.id, u.name, u.email
         ORDER BY u.id
         LIMIT $3",
    )
    .bind(query.role.map(SchoolRole::as_str))
    .bind(query.cursor)
    .bind(limit + 1)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let has_more = rows.len() as i64 > limit;
    let items = rows
        .into_iter()
        .take(limit as usize)
        .map(|(user_id, name, email, roles)| {
            Ok(Member {
                user_id,
                name,
                email,
                roles: roles
                    .iter()
                    .map(|r| r.parse())
                    .collect::<Result<_, domain::UnknownValue>>()
                    .map_err(|e| ApiError::Internal(e.into()))?,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    let next_cursor = if has_more {
        items.last().map(|m| m.user_id)
    } else {
        None
    };
    Ok(Json(MemberPage { items, next_cursor }))
}
