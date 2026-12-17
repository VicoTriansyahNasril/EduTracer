//! `GET /v1/ws`: realtime events for the signed-in user in the selected
//! school. Authenticated with the `Authorization: Bearer` header before the
//! upgrade (tokens are never accepted in the query string). The server only
//! sends; client messages other than close are ignored.

use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::extract::SchoolUser;
use crate::db;
use crate::error::{ApiError, Problem};
use crate::realtime::Subscription;
use crate::routes::school::current_roles;
use crate::state::AppState;

const PING_EVERY: Duration = Duration::from_secs(30);

/// Opens the event stream. Frames are JSON text: `{type, school_id,
/// user_id, data}` with `type` `attendance.recorded` or
/// `notification.created`; only events of the token's school are sent.
#[utoipa::path(get, path = "/v1/ws", tag = "realtime",
    security(("bearer" = [])),
    responses(
        (status = 101, description = "Switching to the WebSocket protocol"),
        (status = 401, description = "missing-token | invalid-token", body = Problem),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
    ))]
pub async fn ws(
    State(state): State<AppState>,
    user: SchoolUser,
    upgrade: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    current_roles(&mut tx).await?;
    tx.commit().await?;
    let subscription = state.realtime.subscribe(user.user_id).await;
    let school = user.school_id;
    Ok(upgrade.on_upgrade(move |socket| stream(socket, subscription, school)))
}

#[derive(Deserialize)]
struct Head {
    school_id: Uuid,
}

async fn stream(mut socket: WebSocket, mut events: Subscription, school: Uuid) {
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.tick().await;
    loop {
        tokio::select! {
            event = events.recv() => {
                let Some(json) = event else { break };
                let same_school = serde_json::from_str::<Head>(&json)
                    .is_ok_and(|h| h.school_id == school);
                if same_school && socket.send(Message::Text(json.as_ref().into())).await.is_err() {
                    break;
                }
            }
            incoming = socket.recv() => match incoming {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break,
                Some(Ok(_)) => {}
            },
            _ = ping.tick() => {
                if socket.send(Message::Ping(Default::default())).await.is_err() {
                    break;
                }
            }
        }
    }
}
