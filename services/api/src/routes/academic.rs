//! Academic structure reads: the active academic year, classes and weekly
//! schedules. All writes happen in the admin panel; `app_api` only has
//! `SELECT` on these tables.
//!
//! Every query runs in `db::scoped`, so RLS limits rows to the token's school;
//! visibility inside the school is decided here from roles re-read from the
//! database: a school admin sees every class, a teacher the classes they are
//! homeroom teacher of or teach a subject in, a student their enrolled class,
//! a parent nothing yet (parent–child links arrive in M6).
//!
//! Schedules are cached in Redis after the visibility check ([`cache`]).

use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::routing::get;
use chrono::{NaiveDate, NaiveTime};
use domain::SchoolRole;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::auth::extract::SchoolUser;
use crate::cache;
use crate::db::{self, Tx};
use crate::error::{ApiError, ApiQuery, Problem};
use crate::routes::school::current_roles;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/academic-years/active", get(active_academic_year))
        .route("/classes", get(classes))
        .route("/classes/{id}", get(class_detail))
        .route("/classes/{id}/schedule", get(class_schedule))
        .route("/schedule", get(weekly_schedule))
}

// ---------------------------------------------------------------------------
// Response types
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PersonRef {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SubjectRef {
    pub id: Uuid,
    pub code: String,
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ClassRef {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Term {
    pub id: Uuid,
    pub name: String,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AcademicYear {
    pub id: Uuid,
    pub name: String,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
    pub terms: Vec<Term>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ClassSummary {
    pub id: Uuid,
    pub name: String,
    pub grade_level: i16,
    pub academic_year_id: Uuid,
    pub homeroom_teacher: Option<PersonRef>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ClassPage {
    pub items: Vec<ClassSummary>,
    pub next_cursor: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ClassSubjectItem {
    pub id: Uuid,
    pub subject: SubjectRef,
    pub teacher: Option<PersonRef>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ClassDetail {
    pub id: Uuid,
    pub name: String,
    pub grade_level: i16,
    pub academic_year_id: Uuid,
    pub homeroom_teacher: Option<PersonRef>,
    pub subjects: Vec<ClassSubjectItem>,
}

/// A weekly slot. Times are wall-clock times in the school's timezone
/// (`HH:MM:SS`), half-open `[starts_at, ends_at)`; `day_of_week` is ISO
/// (1 = Senin … 7 = Minggu).
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ScheduleSlot {
    pub id: Uuid,
    /// Teaching assignment of this slot (used to open attendance sessions).
    pub class_subject_id: Uuid,
    pub day_of_week: i16,
    #[schema(value_type = String, example = "07:00:00")]
    pub starts_at: NaiveTime,
    #[schema(value_type = String, example = "08:30:00")]
    pub ends_at: NaiveTime,
    pub room: Option<String>,
    pub class: ClassRef,
    pub subject: SubjectRef,
    pub teacher: Option<PersonRef>,
}

/// Whose schedule `GET /v1/schedule` returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleRole {
    Teacher,
    Student,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WeeklySchedule {
    pub role: ScheduleRole,
    /// Active academic year; `null` (and no slots) when the school has none.
    pub academic_year_id: Option<Uuid>,
    pub slots: Vec<ScheduleSlot>,
}

// ---------------------------------------------------------------------------
// Visibility
// ---------------------------------------------------------------------------

/// Which classes the caller may see, from roles re-read in this transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Viewer {
    admin: bool,
    teacher: bool,
    student: bool,
}

impl Viewer {
    fn from_roles(roles: &[SchoolRole]) -> Self {
        Self {
            admin: roles.contains(&SchoolRole::SchoolAdmin),
            teacher: roles.contains(&SchoolRole::Teacher),
            student: roles.contains(&SchoolRole::Student),
        }
    }

    fn sees_any_class(self) -> bool {
        self.admin || self.teacher || self.student
    }
}

/// `$1` admin, `$2` teacher, `$3` student flags; class alias `c`.
macro_rules! class_visible {
    () => {
        "($1
          OR ($2 AND (c.homeroom_teacher_id = app_current_user()
                      OR EXISTS (SELECT 1 FROM class_subjects vcs
                                 WHERE vcs.class_id = c.id AND vcs.teacher_id = app_current_user())))
          OR ($3 AND EXISTS (SELECT 1 FROM class_enrollments ve
                             WHERE ve.class_id = c.id AND ve.student_id = app_current_user())))"
    };
}

macro_rules! class_columns {
    () => {
        "SELECT c.id, c.name, c.grade_level, c.academic_year_id, h.id AS homeroom_id, h.name AS homeroom_name
         FROM classes c
         LEFT JOIN users h ON h.id = c.homeroom_teacher_id"
    };
}

macro_rules! slot_columns {
    () => {
        "SELECT s.id, s.class_subject_id, s.day_of_week, s.starts_at, s.ends_at, s.room,
                c.id AS class_id, c.name AS class_name,
                sub.id AS subject_id, sub.code AS subject_code, sub.name AS subject_name,
                t.id AS teacher_id, t.name AS teacher_name
         FROM schedules s
         JOIN class_subjects cs ON cs.id = s.class_subject_id
         JOIN classes c ON c.id = cs.class_id
         JOIN subjects sub ON sub.id = cs.subject_id
         LEFT JOIN users t ON t.id = cs.teacher_id"
    };
}

macro_rules! slot_order {
    () => {
        " ORDER BY s.day_of_week, s.starts_at, c.name, s.id"
    };
}

#[derive(sqlx::FromRow)]
struct ClassRow {
    id: Uuid,
    name: String,
    grade_level: i16,
    academic_year_id: Uuid,
    homeroom_id: Option<Uuid>,
    homeroom_name: Option<String>,
}

impl From<ClassRow> for ClassSummary {
    fn from(r: ClassRow) -> Self {
        ClassSummary {
            id: r.id,
            name: r.name,
            grade_level: r.grade_level,
            academic_year_id: r.academic_year_id,
            homeroom_teacher: person(r.homeroom_id, r.homeroom_name),
        }
    }
}

#[derive(sqlx::FromRow)]
struct SlotRow {
    id: Uuid,
    class_subject_id: Uuid,
    day_of_week: i16,
    starts_at: NaiveTime,
    ends_at: NaiveTime,
    room: Option<String>,
    class_id: Uuid,
    class_name: String,
    subject_id: Uuid,
    subject_code: String,
    subject_name: String,
    teacher_id: Option<Uuid>,
    teacher_name: Option<String>,
}

impl From<SlotRow> for ScheduleSlot {
    fn from(r: SlotRow) -> Self {
        ScheduleSlot {
            id: r.id,
            class_subject_id: r.class_subject_id,
            day_of_week: r.day_of_week,
            starts_at: r.starts_at,
            ends_at: r.ends_at,
            room: r.room,
            class: ClassRef {
                id: r.class_id,
                name: r.class_name,
            },
            subject: SubjectRef {
                id: r.subject_id,
                code: r.subject_code,
                name: r.subject_name,
            },
            teacher: person(r.teacher_id, r.teacher_name),
        }
    }
}

/// A user row is only visible to `app_api` while they belong to the school.
fn person(id: Option<Uuid>, name: Option<String>) -> Option<PersonRef> {
    Some(PersonRef {
        id: id?,
        name: name?,
    })
}

async fn active_year_id(tx: &mut Tx) -> Result<Option<Uuid>, ApiError> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM academic_years WHERE school_id = app_current_school() AND is_active",
    )
    .fetch_optional(&mut **tx)
    .await?)
}

/// The class if the viewer may see it, else `None` (other school or unrelated).
async fn visible_class(
    tx: &mut Tx,
    viewer: Viewer,
    id: Uuid,
) -> Result<Option<ClassRow>, ApiError> {
    Ok(sqlx::query_as(concat!(
        class_columns!(),
        " WHERE c.id = $4 AND ",
        class_visible!()
    ))
    .bind(viewer.admin)
    .bind(viewer.teacher)
    .bind(viewer.student)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?)
}

/// Picks whose schedule to show: an explicit `as` must be a role the user
/// holds; without it, teacher wins over student. No role mixing.
fn schedule_role(
    roles: &[SchoolRole],
    requested: Option<ScheduleRole>,
) -> Result<ScheduleRole, ApiError> {
    let holds = |r: ScheduleRole| match r {
        ScheduleRole::Teacher => roles.contains(&SchoolRole::Teacher),
        ScheduleRole::Student => roles.contains(&SchoolRole::Student),
    };
    let role = match requested {
        Some(r) => r,
        None if holds(ScheduleRole::Teacher) => ScheduleRole::Teacher,
        None => ScheduleRole::Student,
    };
    if holds(role) {
        Ok(role)
    } else {
        Err(ApiError::Forbidden("insufficient-role"))
    }
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// The school's active academic year with its terms.
#[utoipa::path(get, path = "/v1/academic-years/active", tag = "academic",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Active academic year", body = AcademicYear),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
        (status = 404, description = "The school has no active academic year", body = Problem),
    ))]
pub async fn active_academic_year(
    State(state): State<AppState>,
    user: SchoolUser,
) -> Result<Json<AcademicYear>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    current_roles(&mut tx).await?;

    let year: Option<(Uuid, String, NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT id, name, starts_on, ends_on FROM academic_years
         WHERE school_id = app_current_school() AND is_active",
    )
    .fetch_optional(&mut *tx)
    .await?;
    let (id, name, starts_on, ends_on) = year.ok_or(ApiError::NotFound)?;
    let terms: Vec<(Uuid, String, NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT id, name, starts_on, ends_on FROM terms
         WHERE academic_year_id = $1 ORDER BY starts_on, name",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(AcademicYear {
        id,
        name,
        starts_on,
        ends_on,
        terms: terms
            .into_iter()
            .map(|(id, name, starts_on, ends_on)| Term {
                id,
                name,
                starts_on,
                ends_on,
            })
            .collect(),
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct ClassesQuery {
    /// Academic year (default: the active year; none active → empty page).
    pub academic_year_id: Option<Uuid>,
    /// Page size (1–100, default 50).
    pub limit: Option<i64>,
    /// `next_cursor` from the previous page.
    pub cursor: Option<Uuid>,
}

/// Classes the caller may see in one academic year, ordered by id.
#[utoipa::path(get, path = "/v1/classes", tag = "academic",
    security(("bearer" = [])),
    params(ClassesQuery),
    responses(
        (status = 200, description = "One page of classes", body = ClassPage),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
    ))]
