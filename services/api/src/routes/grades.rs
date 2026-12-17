//! Grades (nilai): teachers define grade items (tugas, kuis, UTS, UAS) for
//! a class subject and term, enter whole-number scores for the enrolled
//! students (or import them from a graded assignment); students see their
//! scores with weighted averages per subject (`domain::grading`).
//!
//! Permissions (roles re-read from the database):
//! - manage a class subject's items and scores: school admin or its teacher;
//! - read them: managers and the class's homeroom teacher;
//! - own grades: enrolled students. Parents: none until guardianships (M6).

use std::collections::HashMap;

use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use chrono::{DateTime, NaiveDate, Utc};
use domain::GradeKind;
use domain::grading::{self, Scored};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::assignments::access::Roles;
use crate::auth::extract::SchoolUser;
use crate::db::{self, Tx};
use crate::error::{ApiError, ApiJson, ApiQuery, Problem};
use crate::notifications::{self, NewNotification};
use crate::realtime::kind;
use crate::routes::academic::{ClassRef, PersonRef, SubjectRef, Term};
use crate::state::AppState;

const MAX_TITLE_CHARS: usize = 200;
/// Most scores in one request (a class is far smaller).
const MAX_SCORES: usize = 500;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/grade-items", get(list_items).post(create_item))
        .route(
            "/grade-items/{id}",
            get(item_detail).put(update_item).delete(delete_item),
        )
        .route("/grade-items/{id}/grades", put(save_grades))
        .route("/grade-items/{id}/sync", post(sync_item))
        .route("/me/grades", get(my_grades))
}

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, ToSchema)]
pub struct GradeItem {
    pub id: Uuid,
    pub class_subject_id: Uuid,
    pub term_id: Uuid,
    pub kind: GradeKind,
    pub title: String,
    /// Relative weight in the subject average (1–100).
    pub weight: i32,
    /// Scores are whole numbers from 0 to this value.
    pub max_score: i32,
    /// Assignment whose graded submissions are imported (`sync`).
    pub assignment_id: Option<Uuid>,
    pub class: ClassRef,
    pub subject: SubjectRef,
    /// Students with a score.
    pub graded_count: i64,
    /// Students enrolled in the class.
    pub student_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A student of the class with their score (`null` while not scored).
#[derive(Debug, Serialize, ToSchema)]
pub struct GradeEntry {
    pub student: PersonRef,
    pub score: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GradeItemDetail {
    pub item: GradeItem,
    /// Whether the caller may edit the item and enter scores.
    pub can_manage: bool,
    /// Every enrolled student, by name.
    pub roster: Vec<GradeEntry>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateGradeItemRequest {
    pub class_subject_id: Uuid,
    /// A term of the class's (active) academic year.
    pub term_id: Uuid,
    pub kind: GradeKind,
    /// 1–200 characters.
    pub title: String,
    /// 1–100, default 1.
    pub weight: Option<i32>,
    /// 1–1000, default 100; copied from the assignment when linked.
    pub max_score: Option<i32>,
    /// Graded assignment of the same class subject to import scores from.
    pub assignment_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateGradeItemRequest {
    pub kind: GradeKind,
    pub title: String,
    pub weight: Option<i32>,
    pub max_score: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ScoreInput {
    pub student_id: Uuid,
    /// `null` clears the score.
    pub score: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SaveGradesRequest {
    /// Students not listed keep their score.
    pub grades: Vec<ScoreInput>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct GradeItemsQuery {
    pub class_subject_id: Uuid,
    /// Only items of this term.
    pub term_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct MyGradesQuery {
    /// Defaults to the current term of the active academic year.
    pub term_id: Option<Uuid>,
    /// A linked child's grades (parents); default: the calling student.
    pub student_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MyGradeItem {
    pub id: Uuid,
    pub kind: GradeKind,
    pub title: String,
    pub weight: i32,
    pub max_score: i32,
    /// `null` while not scored.
    pub score: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SubjectGrades {
    pub class_subject_id: Uuid,
    pub subject: SubjectRef,
    pub teacher: Option<PersonRef>,
    /// Weighted average (0–100, 2 decimals) of the scored items.
    pub average: Option<f64>,
    pub items: Vec<MyGradeItem>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MyGrades {
    /// Terms of the active academic year.
    pub terms: Vec<Term>,
    /// The term shown; `null` without an active year or terms.
    pub term: Option<Term>,
    pub class: Option<ClassRef>,
    /// Every subject of the student's class.
    pub subjects: Vec<SubjectGrades>,
    /// Mean of the subject averages.
    pub average: Option<f64>,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// A class subject with what access checks need.
#[derive(Debug, sqlx::FromRow)]
struct ClassSubjectRow {
    id: Uuid,
    class_id: Uuid,
    academic_year_id: Uuid,
    year_active: bool,
    homeroom_teacher_id: Option<Uuid>,
    teacher_id: Option<Uuid>,
    subject_name: String,
}

impl Roles {
    fn can_manage_cs(&self, cs: &ClassSubjectRow) -> bool {
        self.admin || (self.teacher && cs.teacher_id == Some(self.me))
    }

    fn can_review_cs(&self, cs: &ClassSubjectRow) -> bool {
        self.can_manage_cs(cs) || (self.teacher && cs.homeroom_teacher_id == Some(self.me))
    }
}

async fn load_class_subject(tx: &mut Tx, id: Uuid) -> Result<Option<ClassSubjectRow>, ApiError> {
    Ok(sqlx::query_as(
        "SELECT cs.id, c.id AS class_id, c.academic_year_id, ay.is_active AS year_active,
                c.homeroom_teacher_id, cs.teacher_id, sub.name AS subject_name
         FROM class_subjects cs
         JOIN classes c ON c.id = cs.class_id
         JOIN academic_years ay ON ay.id = c.academic_year_id
         JOIN subjects sub ON sub.id = cs.subject_id
         WHERE cs.id = $1",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?)
}

#[derive(Debug, sqlx::FromRow)]
struct ItemRow {
    id: Uuid,
    class_subject_id: Uuid,
    term_id: Uuid,
    kind: String,
    title: String,
    weight: i16,
    max_score: i32,
    assignment_id: Option<Uuid>,
    class_id: Uuid,
    class_name: String,
    subject_id: Uuid,
    subject_code: String,
    subject_name: String,
    graded_count: i64,
    student_count: i64,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

const ITEM_COLUMNS: &str =
    "SELECT g.id, g.class_subject_id, g.term_id, g.kind, g.title, g.weight, g.max_score,
        g.assignment_id, c.id AS class_id, c.name AS class_name, sub.id AS subject_id,
        sub.code AS subject_code, sub.name AS subject_name,
        (SELECT count(*) FROM grades x WHERE x.grade_item_id = g.id) AS graded_count,
        (SELECT count(*) FROM class_enrollments e WHERE e.class_id = c.id) AS student_count,
        g.created_at, g.updated_at
     FROM grade_items g
     JOIN class_subjects cs ON cs.id = g.class_subject_id
     JOIN classes c ON c.id = cs.class_id
     JOIN subjects sub ON sub.id = cs.subject_id";

fn parse_kind(s: &str) -> Result<GradeKind, ApiError> {
    s.parse()
        .map_err(|e: domain::UnknownValue| ApiError::Internal(e.into()))
}

impl ItemRow {
    fn into_item(self) -> Result<GradeItem, ApiError> {
        Ok(GradeItem {
            id: self.id,
            class_subject_id: self.class_subject_id,
            term_id: self.term_id,
            kind: parse_kind(&self.kind)?,
            title: self.title,
            weight: i32::from(self.weight),
            max_score: self.max_score,
            assignment_id: self.assignment_id,
            class: ClassRef {
                id: self.class_id,
                name: self.class_name,
            },
            subject: SubjectRef {
                id: self.subject_id,
                code: self.subject_code,
                name: self.subject_name,
            },
            graded_count: self.graded_count,
            student_count: self.student_count,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

async fn load_item(tx: &mut Tx, id: Uuid) -> Result<Option<ItemRow>, ApiError> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{ITEM_COLUMNS} WHERE g.id = $1"
    )))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?)
}

/// The item, its class subject and whether the caller manages it; items the
/// caller may not read are `404`. `lock` serializes concurrent writes.
async fn visible_item(
    tx: &mut Tx,
    roles: &Roles,
    id: Uuid,
    lock: bool,
) -> Result<(ItemRow, ClassSubjectRow, bool), ApiError> {
    if lock {
        sqlx::query("SELECT 1 FROM grade_items WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?;
    }
    let item = load_item(tx, id).await?.ok_or(ApiError::NotFound)?;
    let cs = load_class_subject(tx, item.class_subject_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if !roles.can_review_cs(&cs) {
        return Err(ApiError::NotFound);
    }
    let manage = roles.can_manage_cs(&cs);
    Ok((item, cs, manage))
}

async fn roster(tx: &mut Tx, item: Uuid, class: Uuid) -> Result<Vec<GradeEntry>, ApiError> {
    let rows: Vec<(Uuid, String, Option<i32>)> = sqlx::query_as(
        "SELECT u.id, u.name, g.score
         FROM class_enrollments e
         JOIN users u ON u.id = e.student_id
         LEFT JOIN grades g ON g.grade_item_id = $1 AND g.student_id = e.student_id
         WHERE e.class_id = $2
         ORDER BY u.name, u.id",
    )
    .bind(item)
    .bind(class)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, score)| GradeEntry {
            student: PersonRef { id, name },
            score,
        })
        .collect())
}

async fn detail(tx: &mut Tx, id: Uuid, manage: bool) -> Result<GradeItemDetail, ApiError> {
    let item = load_item(tx, id).await?.ok_or(ApiError::NotFound)?;
    let roster = roster(tx, item.id, item.class_id).await?;
    Ok(GradeItemDetail {
        item: item.into_item()?,
        can_manage: manage,
        roster,
    })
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

fn weight(value: Option<i32>) -> Result<i16, ApiError> {
    let v = value.unwrap_or(1);
    if !(1..=100).contains(&v) {
        return Err(ApiError::BadRequest("weight must be 1-100".into()));
    }
    Ok(v as i16)
}

fn max_score(value: Option<i32>) -> Result<i32, ApiError> {
    let v = value.unwrap_or(100);
    if !(1..=1000).contains(&v) {
        return Err(ApiError::BadRequest("max_score must be 1-1000".into()));
    }
    Ok(v)
}

/// Copies the graded submission scores of `assignment` (students enrolled
/// in the class only) into the item; students without a graded submission
/// keep their score.
async fn import_assignment(
    tx: &mut Tx,
    item: Uuid,
    assignment: Uuid,
    class: Uuid,
) -> Result<(), ApiError> {
    sqlx::query(
        "INSERT INTO grades AS g (school_id, grade_item_id, student_id, score, graded_by, created_at, updated_at)
         SELECT app_current_school(), $1, s.student_id, s.score, s.graded_by, now(), now()
         FROM submissions s
         JOIN class_enrollments e ON e.student_id = s.student_id AND e.class_id = $3
         WHERE s.assignment_id = $2 AND s.status = 'graded'
         ON CONFLICT (grade_item_id, student_id) DO UPDATE
            SET score = EXCLUDED.score, graded_by = EXCLUDED.graded_by, updated_at = now()
            WHERE g.score IS DISTINCT FROM EXCLUDED.score",
    )
    .bind(item)
    .bind(assignment)
    .bind(class)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn top_score(tx: &mut Tx, item: Uuid) -> Result<Option<i32>, ApiError> {
    Ok(
        sqlx::query_scalar("SELECT max(score) FROM grades WHERE grade_item_id = $1")
            .bind(item)
            .fetch_one(&mut **tx)
            .await?,
    )
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// Grade items of a class subject, newest first (staff of the class subject).
#[utoipa::path(get, path = "/v1/grade-items", tag = "grades",
    security(("bearer" = [])),
    params(GradeItemsQuery),
    responses(
        (status = 200, description = "Grade items", body = [GradeItem]),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 404, description = "Class subject not found", body = Problem),
    ))]
pub async fn list_items(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiQuery(query): ApiQuery<GradeItemsQuery>,
) -> Result<Json<Vec<GradeItem>>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    let cs = load_class_subject(&mut tx, query.class_subject_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if !roles.can_review_cs(&cs) {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    let rows: Vec<ItemRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{ITEM_COLUMNS} WHERE g.class_subject_id = $1 AND ($2::uuid IS NULL OR g.term_id = $2)
         ORDER BY g.id DESC"
    )))
    .bind(cs.id)
    .bind(query.term_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(
        rows.into_iter()
            .map(ItemRow::into_item)
            .collect::<Result<_, _>>()?,
    ))
}

/// Creates a grade item; with `assignment_id` its graded scores are imported.
#[utoipa::path(post, path = "/v1/grade-items", tag = "grades",
    security(("bearer" = [])),
    request_body = CreateGradeItemRequest,
    responses(
        (status = 201, description = "Grade item created", body = GradeItemDetail),
        (status = 400, description = "term-mismatch | inactive-academic-year | invalid-assignment | bad-request", body = Problem),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 404, description = "Class subject not found", body = Problem),
        (status = 409, description = "assignment-already-linked", body = Problem),
    ))]
pub async fn create_item(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiJson(req): ApiJson<CreateGradeItemRequest>,
) -> Result<(StatusCode, Json<GradeItemDetail>), ApiError> {
    let title = title(&req.title)?;
    let weight = weight(req.weight)?;
    let mut max_score = max_score(req.max_score)?;

    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    let cs = load_class_subject(&mut tx, req.class_subject_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if !roles.can_manage_cs(&cs) {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    if !cs.year_active {
        return Err(ApiError::Rejected("inactive-academic-year"));
    }
    let term_year: Option<Uuid> =
        sqlx::query_scalar("SELECT academic_year_id FROM terms WHERE id = $1")
            .bind(req.term_id)
            .fetch_optional(&mut *tx)
            .await?;
    if term_year != Some(cs.academic_year_id) {
        return Err(ApiError::Rejected("term-mismatch"));
    }
    if let Some(assignment) = req.assignment_id {
        let found: Option<(Uuid, i32)> =
            sqlx::query_as("SELECT class_subject_id, max_score FROM assignments WHERE id = $1")
                .bind(assignment)
                .fetch_optional(&mut *tx)
                .await?;
        let Some((assignment_cs, assignment_max)) = found else {
            return Err(ApiError::Rejected("invalid-assignment"));
        };
        if assignment_cs != cs.id {
            return Err(ApiError::Rejected("invalid-assignment"));
        }
        let linked: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM grade_items WHERE assignment_id = $1)",
        )
        .bind(assignment)
        .fetch_one(&mut *tx)
        .await?;
        if linked {
            return Err(ApiError::Conflict("assignment-already-linked"));
        }
        max_score = assignment_max;
    }

    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO grade_items (school_id, class_subject_id, term_id, kind, title, weight, max_score,
                assignment_id, created_by, created_at, updated_at)
         VALUES (app_current_school(), $1, $2, $3, $4, $5, $6, $7, app_current_user(), now(), now())
         RETURNING id",
    )
    .bind(cs.id)
    .bind(req.term_id)
    .bind(req.kind.as_str())
    .bind(&title)
    .bind(weight)
    .bind(max_score)
    .bind(req.assignment_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(d) if d.is_unique_violation() => {
            ApiError::Conflict("assignment-already-linked")
        }
        _ => e.into(),
    })?;
    if let Some(assignment) = req.assignment_id {
        import_assignment(&mut tx, id, assignment, cs.class_id).await?;
    }
    let body = detail(&mut tx, id, true).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(body)))
}

/// One grade item with every student's score (staff of the class subject).
#[utoipa::path(get, path = "/v1/grade-items/{id}", tag = "grades",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Grade item id")),
    responses(
        (status = 200, description = "Grade item with roster", body = GradeItemDetail),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
        (status = 404, description = "Not found or not visible", body = Problem),
    ))]
pub async fn item_detail(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<Json<GradeItemDetail>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    let (_, _, manage) = visible_item(&mut tx, &roles, id, false).await?;
    let body = detail(&mut tx, id, manage).await?;
    tx.commit().await?;
    Ok(Json(body))
}

/// Edits a grade item (managers).
#[utoipa::path(put, path = "/v1/grade-items/{id}", tag = "grades",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Grade item id")),
    request_body = UpdateGradeItemRequest,
    responses(
        (status = 200, description = "Updated", body = GradeItemDetail),
        (status = 400, description = "bad-request", body = Problem),
        (status = 403, description = "insufficient-role", body = Problem),
        (status = 404, description = "Not found or not visible", body = Problem),
        (status = 409, description = "score-above-max", body = Problem),
    ))]
