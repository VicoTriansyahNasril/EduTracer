//! Assignments (tugas): teachers create them for a class subject with a due
//! date, a maximum score and attachments; enrolled students submit a note
//! and attachments (resubmitting until graded); teachers grade.
//!
//! Every query runs in `db::scoped` (RLS pins rows and writes to the token's
//! school); permissions follow `assignments::access`. Files are uploaded
//! beforehand through `POST /v1/uploads` and attached here by id.

use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, put};
use chrono::{DateTime, Utc};
use domain::{AttachmentPurpose, SubmissionStatus};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::assignments::access::{self, AssignmentRow, Roles, View};
use crate::assignments::notify;
use crate::auth::extract::SchoolUser;
use crate::db::{self, Tx};
use crate::error::{ApiError, ApiJson, ApiQuery, Problem};
use crate::routes::academic::{ClassRef, PersonRef, SubjectRef};
use crate::routes::uploads::{ATTACHMENT_COLUMNS, Attachment, AttachmentRow};
use crate::state::AppState;

/// Most attachments on one assignment or submission.
pub const MAX_ATTACHMENTS: usize = 10;
const MAX_TITLE_CHARS: usize = 200;
const MAX_TEXT_CHARS: usize = 10_000;
const MAX_FEEDBACK_CHARS: usize = 5_000;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/me/class-subjects", get(my_class_subjects))
        .route(
            "/assignments",
            get(list_assignments).post(create_assignment),
        )
        .route(
            "/assignments/{id}",
            get(assignment_detail)
                .put(update_assignment)
                .delete(delete_assignment),
        )
        .route("/assignments/{id}/submission", put(submit))
        .route("/assignments/{id}/submissions", get(submissions_roster))
        .route("/submissions/{id}", get(submission_detail))
        .route("/submissions/{id}/grade", put(grade))
}

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// A class subject the caller may create assignments for.
#[derive(Debug, Serialize, ToSchema)]
pub struct TeachingItem {
    /// Class subject id (`class_subject_id` when creating an assignment).
    pub id: Uuid,
    pub class: ClassRef,
    pub subject: SubjectRef,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Assignment {
    pub id: Uuid,
    pub class_subject_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub due_at: DateTime<Utc>,
    /// Scores are whole numbers from 0 to this value.
    pub max_score: i32,
    /// Whether submissions after `due_at` are accepted (flagged late).
    pub allow_late: bool,
    pub class: ClassRef,
    pub subject: SubjectRef,
    pub teacher: Option<PersonRef>,
    pub created_by: Option<PersonRef>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Submission counts, for staff.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct SubmissionCounts {
    /// Students enrolled in the class.
    pub students: i64,
    pub submitted: i64,
    pub graded: i64,
}

/// The caller's own submission, in lists.
#[derive(Debug, Serialize, ToSchema)]
pub struct SubmissionBrief {
    pub id: Uuid,
    pub status: SubmissionStatus,
    pub submitted_at: DateTime<Utc>,
    pub is_late: bool,
    pub score: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AssignmentSummary {
    pub assignment: Assignment,
    /// Whether the caller may edit, delete and grade.
    pub can_manage: bool,
    /// Staff only.
    pub counts: Option<SubmissionCounts>,
    /// Students only; `null` while not submitted.
    pub my_submission: Option<SubmissionBrief>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AssignmentPage {
    pub items: Vec<AssignmentSummary>,
    pub next_cursor: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AssignmentDetail {
    pub assignment: Assignment,
    /// The teacher's files.
    pub attachments: Vec<Attachment>,
    pub can_manage: bool,
    /// Whether the caller may see every submission (managers and the
    /// homeroom teacher).
    pub can_review: bool,
    /// Staff only.
    pub counts: Option<SubmissionCounts>,
    /// Students only; `null` while not submitted.
    pub my_submission: Option<Submission>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Submission {
    pub id: Uuid,
    pub assignment_id: Uuid,
    pub student: PersonRef,
    pub status: SubmissionStatus,
    pub note: Option<String>,
    pub submitted_at: DateTime<Utc>,
    /// Submitted after the due date.
    pub is_late: bool,
    pub score: Option<i32>,
    pub feedback: Option<String>,
    pub graded_at: Option<DateTime<Utc>>,
    pub graded_by: Option<PersonRef>,
    pub attachments: Vec<Attachment>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SubmissionRosterEntry {
    pub student: PersonRef,
    /// `null` while the student has not submitted.
    pub submission: Option<Submission>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateAssignmentRequest {
    pub class_subject_id: Uuid,
    /// 1–200 characters.
    pub title: String,
    /// Up to 10 000 characters.
    pub description: Option<String>,
    /// Must be in the future.
    pub due_at: DateTime<Utc>,
    /// 1–1000, default 100.
    pub max_score: Option<i32>,
    /// Default `true`.
    pub allow_late: Option<bool>,
    /// Unattached uploads (purpose `assignment`) of the caller; at most 10.
    pub attachment_ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateAssignmentRequest {
    pub title: String,
    pub description: Option<String>,
    pub due_at: DateTime<Utc>,
    pub max_score: Option<i32>,
    pub allow_late: Option<bool>,
    /// Replaces the attachment set when given (files left out are removed);
    /// omit to keep the current files.
    pub attachment_ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SubmitRequest {
    /// Up to 10 000 characters.
    pub note: Option<String>,
    /// The caller's uploads (purpose `submission`); replaces the previous
    /// set. A note or at least one file is required.
    #[serde(default)]
    pub attachment_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct GradeRequest {
    /// 0 – the assignment's `max_score`.
    pub score: i32,
    /// Up to 5 000 characters.
    pub feedback: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct ChildQuery {
    /// View as this linked child (parents, read only).
    pub student_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct AssignmentsQuery {
    pub class_subject_id: Option<Uuid>,
    /// A linked child's assignments with the child's submissions (parents,
    /// read only).
    pub student_id: Option<Uuid>,
    /// Page size (1–100, default 50).
    pub limit: Option<i64>,
    /// `next_cursor` from the previous page.
    pub cursor: Option<Uuid>,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn person(id: Option<Uuid>, name: Option<String>) -> Option<PersonRef> {
    Some(PersonRef {
        id: id?,
        name: name?,
    })
}

fn parse<T: std::str::FromStr<Err = domain::UnknownValue>>(s: &str) -> Result<T, ApiError> {
    s.parse()
        .map_err(|e: domain::UnknownValue| ApiError::Internal(e.into()))
}

impl AssignmentRow {
    fn to_assignment(&self) -> Assignment {
        Assignment {
            id: self.id,
            class_subject_id: self.class_subject_id,
            title: self.title.clone(),
            description: self.description.clone(),
            due_at: self.due_at,
            max_score: self.max_score,
            allow_late: self.allow_late,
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
            created_by: person(self.created_by, self.creator_name.clone()),
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

/// Trimmed text; empty becomes `None`; longer than `max` characters is a 400.
fn optional_text(
    value: Option<String>,
    field: &str,
    max: usize,
) -> Result<Option<String>, ApiError> {
    let Some(v) = value else { return Ok(None) };
    let v = v.trim();
    if v.chars().count() > max {
        return Err(ApiError::BadRequest(format!(
            "{field} must be at most {max} characters"
        )));
    }
    Ok((!v.is_empty()).then(|| v.to_owned()))
}

fn title(value: &str) -> Result<String, ApiError> {
    let t = value.trim();
    if t.is_empty() || t.chars().count() > MAX_TITLE_CHARS {
        return Err(ApiError::BadRequest(format!(
            "title must be 1-{MAX_TITLE_CHARS} characters"
        )));
    }
    Ok(t.to_owned())
}

fn max_score(value: Option<i32>) -> Result<i32, ApiError> {
    let v = value.unwrap_or(100);
    if !(1..=1000).contains(&v) {
        return Err(ApiError::BadRequest("max_score must be 1-1000".into()));
    }
    Ok(v)
}

/// Deduplicated ids, at most [`MAX_ATTACHMENTS`].
fn attachment_ids(ids: &[Uuid]) -> Result<Vec<Uuid>, ApiError> {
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

#[derive(Debug, Clone, Copy)]
enum Parent {
    Assignment(Uuid),
    Submission(Uuid),
}

/// Makes `ids` the attachment set of `parent`: each id must be the caller's
/// unattached upload of the parent's purpose or already belong to the
/// parent; other files of the parent are removed. Any invalid id rejects
/// the whole request (the caller's transaction is rolled back).
async fn set_attachments(tx: &mut Tx, parent: Parent, ids: &[Uuid]) -> Result<(), ApiError> {
    let (sql_attach, sql_remove, parent_id, purpose) = match parent {
        Parent::Assignment(id) => (
            "UPDATE attachments SET assignment_id = $1, updated_at = now()
             WHERE id = ANY($2) AND purpose = $3
               AND ((uploaded_by = app_current_user() AND assignment_id IS NULL AND submission_id IS NULL)
                    OR assignment_id = $1)",
            "DELETE FROM attachments WHERE assignment_id = $1 AND id <> ALL($2)",
            id,
            AttachmentPurpose::Assignment,
        ),
        Parent::Submission(id) => (
            "UPDATE attachments SET submission_id = $1, updated_at = now()
             WHERE id = ANY($2) AND purpose = $3
               AND ((uploaded_by = app_current_user() AND assignment_id IS NULL AND submission_id IS NULL)
                    OR submission_id = $1)",
            "DELETE FROM attachments WHERE submission_id = $1 AND id <> ALL($2)",
            id,
            AttachmentPurpose::Submission,
        ),
    };
    let attached = sqlx::query(sql_attach)
        .bind(parent_id)
        .bind(ids)
        .bind(purpose.as_str())
        .execute(&mut **tx)
        .await?
        .rows_affected();
    if attached != ids.len() as u64 {
        return Err(ApiError::Rejected("invalid-attachment"));
    }
    sqlx::query(sql_remove)
        .bind(parent_id)
        .bind(ids)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn attachments_of(tx: &mut Tx, parent: Parent) -> Result<Vec<Attachment>, ApiError> {
    let (sql, id) = match parent {
        Parent::Assignment(id) => ("WHERE f.assignment_id = $1 ORDER BY f.created_at, f.id", id),
        Parent::Submission(id) => ("WHERE f.submission_id = $1 ORDER BY f.created_at, f.id", id),
    };
    let rows: Vec<AttachmentRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {ATTACHMENT_COLUMNS} FROM attachments f {sql}"
    )))
    .bind(id)
    .fetch_all(&mut **tx)
    .await?;
    rows.into_iter()
        .map(AttachmentRow::into_attachment)
        .collect()
}

/// `(assignment_id, id, status, submitted_at, is_late, score)` of the caller's submissions.
type MineRow = (Uuid, Uuid, String, DateTime<Utc>, bool, Option<i32>);

#[derive(Debug, sqlx::FromRow)]
struct SubmissionRow {
    id: Uuid,
    assignment_id: Uuid,
    student_id: Uuid,
    student_name: String,
    status: String,
    note: Option<String>,
    submitted_at: DateTime<Utc>,
    is_late: bool,
    score: Option<i32>,
    feedback: Option<String>,
    graded_at: Option<DateTime<Utc>>,
    graded_by: Option<Uuid>,
    grader_name: Option<String>,
}

const SUBMISSION_COLUMNS: &str = "SELECT s.id, s.assignment_id, s.student_id, u.name AS student_name, s.status, s.note,
        s.submitted_at, s.is_late, s.score, s.feedback, s.graded_at, s.graded_by, g.name AS grader_name
     FROM submissions s
     JOIN users u ON u.id = s.student_id
     LEFT JOIN users g ON g.id = s.graded_by";

impl SubmissionRow {
    fn into_submission(self, attachments: Vec<Attachment>) -> Result<Submission, ApiError> {
        Ok(Submission {
            id: self.id,
            assignment_id: self.assignment_id,
            student: PersonRef {
                id: self.student_id,
                name: self.student_name,
            },
            status: parse(&self.status)?,
            note: self.note,
            submitted_at: self.submitted_at,
            is_late: self.is_late,
            score: self.score,
            feedback: self.feedback,
            graded_at: self.graded_at,
            graded_by: person(self.graded_by, self.grader_name),
            attachments,
        })
    }
}

async fn load_submission(
    tx: &mut Tx,
    filter: &'static str,
    a: Uuid,
    b: Option<Uuid>,
) -> Result<Option<SubmissionRow>, ApiError> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SUBMISSION_COLUMNS} {filter}"
    )))
    .bind(a)
    .bind(b)
    .fetch_optional(&mut **tx)
    .await?)
}

async fn submission_by_id(tx: &mut Tx, id: Uuid) -> Result<Option<SubmissionRow>, ApiError> {
    load_submission(tx, "WHERE s.id = $1 AND $2::uuid IS NULL", id, None).await
}

async fn submission_of(
    tx: &mut Tx,
    assignment: Uuid,
    student: Uuid,
) -> Result<Option<SubmissionRow>, ApiError> {
    load_submission(
        tx,
        "WHERE s.assignment_id = $1 AND s.student_id = $2",
        assignment,
        Some(student),
    )
    .await
}

async fn full_submission(tx: &mut Tx, row: SubmissionRow) -> Result<Submission, ApiError> {
    let files = attachments_of(tx, Parent::Submission(row.id)).await?;
    row.into_submission(files)
}

async fn counts(tx: &mut Tx, ids: &[Uuid]) -> Result<Vec<(Uuid, SubmissionCounts)>, ApiError> {
    let rows: Vec<(Uuid, i64, i64, i64)> = sqlx::query_as(
        "SELECT a.id,
                (SELECT count(*) FROM class_enrollments e WHERE e.class_id = cs.class_id),
                (SELECT count(*) FROM submissions s WHERE s.assignment_id = a.id),
                (SELECT count(*) FROM submissions s WHERE s.assignment_id = a.id AND s.status = 'graded')
         FROM assignments a JOIN class_subjects cs ON cs.id = a.class_subject_id
         WHERE a.id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, students, submitted, graded)| {
            (
                id,
                SubmissionCounts {
                    students,
                    submitted,
                    graded,
                },
            )
        })
        .collect())
}

async fn detail(
    tx: &mut Tx,
    roles: &Roles,
    a: &AssignmentRow,
    view: View,
) -> Result<AssignmentDetail, ApiError> {
    let attachments = attachments_of(tx, Parent::Assignment(a.id)).await?;
    let counts = if view.is_staff() {
        counts(tx, &[a.id]).await?.first().map(|(_, c)| *c)
    } else {
        None
    };
    let my_submission = if view == View::Student {
        match submission_of(tx, a.id, roles.me).await? {
            Some(row) => Some(full_submission(tx, row).await?),
            None => None,
        }
    } else {
        None
    };
    Ok(AssignmentDetail {
        assignment: a.to_assignment(),
        attachments,
        can_manage: view == View::Manager,
        can_review: view.is_staff(),
        counts,
        my_submission,
    })
}

/// The assignment and how the caller sees it; invisible → `404`.
async fn visible(
    tx: &mut Tx,
    roles: &Roles,
    id: Uuid,
    for_update: bool,
) -> Result<(AssignmentRow, View), ApiError> {
    let a = access::load_assignment(tx, id, for_update)
        .await?
        .ok_or(ApiError::NotFound)?;
    match access::view_of(tx, roles, &a).await? {
        View::None => Err(ApiError::NotFound),
        view => Ok((a, view)),
    }
}

fn require_manager(view: View) -> Result<(), ApiError> {
    match view {
        View::Manager => Ok(()),
        _ => Err(ApiError::Forbidden("insufficient-role")),
    }
}

// ---------------------------------------------------------------------------
// Handlers: assignments
// ---------------------------------------------------------------------------

/// Class subjects of the active academic year the caller may create
/// assignments for (teachers: the subjects they teach; school admins: all).
#[utoipa::path(get, path = "/v1/me/class-subjects", tag = "assignments",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Class subjects, by class and subject", body = [TeachingItem]),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
    ))]
pub async fn my_class_subjects(
    State(state): State<AppState>,
    user: SchoolUser,
) -> Result<Json<Vec<TeachingItem>>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    if !(roles.admin || roles.teacher) {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        class_id: Uuid,
        class_name: String,
        subject_id: Uuid,
        subject_code: String,
        subject_name: String,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT cs.id, c.id AS class_id, c.name AS class_name, sub.id AS subject_id,
                sub.code AS subject_code, sub.name AS subject_name
         FROM class_subjects cs
         JOIN classes c ON c.id = cs.class_id
         JOIN academic_years ay ON ay.id = c.academic_year_id AND ay.is_active
         JOIN subjects sub ON sub.id = cs.subject_id
         WHERE $1 OR cs.teacher_id = app_current_user()
         ORDER BY c.name, sub.name, cs.id",
    )
    .bind(roles.admin)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| TeachingItem {
                id: r.id,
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
            .collect(),
    ))
}

/// Creates an assignment and notifies the class's students.
#[utoipa::path(post, path = "/v1/assignments", tag = "assignments",
    security(("bearer" = [])),
    request_body = CreateAssignmentRequest,
    responses(
        (status = 201, description = "Assignment created", body = AssignmentDetail),
        (status = 400, description = "due-in-past | inactive-academic-year | invalid-attachment | too-many-attachments | bad-request", body = Problem),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 404, description = "Class subject not found", body = Problem),
    ))]