pub async fn classes(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiQuery(query): ApiQuery<ClassesQuery>,
) -> Result<Json<ClassPage>, ApiError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let viewer = Viewer::from_roles(&current_roles(&mut tx).await?);
    if !viewer.sees_any_class() {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    let year = match query.academic_year_id {
        Some(id) => Some(id),
        None => active_year_id(&mut tx).await?,
    };
    let Some(year) = year else {
        tx.commit().await?;
        return Ok(Json(ClassPage {
            items: vec![],
            next_cursor: None,
        }));
    };

    let rows: Vec<ClassRow> = sqlx::query_as(concat!(
        class_columns!(),
        " WHERE c.academic_year_id = $4 AND ($5::uuid IS NULL OR c.id > $5) AND ",
        class_visible!(),
        " ORDER BY c.id LIMIT $6"
    ))
    .bind(viewer.admin)
    .bind(viewer.teacher)
    .bind(viewer.student)
    .bind(year)
    .bind(query.cursor)
    .bind(limit + 1)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let has_more = rows.len() as i64 > limit;
    let items: Vec<ClassSummary> = rows
        .into_iter()
        .take(limit as usize)
        .map(Into::into)
        .collect();
    let next_cursor = if has_more {
        items.last().map(|c| c.id)
    } else {
        None
    };
    Ok(Json(ClassPage { items, next_cursor }))
}

