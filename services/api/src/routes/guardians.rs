//! Parents link children with invite codes and list them.

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use domain::{GuardianRelationship, SchoolRole};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::auth::extract::SchoolUser;
use crate::db::{self, Tx};
use crate::error::{ApiError, ApiJson, Problem};
use crate::guardians::hash_code;
use crate::rate_limit::LoginLimiter;
use crate::routes::academic::ClassRef;
use crate::routes::school::current_roles;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/guardianships", post(link_child))
        .route("/me/children", get(my_children))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Child {
    pub id: Uuid,
    pub name: String,
    pub relationship: GuardianRelationship,
    /// The child's class in the active academic year.
    pub class: Option<ClassRef>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LinkChildRequest {
    /// Invite code from the school, e.g. `ABCD-2345` (case and dashes ignored).
    pub code: String,
}

#[derive(sqlx::FromRow)]
struct ChildRow {
    id: Uuid,
    name: String,
    relationship: String,
    class_id: Option<Uuid>,
    class_name: Option<String>,
}

impl ChildRow {
    fn into_child(self) -> Result<Child, ApiError> {
        Ok(Child {
            id: self.id,
            name: self.name,
            relationship: self
                .relationship
                .parse()
                .map_err(|e: domain::UnknownValue| ApiError::Internal(e.into()))?,
            class: self
                .class_id
                .zip(self.class_name)
                .map(|(id, name)| ClassRef { id, name }),
        })
    }
}

const CHILD_COLUMNS: &str =
    "SELECT u.id, u.name, g.relationship, c.id AS class_id, c.name AS class_name
     FROM guardianships g
     JOIN users u ON u.id = g.student_id
     JOIN school_memberships s ON s.user_id = g.student_id AND s.school_id = g.school_id
          AND s.role = 'student' AND s.status = 'active'
     LEFT JOIN LATERAL (
         SELECT c.id, c.name FROM class_enrollments e
         JOIN classes c ON c.id = e.class_id
         JOIN academic_years y ON y.id = c.academic_year_id AND y.is_active
         WHERE e.student_id = g.student_id LIMIT 1) c ON true
     WHERE g.parent_id = app_current_user() AND g.status = 'active'";

async fn children(tx: &mut Tx) -> Result<Vec<Child>, ApiError> {
    let rows: Vec<ChildRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{CHILD_COLUMNS} ORDER BY u.name, u.id"
    )))
    .fetch_all(&mut **tx)
    .await?;
    rows.into_iter().map(ChildRow::into_child).collect()
}

async fn require_parent(tx: &mut Tx) -> Result<(), ApiError> {
    if current_roles(tx).await?.contains(&SchoolRole::Parent) {
        Ok(())
    } else {
        Err(ApiError::Forbidden("insufficient-role"))
    }
}

/// Failed code attempts allowed per user and window.
const MAX_CODE_FAILURES: u32 = 10;
const CODE_WINDOW: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// Links the caller (a parent) to the invite's student.
#[utoipa::path(post, path = "/v1/guardianships", tag = "guardians",
    security(("bearer" = [])),
    request_body = LinkChildRequest,
    responses(
        (status = 201, description = "Linked", body = Child),
        (status = 400, description = "invalid-invite-code | bad-request", body = Problem),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 429, description = "too-many-requests", body = Problem),
    ))]
pub async fn link_child(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiJson(req): ApiJson<LinkChildRequest>,
) -> Result<(StatusCode, Json<Child>), ApiError> {
    let limiter = LoginLimiter::scoped(&state.redis, "invite", MAX_CODE_FAILURES, CODE_WINDOW);
    let who = user.user_id.to_string();
    limiter.check(None, &who).await?;

    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    require_parent(&mut tx).await?;

    #[derive(sqlx::FromRow)]
    struct Invite {
        id: Uuid,
        student_id: Uuid,
        relationship: String,
    }
    let invite: Option<Invite> = sqlx::query_as(
        "SELECT i.id, i.student_id, i.relationship FROM guardian_invites i
         JOIN school_memberships s ON s.user_id = i.student_id AND s.school_id = i.school_id
              AND s.role = 'student' AND s.status = 'active'
         WHERE i.code_hash = $1 AND i.used_at IS NULL AND i.revoked_at IS NULL
           AND i.expires_at > now() AND i.student_id <> app_current_user()
         FOR UPDATE OF i",
    )
    .bind(hash_code(&req.code))
    .fetch_optional(&mut *tx)
    .await?;
    let Some(invite) = invite else {
        drop(tx);
        limiter.record_failure(None, &who).await;
        return Err(ApiError::Rejected("invalid-invite-code"));
    };

    sqlx::query(
        "UPDATE guardian_invites SET used_at = now(), used_by = app_current_user(), updated_at = now()
         WHERE id = $1",
    )
    .bind(invite.id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO guardianships (school_id, parent_id, student_id, relationship, status, invite_id,
                                    created_at, updated_at)
         VALUES (app_current_school(), app_current_user(), $1, $2, 'active', $3, now(), now())
         ON CONFLICT (parent_id, student_id) DO UPDATE
            SET status = 'active', relationship = EXCLUDED.relationship,
                invite_id = EXCLUDED.invite_id, updated_at = now()
            WHERE guardianships.school_id = EXCLUDED.school_id",
    )
    .bind(invite.student_id)
    .bind(&invite.relationship)
    .bind(invite.id)
    .execute(&mut *tx)
    .await?;
    let child: Option<ChildRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{CHILD_COLUMNS} AND g.student_id = $1"
    )))
    .bind(invite.student_id)
    .fetch_optional(&mut *tx)
    .await?;
    let child = child
        .ok_or(ApiError::Rejected("invalid-invite-code"))?
        .into_child()?;
    tx.commit().await?;
    limiter.clear(None, &who).await;
    Ok((StatusCode::CREATED, Json(child)))
}

/// The caller's linked children (parents).
#[utoipa::path(get, path = "/v1/me/children", tag = "guardians",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Linked children, by name", body = [Child]),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
    ))]
pub async fn my_children(
    State(state): State<AppState>,
    user: SchoolUser,
) -> Result<Json<Vec<Child>>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    require_parent(&mut tx).await?;
    let out = children(&mut tx).await?;
    tx.commit().await?;
    Ok(Json(out))
}
