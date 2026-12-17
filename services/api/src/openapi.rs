use utoipa::OpenApi;

use crate::error::Problem;
use crate::routes::{health, v1};

#[derive(OpenApi)]
#[openapi(
    info(title = "EduTracer API", description = "Mobile API for EduTracer (parents, teachers, students)."),
    paths(health::health, health::ready, v1::info),
    components(schemas(health::Health, health::Readiness, v1::ApiInfo, Problem)),
    tags((name = "system", description = "Health and metadata"))
)]
pub struct ApiDoc;

/// The OpenAPI document as pretty JSON (exported to `contracts/openapi.json`).
pub fn openapi_json() -> String {
    ApiDoc::openapi()
        .to_pretty_json()
        .expect("OpenAPI document serializes")
}