/// One class with its subjects and teachers.
#[utoipa::path(get, path = "/v1/classes/{id}", tag = "academic",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Class id")),
    responses(
        (status = 200, description = "Class", body = ClassDetail),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
        (status = 404, description = "Not found or not visible to this user", body = Problem),
    ))]
pub async fn class_detail(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<Json<ClassDetail>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let viewer = Viewer::from_roles(&current_roles(&mut tx).await?);
    let class = visible_class(&mut tx, viewer, id)
        .await?
        .ok_or(ApiError::NotFound)?;

    #[derive(sqlx::FromRow)]
    struct SubjectRow {
        id: Uuid,
        subject_id: Uuid,
        subject_code: String,
        subject_name: String,
        teacher_id: Option<Uuid>,
        teacher_name: Option<String>,
    }
    let subjects: Vec<SubjectRow> = sqlx::query_as(
        "SELECT cs.id, sub.id AS subject_id, sub.code AS subject_code, sub.name AS subject_name,
                t.id AS teacher_id, t.name AS teacher_name
         FROM class_subjects cs
         JOIN subjects sub ON sub.id = cs.subject_id
         LEFT JOIN users t ON t.id = cs.teacher_id
         WHERE cs.class_id = $1
         ORDER BY sub.name, cs.id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let summary = ClassSummary::from(class);
    Ok(Json(ClassDetail {
        id: summary.id,
        name: summary.name,
        grade_level: summary.grade_level,
        academic_year_id: summary.academic_year_id,
        homeroom_teacher: summary.homeroom_teacher,
        subjects: subjects
            .into_iter()
            .map(|r| ClassSubjectItem {
                id: r.id,
                subject: SubjectRef {
                    id: r.subject_id,
                    code: r.subject_code,
                    name: r.subject_name,
                },
                teacher: person(r.teacher_id, r.teacher_name),
            })
            .collect(),
    }))
}

/// Weekly slots of one class.
#[utoipa::path(get, path = "/v1/classes/{id}/schedule", tag = "academic",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Class id")),
    responses(
        (status = 200, description = "Slots ordered by day and start time", body = [ScheduleSlot]),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
        (status = 404, description = "Not found or not visible to this user", body = Problem),
    ))]