pub async fn create_assignment(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiJson(req): ApiJson<CreateAssignmentRequest>,
) -> Result<(StatusCode, Json<AssignmentDetail>), ApiError> {
    let title = title(&req.title)?;
    let description = optional_text(req.description, "description", MAX_TEXT_CHARS)?;
    let max_score = max_score(req.max_score)?;
    let files = attachment_ids(req.attachment_ids.as_deref().unwrap_or_default())?;

    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    let (teacher_id, year_active): (Option<Uuid>, bool) = sqlx::query_as(
        "SELECT cs.teacher_id, ay.is_active
         FROM class_subjects cs
         JOIN classes c ON c.id = cs.class_id
         JOIN academic_years ay ON ay.id = c.academic_year_id
         WHERE cs.id = $1",
    )
    .bind(req.class_subject_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ApiError::NotFound)?;
    if !(roles.admin || (roles.teacher && teacher_id == Some(user.user_id))) {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    if !year_active {
        return Err(ApiError::Rejected("inactive-academic-year"));
    }
    if req.due_at <= Utc::now() {
        return Err(ApiError::Rejected("due-in-past"));
    }

    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO assignments (school_id, class_subject_id, title, description, due_at, max_score,
                allow_late, created_by, created_at, updated_at)
         VALUES (app_current_school(), $1, $2, $3, $4, $5, $6, app_current_user(), now(), now())
         RETURNING id",
    )
    .bind(req.class_subject_id)
    .bind(&title)
    .bind(&description)
    .bind(req.due_at)
    .bind(max_score)
    .bind(req.allow_late.unwrap_or(true))
    .fetch_one(&mut *tx)
    .await?;
    set_attachments(&mut tx, Parent::Assignment(id), &files).await?;
    let a = access::load_assignment(&mut tx, id, false)
        .await?
        .ok_or(ApiError::NotFound)?;
    let events = notify::assignment_created(&mut tx, &a).await?;
    let body = detail(&mut tx, &roles, &a, View::Manager).await?;
    tx.commit().await?;
    state.realtime.publish(&events).await;
    Ok((StatusCode::CREATED, Json(body)))
}