pub async fn update_item(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
    ApiJson(req): ApiJson<UpdateGradeItemRequest>,
) -> Result<Json<GradeItemDetail>, ApiError> {
    let title = title(&req.title)?;
    let weight = weight(req.weight)?;
    let max_score = max_score(req.max_score)?;
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    let (_, _, manage) = visible_item(&mut tx, &roles, id, true).await?;
    if !manage {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    if top_score(&mut tx, id).await?.is_some_and(|t| t > max_score) {
        return Err(ApiError::Conflict("score-above-max"));
    }
    sqlx::query(
        "UPDATE grade_items SET kind = $2, title = $3, weight = $4, max_score = $5, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(req.kind.as_str())
    .bind(&title)
    .bind(weight)
    .bind(max_score)
    .execute(&mut *tx)
    .await?;
    let body = detail(&mut tx, id, true).await?;
    tx.commit().await?;
    Ok(Json(body))
}

/// Deletes a grade item with its scores (managers).
#[utoipa::path(delete, path = "/v1/grade-items/{id}", tag = "grades",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Grade item id")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 403, description = "insufficient-role", body = Problem),
        (status = 404, description = "Not found or not visible", body = Problem),
    ))]
pub async fn delete_item(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    let (_, _, manage) = visible_item(&mut tx, &roles, id, true).await?;
    if !manage {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    sqlx::query("DELETE FROM grade_items WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Enters, changes or clears scores (managers). All-or-nothing; students
/// whose score changed to a value are notified.
#[utoipa::path(put, path = "/v1/grade-items/{id}/grades", tag = "grades",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Grade item id")),
    request_body = SaveGradesRequest,
    responses(
        (status = 200, description = "Saved", body = GradeItemDetail),
        (status = 400, description = "not-enrolled | score-out-of-range | bad-request", body = Problem),
        (status = 403, description = "insufficient-role", body = Problem),
        (status = 404, description = "Not found or not visible", body = Problem),
    ))]
pub async fn save_grades(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
    ApiJson(req): ApiJson<SaveGradesRequest>,
) -> Result<Json<GradeItemDetail>, ApiError> {
    if req.grades.len() > MAX_SCORES {
        return Err(ApiError::BadRequest(format!(
            "at most {MAX_SCORES} scores per request"
        )));
    }
    let mut seen = std::collections::HashSet::new();
    if !req.grades.iter().all(|g| seen.insert(g.student_id)) {
        return Err(ApiError::BadRequest("duplicate student_id".into()));
    }
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    let (item, cs, manage) = visible_item(&mut tx, &roles, id, true).await?;
    if !manage {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    if req
        .grades
        .iter()
        .any(|g| g.score.is_some_and(|s| !(0..=item.max_score).contains(&s)))
    {
        return Err(ApiError::Rejected("score-out-of-range"));
    }
    let students: Vec<Uuid> = req.grades.iter().map(|g| g.student_id).collect();
    let enrolled: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM class_enrollments WHERE class_id = $1 AND student_id = ANY($2)",
    )
    .bind(cs.class_id)
    .bind(&students)
    .fetch_one(&mut *tx)
    .await?;
    if enrolled != students.len() as i64 {
        return Err(ApiError::Rejected("not-enrolled"));
    }

    let current: HashMap<Uuid, i32> = sqlx::query_as::<_, (Uuid, i32)>(
        "SELECT student_id, score FROM grades WHERE grade_item_id = $1",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .collect();
    let mut set: Vec<(Uuid, i32)> = Vec::new();
    let mut clear: Vec<Uuid> = Vec::new();
    for g in &req.grades {
        match (g.score, current.get(&g.student_id)) {
            (Some(s), Some(old)) if s == *old => {}
            (Some(s), _) => set.push((g.student_id, s)),
            (None, Some(_)) => clear.push(g.student_id),
            (None, None) => {}
        }
    }
    if !set.is_empty() {
        let (ids, scores): (Vec<Uuid>, Vec<i32>) = set.iter().copied().unzip();
        sqlx::query(
            "INSERT INTO grades (school_id, grade_item_id, student_id, score, graded_by, created_at, updated_at)
             SELECT app_current_school(), $1, x.student_id, x.score, app_current_user(), now(), now()
             FROM unnest($2::uuid[], $3::int[]) AS x(student_id, score)
             ON CONFLICT (grade_item_id, student_id) DO UPDATE
                SET score = EXCLUDED.score, graded_by = EXCLUDED.graded_by, updated_at = now()",
        )
        .bind(id)
        .bind(&ids)
        .bind(&scores)
        .execute(&mut *tx)
        .await?;
    }
    if !clear.is_empty() {
        sqlx::query("DELETE FROM grades WHERE grade_item_id = $1 AND student_id = ANY($2)")
            .bind(id)
            .bind(&clear)
            .execute(&mut *tx)
            .await?;
    }

    let kind = parse_kind(&item.kind)?;
    let mut notes = Vec::new();
    for (student, score) in &set {
        let mut data = serde_json::Map::new();
        data.insert("grade_item_id".into(), json!(id));
        data.insert("term_id".into(), json!(item.term_id));
        data.insert("score".into(), json!(score));
        data.insert("max_score".into(), json!(item.max_score));
        data.insert("student_id".into(), json!(student));
        for user_id in crate::guardians::student_and_guardians(&mut tx, *student).await? {
            notes.push(NewNotification {
                user_id,
                kind: kind::GRADE_RECORDED,
                title: format!("Nilai {}", cs.subject_name),
                body: format!(
                    "{} ({}) · Nilai {score}/{}",
                    item.title,
                    kind.label_id(),
                    item.max_score
                ),
                data: data.clone(),
            });
        }
    }
    let events = notifications::queue(&mut tx, user.school_id, notes).await?;
    let body = detail(&mut tx, id, true).await?;
    tx.commit().await?;
    state.realtime.publish(&events).await;
    Ok(Json(body))
}

/// Re-imports the scores of the linked assignment (managers).
#[utoipa::path(post, path = "/v1/grade-items/{id}/sync", tag = "grades",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Grade item id")),
    responses(
        (status = 200, description = "Imported", body = GradeItemDetail),
        (status = 403, description = "insufficient-role", body = Problem),
        (status = 404, description = "Not found or not visible", body = Problem),
        (status = 409, description = "not-linked | score-above-max", body = Problem),
    ))]
