//! Attendance (presensi): sessions opened by teachers, records filled
//! manually or by students scanning a rotating QR code, and recaps.
//!
//! Every query runs in `db::scoped` (RLS pins rows and writes to the token's
//! school). Permissions use roles re-read from the database:
//! - open a session: school admin, or the class subject's teacher;
//! - manage (records, close, QR): school admin, the class subject's teacher
//!   or the session's opener;
//! - view a session: managers and the class's homeroom teacher;
//! - scan: a student enrolled in the session's class.
//!
//! Writes add notifications and one push job in the same transaction
//! (`attendance::notify`); realtime events are published after commit.

use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use chrono::{DateTime, Datelike, NaiveDate, NaiveTime, Utc};
use domain::{AttendanceMethod, AttendanceStatus, RecordSource, SchoolRole, SessionStatus};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::attendance::notify::{self, Change, SessionContext};
use crate::attendance::qr;
use crate::auth::extract::SchoolUser;
use crate::db::{self, Tx};
use crate::error::{ApiError, ApiJson, ApiQuery, Problem};
use crate::guardians::effective_student;
use crate::routes::academic::{ClassRef, PersonRef, SubjectRef};
use crate::routes::school::current_roles;
use crate::state::AppState;

/// Most records accepted by one `PUT .../records` request.
pub const MAX_RECORDS_PER_REQUEST: usize = 200;
/// Longest accepted recap range in days.
pub const MAX_RECAP_DAYS: i64 = 366;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/attendance/sessions",
            get(list_sessions).post(open_session),
        )
        .route("/attendance/sessions/{id}", get(session_detail))
        .route("/attendance/sessions/{id}/records", put(save_records))
        .route("/attendance/sessions/{id}/close", post(close_session))
        .route("/attendance/sessions/{id}/qr", get(qr_token))
        .route("/attendance/scan", post(scan))
        .route("/attendance/me/records", get(my_records))
        .route("/attendance/me/recap", get(my_recap))
        .route("/classes/{id}/attendance-recap", get(class_recap))
}

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, ToSchema)]
pub struct Session {
    pub id: Uuid,
    pub class_subject_id: Uuid,
    /// Weekly slot this session belongs to; `null` for ad hoc sessions.
    pub schedule_id: Option<Uuid>,
    /// Day of the session in the school's timezone.
    pub date: NaiveDate,
    pub method: AttendanceMethod,
    pub status: SessionStatus,
    pub opened_at: DateTime<Utc>,
    /// QR scans after this instant are recorded as `late`.
    pub late_after: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub class: ClassRef,
    pub subject: SubjectRef,
    pub teacher: Option<PersonRef>,
    pub opened_by: Option<PersonRef>,
    /// Whether the caller may edit records, close the session and show the QR.
    pub can_manage: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Record {
    pub id: Uuid,
    pub student_id: Uuid,
    pub status: AttendanceStatus,
    pub source: RecordSource,
    pub recorded_at: DateTime<Utc>,
    pub note: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RosterEntry {
    pub student: PersonRef,
    /// `null` while the student has no record in this session.
    pub record: Option<Record>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SessionDetail {
    pub session: Session,
    /// Students enrolled in the class, by name.
    pub roster: Vec<RosterEntry>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SessionPage {
    pub items: Vec<Session>,
    pub next_cursor: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct OpenSessionRequest {
    pub class_subject_id: Uuid,
    /// Weekly slot; its weekday must match `date`.
    pub schedule_id: Option<Uuid>,
    /// Default: today in the school's timezone. Future dates are rejected.
    pub date: Option<NaiveDate>,
    pub method: AttendanceMethod,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RecordInput {
    pub student_id: Uuid,
    pub status: AttendanceStatus,
    /// Up to 255 characters.
    pub note: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SaveRecordsRequest {
    /// 1–200 records, one per student.
    pub records: Vec<RecordInput>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct CloseQuery {
    /// Mark enrolled students without a record `absent` (default `true`).
    pub mark_absent: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QrToken {
    /// Show as a QR code; rotates every 30 seconds.
    pub token: String,
    pub expires_at: DateTime<Utc>,
    /// Fetch a new token after this many seconds.
    pub refresh_after_secs: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ScanRequest {
    pub token: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ScanResult {
    /// `false` when the student already had a record (it is returned unchanged).
    pub created: bool,
    pub record: Record,
    pub session: Session,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MyRecord {
    pub record: Record,
    pub session_id: Uuid,
    pub date: NaiveDate,
    pub class: ClassRef,
    pub subject: SubjectRef,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MyRecordPage {
    pub items: Vec<MyRecord>,
    pub next_cursor: Option<Uuid>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, ToSchema, sqlx::FromRow)]
pub struct StatusCounts {
    pub present: i64,
    pub late: i64,
    pub sick: i64,
    pub excused: i64,
    pub absent: i64,
    pub total: i64,
}

impl StatusCounts {
    fn add(&mut self, status: AttendanceStatus, n: i64) {
        match status {
            AttendanceStatus::Present => self.present += n,
            AttendanceStatus::Late => self.late += n,
            AttendanceStatus::Sick => self.sick += n,
            AttendanceStatus::Excused => self.excused += n,
            AttendanceStatus::Absent => self.absent += n,
        }
        self.total += n;
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Recap {
    /// Active academic year; `null` (all zeros) when the school has none.
    pub academic_year_id: Option<Uuid>,
    pub counts: StatusCounts,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StudentRecap {
    pub student: PersonRef,
    pub counts: StatusCounts,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ClassRecap {
    pub class_id: Uuid,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub students: Vec<StudentRecap>,
}

// ---------------------------------------------------------------------------
// Access and rows
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct Access {
    me: Uuid,
    admin: bool,
    teacher: bool,
    student: bool,
}

impl Access {
    async fn load(tx: &mut Tx, me: Uuid) -> Result<Self, ApiError> {
        let roles = current_roles(tx).await?;
        Ok(Self {
            me,
            admin: roles.contains(&SchoolRole::SchoolAdmin),
            teacher: roles.contains(&SchoolRole::Teacher),
            student: roles.contains(&SchoolRole::Student),
        })
    }

    fn can_manage(&self, s: &SessionRow) -> bool {
        self.admin
            || (self.teacher && (s.cs_teacher_id == Some(self.me) || s.opened_by == Some(self.me)))
    }

    fn can_view(&self, s: &SessionRow) -> bool {
        self.can_manage(s) || (self.teacher && s.homeroom_teacher_id == Some(self.me))
    }
}

#[derive(Debug, sqlx::FromRow)]
struct SessionRow {
    id: Uuid,
    school_id: Uuid,
    class_subject_id: Uuid,
    schedule_id: Option<Uuid>,
    session_date: NaiveDate,
    method: String,
    status: String,
    opened_at: DateTime<Utc>,
    late_after: DateTime<Utc>,
    closed_at: Option<DateTime<Utc>>,
    opened_by: Option<Uuid>,
    opener_name: Option<String>,
    class_id: Uuid,
    class_name: String,
    homeroom_teacher_id: Option<Uuid>,
    subject_id: Uuid,
    subject_code: String,
    subject_name: String,
    cs_teacher_id: Option<Uuid>,
    teacher_name: Option<String>,
}

macro_rules! session_columns {
    () => {
        "SELECT a.id, a.school_id, a.class_subject_id, a.schedule_id, a.session_date, a.method, a.status,
                a.opened_at, a.late_after, a.closed_at, a.opened_by, o.name AS opener_name,
                c.id AS class_id, c.name AS class_name, c.homeroom_teacher_id,
                sub.id AS subject_id, sub.code AS subject_code, sub.name AS subject_name,
                cs.teacher_id AS cs_teacher_id, t.name AS teacher_name
         FROM attendance_sessions a
         JOIN class_subjects cs ON cs.id = a.class_subject_id
         JOIN classes c ON c.id = cs.class_id
         JOIN subjects sub ON sub.id = cs.subject_id
         LEFT JOIN users t ON t.id = cs.teacher_id
         LEFT JOIN users o ON o.id = a.opened_by"
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lock {
    None,
    /// Waits for a concurrent close; many scans may hold it at once.
    Share,
    /// Serializes record edits and closing.
    Update,
}

async fn load_session(tx: &mut Tx, id: Uuid, lock: Lock) -> Result<Option<SessionRow>, ApiError> {
    let sql = match lock {
        Lock::None => concat!(session_columns!(), " WHERE a.id = $1"),
        Lock::Share => concat!(session_columns!(), " WHERE a.id = $1 FOR SHARE OF a"),
        Lock::Update => concat!(session_columns!(), " WHERE a.id = $1 FOR UPDATE OF a"),
    };
    Ok(sqlx::query_as(sql)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?)
}

fn parse<T: std::str::FromStr<Err = domain::UnknownValue>>(s: &str) -> Result<T, ApiError> {
    s.parse()
        .map_err(|e: domain::UnknownValue| ApiError::Internal(e.into()))
}

fn person(id: Option<Uuid>, name: Option<String>) -> Option<PersonRef> {
    Some(PersonRef {
        id: id?,
        name: name?,
    })
}

impl SessionRow {
    fn to_session(&self, access: &Access) -> Result<Session, ApiError> {
        Ok(Session {
            id: self.id,
            class_subject_id: self.class_subject_id,
            schedule_id: self.schedule_id,
            date: self.session_date,
            method: parse(&self.method)?,
            status: parse(&self.status)?,
            opened_at: self.opened_at,
            late_after: self.late_after,
            closed_at: self.closed_at,
            class: ClassRef {
                id: self.class_id,
                name: self.class_name.clone(),
            },
            subject: SubjectRef {
                id: self.subject_id,
                code: self.subject_code.clone(),
                name: self.subject_name.clone(),
            },
            teacher: person(self.cs_teacher_id, self.teacher_name.clone()),
            opened_by: person(self.opened_by, self.opener_name.clone()),
            can_manage: access.can_manage(self),
        })
    }

    fn is_open(&self) -> bool {
        self.status == SessionStatus::Open.as_str()
    }

    fn context(&self) -> SessionContext {
        let mut watchers: Vec<Uuid> = Vec::new();
        for w in [self.cs_teacher_id, self.opened_by].into_iter().flatten() {
            if !watchers.contains(&w) {
                watchers.push(w);
            }
        }
        SessionContext {
            school_id: self.school_id,
            session_id: self.id,
            date: self.session_date,
            class_name: self.class_name.clone(),
            subject_name: self.subject_name.clone(),
            watchers,
        }
    }
}

#[derive(Debug, sqlx::FromRow)]
struct RecordRow {
    id: Uuid,
    student_id: Uuid,
    status: String,
    source: String,
    recorded_at: DateTime<Utc>,
    note: Option<String>,
}

impl RecordRow {
    fn to_record(&self) -> Result<Record, ApiError> {
        Ok(Record {
            id: self.id,
            student_id: self.student_id,
            status: parse(&self.status)?,
            source: parse(&self.source)?,
            recorded_at: self.recorded_at,
            note: self.note.clone(),
        })
    }

    fn to_change(&self) -> Result<Change, ApiError> {
        Ok(Change {
            record_id: self.id,
            student_id: self.student_id,
            status: parse(&self.status)?,
            source: parse(&self.source)?,
            recorded_at: self.recorded_at,
        })
    }
}

async fn detail(tx: &mut Tx, access: &Access, row: &SessionRow) -> Result<SessionDetail, ApiError> {
    #[derive(sqlx::FromRow)]
    struct Line {
        student_id: Uuid,
        student_name: String,
        record_id: Option<Uuid>,
        status: Option<String>,
        source: Option<String>,
        recorded_at: Option<DateTime<Utc>>,
        note: Option<String>,
    }
    let lines: Vec<Line> = sqlx::query_as(
        "SELECT u.id AS student_id, u.name AS student_name, r.id AS record_id, r.status, r.source,
                r.recorded_at, r.note
         FROM class_enrollments e
         JOIN users u ON u.id = e.student_id
         LEFT JOIN attendance_records r ON r.session_id = $1 AND r.student_id = e.student_id
         WHERE e.class_id = $2
         ORDER BY u.name, u.id",
    )
    .bind(row.id)
    .bind(row.class_id)
    .fetch_all(&mut **tx)
    .await?;

    let roster = lines
        .into_iter()
        .map(|l| {
            let record = match (l.record_id, l.status, l.source, l.recorded_at) {
                (Some(id), Some(status), Some(source), Some(recorded_at)) => Some(Record {
                    id,
                    student_id: l.student_id,
                    status: parse(&status)?,
                    source: parse(&source)?,
                    recorded_at,
                    note: l.note,
                }),
                _ => None,
            };
            Ok(RosterEntry {
                student: PersonRef {
                    id: l.student_id,
                    name: l.student_name,
                },
                record,
            })
        })
        .collect::<Result<_, ApiError>>()?;
    Ok(SessionDetail {
        session: row.to_session(access)?,
        roster,
    })
}

/// The school's timezone and today's date in it.
async fn school_today(tx: &mut Tx) -> Result<(String, NaiveDate), ApiError> {
    Ok(sqlx::query_as(
        "SELECT timezone, (now() AT TIME ZONE timezone)::date FROM schools WHERE id = app_current_school()",
    )
    .fetch_one(&mut **tx)
    .await?)
}

fn page<T>(rows: Vec<T>, limit: i64, id: impl Fn(&T) -> Uuid) -> (Vec<T>, Option<Uuid>) {
    let has_more = rows.len() as i64 > limit;
    let items: Vec<T> = rows.into_iter().take(limit as usize).collect();
    let next = if has_more {
        items.last().map(&id)
    } else {
        None
    };
    (items, next)
}

// ---------------------------------------------------------------------------
// Handlers: sessions
// ---------------------------------------------------------------------------

/// Opens (or returns the existing) attendance session of a class subject.
///
/// Idempotent per slot and day: an existing session for `(schedule_id, date)`
/// or the class subject's open session for the same slot and day is returned
/// with `200`; a new session is created with `201`.
#[utoipa::path(post, path = "/v1/attendance/sessions", tag = "attendance",
    security(("bearer" = [])),
    request_body = OpenSessionRequest,
    responses(
        (status = 201, description = "Session opened", body = SessionDetail),
        (status = 200, description = "Existing session for this slot and day", body = SessionDetail),
        (status = 400, description = "inactive-academic-year | future-date | invalid-schedule | weekday-mismatch", body = Problem),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 404, description = "Class subject not found", body = Problem),
        (status = 409, description = "session-already-open: another slot or day of this class subject is still open", body = Problem),
    ))]
pub async fn open_session(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiJson(req): ApiJson<OpenSessionRequest>,
) -> Result<(StatusCode, Json<SessionDetail>), ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let access = Access::load(&mut tx, user.user_id).await?;

    #[derive(sqlx::FromRow)]
    struct Target {
        teacher_id: Option<Uuid>,
        year_active: bool,
    }
    let target: Target = sqlx::query_as(
        "SELECT cs.teacher_id, ay.is_active AS year_active
         FROM class_subjects cs
         JOIN classes c ON c.id = cs.class_id
         JOIN academic_years ay ON ay.id = c.academic_year_id
         WHERE cs.id = $1",
    )
    .bind(req.class_subject_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ApiError::NotFound)?;
    if !(access.admin || (access.teacher && target.teacher_id == Some(user.user_id))) {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    if !target.year_active {
        return Err(ApiError::Rejected("inactive-academic-year"));
    }
    let (timezone, today) = school_today(&mut tx).await?;
    let date = req.date.unwrap_or(today);
    if date > today {
        return Err(ApiError::Rejected("future-date"));
    }
    let slot_start: Option<NaiveTime> = match req.schedule_id {
        None => None,
        Some(schedule_id) => {
            let (day, starts_at): (i16, NaiveTime) = sqlx::query_as(
                "SELECT day_of_week, starts_at FROM schedules WHERE id = $1 AND class_subject_id = $2",
            )
            .bind(schedule_id)
            .bind(req.class_subject_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(ApiError::Rejected("invalid-schedule"))?;
            if i64::from(day) != i64::from(date.weekday().number_from_monday()) {
                return Err(ApiError::Rejected("weekday-mismatch"));
            }
            Some(starts_at)
        }
    };

    let existing = existing_session(&mut tx, &req, date).await?;
    let (status, id) = match existing {
        Some(id) => (StatusCode::OK, id),
        None => {
            let mut secret = [0u8; 32];
            rand::Rng::fill_bytes(&mut rand::rng(), &mut secret);
            let inserted: Option<Uuid> = sqlx::query_scalar(
                "INSERT INTO attendance_sessions (school_id, class_subject_id, schedule_id, session_date, method,
                        status, opened_by, opened_at, late_after, qr_secret, created_at, updated_at)
                 VALUES (app_current_school(), $1, $2, $3, $4, 'open', app_current_user(), now(),
                         CASE WHEN $5::time IS NULL THEN now()
                              ELSE ($3::date + $5::time) AT TIME ZONE $6 END
                           + make_interval(mins => $7),
                         $8, now(), now())
                 ON CONFLICT DO NOTHING
                 RETURNING id",
            )
            .bind(req.class_subject_id)
            .bind(req.schedule_id)
            .bind(date)
            .bind(req.method.as_str())
            .bind(slot_start)
            .bind(&timezone)
            .bind(state.config.attendance_late_minutes)
            .bind(&secret[..])
            .fetch_optional(&mut *tx)
            .await?;
            match inserted {
                Some(id) => (StatusCode::CREATED, id),
                // Lost a race with a concurrent open: return the winner.
                None => (
                    StatusCode::OK,
                    existing_session(&mut tx, &req, date)
                        .await?
                        .ok_or(ApiError::Conflict("session-already-open"))?,
                ),
            }
        }
    };

    let row = load_session(&mut tx, id, Lock::None)
        .await?
        .ok_or(ApiError::NotFound)?;
    let body = detail(&mut tx, &access, &row).await?;
    tx.commit().await?;
    Ok((status, Json(body)))
}

/// The session `req` refers to, if it exists. An open session of the class
/// subject for another slot or day is a conflict.
async fn existing_session(
    tx: &mut Tx,
    req: &OpenSessionRequest,
    date: NaiveDate,
) -> Result<Option<Uuid>, ApiError> {
    let open: Option<(Uuid, Option<Uuid>, NaiveDate)> = sqlx::query_as(
        "SELECT id, schedule_id, session_date FROM attendance_sessions
         WHERE class_subject_id = $1 AND status = 'open'",
    )
    .bind(req.class_subject_id)
    .fetch_optional(&mut **tx)
    .await?;
    if let Some((id, schedule_id, session_date)) = open {
        return if schedule_id == req.schedule_id && session_date == date {
            Ok(Some(id))
        } else {
            Err(ApiError::Conflict("session-already-open"))
        };
    }
    let Some(schedule_id) = req.schedule_id else {
        return Ok(None);
    };
    Ok(sqlx::query_scalar(
        "SELECT id FROM attendance_sessions WHERE schedule_id = $1 AND session_date = $2",
    )
    .bind(schedule_id)
    .bind(date)
    .fetch_optional(&mut **tx)
    .await?)
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct SessionsQuery {
    /// Only sessions on this day.
    pub date: Option<NaiveDate>,
    pub class_subject_id: Option<Uuid>,
    pub status: Option<SessionStatus>,
    /// Page size (1–100, default 50).
    pub limit: Option<i64>,
    /// `next_cursor` from the previous page.
    pub cursor: Option<Uuid>,
}

/// Sessions the caller may see, newest first (admins: all; teachers: the
/// subjects they teach, sessions they opened and their homeroom class).
#[utoipa::path(get, path = "/v1/attendance/sessions", tag = "attendance",
    security(("bearer" = [])),
    params(SessionsQuery),
    responses(
        (status = 200, description = "One page of sessions", body = SessionPage),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
    ))]
pub async fn list_sessions(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiQuery(query): ApiQuery<SessionsQuery>,
) -> Result<Json<SessionPage>, ApiError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let access = Access::load(&mut tx, user.user_id).await?;
    if !(access.admin || access.teacher) {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    let rows: Vec<SessionRow> = sqlx::query_as(concat!(
        session_columns!(),
        " WHERE ($1 OR (cs.teacher_id = app_current_user() OR a.opened_by = app_current_user()
                        OR c.homeroom_teacher_id = app_current_user()))
            AND ($2::date IS NULL OR a.session_date = $2)
            AND ($3::uuid IS NULL OR a.class_subject_id = $3)
            AND ($4::text IS NULL OR a.status = $4)
            AND ($5::uuid IS NULL OR a.id < $5)
          ORDER BY a.id DESC
          LIMIT $6"
    ))
    .bind(access.admin)
    .bind(query.date)
    .bind(query.class_subject_id)
    .bind(query.status.map(SessionStatus::as_str))
    .bind(query.cursor)
    .bind(limit + 1)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let (rows, next_cursor) = page(rows, limit, |r| r.id);
    let items = rows
        .iter()
        .map(|r| r.to_session(&access))
        .collect::<Result<_, _>>()?;
    Ok(Json(SessionPage { items, next_cursor }))
}

/// A session with its roster.
#[utoipa::path(get, path = "/v1/attendance/sessions/{id}", tag = "attendance",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Session id")),
    responses(
        (status = 200, description = "Session and roster", body = SessionDetail),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
        (status = 404, description = "Not found or not visible to this user", body = Problem),
    ))]
pub async fn session_detail(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<Json<SessionDetail>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let access = Access::load(&mut tx, user.user_id).await?;
    let row = load_session(&mut tx, id, Lock::None)
        .await?
        .filter(|r| access.can_view(r))
        .ok_or(ApiError::NotFound)?;
    let body = detail(&mut tx, &access, &row).await?;
    tx.commit().await?;
    Ok(Json(body))
}

/// Loads a session for a write: `404` unless visible, `403` unless manageable.
async fn managed_session(tx: &mut Tx, access: &Access, id: Uuid) -> Result<SessionRow, ApiError> {
    let row = load_session(tx, id, Lock::Update)
        .await?
        .filter(|r| access.can_view(r))
        .ok_or(ApiError::NotFound)?;
    if !access.can_manage(&row) {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    Ok(row)
}

/// Sets statuses of students in the session (manual source). Closed sessions
/// stay editable for corrections. Only status changes notify.
#[utoipa::path(put, path = "/v1/attendance/sessions/{id}/records", tag = "attendance",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Session id")),
    request_body = SaveRecordsRequest,
    responses(
        (status = 200, description = "Updated session and roster", body = SessionDetail),
        (status = 400, description = "bad-request (1–200 records) | duplicate-student | note-too-long | not-enrolled", body = Problem),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 404, description = "Not found or not visible to this user", body = Problem),
    ))]
pub async fn save_records(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
    ApiJson(req): ApiJson<SaveRecordsRequest>,
) -> Result<Json<SessionDetail>, ApiError> {
    if req.records.is_empty() || req.records.len() > MAX_RECORDS_PER_REQUEST {
        return Err(ApiError::BadRequest(format!(
            "records must contain 1 to {MAX_RECORDS_PER_REQUEST} entries"
        )));
    }
    let mut students: Vec<Uuid> = req.records.iter().map(|r| r.student_id).collect();
    students.sort_unstable();
    students.dedup();
    if students.len() != req.records.len() {
        return Err(ApiError::Rejected("duplicate-student"));
    }
    if req
        .records
        .iter()
        .any(|r| r.note.as_deref().is_some_and(|n| n.chars().count() > 255))
    {
        return Err(ApiError::Rejected("note-too-long"));
    }

    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let access = Access::load(&mut tx, user.user_id).await?;
    let row = managed_session(&mut tx, &access, id).await?;

    let enrolled: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM class_enrollments WHERE class_id = $1 AND student_id = ANY($2)",
    )
    .bind(row.class_id)
    .bind(&students)
    .fetch_one(&mut *tx)
    .await?;
    if enrolled != students.len() as i64 {
        return Err(ApiError::Rejected("not-enrolled"));
    }

    let before: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT student_id, status FROM attendance_records WHERE session_id = $1 AND student_id = ANY($2)",
    )
    .bind(id)
    .bind(&students)
    .fetch_all(&mut *tx)
    .await?;

    let ids: Vec<Uuid> = req.records.iter().map(|r| r.student_id).collect();
    let statuses: Vec<&str> = req.records.iter().map(|r| r.status.as_str()).collect();
    let notes: Vec<Option<&str>> = req
        .records
        .iter()
        .map(|r| r.note.as_deref().map(str::trim).filter(|n| !n.is_empty()))
        .collect();
    let written: Vec<RecordRow> = sqlx::query_as(
        "INSERT INTO attendance_records (school_id, session_id, student_id, status, source, recorded_by,
                recorded_at, note, created_at, updated_at)
         SELECT app_current_school(), $1, x.student_id, x.status, 'manual', app_current_user(), now(), x.note, now(), now()
         FROM unnest($2::uuid[], $3::text[], $4::text[]) AS x(student_id, status, note)
         ON CONFLICT (session_id, student_id) DO UPDATE
            SET status = EXCLUDED.status, source = 'manual', recorded_by = EXCLUDED.recorded_by,
                recorded_at = now(), note = EXCLUDED.note, updated_at = now()
          WHERE attendance_records.status IS DISTINCT FROM EXCLUDED.status
             OR attendance_records.note IS DISTINCT FROM EXCLUDED.note
         RETURNING id, student_id, status, source, recorded_at, note",
    )
    .bind(id)
    .bind(&ids)
    .bind(&statuses)
    .bind(&notes)
    .fetch_all(&mut *tx)
    .await?;

    let changes = written
        .iter()
        .filter(|w| {
            !before
                .iter()
                .any(|(student, status)| *student == w.student_id && *status == w.status)
        })
        .map(RecordRow::to_change)
        .collect::<Result<Vec<_>, _>>()?;
    let events = notify::attendance_recorded(&mut tx, &row.context(), &changes).await?;
    let body = detail(&mut tx, &access, &row).await?;
    tx.commit().await?;
    state.realtime.publish(&events).await;
    Ok(Json(body))
}

/// Closes the session (idempotent). By default every enrolled student
/// without a record is marked `absent` (source `system`).
#[utoipa::path(post, path = "/v1/attendance/sessions/{id}/close", tag = "attendance",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Session id"), CloseQuery),
    responses(
        (status = 200, description = "Closed session and roster", body = SessionDetail),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 404, description = "Not found or not visible to this user", body = Problem),
    ))]
pub async fn close_session(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
    ApiQuery(query): ApiQuery<CloseQuery>,
) -> Result<Json<SessionDetail>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let access = Access::load(&mut tx, user.user_id).await?;
    let mut row = managed_session(&mut tx, &access, id).await?;

    let mut events = Vec::new();
    if row.is_open() {
        if query.mark_absent.unwrap_or(true) {
            let marked: Vec<RecordRow> = sqlx::query_as(
                "INSERT INTO attendance_records (school_id, session_id, student_id, status, source, recorded_by,
                        recorded_at, created_at, updated_at)
                 SELECT app_current_school(), $1, e.student_id, 'absent', 'system', app_current_user(), now(), now(), now()
                 FROM class_enrollments e WHERE e.class_id = $2
                 ON CONFLICT (session_id, student_id) DO NOTHING
                 RETURNING id, student_id, status, source, recorded_at, note",
            )
            .bind(id)
            .bind(row.class_id)
            .fetch_all(&mut *tx)
            .await?;
            let changes = marked
                .iter()
                .map(RecordRow::to_change)
                .collect::<Result<Vec<_>, _>>()?;
            events = notify::attendance_recorded(&mut tx, &row.context(), &changes).await?;
        }
        sqlx::query(
            "UPDATE attendance_sessions SET status = 'closed', closed_at = now(), updated_at = now() WHERE id = $1",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        row = load_session(&mut tx, id, Lock::None)
            .await?
            .ok_or(ApiError::NotFound)?;
    }
    let body = detail(&mut tx, &access, &row).await?;
    tx.commit().await?;
    state.realtime.publish(&events).await;
    Ok(Json(body))
}

/// The current QR token of an open QR session (rotates every 30 s).
#[utoipa::path(get, path = "/v1/attendance/sessions/{id}/qr", tag = "attendance",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Session id")),
    responses(
        (status = 200, description = "Current token", body = QrToken),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 404, description = "Not found or not visible to this user", body = Problem),
        (status = 409, description = "session-closed | not-qr-session", body = Problem),
    ))]
