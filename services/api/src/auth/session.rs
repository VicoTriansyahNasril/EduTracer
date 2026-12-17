//! Token issuing and refresh-token bookkeeping shared by the auth routes.
//!
//! All functions take a transaction opened with [`crate::db::scoped`] for the
//! user in question; RLS then limits memberships/schools to that user.

use std::net::IpAddr;

use chrono::{DateTime, Utc};
use domain::SchoolRole;
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::auth::refresh;
use crate::db::Tx;
use crate::error::ApiError;
use crate::state::AppState;

/// An active school the user belongs to, with their roles there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Membership {
    pub school_id: Uuid,
    pub school_name: String,
    pub roles: Vec<SchoolRole>,
}

/// Returned by login, refresh and switch-school.
#[derive(Debug, Serialize, ToSchema)]
pub struct TokenResponse {
    pub access_token: String,
    /// Always `Bearer`.
    pub token_type: &'static str,
    /// Access token lifetime in seconds.
    pub expires_in: u64,
    /// Opaque; rotate on every use. Reusing an old one revokes the session.
    pub refresh_token: String,
    /// Selected school, or null when the user must pick one (switch-school).
    pub active_school_id: Option<Uuid>,
    /// Roles in the active school (empty when none is selected).
    pub roles: Vec<SchoolRole>,
    pub memberships: Vec<Membership>,
}

/// Client metadata stored with refresh tokens (for session listings later).
#[derive(Debug, Clone, Default)]
pub struct ClientInfo {
    pub ip: Option<IpAddr>,
    pub user_agent: Option<String>,
}

/// Active memberships in active schools of the transaction's user (`app.user_id`).
pub async fn memberships(tx: &mut Tx) -> Result<Vec<Membership>, ApiError> {
    let rows: Vec<(Uuid, String, Vec<String>)> = sqlx::query_as(
        "SELECT m.school_id, s.name, array_agg(m.role::text ORDER BY m.role)
         FROM school_memberships m
         JOIN schools s ON s.id = m.school_id
         WHERE m.user_id = app_current_user() AND m.status = 'active' AND s.is_active
         GROUP BY m.school_id, s.name
         ORDER BY s.name, m.school_id",
    )
    .fetch_all(&mut **tx)
    .await?;
    rows.into_iter()
        .map(|(school_id, school_name, roles)| {
            let roles = roles
                .iter()
                .map(|r| r.parse::<SchoolRole>())
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| ApiError::Internal(e.into()))?;
            Ok(Membership {
                school_id,
                school_name,
                roles,
            })
        })
        .collect()
}

/// Keeps `preferred` if the user is still a member there; otherwise picks the
/// only school when there is exactly one, else none.
pub fn choose_school(preferred: Option<Uuid>, memberships: &[Membership]) -> Option<Uuid> {
    match preferred {
        Some(id) if memberships.iter().any(|m| m.school_id == id) => Some(id),
        _ if memberships.len() == 1 => Some(memberships[0].school_id),
        _ => None,
    }
}

/// Issues an access token and stores a new refresh token in `family`.
pub async fn issue(
    state: &AppState,
    tx: &mut Tx,
    user: Uuid,
    school: Option<Uuid>,
    memberships: Vec<Membership>,
    family: Uuid,
    client: &ClientInfo,
) -> Result<(TokenResponse, Uuid), ApiError> {
    let roles = school
        .and_then(|id| memberships.iter().find(|m| m.school_id == id))
        .map(|m| m.roles.clone())
        .unwrap_or_default();
    let access_token = state
        .jwt
        .issue(user, school, roles.clone(), state.config.access_ttl)?;
    let (refresh_token, digest) = refresh::generate();
    let expires_at = Utc::now()
        + chrono::Duration::from_std(state.config.refresh_ttl)
            .map_err(|e| ApiError::Internal(e.into()))?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO refresh_tokens (user_id, school_id, family_id, token_hash, expires_at, user_agent, ip)
         VALUES ($1, $2, $3, $4, $5, $6, $7::inet)
         RETURNING id",
    )
    .bind(user)
    .bind(school)
    .bind(family)
    .bind(digest)
    .bind(expires_at)
    .bind(client.user_agent.as_deref().map(|ua| truncate(ua, 512)))
    .bind(client.ip.map(|ip| ip.to_string()))
    .fetch_one(&mut **tx)
    .await?;
    Ok((
        TokenResponse {
            access_token,
            token_type: "Bearer",
            expires_in: state.config.access_ttl.as_secs(),
            refresh_token,
            active_school_id: school,
            roles,
            memberships,
        },
        id,
    ))
}