/// Assignments the caller may see, newest first: school admins all,
/// teachers those of the subjects they teach, created or of their homeroom
/// class, students those of their classes. Parents: `403` until M6.
#[utoipa::path(get, path = "/v1/assignments", tag = "assignments",
    security(("bearer" = [])),
    params(AssignmentsQuery),
    responses(
        (status = 200, description = "One page of assignments", body = AssignmentPage),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
    ))]
pub async fn list_assignments(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiQuery(query): ApiQuery<AssignmentsQuery>,
) -> Result<Json<AssignmentPage>, ApiError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = match query.student_id {
        Some(id) => Roles::as_child(
            crate::guardians::effective_student(&mut tx, user.user_id, Some(id)).await?,
        ),
        None => Roles::load(&mut tx, user.user_id).await?,
    };
    if !(roles.admin || roles.teacher || roles.student) {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    let rows: Vec<AssignmentRow> = sqlx::query_as(concat!(
        crate::assignment_columns!(),
        " WHERE ($1
                 OR ($2 AND (cs.teacher_id = $7 OR a.created_by = $7 OR c.homeroom_teacher_id = $7))
                 OR ($3 AND EXISTS (SELECT 1 FROM class_enrollments e
                                    WHERE e.class_id = c.id AND e.student_id = $7)))
            AND ($4::uuid IS NULL OR a.class_subject_id = $4)
            AND ($5::uuid IS NULL OR a.id < $5)
          ORDER BY a.id DESC
          LIMIT $6"
    ))
    .bind(roles.admin)
    .bind(roles.teacher)
    .bind(roles.student)
    .bind(query.class_subject_id)
    .bind(query.cursor)
    .bind(limit + 1)
    .bind(roles.me)
    .fetch_all(&mut *tx)
    .await?;
    let has_more = rows.len() as i64 > limit;
    let rows: Vec<AssignmentRow> = rows.into_iter().take(limit as usize).collect();
    let next_cursor = if has_more {
        rows.last().map(|r| r.id)
    } else {
        None
    };

    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let staff_ids: Vec<Uuid> = rows
        .iter()
        .filter(|r| roles.can_review(r))
        .map(|r| r.id)
        .collect();
    let counts = counts(&mut tx, &staff_ids).await?;
    let mine: Vec<MineRow> = if roles.student {
        sqlx::query_as(
            "SELECT assignment_id, id, status, submitted_at, is_late, score FROM submissions
             WHERE student_id = $2 AND assignment_id = ANY($1)",
        )
        .bind(&ids)
        .bind(roles.me)
        .fetch_all(&mut *tx)
        .await?
    } else {
        vec![]
    };
    tx.commit().await?;

    let items = rows
        .iter()
        .map(|r| {
            let staff = roles.can_review(r);
            let my_submission = mine
                .iter()
                .find(|m| m.0 == r.id)
                .map(|m| {
                    Ok::<_, ApiError>(SubmissionBrief {
                        id: m.1,
                        status: parse(&m.2)?,
                        submitted_at: m.3,
                        is_late: m.4,
                        score: m.5,
                    })
                })
                .transpose()?;
            Ok(AssignmentSummary {
                assignment: r.to_assignment(),
                can_manage: roles.can_manage(r),
                counts: if staff {
                    counts.iter().find(|c| c.0 == r.id).map(|c| c.1)
                } else {
                    None
                },
                my_submission,
            })
        })
        .collect::<Result<_, ApiError>>()?;
    Ok(Json(AssignmentPage { items, next_cursor }))
}

