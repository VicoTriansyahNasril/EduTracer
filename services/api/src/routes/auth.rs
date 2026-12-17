//! `/v1/auth/*`: login, refresh rotation, school switching, logout.

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::auth::extract::{AuthUser, ClientIp};
use crate::auth::password;
use crate::auth::session::{self, ClientInfo, TokenResponse};
use crate::db;
use crate::error::{ApiError, ApiJson, Problem};
use crate::rate_limit::LoginLimiter;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/login", post(login))
        .route("/refresh", post(refresh))
        .route("/switch-school", post(switch_school))
        .route("/logout", post(logout))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SwitchSchoolRequest {
    pub school_id: Uuid,
    /// The current refresh token; it is rotated into the new school.
    pub refresh_token: String,
}

fn client_info(ip: ClientIp, headers: &HeaderMap) -> ClientInfo {
    ClientInfo {
        ip: ip.0,
        user_agent: headers
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned),
    }
}

/// Log in with email and password.
///
/// With exactly one active school it is selected automatically; with several,
/// `active_school_id` is null and the client calls `switch-school`.
#[utoipa::path(post, path = "/v1/auth/login", tag = "auth",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Logged in", body = TokenResponse),
        (status = 401, description = "invalid-credentials", body = Problem),
        (status = 403, description = "account-disabled | no-active-membership", body = Problem),
        (status = 429, description = "Too many failed attempts (see Retry-After)", body = Problem),
    ))]
pub async fn login(
    State(state): State<AppState>,
    ip: ClientIp,
    headers: HeaderMap,
    ApiJson(body): ApiJson<LoginRequest>,
) -> Result<Json<TokenResponse>, ApiError> {
    let email = body.email.trim().to_lowercase();
    if email.is_empty() || body.password.is_empty() {
        return Err(ApiError::BadRequest(
            "email and password are required".into(),
        ));
    }
    let limiter = LoginLimiter::new(
        &state.redis,
        state.config.login_max_failures,
        state.config.login_window,
    );
    limiter.check(ip.0, &email).await?;

    let mut tx = db::scoped(&state.db, None, None).await?;
    let found: Option<(Uuid, String, bool)> =
        sqlx::query_as("SELECT id, password, is_active FROM auth_find_user($1)")
            .bind(&email)
            .fetch_optional(&mut *tx)
            .await?;
    // Unknown emails still pay for a (dummy) hash check: equal timing.
    let (user, hash, active) = match found {
        Some((user, hash, active)) => (Some(user), Some(hash), active),
        None => (None, None, false),
    };
    let verified = password::verify(hash, body.password).await;
    let Some(user) = user.filter(|_| verified) else {
        limiter.record_failure(ip.0, &email).await;
        return Err(ApiError::Unauthorized("invalid-credentials"));
    };
    if !active {
        return Err(ApiError::Forbidden("account-disabled"));
    }
    limiter.clear(ip.0, &email).await;

    session::act_as(&mut tx, user).await?;
    let memberships = session::memberships(&mut tx).await?;
    if memberships.is_empty() {
        return Err(ApiError::Forbidden("no-active-membership"));
    }
    let school = session::choose_school(None, &memberships);
    let (response, _) = session::issue(
        &state,
        &mut tx,
        user,
        school,
        memberships,
        Uuid::now_v7(),
        &client_info(ip, &headers),
    )
    .await?;
    sqlx::query("SELECT auth_touch_login($1)")
        .bind(user)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(response))
}

/// Exchange a refresh token for a new token pair (the old one stops working).
#[utoipa::path(post, path = "/v1/auth/refresh", tag = "auth",
    request_body = RefreshRequest,
    responses(
        (status = 200, description = "New tokens", body = TokenResponse),
        (status = 401, description = "invalid-refresh-token (unknown, expired, reused or user disabled)", body = Problem),
        (status = 403, description = "no-active-membership", body = Problem),
    ))]
pub async fn refresh(
    State(state): State<AppState>,
    ip: ClientIp,
    headers: HeaderMap,
    ApiJson(body): ApiJson<RefreshRequest>,
) -> Result<Json<TokenResponse>, ApiError> {
    let mut tx = db::scoped(&state.db, None, None).await?;
    let stored = session::lock_refresh(&mut tx, &body.refresh_token)
        .await?
        .ok_or(ApiError::Unauthorized("invalid-refresh-token"))?;
    if let Err(err) = session::ensure_usable(&mut tx, &stored).await {
        tx.commit().await?; // persist a family revocation
        return Err(err);
    }

    session::act_as(&mut tx, stored.user_id).await?;
    let active: Option<bool> = sqlx::query_scalar("SELECT is_active FROM users WHERE id = $1")
        .bind(stored.user_id)
        .fetch_optional(&mut *tx)
        .await?;
    if active != Some(true) {
        session::revoke_family(&mut tx, stored.family_id).await?;
        tx.commit().await?;
        return Err(ApiError::Unauthorized("invalid-refresh-token"));
    }
    let memberships = session::memberships(&mut tx).await?;
    if memberships.is_empty() {
        session::revoke_family(&mut tx, stored.family_id).await?;
        tx.commit().await?;
        return Err(ApiError::Forbidden("no-active-membership"));
    }
    let school = session::choose_school(stored.school_id, &memberships);
    let (response, new_id) = session::issue(
        &state,
        &mut tx,
        stored.user_id,
        school,
        memberships,
        stored.family_id,
        &client_info(ip, &headers),
    )
    .await?;
    session::mark_rotated(&mut tx, stored.id, new_id).await?;
    tx.commit().await?;
    Ok(Json(response))
}

/// Select another school the user belongs to. Rotates the refresh token.
#[utoipa::path(post, path = "/v1/auth/switch-school", tag = "auth",
    request_body = SwitchSchoolRequest,
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Tokens for the selected school", body = TokenResponse),
        (status = 401, description = "invalid access or refresh token", body = Problem),
        (status = 403, description = "not-a-member", body = Problem),
    ))]
pub async fn switch_school(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    headers: HeaderMap,
    ApiJson(body): ApiJson<SwitchSchoolRequest>,
) -> Result<Json<TokenResponse>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), None).await?;
    let stored = session::lock_refresh(&mut tx, &body.refresh_token)
        .await?
        .filter(|s| s.user_id == user.user_id)
        .ok_or(ApiError::Unauthorized("invalid-refresh-token"))?;
    if let Err(err) = session::ensure_usable(&mut tx, &stored).await {
        tx.commit().await?;
        return Err(err);
    }
    let memberships = session::memberships(&mut tx).await?;
    if !memberships.iter().any(|m| m.school_id == body.school_id) {
        return Err(ApiError::Forbidden("not-a-member"));
    }
    let (response, new_id) = session::issue(
        &state,
        &mut tx,
        user.user_id,
        Some(body.school_id),
        memberships,
        stored.family_id,
        &client_info(ip, &headers),
    )
    .await?;
    session::mark_rotated(&mut tx, stored.id, new_id).await?;
    tx.commit().await?;
    Ok(Json(response))
}

/// End the session: revokes the refresh token and every token rotated from it.
/// Always `204`, so the response does not reveal whether the token existed.
#[utoipa::path(post, path = "/v1/auth/logout", tag = "auth",
    request_body = RefreshRequest,
    responses((status = 204, description = "Logged out")))]
pub async fn logout(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<RefreshRequest>,
) -> Result<StatusCode, ApiError> {
    let mut tx = db::scoped(&state.db, None, None).await?;
    if let Some(stored) = session::lock_refresh(&mut tx, &body.refresh_token).await? {
        session::revoke_family(&mut tx, stored.family_id).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
