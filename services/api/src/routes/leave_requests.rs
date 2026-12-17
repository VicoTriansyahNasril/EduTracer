//! Leave requests (surat izin).
//!
//! - submit: a student for themselves, or a parent for a linked child
//!   ([`effective_student`]); up to 30 days, not starting more than 30 days
//!   ago, up to 5 attachments (uploads with purpose `leave_request`);
//! - see: the student, their active guardians, the homeroom teacher of the
//!   student's class in the active year, school admins (others get `404`);
//! - review (approve/reject a pending request): school admins and that
//!   homeroom teacher. Approval turns the student's `absent` records in the
//!   range into `sick` (kind sick) or `excused` (otherwise);
//! - cancel: the requester, while pending.
//!
//! Submitting notifies the homeroom teacher (`leave.submitted`); a review
//! notifies the student and their guardians (`leave.reviewed`).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use domain::{AttachmentPurpose, LeaveKind, LeaveStatus, SchoolRole};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::attendance::notify::date_label;
use crate::auth::extract::SchoolUser;
use crate::db::{self, Tx};
use crate::error::{ApiError, ApiJson, ApiQuery, Problem};
use crate::guardians::{effective_student, student_and_guardians};
use crate::notifications::{self, NewNotification};
use crate::realtime::{Event, kind};
use crate::routes::academic::{ClassRef, PersonRef};
use crate::routes::school::current_roles;
use crate::routes::uploads::{ATTACHMENT_COLUMNS, Attachment, AttachmentRow};
use crate::state::AppState;

