//! Redis-backed login throttling: N failed attempts per (client ip, email) per window.

use std::net::IpAddr;
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::error::ApiError;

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

#[cfg(test)]
mod tests {
    use super::*;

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