/// One assignment with its files; students also get their submission,
/// staff the submission counts.
#[utoipa::path(get, path = "/v1/assignments/{id}", tag = "assignments",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Assignment id"), ChildQuery),
    responses(
        (status = 200, description = "Assignment", body = AssignmentDetail),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
        (status = 404, description = "Assignment not found or not visible", body = Problem),
    ))]
pub async fn assignment_detail(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
    ApiQuery(query): ApiQuery<ChildQuery>,
) -> Result<Json<AssignmentDetail>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = match query.student_id {
        Some(child) => Roles::as_child(
            crate::guardians::effective_student(&mut tx, user.user_id, Some(child)).await?,
        ),
        None => Roles::load(&mut tx, user.user_id).await?,
    };
    let (a, view) = visible(&mut tx, &roles, id, false).await?;
    let body = detail(&mut tx, &roles, &a, view).await?;
    tx.commit().await?;
    Ok(Json(body))
}

/// Edits an assignment (managers). `attachment_ids`, when given, replaces
/// the files.
#[utoipa::path(put, path = "/v1/assignments/{id}", tag = "assignments",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Assignment id")),
    request_body = UpdateAssignmentRequest,
    responses(
        (status = 200, description = "Assignment updated", body = AssignmentDetail),
        (status = 400, description = "invalid-attachment | too-many-attachments | bad-request", body = Problem),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 404, description = "Assignment not found or not visible", body = Problem),
        (status = 409, description = "score-above-max: a graded submission scores above the new max_score", body = Problem),
    ))]