pub async fn class_schedule(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<ScheduleSlot>>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let viewer = Viewer::from_roles(&current_roles(&mut tx).await?);
    visible_class(&mut tx, viewer, id)
        .await?
        .ok_or(ApiError::NotFound)?;

    let key = cache::schedule_key(
        user.school_id,
        cache::schedule_version(&mut tx).await?,
        &format!("class:{id}"),
    );
    if let Some(slots) = cache::get(&state.redis, &key).await {
        tx.commit().await?;
        return Ok(Json(slots));
    }
    let rows: Vec<SlotRow> =
        sqlx::query_as(concat!(slot_columns!(), " WHERE c.id = $1", slot_order!()))
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
    tx.commit().await?;
    let slots: Vec<ScheduleSlot> = rows.into_iter().map(Into::into).collect();
    cache::put(&state.redis, &key, &slots).await;
    Ok(Json(slots))
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct ScheduleQuery {
    /// Whose schedule: `teacher` (slots the user teaches) or `student` (the
    /// user's class). Default: teacher if the user is a teacher, else student.
    #[serde(rename = "as")]
    #[param(rename = "as")]
    pub view: Option<ScheduleRole>,
    /// A linked child's class schedule (parents; implies `as=student`).
    pub student_id: Option<Uuid>,
}

/// The caller's weekly schedule in the active academic year.
#[utoipa::path(get, path = "/v1/schedule", tag = "academic",
    security(("bearer" = [])),
    params(ScheduleQuery),
    responses(
        (status = 200, description = "Weekly schedule", body = WeeklySchedule),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
    ))]