pub async fn qr_token(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<Json<QrToken>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let access = Access::load(&mut tx, user.user_id).await?;
    let row = load_session(&mut tx, id, Lock::None)
        .await?
        .filter(|r| access.can_view(r))
        .ok_or(ApiError::NotFound)?;
    if !access.can_manage(&row) {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    if !row.is_open() {
        return Err(ApiError::Conflict("session-closed"));
    }
    if row.method != AttendanceMethod::Qr.as_str() {
        return Err(ApiError::Conflict("not-qr-session"));
    }
    let secret: Vec<u8> =
        sqlx::query_scalar("SELECT qr_secret FROM attendance_sessions WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    tx.commit().await?;

    let issued = qr::issue(&secret, id, Utc::now().timestamp());
    Ok(Json(QrToken {
        token: issued.token,
        expires_at: DateTime::from_timestamp(issued.expires_at, 0).unwrap_or_default(),
        refresh_after_secs: issued.refresh_after_secs,
    }))
}

/// A student records their own attendance by scanning the session's QR code:
/// `present`, or `late` after the session's `late_after`. An existing record
/// (e.g. set by the teacher) is returned unchanged.
#[utoipa::path(post, path = "/v1/attendance/scan", tag = "attendance",
    security(("bearer" = [])),
    request_body = ScanRequest,
    responses(
        (status = 201, description = "Recorded", body = ScanResult),
        (status = 200, description = "Already recorded; existing record returned", body = ScanResult),
        (status = 400, description = "invalid-qr (malformed, expired, forged or unknown session)", body = Problem),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role | not-enrolled", body = Problem),
        (status = 409, description = "session-closed", body = Problem),
    ))]
