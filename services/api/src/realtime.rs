//! Realtime events for connected mobile clients.
//!
//! Handlers publish events **after** their transaction commits (best effort:
//! `user_notifications` is the durable history clients reload on reconnect).
//! Events go to the Redis channel `edutracer:user:{user_id}` so every API
//! instance receives them. Each instance runs one `PSUBSCRIBE
//! edutracer:user:*` task (started on the first WebSocket) and forwards
//! messages to the local subscribers of that user through in-memory
//! broadcast channels.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use serde::Serialize;
use tokio::sync::{OnceCell, broadcast, watch};
use uuid::Uuid;

/// Redis channel prefix; the user id follows.
pub const CHANNEL_PREFIX: &str = "edutracer:user:";
/// Buffered events per user before a slow connection starts skipping.
const PER_USER_BUFFER: usize = 64;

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
    /// A new assignment for the student's class (notification kind).
    pub const ASSIGNMENT_CREATED: &str = "assignment.created";
    /// The student's submission was graded (notification kind).
    pub const ASSIGNMENT_GRADED: &str = "assignment.graded";
    /// The assignment is due soon and the student has not submitted
    /// (notification kind, written by the worker; once per due date).
    pub const ASSIGNMENT_DUE_SOON: &str = "assignment.due_soon";
    /// A score was entered or changed for the student (notification kind).
    pub const GRADE_RECORDED: &str = "grade.recorded";
    /// The student's report card was published (notification kind, written
    /// by the worker).
    pub const REPORT_CARD_PUBLISHED: &str = "report_card.published";
    /// A leave request waits for review (homeroom teachers).
    pub const LEAVE_SUBMITTED: &str = "leave.submitted";
    /// A leave request was approved or rejected (student and guardians).
    pub const LEAVE_REVIEWED: &str = "leave.reviewed";
    /// An announcement was published (stored by Laravel; no realtime event).
    pub const ANNOUNCEMENT_PUBLISHED: &str = "announcement.published";
}

type Senders = Mutex<HashMap<Uuid, broadcast::Sender<Arc<str>>>>;

struct Inner {
    redis: redis::Client,
    senders: Senders,
    started: OnceCell<()>,
    /// `true` while the PSUBSCRIBE is active.
    ready: watch::Sender<bool>,
}

/// Publishes events to Redis and fans incoming ones out to local
/// subscribers. Cheap to clone.
#[derive(Clone)]
pub struct Realtime {
    inner: Arc<Inner>,
}

impl Realtime {
    pub fn new(redis: redis::Client) -> Self {
        Self {
            inner: Arc::new(Inner {
                redis,
                senders: Mutex::new(HashMap::new()),
                started: OnceCell::new(),
                ready: watch::channel(false).0,
            }),
        }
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
            let mut conn = self.inner.redis.get_multiplexed_async_connection().await?;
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

    /// Subscribes to the events of `user_id` on this instance. Starts the
    /// Redis listener on first use and waits (up to 2 s) until it is
    /// subscribed, so events published right after this returns arrive.
    pub async fn subscribe(&self, user_id: Uuid) -> Subscription {
        self.inner
            .started
            .get_or_init(|| async {
                tokio::spawn(listen(self.inner.clone()));
            })
            .await;
        let mut ready = self.inner.ready.subscribe();
        let _ = tokio::time::timeout(Duration::from_secs(2), ready.wait_for(|r| *r)).await;

        let rx = {
            let mut senders = self.inner.senders.lock().expect("senders lock");
            senders
                .entry(user_id)
                .or_insert_with(|| broadcast::channel(PER_USER_BUFFER).0)
                .subscribe()
        };
        Subscription {
            user_id,
            rx: Some(rx),
            inner: self.inner.clone(),
        }
    }
}

/// Events for one user; unregisters itself when dropped.
pub struct Subscription {
    user_id: Uuid,
    rx: Option<broadcast::Receiver<Arc<str>>>,
    inner: Arc<Inner>,
}

impl Subscription {
    /// Next event JSON; `None` when the hub is gone. Skips over events a
    /// slow reader missed (clients reload history on demand).
    pub async fn recv(&mut self) -> Option<Arc<str>> {
        let rx = self.rx.as_mut()?;
        loop {
            match rx.recv().await {
                Ok(msg) => return Some(msg),
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    tracing::debug!(skipped = n, "realtime subscriber lagged");
                }
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        drop(self.rx.take());
        let mut senders = self.inner.senders.lock().expect("senders lock");
        if senders
            .get(&self.user_id)
            .is_some_and(|tx| tx.receiver_count() == 0)
        {
            senders.remove(&self.user_id);
        }
    }
}

/// Keeps one PSUBSCRIBE alive (reconnecting with backoff) and routes
/// messages to local subscribers.
async fn listen(inner: Arc<Inner>) {
    let mut backoff = Duration::from_millis(500);
    loop {
        match inner.redis.get_async_pubsub().await {
            Ok(mut pubsub) => match pubsub.psubscribe(format!("{CHANNEL_PREFIX}*")).await {
                Ok(()) => {
                    backoff = Duration::from_millis(500);
                    inner.ready.send_replace(true);
                    let mut stream = pubsub.on_message();
                    while let Some(msg) = stream.next().await {
                        let Some(user_id) = msg
                            .get_channel_name()
                            .strip_prefix(CHANNEL_PREFIX)
                            .and_then(|id| id.parse::<Uuid>().ok())
                        else {
                            continue;
                        };
                        let Ok(payload) = msg.get_payload::<String>() else {
                            continue;
                        };
                        let senders = inner.senders.lock().expect("senders lock");
                        if let Some(tx) = senders.get(&user_id) {
                            let _ = tx.send(Arc::from(payload));
                        }
                    }
                    inner.ready.send_replace(false);
                    tracing::warn!("realtime subscription ended; reconnecting");
                }
                Err(err) => tracing::warn!(error = %err, "PSUBSCRIBE failed"),
            },
            Err(err) => tracing::warn!(error = %err, "cannot connect realtime listener"),
        }
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(Duration::from_secs(30));
    }
}