/// Longest range, in days (inclusive).
const MAX_DAYS: i64 = 30;
/// Earliest start, in days before today.
const MAX_DAYS_BACK: i64 = 30;
const MAX_ATTACHMENTS: usize = 5;
const MAX_REASON: usize = 2000;
const APPROVED_NOTE: &str = "Surat izin disetujui";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/leave-requests", get(list).post(create))
        .route("/leave-requests/{id}", get(detail))
        .route("/leave-requests/{id}/cancel", post(cancel))
        .route("/leave-requests/{id}/review", post(review))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LeaveRequest {
    pub id: Uuid,
    pub student: PersonRef,
    /// The student's class in the active academic year.
    pub class: Option<ClassRef>,
    /// The student or a guardian; `null` if that account was deleted.
    pub requested_by: Option<PersonRef>,
    pub kind: LeaveKind,
    pub starts_on: NaiveDate,
    /// Inclusive.
    pub ends_on: NaiveDate,
    /// Days in the range (inclusive).
    pub days: i64,
    pub reason: String,
    pub status: LeaveStatus,
    pub reviewed_by: Option<PersonRef>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub review_note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub attachment_count: i64,
    /// The caller requested it and it is still pending.
    pub can_cancel: bool,
    /// The caller may approve or reject it (pending only).
    pub can_review: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LeaveRequestDetail {
    pub request: LeaveRequest,
    pub attachments: Vec<Attachment>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LeaveRequestPage {
    pub items: Vec<LeaveRequest>,
    pub next_cursor: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateLeaveRequest {
    /// The child (parents). Students omit it (or send their own id).
    pub student_id: Option<Uuid>,
    pub kind: LeaveKind,
    pub starts_on: NaiveDate,
    /// Inclusive; at most 30 days after `starts_on` counting both ends.
    pub ends_on: NaiveDate,
    /// 1–2000 characters.
    pub reason: String,
    /// The caller's unattached uploads with purpose `leave_request`; at most 5.
    #[serde(default)]
    pub attachment_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReviewLeaveRequest {
    /// `approved` or `rejected`.
    pub decision: LeaveStatus,
    /// Up to 2000 characters.
    pub note: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct LeaveRequestsQuery {
    pub status: Option<LeaveStatus>,
    /// Only this student's requests.
    pub student_id: Option<Uuid>,
    /// Page size (1–100, default 50).
    pub limit: Option<i64>,
    /// `next_cursor` from the previous page.
    pub cursor: Option<Uuid>,
}

/// The caller's roles, used for visibility and permissions.
#[derive(Debug, Clone, Copy)]
struct Access {
    me: Uuid,
    admin: bool,
    teacher: bool,
    student: bool,
    parent: bool,
}

impl Access {
    async fn load(tx: &mut Tx, me: Uuid) -> Result<Self, ApiError> {
        let roles = current_roles(tx).await?;
        Ok(Self {
            me,
            admin: roles.contains(&SchoolRole::SchoolAdmin),
            teacher: roles.contains(&SchoolRole::Teacher),
            student: roles.contains(&SchoolRole::Student),
            parent: roles.contains(&SchoolRole::Parent),
        })
    }

    fn is_reviewer(&self, row: &Row) -> bool {
        self.admin || (self.teacher && row.homeroom_teacher_id == Some(self.me))
    }
}

#[derive(Debug, sqlx::FromRow)]
struct Row {
    id: Uuid,
    school_id: Uuid,
    student_id: Uuid,
    student_name: String,
    class_id: Option<Uuid>,
    class_name: Option<String>,
    homeroom_teacher_id: Option<Uuid>,
    requested_by: Option<Uuid>,
    requester_name: Option<String>,
    kind: String,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
    reason: String,
    status: String,
    reviewed_by: Option<Uuid>,
    reviewer_name: Option<String>,
    reviewed_at: Option<DateTime<Utc>>,
    review_note: Option<String>,
    created_at: DateTime<Utc>,
    attachment_count: i64,
}

fn person(id: Option<Uuid>, name: Option<String>) -> Option<PersonRef> {
    id.zip(name).map(|(id, name)| PersonRef { id, name })
}

impl Row {
    fn kind(&self) -> Result<LeaveKind, ApiError> {
        self.kind
            .parse()
            .map_err(|e: domain::UnknownValue| ApiError::Internal(e.into()))
    }

    fn status(&self) -> Result<LeaveStatus, ApiError> {
        self.status
            .parse()
            .map_err(|e: domain::UnknownValue| ApiError::Internal(e.into()))
    }

    fn into_request(self, access: &Access) -> Result<LeaveRequest, ApiError> {
        let status = self.status()?;
        let pending = status == LeaveStatus::Pending;
        Ok(LeaveRequest {
            can_cancel: pending && self.requested_by == Some(access.me),
            can_review: pending && access.is_reviewer(&self),
            kind: self.kind()?,
            status,
            id: self.id,
            student: PersonRef {
                id: self.student_id,
                name: self.student_name,
            },
            class: self
                .class_id
                .zip(self.class_name)
                .map(|(id, name)| ClassRef { id, name }),
            requested_by: person(self.requested_by, self.requester_name),
            days: (self.ends_on - self.starts_on).num_days() + 1,
            starts_on: self.starts_on,
            ends_on: self.ends_on,
            reason: self.reason,
            reviewed_by: person(self.reviewed_by, self.reviewer_name),
            reviewed_at: self.reviewed_at,
            review_note: self.review_note,
            created_at: self.created_at,
            attachment_count: self.attachment_count,
        })
    }

    /// `Sakit · Senin, 14 Desember 2026 – Selasa, 15 Desember 2026`.
    fn summary(&self) -> Result<String, ApiError> {
        let range = if self.starts_on == self.ends_on {
            date_label(self.starts_on)
        } else {
            format!(
                "{} – {}",
                date_label(self.starts_on),
                date_label(self.ends_on)
            )
        };
        Ok(format!("{} · {range}", self.kind()?.label_id()))
    }
}

/// Select list; `$1..$4` = admin, teacher, student, parent flags of the caller.
macro_rules! leave_select {
    () => {
        "SELECT l.id, l.school_id, l.student_id, st.name AS student_name,
                c.id AS class_id, c.name AS class_name, c.homeroom_teacher_id,
                l.requested_by, rq.name AS requester_name, l.kind, l.starts_on, l.ends_on, l.reason,
                l.status, l.reviewed_by, rv.name AS reviewer_name, l.reviewed_at, l.review_note,
                l.created_at,
                (SELECT count(*) FROM attachments f WHERE f.leave_request_id = l.id) AS attachment_count
         FROM leave_requests l
         JOIN users st ON st.id = l.student_id
         LEFT JOIN users rq ON rq.id = l.requested_by
         LEFT JOIN users rv ON rv.id = l.reviewed_by
         LEFT JOIN LATERAL (
             SELECT c.id, c.name, c.homeroom_teacher_id FROM class_enrollments e
             JOIN classes c ON c.id = e.class_id
             JOIN academic_years y ON y.id = c.academic_year_id AND y.is_active
             WHERE e.student_id = l.student_id LIMIT 1) c ON true
         WHERE ($1 OR ($2 AND c.homeroom_teacher_id = app_current_user())
                OR ($3 AND l.student_id = app_current_user())
                OR ($4 AND EXISTS (
                    SELECT 1 FROM guardianships g
                    WHERE g.parent_id = app_current_user() AND g.student_id = l.student_id
                      AND g.status = 'active')))"
    };
}

fn bind_access<'q, O>(
    q: sqlx::query::QueryAs<'q, sqlx::Postgres, O, sqlx::postgres::PgArguments>,
    a: &Access,
) -> sqlx::query::QueryAs<'q, sqlx::Postgres, O, sqlx::postgres::PgArguments> {
    q.bind(a.admin)
        .bind(a.teacher)
        .bind(a.student)
        .bind(a.parent)
}

/// The request `id` if the caller may see it.
async fn load_visible(
    tx: &mut Tx,
    access: &Access,
    id: Uuid,
    for_update: bool,
) -> Result<Option<Row>, ApiError> {
    let sql = if for_update {
        concat!(leave_select!(), " AND l.id = $5 FOR UPDATE OF l")
    } else {
        concat!(leave_select!(), " AND l.id = $5")
    };
    Ok(bind_access(sqlx::query_as(sql), access)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?)
}

/// Whether the caller may see leave request `id` (attachment downloads).
pub async fn is_visible(tx: &mut Tx, me: Uuid, id: Uuid) -> Result<bool, ApiError> {
    let access = Access::load(tx, me).await?;
    Ok(load_visible(tx, &access, id, false).await?.is_some())
}

async fn attachments_of(tx: &mut Tx, id: Uuid) -> Result<Vec<Attachment>, ApiError> {
    let rows: Vec<AttachmentRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {ATTACHMENT_COLUMNS} FROM attachments f
         WHERE f.leave_request_id = $1 ORDER BY f.created_at, f.id"
    )))
    .bind(id)
    .fetch_all(&mut **tx)
    .await?;
    rows.into_iter()
        .map(AttachmentRow::into_attachment)
        .collect()
}