pub async fn update_assignment(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
    ApiJson(req): ApiJson<UpdateAssignmentRequest>,
) -> Result<Json<AssignmentDetail>, ApiError> {
    let title = title(&req.title)?;
    let description = optional_text(req.description, "description", MAX_TEXT_CHARS)?;
    let max_score = max_score(req.max_score)?;
    let files = req
        .attachment_ids
        .as_deref()
        .map(attachment_ids)
        .transpose()?;

    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    let (a, view) = visible(&mut tx, &roles, id, true).await?;
    require_manager(view)?;
    let top: Option<i32> = sqlx::query_scalar(
        "SELECT max(score) FROM submissions WHERE assignment_id = $1 AND status = 'graded'",
    )
    .bind(a.id)
    .fetch_one(&mut *tx)
    .await?;
    if top.is_some_and(|t| t > max_score) {
        return Err(ApiError::Conflict("score-above-max"));
    }
    sqlx::query(
        "UPDATE assignments SET title = $2, description = $3, due_at = $4, max_score = $5,
                allow_late = $6, updated_at = now(),
                reminded_at = CASE WHEN due_at = $4 THEN reminded_at END
         WHERE id = $1",
    )
    .bind(a.id)
    .bind(&title)
    .bind(&description)
    .bind(req.due_at)
    .bind(max_score)
    .bind(req.allow_late.unwrap_or(a.allow_late))
    .execute(&mut *tx)
    .await?;
    if let Some(files) = files {
        set_attachments(&mut tx, Parent::Assignment(a.id), &files).await?;
    }
    let a = access::load_assignment(&mut tx, id, false)
        .await?
        .ok_or(ApiError::NotFound)?;
    let body = detail(&mut tx, &roles, &a, view).await?;
    tx.commit().await?;
    Ok(Json(body))
}

