use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use utoipa::ToSchema;

use crate::state::AppState;

#[derive(Debug, Serialize, ToSchema)]
pub struct ApiInfo {
    pub name: &'static str,
    pub version: &'static str,
}

/// Versioned API root; feature routers are nested here.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(info))
        .nest("/auth", super::auth::router())
        .route("/me", get(super::me::me))
        .merge(super::school::router())
        .merge(super::academic::router())
        .merge(super::attendance::router())
        .merge(super::notifications::router())
        .merge(super::uploads::router())
        .merge(super::assignments::router())
        .merge(super::grades::router())
        .merge(super::report_cards::router())
        .merge(super::guardians::router())
        .merge(super::leave_requests::router())
        .merge(super::announcements::router())
        .route("/ws", get(super::ws::ws))
}

/// Basic information about API v1.
#[utoipa::path(get, path = "/v1", tag = "system",
    responses((status = 200, description = "API information", body = ApiInfo)))]
pub async fn info() -> Json<ApiInfo> {
    Json(ApiInfo {
        name: "edutracer-api",
        version: env!("CARGO_PKG_VERSION"),
    })
}