pub async fn scan(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiJson(req): ApiJson<ScanRequest>,
) -> Result<(StatusCode, Json<ScanResult>), ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let access = Access::load(&mut tx, user.user_id).await?;
    if !access.student {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    let parsed = qr::parse(&req.token).ok_or(ApiError::Rejected("invalid-qr"))?;
    // Other schools' sessions are invisible (RLS) and look like forgeries.
    let row = load_session(&mut tx, parsed.session_id, Lock::Share)
        .await?
        .ok_or(ApiError::Rejected("invalid-qr"))?;
    let secret: Vec<u8> =
        sqlx::query_scalar("SELECT qr_secret FROM attendance_sessions WHERE id = $1")
            .bind(row.id)
            .fetch_one(&mut *tx)
            .await?;
    if row.method != AttendanceMethod::Qr.as_str()
        || !qr::verify(&secret, &parsed, Utc::now().timestamp())
    {
        return Err(ApiError::Rejected("invalid-qr"));
    }
    if !row.is_open() {
        return Err(ApiError::Conflict("session-closed"));
    }
    let enrolled: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM class_enrollments WHERE class_id = $1 AND student_id = app_current_user())",
    )
    .bind(row.class_id)
    .fetch_one(&mut *tx)
    .await?;
    if !enrolled {
        return Err(ApiError::Forbidden("not-enrolled"));
    }

    let inserted: Option<RecordRow> = sqlx::query_as(
        "INSERT INTO attendance_records (school_id, session_id, student_id, status, source, recorded_by,
                recorded_at, created_at, updated_at)
         VALUES (app_current_school(), $1, app_current_user(),
                 CASE WHEN now() > $2 THEN 'late' ELSE 'present' END, 'qr', app_current_user(), now(), now(), now())
         ON CONFLICT (session_id, student_id) DO NOTHING
         RETURNING id, student_id, status, source, recorded_at, note",
    )
    .bind(row.id)
    .bind(row.late_after)
    .fetch_optional(&mut *tx)
    .await?;
    let created = inserted.is_some();
    let record =
        match inserted {
            Some(r) => r,
            None => sqlx::query_as(
                "SELECT id, student_id, status, source, recorded_at, note FROM attendance_records
             WHERE session_id = $1 AND student_id = app_current_user()",
            )
            .bind(row.id)
            .fetch_one(&mut *tx)
            .await?,
        };
    let events = if created {
        notify::attendance_recorded(&mut tx, &row.context(), &[record.to_change()?]).await?
    } else {
        Vec::new()
    };
    tx.commit().await?;
    state.realtime.publish(&events).await;

    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((
        status,
        Json(ScanResult {
            created,
            record: record.to_record()?,
            session: row.to_session(&access)?,
        }),
    ))
}

