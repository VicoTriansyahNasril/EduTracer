//! Realtime events for connected mobile clients.
//!
//! Handlers publish events **after** their transaction commits (best effort:
//! `user_notifications` is the durable history clients reload on reconnect).
//! Events go to the Redis channel `edutracer:user:{user_id}` so every API
//! instance receives them; each instance forwards them to its own WebSocket
//! connections (see [`Hub`]).

use serde::Serialize;
use uuid::Uuid;

/// Redis channel prefix; the user id follows.
pub const CHANNEL_PREFIX: &str = "edutracer:user:";

/// One event for one user in one school.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub school_id: Uuid,
    pub user_id: Uuid,
    pub data: serde_json::Value,
}

pub mod kind {
    /// A student's attendance status was recorded or changed.
    pub const ATTENDANCE_RECORDED: &str = "attendance.recorded";
    /// A row was added to the user's notification history.
    pub const NOTIFICATION_CREATED: &str = "notification.created";
}

/// Publishes events to Redis. Cheap to clone.
#[derive(Clone)]
pub struct Realtime {
    redis: redis::Client,
}

impl Realtime {
    pub fn new(redis: redis::Client) -> Self {
        Self { redis }
    }

    pub fn channel(user_id: Uuid) -> String {
        format!("{CHANNEL_PREFIX}{user_id}")
    }

    /// Publishes every event; failures are logged, never returned (the data
    /// change is already committed).
    pub async fn publish(&self, events: &[Event]) {
        if events.is_empty() {
            return;
        }
        let result: redis::RedisResult<()> = async {
            let mut conn = self.redis.get_multiplexed_async_connection().await?;
            let mut pipe = redis::pipe();
            for event in events {
                let json = serde_json::to_string(event).unwrap_or_default();
                pipe.publish(Self::channel(event.user_id), json).ignore();
            }
            pipe.query_async::<()>(&mut conn).await
        }
        .await;
        if let Err(err) = result {
            tracing::warn!(error = %err, count = events.len(), "cannot publish realtime events");
        }
    }
}
