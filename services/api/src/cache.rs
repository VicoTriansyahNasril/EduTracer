//! Read-through cache in Redis for data every allowed reader sees the same
//! way (weekly schedules).
//!
//! Keys carry the school's `cache_versions.schedule` counter, which Postgres
//! triggers bump on every write to the academic tables (also from the admin
//! panel), so a change makes the old keys unreachable; they expire after
//! [`TTL`]. Redis is optional here: errors and slow calls are logged and the
//! caller reads the database.

use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::db::Tx;
use crate::error::ApiError;

/// How long a cached value lives (bounds staleness of data the version does
/// not cover, such as a teacher's renamed account).
pub const TTL: Duration = Duration::from_secs(600);

/// Upper bound for one Redis round trip before falling back.
const TIMEOUT: Duration = Duration::from_millis(250);

/// The current school's schedule version (0 before the first write).
pub async fn schedule_version(tx: &mut Tx) -> Result<i64, ApiError> {
    Ok(sqlx::query_scalar(
        "SELECT coalesce((SELECT schedule FROM cache_versions WHERE school_id = app_current_school()), 0)",
    )
    .fetch_one(&mut **tx)
    .await?)
}

/// `edutracer:schedule:{school}:{version}:{variant}`.
pub fn schedule_key(school: Uuid, version: i64, variant: &str) -> String {
    format!("edutracer:schedule:{school}:{version}:{variant}")
}

/// The cached value, or `None` on a miss or any Redis/decoding problem.
pub async fn get<T: DeserializeOwned>(redis: &redis::Client, key: &str) -> Option<T> {
    let result = tokio::time::timeout(TIMEOUT, async {
        let mut conn = redis.get_multiplexed_async_connection().await?;
        redis::cmd("GET")
            .arg(key)
            .query_async::<Option<Vec<u8>>>(&mut conn)
            .await
    })
    .await;
    match result {
        Ok(Ok(Some(bytes))) => serde_json::from_slice(&bytes)
            .inspect_err(
                |err| tracing::warn!(%key, error = %err, "dropping undecodable cache entry"),
            )
            .ok(),
        Ok(Ok(None)) => None,
        Ok(Err(err)) => {
            tracing::warn!(error = %err, "cache unavailable; reading the database");
            None
        }
        Err(_) => {
            tracing::warn!("cache read timed out; reading the database");
            None
        }
    }
}

/// Stores `value` for [`TTL`]; failures are only logged.
pub async fn put<T: Serialize>(redis: &redis::Client, key: &str, value: &T) {
    let Ok(bytes) = serde_json::to_vec(value) else {
        return;
    };
    let result = tokio::time::timeout(TIMEOUT, async {
        let mut conn = redis.get_multiplexed_async_connection().await?;
        redis::cmd("SET")
            .arg(key)
            .arg(bytes)
            .arg("EX")
            .arg(TTL.as_secs())
            .query_async::<()>(&mut conn)
            .await
    })
    .await;
    match result {
        Ok(Ok(())) => {}
        Ok(Err(err)) => tracing::warn!(error = %err, "cache write failed"),
        Err(_) => tracing::warn!("cache write timed out"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_carry_school_version_and_variant() {
        let school = Uuid::nil();
        assert_eq!(
            schedule_key(school, 7, "class:abc"),
            "edutracer:schedule:00000000-0000-0000-0000-000000000000:7:class:abc"
        );
    }

    #[tokio::test]
    async fn unreachable_redis_is_a_miss() {
        let client = redis::Client::open("redis://127.0.0.1:1").unwrap();
        assert_eq!(get::<Vec<u8>>(&client, "k").await, None);
        put(&client, "k", &vec![1u8]).await;
    }
}