// ---------------------------------------------------------------------------
// Handlers: student views and recaps
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, IntoParams)]
pub struct PageQuery {
    /// Page size (1–100, default 50).
    pub limit: Option<i64>,
    /// `next_cursor` from the previous page.
    pub cursor: Option<Uuid>,
    /// A linked child's records (parents); default: the calling student.
    pub student_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct MyRecapQuery {
    /// A linked child's recap (parents); default: the calling student.
    pub student_id: Option<Uuid>,
}

/// The calling student's attendance records, newest first.
#[utoipa::path(get, path = "/v1/attendance/me/records", tag = "attendance",
    security(("bearer" = [])),
    params(PageQuery),
    responses(
        (status = 200, description = "One page of records", body = MyRecordPage),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
    ))]
pub async fn my_records(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiQuery(query): ApiQuery<PageQuery>,
) -> Result<Json<MyRecordPage>, ApiError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let student = effective_student(&mut tx, user.user_id, query.student_id).await?;

    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        record: RecordRow,
        session_id: Uuid,
        session_date: NaiveDate,
        class_id: Uuid,
        class_name: String,
        subject_id: Uuid,
        subject_code: String,
        subject_name: String,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT r.id, r.student_id, r.status, r.source, r.recorded_at, r.note,
                a.id AS session_id, a.session_date, c.id AS class_id, c.name AS class_name,
                sub.id AS subject_id, sub.code AS subject_code, sub.name AS subject_name
         FROM attendance_records r
         JOIN attendance_sessions a ON a.id = r.session_id
         JOIN class_subjects cs ON cs.id = a.class_subject_id
         JOIN classes c ON c.id = cs.class_id
         JOIN subjects sub ON sub.id = cs.subject_id
         WHERE r.student_id = $3 AND ($1::uuid IS NULL OR r.id < $1)
         ORDER BY r.id DESC
         LIMIT $2",
    )
    .bind(query.cursor)
    .bind(limit + 1)
    .bind(student)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let (rows, next_cursor) = page(rows, limit, |r| r.record.id);
    let items = rows
        .into_iter()
        .map(|r| {
            Ok(MyRecord {
                record: r.record.to_record()?,
                session_id: r.session_id,
                date: r.session_date,
                class: ClassRef {
                    id: r.class_id,
                    name: r.class_name,
                },
                subject: SubjectRef {
                    id: r.subject_id,
                    code: r.subject_code,
                    name: r.subject_name,
                },
            })
        })
        .collect::<Result<_, ApiError>>()?;
    Ok(Json(MyRecordPage { items, next_cursor }))
}

