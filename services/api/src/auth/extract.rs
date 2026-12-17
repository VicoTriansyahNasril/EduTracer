//! Request extractors for authenticated users.

use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use domain::SchoolRole;
use uuid::Uuid;

use crate::error::ApiError;
use crate::state::AppState;

/// A user with a valid access token; a school may or may not be selected.
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: Uuid,
    pub school_id: Option<Uuid>,
    pub roles: Vec<SchoolRole>,
}

/// A user with a valid access token **and** an active school (`sid`).
#[derive(Debug, Clone)]
pub struct SchoolUser {
    pub user_id: Uuid,
    pub school_id: Uuid,
    pub roles: Vec<SchoolRole>,
}

impl SchoolUser {
    /// `403 insufficient-role` unless the user holds one of `roles` in the active school.
    pub fn require_any(&self, roles: &[SchoolRole]) -> Result<(), ApiError> {
        if self.roles.iter().any(|r| roles.contains(r)) {
            Ok(())
        } else {
            Err(ApiError::Forbidden("insufficient-role"))
        }
    }
}

fn bearer(parts: &Parts) -> Result<&str, ApiError> {
    parts
        .headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.strip_prefix("Bearer ")
                .or_else(|| v.strip_prefix("bearer "))
        })
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .ok_or(ApiError::Unauthorized("missing-token"))
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let claims = state.jwt.verify(bearer(parts)?)?;
        Ok(Self {
            user_id: claims.sub,
            school_id: claims.sid,
            roles: claims.roles,
        })
    }
}

impl FromRequestParts<AppState> for SchoolUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        let school_id = user
            .school_id
            .ok_or(ApiError::Forbidden("school-not-selected"))?;
        Ok(Self {
            user_id: user.user_id,
            school_id,
            roles: user.roles,
        })
    }
}

/// Client IP as seen through the configured number of trusted proxies.
#[derive(Debug, Clone, Copy)]
pub struct ClientIp(pub Option<IpAddr>);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        Ok(Self(client_ip(parts, state.config.proxy_hops)))
    }
}

/// Client IP for rate limiting. With `proxy_hops == 0` the socket address is
/// used; otherwise the `proxy_hops`-th entry from the right of `X-Forwarded-For`
/// (entries further left are client-controlled and cannot be trusted).
pub fn client_ip(parts: &Parts, proxy_hops: usize) -> Option<IpAddr> {
    if proxy_hops > 0 {
        let forwarded = parts
            .headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .map(str::trim)
            .collect::<Vec<_>>();
        if forwarded.len() >= proxy_hops {
            return forwarded[forwarded.len() - proxy_hops].parse().ok();
        }
        return None;
    }
    parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| addr.ip())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;

    fn parts(xff: &[&str]) -> Parts {
        let mut req = Request::builder();
        for v in xff {
            req = req.header("x-forwarded-for", *v);
        }
        let mut parts = req.body(()).unwrap().into_parts().0;
        parts
            .extensions
            .insert(ConnectInfo(SocketAddr::from(([10, 0, 0, 1], 5000))));
        parts
    }

    #[test]
    fn uses_socket_address_without_proxies() {
        let p = parts(&["1.2.3.4"]);
        assert_eq!(client_ip(&p, 0), Some([10, 0, 0, 1].into()));
    }

    #[test]
    fn uses_rightmost_trusted_hop() {
        let p = parts(&["6.6.6.6, 1.2.3.4", "5.6.7.8"]);
        assert_eq!(client_ip(&p, 1), Some([5, 6, 7, 8].into()));
        assert_eq!(client_ip(&p, 2), Some([1, 2, 3, 4].into()));
    }

    #[test]
    fn missing_forwarded_header_with_proxies_is_unknown() {
        assert_eq!(client_ip(&parts(&[]), 1), None);
    }

    #[test]
    fn require_any_checks_roles() {
        let u = SchoolUser {
            user_id: Uuid::nil(),
            school_id: Uuid::nil(),
            roles: vec![SchoolRole::Teacher],
        };
        assert!(
            u.require_any(&[SchoolRole::Teacher, SchoolRole::SchoolAdmin])
                .is_ok()
        );
        assert!(matches!(
            u.require_any(&[SchoolRole::SchoolAdmin]),
            Err(ApiError::Forbidden("insufficient-role"))
        ));
    }
}
