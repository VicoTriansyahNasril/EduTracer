//! Push delivery for `push.notify` jobs, behind the [`PushSender`] interface.
//!
//! Senders:
//! - [`LogSender`] (`PUSH_PROVIDER=log`, the default): logs each message and
//!   reports success. Used in development and CI.
//! - [`RecordingSender`]: records messages and returns scripted outcomes; for
//!   tests.
//! - FCM HTTP v1 (`PUSH_PROVIDER=fcm`): not implemented yet. It needs a
//!   Firebase project id (`FCM_PROJECT_ID`) and a service account JSON with
//!   the `firebase.messaging` scope (`GOOGLE_APPLICATION_CREDENTIALS`, a path
//!   to a file kept outside the repo), exchanges a signed JWT for an OAuth
//!   access token and POSTs to
//!   `https://fcm.googleapis.com/v1/projects/{project}/messages:send`. FCM
//!   `UNREGISTERED`/`INVALID_ARGUMENT` map to [`SendOutcome::InvalidToken`],
//!   `429`/`5xx`/timeouts to [`SendOutcome::Transient`].

use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use domain::PushNotify;
use sqlx::PgPool;
use uuid::Uuid;

use crate::outbox::Outcome;

/// One message to one device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushMessage {
    pub token: String,
    pub title: String,
    pub body: String,
    /// FCM data payload (string values only).
    pub data: BTreeMap<String, String>,
}

/// Result of sending one message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendOutcome {
    Sent,
    /// The token is no longer valid; it is deleted.
    InvalidToken,
    /// Temporary failure (rate limit, outage, timeout).
    Transient(String),
}

pub type SendFuture<'a> = Pin<Box<dyn Future<Output = SendOutcome> + Send + 'a>>;

/// Delivers push messages to devices (FCM in production).
pub trait PushSender: Send + Sync {
    fn send<'a>(&'a self, message: &'a PushMessage) -> SendFuture<'a>;
}

/// Logs messages instead of sending them.
#[derive(Debug, Default, Clone, Copy)]
pub struct LogSender;

impl PushSender for LogSender {
    fn send<'a>(&'a self, message: &'a PushMessage) -> SendFuture<'a> {
        Box::pin(async move {
            // Tokens are credentials of a device: log only a short prefix.
            let prefix: String = message.token.chars().take(8).collect();
            tracing::info!(token_prefix = %prefix, title = %message.title, body = %message.body, "push (log sender)");
            SendOutcome::Sent
        })
    }
}

/// Records every message; outcomes per token can be scripted (default `Sent`).
#[derive(Debug, Default)]
pub struct RecordingSender {
    pub sent: Mutex<Vec<PushMessage>>,
    pub outcomes: Mutex<HashMap<String, SendOutcome>>,
}

impl RecordingSender {
    pub fn script(&self, token: &str, outcome: SendOutcome) {
        self.outcomes
            .lock()
            .expect("outcomes lock")
            .insert(token.to_owned(), outcome);
    }

    pub fn sent(&self) -> Vec<PushMessage> {
        self.sent.lock().expect("sent lock").clone()
    }
}

impl PushSender for RecordingSender {
    fn send<'a>(&'a self, message: &'a PushMessage) -> SendFuture<'a> {
        Box::pin(async move {
            self.sent.lock().expect("sent lock").push(message.clone());
            self.outcomes
                .lock()
                .expect("outcomes lock")
                .get(&message.token)
                .cloned()
                .unwrap_or(SendOutcome::Sent)
        })
    }
}

fn string_data(data: &serde_json::Map<String, serde_json::Value>) -> BTreeMap<String, String> {
    data.iter()
        .map(|(k, v)| {
            let v = match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            (k.clone(), v)
        })
        .collect()
}

/// Handles one `push.notify` job: sends each item to every device of its
/// user. Invalid tokens are deleted. The job is retried only when every send
/// failed transiently (provider outage); otherwise partial transient failures
/// are logged and dropped so devices that got the message are not pushed
/// twice.
pub async fn deliver(db: &PgPool, sender: &dyn PushSender, payload: &serde_json::Value) -> Outcome {
    let payload: PushNotify = match serde_json::from_value(payload.clone()) {
        Ok(p) => p,
        Err(err) => return Outcome::Dead(format!("invalid push.notify payload: {err}")),
    };
    let users: Vec<Uuid> = payload.items.iter().map(|i| i.user_id).collect();
    let tokens: Vec<(Uuid, String)> = match sqlx::query_as(
        "SELECT user_id, token FROM device_tokens WHERE user_id = ANY($1) ORDER BY token",
    )
    .bind(&users)
    .fetch_all(db)
    .await
    {
        Ok(t) => t,
        Err(err) => return Outcome::Retry(format!("cannot load device tokens: {err}")),
    };

    let mut attempted = 0usize;
    let mut transient: Vec<String> = Vec::new();
    let mut invalid: Vec<String> = Vec::new();
    for item in &payload.items {
        let data = string_data(&item.data);
        for (_, token) in tokens.iter().filter(|(u, _)| *u == item.user_id) {
            attempted += 1;
            let message = PushMessage {
                token: token.clone(),
                title: item.title.clone(),
                body: item.body.clone(),
                data: data.clone(),
            };
            match sender.send(&message).await {
                SendOutcome::Sent => {}
                SendOutcome::InvalidToken => invalid.push(token.clone()),
                SendOutcome::Transient(err) => transient.push(err),
            }
        }
    }

    if !invalid.is_empty()
        && let Err(err) = sqlx::query("DELETE FROM device_tokens WHERE token = ANY($1)")
            .bind(&invalid)
            .execute(db)
            .await
    {
        tracing::warn!(error = %err, "cannot delete invalid device tokens");
    }
    if attempted > 0 && transient.len() == attempted {
        return Outcome::Retry(format!("all {attempted} sends failed: {}", transient[0]));
    }
    if !transient.is_empty() {
        tracing::warn!(
            failed = transient.len(),
            attempted,
            "some pushes failed and are dropped"
        );
    }
    Outcome::Done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_values_become_strings() {
        let mut map = serde_json::Map::new();
        map.insert("a".into(), serde_json::json!("x"));
        map.insert("n".into(), serde_json::json!(3));
        let data = string_data(&map);
        assert_eq!(data["a"], "x");
        assert_eq!(data["n"], "3");
    }
}