/// A refresh token row locked `FOR UPDATE` for rotation.
#[derive(Debug, sqlx::FromRow)]
pub struct StoredRefresh {
    pub id: Uuid,
    pub user_id: Uuid,
    pub school_id: Option<Uuid>,
    pub family_id: Uuid,
    pub expires_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

pub async fn lock_refresh(tx: &mut Tx, token: &str) -> Result<Option<StoredRefresh>, ApiError> {
    Ok(sqlx::query_as(
        "SELECT id, user_id, school_id, family_id, expires_at, revoked_at
         FROM refresh_tokens WHERE token_hash = $1 FOR UPDATE",
    )
    .bind(refresh::hash(token))
    .fetch_optional(&mut **tx)
    .await?)
}

/// Rejects revoked (reused) or expired tokens. Reuse revokes the whole family,
/// so a stolen-and-rotated token also kills the thief's session.
pub async fn ensure_usable(tx: &mut Tx, stored: &StoredRefresh) -> Result<(), ApiError> {
    if stored.revoked_at.is_some() {
        tracing::warn!(family_id = %stored.family_id, user_id = %stored.user_id, "refresh token reuse detected; revoking family");
        revoke_family(tx, stored.family_id).await?;
        return Err(ApiError::Unauthorized("invalid-refresh-token"));
    }
    if stored.expires_at <= Utc::now() {
        return Err(ApiError::Unauthorized("invalid-refresh-token"));
    }
    Ok(())
}

pub async fn mark_rotated(tx: &mut Tx, old: Uuid, new: Uuid) -> Result<(), ApiError> {
    sqlx::query("UPDATE refresh_tokens SET revoked_at = now(), replaced_by = $2 WHERE id = $1")
        .bind(old)
        .bind(new)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn revoke_family(tx: &mut Tx, family: Uuid) -> Result<(), ApiError> {
    sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = now() WHERE family_id = $1 AND revoked_at IS NULL",
    )
    .bind(family)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Sets `app.user_id` for the rest of the transaction (after the user is known).
pub async fn act_as(tx: &mut Tx, user: Uuid) -> Result<(), ApiError> {
    sqlx::query("SELECT set_config('app.user_id', $1, true)")
        .bind(user.to_string())
        .execute(&mut **tx)
        .await?;
    Ok(())
}

fn truncate(s: &str, max: usize) -> &str {
    match s.char_indices().nth(max) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: u128) -> Membership {
        Membership {
            school_id: Uuid::from_u128(id),
            school_name: String::new(),
            roles: vec![],
        }
    }

    #[test]
    fn choose_school_keeps_valid_preference() {
        assert_eq!(
            choose_school(Some(Uuid::from_u128(2)), &[m(1), m(2)]),
            Some(Uuid::from_u128(2))
        );
    }

    #[test]
    fn choose_school_falls_back_to_the_only_school() {
        assert_eq!(
            choose_school(Some(Uuid::from_u128(9)), &[m(1)]),
            Some(Uuid::from_u128(1))
        );
        assert_eq!(choose_school(None, &[m(1)]), Some(Uuid::from_u128(1)));
    }

    #[test]
    fn choose_school_needs_a_choice_with_several() {
        assert_eq!(choose_school(Some(Uuid::from_u128(9)), &[m(1), m(2)]), None);
        assert_eq!(choose_school(None, &[]), None);
    }

    #[test]
    fn truncate_respects_char_boundaries() {
        assert_eq!(truncate("héllo", 2), "hé");
        assert_eq!(truncate("hi", 10), "hi");
    }
}
