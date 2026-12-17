//! Redis-backed throttling: failed logins per (client ip, email) and write
//! bursts per (user, route group). Both fail open when Redis is unavailable.

use std::net::IpAddr;
use std::time::Duration;

use axum::extract::{MatchedPath, Request, State};
use axum::http::Method;
use axum::http::header::AUTHORIZATION;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::config::WriteLimits;
use crate::error::ApiError;
use crate::state::AppState;

pub struct LoginLimiter<'a> {
    redis: &'a redis::Client,
    scope: &'static str,
    max_failures: u32,
    window: Duration,
}

impl<'a> LoginLimiter<'a> {
    pub fn new(redis: &'a redis::Client, max_failures: u32, window: Duration) -> Self {
        Self::scoped(redis, "login", max_failures, window)
    }

    /// A limiter with its own key space (e.g. `invite` for invite codes).
    pub fn scoped(
        redis: &'a redis::Client,
        scope: &'static str,
        max_failures: u32,
        window: Duration,
    ) -> Self {
        Self {
            redis,
            scope,
            max_failures,
            window,
        }
    }

    /// The email is hashed so raw addresses never end up in Redis.
    fn key(&self, ip: Option<IpAddr>, email: &str) -> String {
        let ip = ip.map_or_else(|| "unknown".to_owned(), |ip| ip.to_string());
        let digest = hex::encode(Sha256::digest(email.as_bytes()));
        format!("rl:{}:{ip}:{digest}", self.scope)
    }

    /// `429` with the remaining window when the limit is reached.
    /// Redis errors fail open (logged): an outage must not lock everyone out.
    pub async fn check(&self, ip: Option<IpAddr>, email: &str) -> Result<(), ApiError> {
        let key = self.key(ip, email);
        let result: redis::RedisResult<(Option<u32>, i64)> = async {
            let mut conn = self.redis.get_multiplexed_async_connection().await?;
            redis::pipe()
                .get(&key)
                .ttl(&key)
                .query_async(&mut conn)
                .await
        }
        .await;
        match result {
            Ok((Some(count), ttl)) if count >= self.max_failures => {
                Err(ApiError::TooManyRequests {
                    retry_after: u64::try_from(ttl).unwrap_or(1).max(1),
                })
            }
            Ok(_) => Ok(()),
            Err(err) => {
                tracing::error!(error = %err, "login rate limiter unavailable; allowing attempt");
                Ok(())
            }
        }
    }

    pub async fn record_failure(&self, ip: Option<IpAddr>, email: &str) {
        let key = self.key(ip, email);
        let window = self.window.as_secs().max(1);
        let result: redis::RedisResult<()> = async {
            let mut conn = self.redis.get_multiplexed_async_connection().await?;
            redis::pipe()
                .incr(&key, 1)
                .ignore()
                .cmd("EXPIRE")
                .arg(&key)
                .arg(window)
                .arg("NX")
                .ignore()
                .query_async(&mut conn)
                .await
        }
        .await;
        if let Err(err) = result {
            tracing::error!(error = %err, "cannot record failed login");
        }
    }

    pub async fn clear(&self, ip: Option<IpAddr>, email: &str) {
        let key = self.key(ip, email);
        let result: redis::RedisResult<()> = async {
            let mut conn = self.redis.get_multiplexed_async_connection().await?;
            redis::cmd("DEL").arg(&key).query_async(&mut conn).await
        }
        .await;
        if let Err(err) = result {
            tracing::error!(error = %err, "cannot clear failed logins");
        }
    }
}

/// Route groups with their own write budget (see [`crate::config::WriteLimits`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteGroup {
    Uploads,
    LeaveRequests,
    Coursework,
}