async fn detail_of(tx: &mut Tx, access: &Access, id: Uuid) -> Result<LeaveRequestDetail, ApiError> {
    let row = load_visible(tx, access, id, false)
        .await?
        .ok_or(ApiError::NotFound)?;
    let attachments = attachments_of(tx, id).await?;
    Ok(LeaveRequestDetail {
        request: row.into_request(access)?,
        attachments,
    })
}

fn clean_text(value: &str, field: &str) -> Result<String, ApiError> {
    let t = value.trim();
    if t.is_empty() || t.chars().count() > MAX_REASON {
        return Err(ApiError::BadRequest(format!(
            "{field} must be 1-{MAX_REASON} characters"
        )));
    }
    Ok(t.to_owned())
}

fn dedup(ids: &[Uuid]) -> Result<Vec<Uuid>, ApiError> {
    let mut out: Vec<Uuid> = Vec::with_capacity(ids.len());
    for id in ids {
        if !out.contains(id) {
            out.push(*id);
        }
    }
    if out.len() > MAX_ATTACHMENTS {
        return Err(ApiError::Rejected("too-many-attachments"));
    }
    Ok(out)
}

/// Checks the range against today (school timezone).
fn check_range(starts_on: NaiveDate, ends_on: NaiveDate, today: NaiveDate) -> Result<(), ApiError> {
    if starts_on > ends_on {
        return Err(ApiError::Rejected("invalid-date-range"));
    }
    if (ends_on - starts_on).num_days() + 1 > MAX_DAYS {
        return Err(ApiError::Rejected("range-too-long"));
    }
    if starts_on < today - chrono::Duration::days(MAX_DAYS_BACK) {
        return Err(ApiError::Rejected("too-far-in-past"));
    }
    Ok(())
}