pub async fn sync_item(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<Json<GradeItemDetail>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    let (item, cs, manage) = visible_item(&mut tx, &roles, id, true).await?;
    if !manage {
        return Err(ApiError::Forbidden("insufficient-role"));
    }
    let assignment = item.assignment_id.ok_or(ApiError::Conflict("not-linked"))?;
    let max: i32 = sqlx::query_scalar("SELECT max_score FROM assignments WHERE id = $1")
        .bind(assignment)
        .fetch_one(&mut *tx)
        .await?;
    import_assignment(&mut tx, id, assignment, cs.class_id).await?;
    if top_score(&mut tx, id).await?.is_some_and(|t| t > max) {
        return Err(ApiError::Conflict("score-above-max"));
    }
    sqlx::query("UPDATE grade_items SET max_score = $2, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(max)
        .execute(&mut *tx)
        .await?;
    let body = detail(&mut tx, id, true).await?;
    tx.commit().await?;
    Ok(Json(body))
}

/// The caller's scores in one term of the active year, per subject of their
/// class, with weighted averages (students).
#[utoipa::path(get, path = "/v1/me/grades", tag = "grades",
    security(("bearer" = [])),
    params(MyGradesQuery),
    responses(
        (status = 200, description = "Scores per subject", body = MyGrades),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
        (status = 404, description = "Term not found in the active academic year", body = Problem),
    ))]