impl WriteGroup {
    /// The group of a write request by its route template (`None` = not limited).
    pub fn of(method: &Method, route: &str) -> Option<Self> {
        if *method == Method::GET || *method == Method::HEAD || *method == Method::OPTIONS {
            return None;
        }
        match route {
            "/v1/uploads" => Some(Self::Uploads),
            "/v1/leave-requests" => Some(Self::LeaveRequests),
            r if r.starts_with("/v1/assignments")
                || r.starts_with("/v1/submissions")
                || r.starts_with("/v1/grade-items") =>
            {
                Some(Self::Coursework)
            }
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Uploads => "uploads",
            Self::LeaveRequests => "leave",
            Self::Coursework => "coursework",
        }
    }

    fn limit(self, limits: &WriteLimits) -> u32 {
        match self {
            Self::Uploads => limits.uploads,
            Self::LeaveRequests => limits.leave_requests,
            Self::Coursework => limits.coursework,
        }
    }
}

/// Counts one write of `user` in `group`; `429` with the remaining window
/// once the budget is spent. Redis errors fail open (logged).
pub async fn count_write(
    redis: &redis::Client,
    limits: &WriteLimits,
    user: Uuid,
    group: WriteGroup,
) -> Result<(), ApiError> {
    let key = format!("rl:write:{}:{user}", group.name());
    let window = limits.window.as_secs().max(1);
    let result: redis::RedisResult<(u32, i64)> = async {
        let mut conn = redis.get_multiplexed_async_connection().await?;
        redis::pipe()
            .incr(&key, 1)
            .cmd("EXPIRE")
            .arg(&key)
            .arg(window)
            .arg("NX")
            .ignore()
            .ttl(&key)
            .query_async(&mut conn)
            .await
    }
    .await;
    match result {
        Ok((count, ttl)) if count > group.limit(limits) => Err(ApiError::TooManyRequests {
            retry_after: u64::try_from(ttl).unwrap_or(1).max(1),
        }),
        Ok(_) => Ok(()),
        Err(err) => {
            tracing::error!(error = %err, "write limiter unavailable; allowing request");
            Ok(())
        }
    }
}

/// Middleware on the API router: limits writes of authenticated users by
/// route group. Requests without a valid token pass through (the handler
/// answers 401).
pub async fn limit_writes(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let group = req
        .extensions()
        .get::<MatchedPath>()
        .and_then(|p| WriteGroup::of(req.method(), p.as_str()));
    if let Some(group) = group {
        let user = req
            .headers()
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .and_then(|t| state.jwt.verify(t.trim()).ok())
            .map(|claims| claims.sub);
        if let Some(user) = user
            && let Err(err) =
                count_write(&state.redis, &state.config.write_limits, user, group).await
        {
            return err.into_response();
        }
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_groups_follow_route_templates() {
        assert_eq!(
            WriteGroup::of(&Method::POST, "/v1/uploads"),
            Some(WriteGroup::Uploads)
        );
        assert_eq!(
            WriteGroup::of(&Method::POST, "/v1/leave-requests"),
            Some(WriteGroup::LeaveRequests)
        );
        assert_eq!(
            WriteGroup::of(&Method::PUT, "/v1/grade-items/{id}/grades"),
            Some(WriteGroup::Coursework)
        );
        assert_eq!(WriteGroup::of(&Method::GET, "/v1/assignments"), None);
        assert_eq!(
            WriteGroup::of(&Method::POST, "/v1/leave-requests/{id}/review"),
            None
        );
        assert_eq!(WriteGroup::of(&Method::POST, "/v1/auth/login"), None);
    }

    #[test]
    fn key_hashes_the_email_and_keeps_the_ip() {
        let client = redis::Client::open("redis://127.0.0.1:1").unwrap();
        let login = LoginLimiter::new(&client, 5, Duration::from_secs(60));
        let key = login.key(Some([1, 2, 3, 4].into()), "guru@x.id");
        assert!(key.starts_with("rl:login:1.2.3.4:"));
        assert!(!key.contains("guru"));
        assert_eq!(login.key(None, "a").split(':').nth(2), Some("unknown"));
        let invite = LoginLimiter::scoped(&client, "invite", 5, Duration::from_secs(60));
        assert!(invite.key(None, "a").starts_with("rl:invite:unknown:"));
    }
}