/// Submits a leave request for the caller (student) or a linked child (parent).
#[utoipa::path(post, path = "/v1/leave-requests", tag = "leave",
    security(("bearer" = [])),
    request_body = CreateLeaveRequest,
    responses(
        (status = 201, description = "Submitted (pending)", body = LeaveRequestDetail),
        (status = 400, description = "invalid-date-range | range-too-long | too-far-in-past | invalid-attachment | too-many-attachments | bad-request", body = Problem),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 404, description = "Not a linked child", body = Problem),
    ))]
pub async fn create(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiJson(req): ApiJson<CreateLeaveRequest>,
) -> Result<(StatusCode, Json<LeaveRequestDetail>), ApiError> {
    let files = dedup(&req.attachment_ids)?;
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let student = effective_student(&mut tx, user.user_id, req.student_id).await?;
    let reason = clean_text(&req.reason, "reason")?;
    let today: NaiveDate = sqlx::query_scalar(
        "SELECT (now() AT TIME ZONE timezone)::date FROM schools WHERE id = app_current_school()",
    )
    .fetch_one(&mut *tx)
    .await?;
    check_range(req.starts_on, req.ends_on, today)?;

    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO leave_requests (school_id, student_id, requested_by, kind, starts_on, ends_on,
                                     reason, status, created_at, updated_at)
         VALUES (app_current_school(), $1, app_current_user(), $2, $3, $4, $5, 'pending', now(), now())
         RETURNING id",
    )
    .bind(student)
    .bind(req.kind.as_str())
    .bind(req.starts_on)
    .bind(req.ends_on)
    .bind(&reason)
    .fetch_one(&mut *tx)
    .await?;
    let attached = sqlx::query(
        "UPDATE attachments SET leave_request_id = $1, updated_at = now()
         WHERE id = ANY($2) AND purpose = $3 AND uploaded_by = app_current_user()
           AND assignment_id IS NULL AND submission_id IS NULL AND leave_request_id IS NULL",
    )
    .bind(id)
    .bind(&files)
    .bind(AttachmentPurpose::LeaveRequest.as_str())
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if attached != files.len() as u64 {
        return Err(ApiError::Rejected("invalid-attachment"));
    }

    let access = Access::load(&mut tx, user.user_id).await?;
    let row = load_visible(&mut tx, &access, id, false)
        .await?
        .ok_or_else(|| ApiError::Internal(anyhow::anyhow!("new leave request not visible")))?;
    let events = notify_submitted(&mut tx, &row).await?;
    let out = LeaveRequestDetail {
        attachments: attachments_of(&mut tx, id).await?,
        request: row.into_request(&access)?,
    };
    tx.commit().await?;
    state.realtime.publish(&events).await;
    Ok((StatusCode::CREATED, Json(out)))
}

async fn notify_submitted(tx: &mut Tx, row: &Row) -> Result<Vec<Event>, ApiError> {
    let Some(teacher) = row
        .homeroom_teacher_id
        .filter(|t| Some(*t) != row.requested_by)
    else {
        return Ok(vec![]);
    };
    let mut data = serde_json::Map::new();
    data.insert("leave_request_id".into(), json!(row.id));
    data.insert("student_id".into(), json!(row.student_id));
    let item = NewNotification {
        user_id: teacher,
        kind: kind::LEAVE_SUBMITTED,
        title: format!("Surat izin {}", row.student_name),
        body: row.summary()?,
        data,
    };
    notifications::queue(tx, row.school_id, vec![item]).await
}