pub async fn weekly_schedule(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiQuery(query): ApiQuery<ScheduleQuery>,
) -> Result<Json<WeeklySchedule>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let (role, student) = match query.student_id {
        Some(id) => (
            ScheduleRole::Student,
            crate::guardians::effective_student(&mut tx, user.user_id, Some(id)).await?,
        ),
        None => (
            schedule_role(&current_roles(&mut tx).await?, query.view)?,
            user.user_id,
        ),
    };
    let Some(year) = active_year_id(&mut tx).await? else {
        tx.commit().await?;
        return Ok(Json(WeeklySchedule {
            role,
            academic_year_id: None,
            slots: vec![],
        }));
    };

    // Teacher view: the slots the user teaches; student view: the class of
    // `student` (the user or a linked child), so keys are per person.
    let variant = match role {
        ScheduleRole::Teacher => format!("teacher:{}:{year}", user.user_id),
        ScheduleRole::Student => format!("student:{student}:{year}"),
    };
    let key = cache::schedule_key(
        user.school_id,
        cache::schedule_version(&mut tx).await?,
        &variant,
    );
    if let Some(slots) = cache::get(&state.redis, &key).await {
        tx.commit().await?;
        return Ok(Json(WeeklySchedule {
            role,
            academic_year_id: Some(year),
            slots,
        }));
    }

    let sql = match role {
        ScheduleRole::Teacher => concat!(
            slot_columns!(),
            " WHERE c.academic_year_id = $1 AND cs.teacher_id = app_current_user()",
            slot_order!()
        ),
        ScheduleRole::Student => concat!(
            slot_columns!(),
            " WHERE c.academic_year_id = $1 AND EXISTS (SELECT 1 FROM class_enrollments e
                 WHERE e.class_id = c.id AND e.student_id = $2)",
            slot_order!()
        ),
    };
    let query = sqlx::query_as(sql).bind(year);
    let query = match role {
        ScheduleRole::Teacher => query,
        ScheduleRole::Student => query.bind(student),
    };
    let rows: Vec<SlotRow> = query.fetch_all(&mut *tx).await?;
    tx.commit().await?;
    let slots: Vec<ScheduleSlot> = rows.into_iter().map(Into::into).collect();
    cache::put(&state.redis, &key, &slots).await;

    Ok(Json(WeeklySchedule {
        role,
        academic_year_id: Some(year),
        slots,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_role_defaults_to_teacher_then_student() {
        let both = [SchoolRole::Teacher, SchoolRole::Student];
        assert_eq!(schedule_role(&both, None).unwrap(), ScheduleRole::Teacher);
        assert_eq!(
            schedule_role(&both, Some(ScheduleRole::Student)).unwrap(),
            ScheduleRole::Student
        );
        assert_eq!(
            schedule_role(&[SchoolRole::Student], None).unwrap(),
            ScheduleRole::Student
        );
    }

    #[test]
    fn schedule_role_must_be_held() {
        assert!(matches!(
            schedule_role(&[SchoolRole::Student], Some(ScheduleRole::Teacher)),
            Err(ApiError::Forbidden("insufficient-role"))
        ));
        assert!(matches!(
            schedule_role(&[SchoolRole::Parent], None),
            Err(ApiError::Forbidden("insufficient-role"))
        ));
        assert!(matches!(
            schedule_role(&[SchoolRole::SchoolAdmin], None),
            Err(ApiError::Forbidden("insufficient-role"))
        ));
    }

    #[test]
    fn viewer_flags_follow_roles() {
        let v = Viewer::from_roles(&[SchoolRole::Parent]);
        assert!(!v.sees_any_class());
        let v = Viewer::from_roles(&[SchoolRole::SchoolAdmin, SchoolRole::Parent]);
        assert!(v.admin && v.sees_any_class());
    }

    #[test]
    fn person_needs_a_visible_user_row() {
        assert!(person(None, None).is_none());
        assert!(person(Some(Uuid::nil()), None).is_none());
        let p = person(Some(Uuid::nil()), Some("Rina".into())).unwrap();
        assert_eq!(p.name, "Rina");
    }

    #[test]
    fn times_serialize_as_wall_clock() {
        let t = NaiveTime::from_hms_opt(7, 0, 0).unwrap();
        assert_eq!(serde_json::to_value(t).unwrap(), "07:00:00");
    }
}
