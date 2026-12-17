use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::{Modify, OpenApi};

use crate::auth::session::{Membership, TokenResponse};
use crate::error::Problem;
use crate::routes::{academic, auth, health, me, school, v1};

#[derive(OpenApi)]
#[openapi(
    info(title = "EduTracer API", description = "Mobile API for EduTracer (parents, teachers, students)."),
    paths(
        health::health, health::ready, v1::info,
        auth::login, auth::refresh, auth::switch_school, auth::logout, me::me,
        school::school, school::members,
        academic::active_academic_year, academic::classes, academic::class_detail,
        academic::class_schedule, academic::weekly_schedule,
    ),
    components(schemas(
        health::Health, health::Readiness, v1::ApiInfo, Problem,
        auth::LoginRequest, auth::RefreshRequest, auth::SwitchSchoolRequest,
        TokenResponse, Membership, me::Me, domain::SchoolRole,
        school::School, school::Member, school::MemberPage,
        academic::AcademicYear, academic::Term, academic::ClassSummary, academic::ClassPage,
        academic::ClassDetail, academic::ClassSubjectItem, academic::ScheduleSlot,
        academic::WeeklySchedule, academic::ScheduleRole, academic::PersonRef,
        academic::SubjectRef, academic::ClassRef,
    )),
    modifiers(&BearerAuth),
    tags(
        (name = "system", description = "Health and metadata"),
        (name = "auth", description = "Sessions: login, token refresh, school selection"),
        (name = "school", description = "Data of the selected school"),
        (name = "academic", description = "Academic years, classes and schedules (read only)"),
    )
)]
pub struct ApiDoc;

struct BearerAuth;

impl Modify for BearerAuth {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "bearer",
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .bearer_format("JWT")
                    .build(),
            ),
        );
    }
}

/// The OpenAPI document as pretty JSON (exported to `contracts/openapi.json`).
pub fn openapi_json() -> String {
    ApiDoc::openapi()
        .to_pretty_json()
        .expect("OpenAPI document serializes")
}