/// Deletes an assignment that has no submissions yet (managers).
#[utoipa::path(delete, path = "/v1/assignments/{id}", tag = "assignments",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Assignment id")),
    responses(
        (status = 204, description = "Deleted with its files"),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 404, description = "Assignment not found or not visible", body = Problem),
        (status = 409, description = "has-submissions", body = Problem),
    ))]
pub async fn delete_assignment(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    let (a, view) = visible(&mut tx, &roles, id, true).await?;
    require_manager(view)?;
    let has_submissions: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM submissions WHERE assignment_id = $1)")
            .bind(a.id)
            .fetch_one(&mut *tx)
            .await?;
    if has_submissions {
        return Err(ApiError::Conflict("has-submissions"));
    }
    sqlx::query("DELETE FROM assignments WHERE id = $1")
        .bind(a.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------
// Handlers: submissions
// ---------------------------------------------------------------------------

/// Submits (or resubmits) the caller's work: a note and/or files. Allowed
/// until graded; after the due date only when the assignment accepts late
/// work (the submission is then flagged `is_late`).
#[utoipa::path(put, path = "/v1/assignments/{id}/submission", tag = "assignments",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Assignment id")),
    request_body = SubmitRequest,
    responses(
        (status = 201, description = "Submitted", body = Submission),
        (status = 200, description = "Resubmitted", body = Submission),
        (status = 400, description = "empty-submission | invalid-attachment | too-many-attachments | bad-request", body = Problem),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role (staff cannot submit)", body = Problem),
        (status = 404, description = "Assignment not found or not visible", body = Problem),
        (status = 409, description = "already-graded | past-due", body = Problem),
    ))]