/// Leave requests the caller may see, newest first.
#[utoipa::path(get, path = "/v1/leave-requests", tag = "leave",
    security(("bearer" = [])),
    params(LeaveRequestsQuery),
    responses(
        (status = 200, description = "One page of leave requests", body = LeaveRequestPage),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
    ))]
pub async fn list(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiQuery(query): ApiQuery<LeaveRequestsQuery>,
) -> Result<Json<LeaveRequestPage>, ApiError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let access = Access::load(&mut tx, user.user_id).await?;
    let rows: Vec<Row> = bind_access(
        sqlx::query_as(concat!(
            leave_select!(),
            " AND ($5::text IS NULL OR l.status = $5)
              AND ($6::uuid IS NULL OR l.student_id = $6)
              AND ($7::uuid IS NULL OR l.id < $7)
            ORDER BY l.id DESC LIMIT $8"
        )),
        &access,
    )
    .bind(query.status.map(|s| s.as_str()))
    .bind(query.student_id)
    .bind(query.cursor)
    .bind(limit + 1)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let has_more = rows.len() as i64 > limit;
    let items = rows
        .into_iter()
        .take(limit as usize)
        .map(|r| r.into_request(&access))
        .collect::<Result<Vec<_>, _>>()?;
    let next_cursor = if has_more {
        items.last().map(|r| r.id)
    } else {
        None
    };
    Ok(Json(LeaveRequestPage { items, next_cursor }))
}

/// One leave request with its attachments.
#[utoipa::path(get, path = "/v1/leave-requests/{id}", tag = "leave",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Leave request id")),
    responses(
        (status = 200, description = "Leave request", body = LeaveRequestDetail),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
        (status = 404, description = "Not found or not visible", body = Problem),
    ))]
pub async fn detail(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<Json<LeaveRequestDetail>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let access = Access::load(&mut tx, user.user_id).await?;
    let out = detail_of(&mut tx, &access, id).await?;
    tx.commit().await?;
    Ok(Json(out))
}

/// Cancels a pending request (the requester only).
#[utoipa::path(post, path = "/v1/leave-requests/{id}/cancel", tag = "leave",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Leave request id")),
    responses(
        (status = 200, description = "Cancelled", body = LeaveRequestDetail),
        (status = 403, description = "school-not-selected | not-a-member | not-requester", body = Problem),
        (status = 404, description = "Not found or not visible", body = Problem),
        (status = 409, description = "not-pending", body = Problem),
    ))]
pub async fn cancel(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<Json<LeaveRequestDetail>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let access = Access::load(&mut tx, user.user_id).await?;
    let row = load_visible(&mut tx, &access, id, true)
        .await?
        .ok_or(ApiError::NotFound)?;
    if row.requested_by != Some(user.user_id) {
        return Err(ApiError::Forbidden("not-requester"));
    }
    if row.status()? != LeaveStatus::Pending {
        return Err(ApiError::Conflict("not-pending"));
    }
    sqlx::query("UPDATE leave_requests SET status = 'cancelled', updated_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let out = detail_of(&mut tx, &access, id).await?;
    tx.commit().await?;
    Ok(Json(out))
}

/// Approves or rejects a pending request (school admin or the student's
/// homeroom teacher). Approval marks the student's `absent` records dated
/// in the range as `sick` / `excused` (source `system`).
#[utoipa::path(post, path = "/v1/leave-requests/{id}/review", tag = "leave",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Leave request id")),
    request_body = ReviewLeaveRequest,
    responses(
        (status = 200, description = "Reviewed", body = LeaveRequestDetail),
        (status = 400, description = "bad-request", body = Problem),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 404, description = "Not found or not visible", body = Problem),
        (status = 409, description = "not-pending", body = Problem),
    ))]
