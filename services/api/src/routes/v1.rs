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

/// Versioned API root. Feature routers (auth, attendance, ...) are nested here from M1.
pub fn router() -> Router<AppState> {
    Router::new().route("/", get(info))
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