pub async fn submit(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
    ApiJson(req): ApiJson<SubmitRequest>,
) -> Result<(StatusCode, Json<Submission>), ApiError> {
    let note = optional_text(req.note, "note", MAX_TEXT_CHARS)?;
    let files = attachment_ids(&req.attachment_ids)?;
    if note.is_none() && files.is_empty() {
        return Err(ApiError::Rejected("empty-submission"));
    }

    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    let a = access::load_assignment(&mut tx, id, false)
        .await?
        .ok_or(ApiError::NotFound)?;
    let enrolled = roles.student && access::is_enrolled(&mut tx, a.class_id, user.user_id).await?;
    if !enrolled {
        return Err(if roles.can_review(&a) {
            ApiError::Forbidden("insufficient-role")
        } else {
            ApiError::NotFound
        });
    }
    let late = Utc::now() > a.due_at;
    if late && !a.allow_late {
        return Err(ApiError::Conflict("past-due"));
    }

    // Upsert unless already graded (also guards a concurrent grading).
    let saved: Option<(Uuid, bool)> = sqlx::query_as(
        "INSERT INTO submissions AS s (school_id, assignment_id, student_id, status, note, submitted_at,
                is_late, created_at, updated_at)
         VALUES (app_current_school(), $1, app_current_user(), 'submitted', $2, now(), $3, now(), now())
         ON CONFLICT (assignment_id, student_id) DO UPDATE
            SET note = EXCLUDED.note, submitted_at = now(), is_late = EXCLUDED.is_late, updated_at = now()
            WHERE s.status = 'submitted'
         RETURNING s.id, (xmax = 0) AS inserted",
    )
    .bind(a.id)
    .bind(&note)
    .bind(late)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((submission_id, inserted)) = saved else {
        return Err(ApiError::Conflict("already-graded"));
    };
    set_attachments(&mut tx, Parent::Submission(submission_id), &files).await?;
    let row = submission_by_id(&mut tx, submission_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let body = full_submission(&mut tx, row).await?;
    tx.commit().await?;
    let status = if inserted {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(body)))
}

/// Every enrolled student with their submission (staff: managers and the
/// homeroom teacher).
#[utoipa::path(get, path = "/v1/assignments/{id}/submissions", tag = "assignments",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Assignment id")),
    responses(
        (status = 200, description = "Students by name with their submissions", body = [SubmissionRosterEntry]),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 404, description = "Assignment not found or not visible", body = Problem),
    ))]
