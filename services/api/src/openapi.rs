use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::{Modify, OpenApi};

use crate::auth::session::{Membership, TokenResponse};
use crate::error::Problem;
use crate::notifications::Notification;
use crate::routes::{
    academic, attendance, auth, health, me, notifications, school, uploads, v1, ws,
};
use crate::storage::PresignedRequest;

#[derive(OpenApi)]
#[openapi(
    info(title = "EduTracer API", description = "Mobile API for EduTracer (parents, teachers, students)."),
    paths(
        health::health, health::ready, v1::info,
        auth::login, auth::refresh, auth::switch_school, auth::logout, me::me,
        school::school, school::members,
        academic::active_academic_year, academic::classes, academic::class_detail,
        academic::class_schedule, academic::weekly_schedule,
        attendance::open_session, attendance::list_sessions, attendance::session_detail,
        attendance::save_records, attendance::close_session, attendance::qr_token, attendance::scan,
        attendance::my_records, attendance::my_recap, attendance::class_recap,
        notifications::list, notifications::read_one, notifications::read_all,
        notifications::register_device, notifications::unregister_device, ws::ws,
        uploads::create_upload, uploads::download,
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
        attendance::Session, attendance::Record, attendance::RosterEntry, attendance::SessionDetail,
        attendance::SessionPage, attendance::OpenSessionRequest, attendance::RecordInput,
        attendance::SaveRecordsRequest, attendance::QrToken, attendance::ScanRequest,
        attendance::ScanResult, attendance::MyRecord, attendance::MyRecordPage,
        attendance::StatusCounts, attendance::Recap, attendance::StudentRecap, attendance::ClassRecap,
        domain::AttendanceStatus, domain::AttendanceMethod, domain::SessionStatus, domain::RecordSource,
        Notification, notifications::NotificationPage, notifications::DeviceRequest,
        notifications::UnregisterDeviceRequest, domain::DevicePlatform,
        uploads::Attachment, uploads::UploadRequest, uploads::UploadTicket, PresignedRequest,
        domain::AttachmentPurpose,
    )),
    modifiers(&BearerAuth),
    tags(
        (name = "system", description = "Health and metadata"),
        (name = "auth", description = "Sessions: login, token refresh, school selection"),
        (name = "school", description = "Data of the selected school"),
        (name = "academic", description = "Academic years, classes and schedules (read only)"),
        (name = "attendance", description = "Attendance sessions, QR scanning and recaps"),
        (name = "notifications", description = "Notification history and push devices"),
        (name = "realtime", description = "WebSocket event stream"),
        (name = "files", description = "Attachment uploads and downloads via presigned object-storage URLs"),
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