pub async fn my_grades(
    State(state): State<AppState>,
    user: SchoolUser,
    ApiQuery(query): ApiQuery<MyGradesQuery>,
) -> Result<Json<MyGrades>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let student =
        crate::guardians::effective_student(&mut tx, user.user_id, query.student_id).await?;
    let body = grades_of(&mut tx, student, query.term_id).await?;
    tx.commit().await?;
    Ok(Json(body))
}

/// `student`'s grades in `term` (default: current term) of the active year.
/// Shared with parent views (M6).
pub async fn grades_of(
    tx: &mut Tx,
    student: Uuid,
    term: Option<Uuid>,
) -> Result<MyGrades, ApiError> {
    let terms: Vec<(Uuid, String, NaiveDate, NaiveDate, bool)> = sqlx::query_as(
        "SELECT t.id, t.name, t.starts_on, t.ends_on,
                t.starts_on <= (now() AT TIME ZONE s.timezone)::date AS started
         FROM terms t
         JOIN academic_years ay ON ay.id = t.academic_year_id AND ay.is_active
         JOIN schools s ON s.id = t.school_id
         ORDER BY t.starts_on, t.name",
    )
    .fetch_all(&mut **tx)
    .await?;
    let selected = match term {
        Some(id) => Some(
            terms
                .iter()
                .find(|t| t.0 == id)
                .ok_or(ApiError::NotFound)?
                .0,
        ),
        // The latest term that has started, else the first one.
        None => terms
            .iter()
            .rev()
            .find(|t| t.4)
            .or(terms.first())
            .map(|t| t.0),
    };
    let to_term = |t: &(Uuid, String, NaiveDate, NaiveDate, bool)| Term {
        id: t.0,
        name: t.1.clone(),
        starts_on: t.2,
        ends_on: t.3,
    };
    let class: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT c.id, c.name FROM class_enrollments e
         JOIN classes c ON c.id = e.class_id
         JOIN academic_years ay ON ay.id = e.academic_year_id AND ay.is_active
         WHERE e.student_id = $1",
    )
    .bind(student)
    .fetch_optional(&mut **tx)
    .await?;

    let mut subjects = Vec::new();
    if let (Some((class_id, _)), Some(term_id)) = (&class, selected) {
        #[derive(sqlx::FromRow)]
        struct Row {
            cs_id: Uuid,
            subject_id: Uuid,
            subject_code: String,
            subject_name: String,
            teacher_id: Option<Uuid>,
            teacher_name: Option<String>,
            item_id: Option<Uuid>,
            kind: Option<String>,
            title: Option<String>,
            weight: Option<i16>,
            max_score: Option<i32>,
            score: Option<i32>,
        }
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT cs.id AS cs_id, sub.id AS subject_id, sub.code AS subject_code, sub.name AS subject_name,
                    t.id AS teacher_id, t.name AS teacher_name,
                    g.id AS item_id, g.kind, g.title, g.weight, g.max_score, gr.score
             FROM class_subjects cs
             JOIN subjects sub ON sub.id = cs.subject_id
             LEFT JOIN users t ON t.id = cs.teacher_id
             LEFT JOIN grade_items g ON g.class_subject_id = cs.id AND g.term_id = $2
             LEFT JOIN grades gr ON gr.grade_item_id = g.id AND gr.student_id = $3
             WHERE cs.class_id = $1
             ORDER BY sub.name, cs.id, g.id",
        )
        .bind(class_id)
        .bind(term_id)
        .bind(student)
        .fetch_all(&mut **tx)
        .await?;
        for r in rows {
            if subjects
                .last()
                .is_none_or(|s: &SubjectGrades| s.class_subject_id != r.cs_id)
            {
                subjects.push(SubjectGrades {
                    class_subject_id: r.cs_id,
                    subject: SubjectRef {
                        id: r.subject_id,
                        code: r.subject_code,
                        name: r.subject_name,
                    },
                    teacher: match (r.teacher_id, r.teacher_name) {
                        (Some(id), Some(name)) => Some(PersonRef { id, name }),
                        _ => None,
                    },
                    average: None,
                    items: vec![],
                });
            }
            if let (Some(id), Some(kind), Some(title), Some(weight), Some(max_score)) =
                (r.item_id, r.kind, r.title, r.weight, r.max_score)
                && let Some(s) = subjects.last_mut()
            {
                s.items.push(MyGradeItem {
                    id,
                    kind: parse_kind(&kind)?,
                    title,
                    weight: i32::from(weight),
                    max_score,
                    score: r.score,
                });
            }
        }
        for s in &mut subjects {
            let scored: Vec<Scored> = s
                .items
                .iter()
                .filter_map(|i| {
                    i.score.map(|score| Scored {
                        score,
                        max_score: i.max_score,
                        weight: i.weight,
                    })
                })
                .collect();
            s.average = grading::weighted_average(&scored);
        }
    }
    let average = grading::overall_average(&subjects.iter().map(|s| s.average).collect::<Vec<_>>());
    Ok(MyGrades {
        term: selected.and_then(|id| terms.iter().find(|t| t.0 == id).map(to_term)),
        terms: terms.iter().map(to_term).collect(),
        class: class.map(|(id, name)| ClassRef { id, name }),
        subjects,
        average,
    })
}