pub async fn submissions_roster(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<SubmissionRosterEntry>>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    let (a, view) = visible(&mut tx, &roles, id, false).await?;
    if !view.is_staff() {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    let students: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT u.id, u.name FROM class_enrollments e JOIN users u ON u.id = e.student_id
         WHERE e.class_id = $1 ORDER BY u.name, u.id",
    )
    .bind(a.class_id)
    .fetch_all(&mut *tx)
    .await?;
    let submissions: Vec<SubmissionRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SUBMISSION_COLUMNS} WHERE s.assignment_id = $1"
    )))
    .bind(a.id)
    .fetch_all(&mut *tx)
    .await?;
    let submission_ids: Vec<Uuid> = submissions.iter().map(|s| s.id).collect();
    #[derive(sqlx::FromRow)]
    struct FileOf {
        submission_id: Uuid,
        #[sqlx(flatten)]
        file: AttachmentRow,
    }
    let files: Vec<FileOf> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT f.submission_id, {ATTACHMENT_COLUMNS} FROM attachments f
         WHERE f.submission_id = ANY($1) ORDER BY f.created_at, f.id"
    )))
    .bind(&submission_ids)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let mut by_student: std::collections::HashMap<Uuid, SubmissionRow> =
        submissions.into_iter().map(|s| (s.student_id, s)).collect();
    let mut files_of: std::collections::HashMap<Uuid, Vec<Attachment>> =
        std::collections::HashMap::new();
    for f in files {
        files_of
            .entry(f.submission_id)
            .or_default()
            .push(f.file.into_attachment()?);
    }
    let roster = students
        .into_iter()
        .map(|(student_id, name)| {
            let submission = by_student
                .remove(&student_id)
                .map(|row| {
                    let files = files_of.remove(&row.id).unwrap_or_default();
                    row.into_submission(files)
                })
                .transpose()?;
            Ok(SubmissionRosterEntry {
                student: PersonRef {
                    id: student_id,
                    name,
                },
                submission,
            })
        })
        .collect::<Result<_, ApiError>>()?;
    Ok(Json(roster))
}

/// One submission: its student, or staff of the assignment.
#[utoipa::path(get, path = "/v1/submissions/{id}", tag = "assignments",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Submission id")),
    responses(
        (status = 200, description = "Submission with files", body = Submission),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
        (status = 404, description = "Submission not found or not visible", body = Problem),
    ))]
pub async fn submission_detail(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Submission>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let row = submission_by_id(&mut tx, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if row.student_id != user.user_id {
        let roles = Roles::load(&mut tx, user.user_id).await?;
        let (_, view) = visible(&mut tx, &roles, row.assignment_id, false).await?;
        if !view.is_staff() {
            return Err(ApiError::NotFound);
        }
    }
    let body = full_submission(&mut tx, row).await?;
    tx.commit().await?;
    Ok(Json(body))
}

/// Grades (or regrades) a submission and notifies the student.
#[utoipa::path(put, path = "/v1/submissions/{id}/grade", tag = "assignments",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Submission id")),
    request_body = GradeRequest,
    responses(
        (status = 200, description = "Graded", body = Submission),
        (status = 400, description = "score-out-of-range | bad-request", body = Problem),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 404, description = "Submission not found or not visible", body = Problem),
    ))]
pub async fn grade(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
    ApiJson(req): ApiJson<GradeRequest>,
) -> Result<Json<Submission>, ApiError> {
    let feedback = optional_text(req.feedback, "feedback", MAX_FEEDBACK_CHARS)?;
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    let (assignment_id, student_id): (Uuid, Uuid) = sqlx::query_as(
        "SELECT assignment_id, student_id FROM submissions WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ApiError::NotFound)?;
    let (a, view) = visible(&mut tx, &roles, assignment_id, false).await?;
    if !view.is_staff() {
        return Err(ApiError::NotFound);
    }
    require_manager(view)?;
    if !(0..=a.max_score).contains(&req.score) {
        return Err(ApiError::Rejected("score-out-of-range"));
    }
    sqlx::query(
        "UPDATE submissions SET status = 'graded', score = $2, feedback = $3,
                graded_by = app_current_user(), graded_at = now(), updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(req.score)
    .bind(&feedback)
    .execute(&mut *tx)
    .await?;
    let events = notify::assignment_graded(&mut tx, &a, id, student_id, req.score).await?;
    let row = submission_by_id(&mut tx, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let body = full_submission(&mut tx, row).await?;
    tx.commit().await?;
    state.realtime.publish(&events).await;
    Ok(Json(body))
}