pub async fn review(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
    ApiJson(req): ApiJson<ReviewLeaveRequest>,
) -> Result<Json<LeaveRequestDetail>, ApiError> {
    if !matches!(req.decision, LeaveStatus::Approved | LeaveStatus::Rejected) {
        return Err(ApiError::BadRequest(
            "decision must be approved or rejected".into(),
        ));
    }
    let note = match req.note.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(n) => Some(clean_text(n, "note")?),
    };
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let access = Access::load(&mut tx, user.user_id).await?;
    let row = load_visible(&mut tx, &access, id, true)
        .await?
        .ok_or(ApiError::NotFound)?;
    if !access.is_reviewer(&row) {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    if row.status()? != LeaveStatus::Pending {
        return Err(ApiError::Conflict("not-pending"));
    }
    sqlx::query(
        "UPDATE leave_requests SET status = $2, reviewed_by = app_current_user(), reviewed_at = now(),
                review_note = $3, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(req.decision.as_str())
    .bind(&note)
    .execute(&mut *tx)
    .await?;
    if req.decision == LeaveStatus::Approved {
        let status = match row.kind()? {
            LeaveKind::Sick => domain::AttendanceStatus::Sick,
            LeaveKind::Excused | LeaveKind::Other => domain::AttendanceStatus::Excused,
        };
        sqlx::query(
            "UPDATE attendance_records r
             SET status = $2, source = 'system', note = $5, recorded_by = app_current_user(),
                 recorded_at = now(), updated_at = now()
             FROM attendance_sessions s
             WHERE s.id = r.session_id AND r.student_id = $1 AND r.status = 'absent'
               AND s.session_date BETWEEN $3 AND $4",
        )
        .bind(row.student_id)
        .bind(status.as_str())
        .bind(row.starts_on)
        .bind(row.ends_on)
        .bind(APPROVED_NOTE)
        .execute(&mut *tx)
        .await?;
    }
    let events = notify_reviewed(&mut tx, &row, req.decision).await?;
    let out = detail_of(&mut tx, &access, id).await?;
    tx.commit().await?;
    state.realtime.publish(&events).await;
    Ok(Json(out))
}

async fn notify_reviewed(
    tx: &mut Tx,
    row: &Row,
    decision: LeaveStatus,
) -> Result<Vec<Event>, ApiError> {
    let title = if decision == LeaveStatus::Approved {
        format!("Surat izin {} disetujui", row.student_name)
    } else {
        format!("Surat izin {} ditolak", row.student_name)
    };
    let body = row.summary()?;
    let mut data = serde_json::Map::new();
    data.insert("leave_request_id".into(), json!(row.id));
    data.insert("student_id".into(), json!(row.student_id));
    data.insert("status".into(), json!(decision));
    let items = student_and_guardians(tx, row.student_id)
        .await?
        .into_iter()
        .map(|user_id| NewNotification {
            user_id,
            kind: kind::LEAVE_REVIEWED,
            title: title.clone(),
            body: body.clone(),
            data: data.clone(),
        })
        .collect();
    notifications::queue(tx, row.school_id, items).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn ranges_are_limited() {
        let today = d("2026-12-17");
        assert!(check_range(d("2026-11-17"), d("2026-12-16"), today).is_ok());
        assert!(matches!(
            check_range(d("2026-11-16"), d("2026-11-16"), today),
            Err(ApiError::Rejected("too-far-in-past"))
        ));
        assert!(matches!(
            check_range(d("2026-12-17"), d("2027-01-16"), today),
            Err(ApiError::Rejected("range-too-long"))
        ));
        assert!(matches!(
            check_range(d("2026-12-18"), d("2026-12-17"), today),
            Err(ApiError::Rejected("invalid-date-range"))
        ));
    }
}