/// The calling student's counts per status in the active academic year.
#[utoipa::path(get, path = "/v1/attendance/me/recap", tag = "attendance",
    security(("bearer" = [])),
    params(MyRecapQuery),
    responses(
        (status = 200, description = "Counts per status", body = Recap),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
    ))]
pub async fn my_recap(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiQuery(query): ApiQuery<MyRecapQuery>,
) -> Result<Json<Recap>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let student = effective_student(&mut tx, user.user_id, query.student_id).await?;
    let year: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM academic_years WHERE school_id = app_current_school() AND is_active",
    )
    .fetch_optional(&mut *tx)
    .await?;
    let mut counts = StatusCounts::default();
    if let Some(year) = year {
        let rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT r.status, count(*) FROM attendance_records r
             JOIN attendance_sessions a ON a.id = r.session_id
             JOIN class_subjects cs ON cs.id = a.class_subject_id
             JOIN classes c ON c.id = cs.class_id
             WHERE r.student_id = $2 AND c.academic_year_id = $1
             GROUP BY r.status",
        )
        .bind(year)
        .bind(student)
        .fetch_all(&mut *tx)
        .await?;
        for (status, n) in rows {
            counts.add(parse(&status)?, n);
        }
    }
    tx.commit().await?;
    Ok(Json(Recap {
        academic_year_id: year,
        counts,
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct RecapQuery {
    /// First day (default: the first day of this month in the school's timezone).
    pub from: Option<NaiveDate>,
    /// Last day, inclusive (default: today). At most 366 days after `from`.
    pub to: Option<NaiveDate>,
}

/// Per-student counts of one class over a date range, across all its
/// subjects. For school admins, the homeroom teacher and the class's teachers.
#[utoipa::path(get, path = "/v1/classes/{id}/attendance-recap", tag = "attendance",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Class id"), RecapQuery),
    responses(
        (status = 200, description = "Recap per enrolled student", body = ClassRecap),
        (status = 400, description = "invalid-range | range-too-long", body = Problem),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
        (status = 404, description = "Not found or not visible to this user", body = Problem),
    ))]
pub async fn class_recap(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
    ApiQuery(query): ApiQuery<RecapQuery>,
) -> Result<Json<ClassRecap>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let access = Access::load(&mut tx, user.user_id).await?;
    let visible: bool = sqlx::query_scalar(
        "SELECT $2 OR ($3 AND (c.homeroom_teacher_id = app_current_user()
                     OR EXISTS (SELECT 1 FROM class_subjects cs
                                WHERE cs.class_id = c.id AND cs.teacher_id = app_current_user())))
         FROM classes c WHERE c.id = $1",
    )
    .bind(id)
    .bind(access.admin)
    .bind(access.teacher)
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or(false);
    if !visible {
        return Err(ApiError::NotFound);
    }
    let (_, today) = school_today(&mut tx).await?;
    let to = query.to.unwrap_or(today);
    let from = query
        .from
        .unwrap_or_else(|| today.with_day(1).unwrap_or(today));
    if from > to {
        return Err(ApiError::Rejected("invalid-range"));
    }
    if (to - from).num_days() > MAX_RECAP_DAYS {
        return Err(ApiError::Rejected("range-too-long"));
    }

    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        name: String,
        #[sqlx(flatten)]
        counts: StatusCounts,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT u.id, u.name,
                count(r.id) FILTER (WHERE r.status = 'present') AS present,
                count(r.id) FILTER (WHERE r.status = 'late') AS late,
                count(r.id) FILTER (WHERE r.status = 'sick') AS sick,
                count(r.id) FILTER (WHERE r.status = 'excused') AS excused,
                count(r.id) FILTER (WHERE r.status = 'absent') AS absent,
                count(r.id) AS total
         FROM class_enrollments e
         JOIN users u ON u.id = e.student_id
         LEFT JOIN (attendance_records r
                    JOIN attendance_sessions a ON a.id = r.session_id AND a.session_date BETWEEN $2 AND $3
                    JOIN class_subjects cs ON cs.id = a.class_subject_id AND cs.class_id = $1)
                ON r.student_id = e.student_id
         WHERE e.class_id = $1
         GROUP BY u.id, u.name
         ORDER BY u.name, u.id",
    )
    .bind(id)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(ClassRecap {
        class_id: id,
        from,
        to,
        students: rows
            .into_iter()
            .map(|r| StudentRecap {
                student: PersonRef {
                    id: r.id,
                    name: r.name,
                },
                counts: r.counts,
            })
            .collect(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_add_up() {
        let mut c = StatusCounts::default();
        c.add(AttendanceStatus::Present, 3);
        c.add(AttendanceStatus::Absent, 1);
        assert_eq!((c.present, c.absent, c.total), (3, 1, 4));
    }

    #[test]
    fn pages_report_a_cursor_only_when_more_rows_exist() {
        let ids: Vec<Uuid> = (0..3).map(|_| Uuid::now_v7()).collect();
        let (items, next) = page(ids.clone(), 2, |u| *u);
        assert_eq!(items.len(), 2);
        assert_eq!(next, Some(ids[1]));
        let (_, next) = page(ids, 3, |u| *u);
        assert_eq!(next, None);
    }
}
