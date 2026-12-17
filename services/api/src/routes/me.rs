//! `GET /v1/me`: the signed-in user's profile and memberships.

use axum::Json;
use axum::extract::State;
use domain::SchoolRole;
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::auth::extract::AuthUser;
use crate::auth::session::{self, Membership};
use crate::db;
use crate::error::{ApiError, Problem};
use crate::state::AppState;

#[derive(Debug, Serialize, ToSchema)]
pub struct Me {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    /// Active school from the access token, if the user is still a member there.
    pub active_school_id: Option<Uuid>,
    /// Current roles in the active school (read from the database, not the token).
    pub roles: Vec<SchoolRole>,
    pub memberships: Vec<Membership>,
}

#[utoipa::path(get, path = "/v1/me", tag = "auth",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Profile", body = Me),
        (status = 401, description = "missing-token | invalid-token", body = Problem),
    ))]
pub async fn me(State(state): State<AppState>, user: AuthUser) -> Result<Json<Me>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), user.school_id).await?;
    let (id, name, email, phone): (Uuid, String, String, Option<String>) =
        sqlx::query_as("SELECT id, name, email, phone FROM users WHERE id = $1 AND is_active")
            .bind(user.user_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(ApiError::Unauthorized("invalid-token"))?;
    let memberships = session::memberships(&mut tx).await?;
    tx.commit().await?;

    let active = user
        .school_id
        .and_then(|sid| memberships.iter().find(|m| m.school_id == sid));
    Ok(Json(Me {
        id,
        name,
        email,
        phone,
        active_school_id: active.map(|m| m.school_id),
        roles: active.map(|m| m.roles.clone()).unwrap_or_default(),
        memberships,
    }))
}
