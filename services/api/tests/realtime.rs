//! WebSocket event stream: authentication before the upgrade, delivery of
//! the user's own events, and no events of other schools or users.

mod common;

use std::time::Duration;

use axum::http::{Method, StatusCode};
use common::TestEnv;
use domain::SchoolRole;
use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use uuid::Uuid;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn token(env: &TestEnv, user: Uuid, school: Uuid, role: SchoolRole) -> String {
    env.state
        .jwt
        .issue(user, Some(school), vec![role], Duration::from_secs(300))
        .unwrap()
}

/// Serves the app on an ephemeral port (WebSockets need a real connection).
async fn serve(env: &TestEnv) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = env.app.clone();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("ws://{addr}/v1/ws")
}

async fn connect(url: &str, bearer: &str) -> Socket {
    let mut req = url.into_client_request().unwrap();
    req.headers_mut()
        .insert("authorization", format!("Bearer {bearer}").parse().unwrap());
    let (socket, res) = tokio_tungstenite::connect_async(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::SWITCHING_PROTOCOLS);
    socket
}

/// Next JSON text frame within `wait`, skipping pings.
async fn next_event(socket: &mut Socket, wait: Duration) -> Option<Value> {
    tokio::time::timeout(wait, async {
        while let Some(msg) = socket.next().await {
            if let Ok(Message::Text(text)) = msg {
                return serde_json::from_str(&text).ok();
            }
        }
        None
    })
    .await
    .ok()
    .flatten()
}

struct Fx {
    a: Uuid,
    b: Uuid,
    teacher: String,
    sari_id: Uuid,
    tono_id: Uuid,
    math: Uuid,
}

/// Teacher teaches MTK in X-1 of school A; Sari and Tono are in X-1. Sari is
/// also a student of school B.
async fn fixture(env: &TestEnv) -> Fx {
    let a = env.seed_school("SMA Realtime A").await;
    let b = env.seed_school("SMA Realtime B").await;
    let (teacher, _) = env.seed_user("Guru", true).await;
    let (sari, _) = env.seed_user("Sari", true).await;
    let (tono, _) = env.seed_user("Tono", true).await;
    env.add_membership(a, teacher, "teacher", "active").await;
    env.add_membership(a, sari, "student", "active").await;
    env.add_membership(b, sari, "student", "active").await;
    env.add_membership(a, tono, "student", "active").await;
    let year = env.seed_academic_year(a, "2026/2027", true).await;
    let class = env.seed_class(a, year, "X-1", None).await;
    let subject = env.seed_subject(a, "MTK", "Matematika").await;
    let math = env
        .seed_class_subject(a, class, subject, Some(teacher))
        .await;
    env.enroll(a, class, sari).await;
    env.enroll(a, class, tono).await;
    Fx {
        a,
        b,
        teacher: token(env, teacher, a, SchoolRole::Teacher),
        sari_id: sari,
        tono_id: tono,
        math,
    }
}

async fn record_sari(env: &TestEnv, fx: &Fx) -> Uuid {
    let (status, _, body) = env
        .request(
            Method::POST,
            "/v1/attendance/sessions",
            Some(&fx.teacher),
            Some(json!({"class_subject_id": fx.math, "method": "manual"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let session: Uuid = body["session"]["id"].as_str().unwrap().parse().unwrap();
    let (status, _, body) = env
        .request(
            Method::PUT,
            &format!("/v1/attendance/sessions/{session}/records"),
            Some(&fx.teacher),
            Some(json!({"records": [{"student_id": fx.sari_id, "status": "present"}]})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    session
}

#[tokio::test]
async fn ws_requires_token() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let (status, headers, body) = env.request(Method::GET, "/v1/ws", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(headers["content-type"], "application/problem+json");
    assert_eq!(body["status"], 401);

    let url = serve(&env).await;
    let mut req = url.into_client_request().unwrap();
    req.headers_mut()
        .insert("authorization", "Bearer forged".parse().unwrap());
    assert!(tokio_tungstenite::connect_async(req).await.is_err());
}

#[tokio::test]
async fn ws_delivers_own_attendance_events() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let url = serve(&env).await;
    let mut sari = connect(&url, &token(&env, fx.sari_id, fx.a, SchoolRole::Student)).await;
    let mut teacher = connect(&url, &fx.teacher).await;

    let session = record_sari(&env, &fx).await;

    let mut kinds = Vec::new();
    for _ in 0..2 {
        let event = next_event(&mut sari, Duration::from_secs(5))
            .await
            .expect("event for the student");
        assert_eq!(event["school_id"], json!(fx.a));
        assert_eq!(event["user_id"], json!(fx.sari_id));
        if event["type"] == "attendance.recorded" {
            assert_eq!(event["data"]["session_id"], json!(session));
            assert_eq!(event["data"]["record"]["status"], "present");
        } else {
            assert_eq!(event["data"]["title"], "Presensi Matematika");
        }
        kinds.push(event["type"].as_str().unwrap().to_owned());
    }
    kinds.sort();
    assert_eq!(kinds, ["attendance.recorded", "notification.created"]);

    let event = next_event(&mut teacher, Duration::from_secs(5))
        .await
        .expect("the teacher sees the roster change");
    assert_eq!(event["type"], "attendance.recorded");
    assert_eq!(event["data"]["record"]["student_id"], json!(fx.sari_id));
}

#[tokio::test]
async fn ws_delivers_only_own_school_and_user_events() {
    let Some(env) = TestEnv::new().await else {
        return;
    };
    let fx = fixture(&env).await;
    let url = serve(&env).await;
    let mut sari_in_b = connect(&url, &token(&env, fx.sari_id, fx.b, SchoolRole::Student)).await;
    let mut tono = connect(&url, &token(&env, fx.tono_id, fx.a, SchoolRole::Student)).await;

    record_sari(&env, &fx).await;

    assert!(
        next_event(&mut sari_in_b, Duration::from_millis(1500))
            .await
            .is_none(),
        "events of school A never reach a school B connection"
    );
    assert!(
        next_event(&mut tono, Duration::from_millis(500))
            .await
            .is_none(),
        "events of another student are not delivered"
    );
}
