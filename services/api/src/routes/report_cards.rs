//! Report cards (rapot) for students: their own published cards with the
//! frozen snapshot, and a presigned download of the PDF the worker
//! rendered. Drafts and other students' cards are `404`. Report cards are
//! written by the admin panel and the worker only (`app_api` reads).

use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::routing::get;
use chrono::{DateTime, NaiveDate, Utc};
use domain::ReportCardStatus;
use domain::report_card::Snapshot;
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::assignments::access::Roles;
use crate::auth::extract::SchoolUser;
use crate::db::{self, Tx};
use crate::error::{ApiError, Problem};
use crate::routes::academic::{ClassRef, Term};
use crate::state::AppState;
use crate::storage::PresignedRequest;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/report-cards", get(list))
        .route("/report-cards/{id}", get(detail))
        .route("/report-cards/{id}/download", get(download))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReportCard {
    pub id: Uuid,
    pub student_id: Uuid,
    pub term: Term,
    pub class: ClassRef,
    pub status: ReportCardStatus,
    pub published_at: Option<DateTime<Utc>>,
    /// The PDF exists and can be downloaded.
    pub pdf_ready: bool,
    /// Snapshot of averages and attendance; `null` until first rendered.
    #[schema(value_type = Option<domain::report_card::Snapshot>)]
    pub data: Option<Snapshot>,
}

#[derive(Debug, sqlx::FromRow)]
struct Row {
    id: Uuid,
    student_id: Uuid,
    student_name: String,
    term_id: Uuid,
    term_name: String,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
    class_id: Uuid,
    class_name: String,
    status: String,
    published_at: Option<DateTime<Utc>>,
    pdf_key: Option<String>,
    data: Option<serde_json::Value>,
}

const COLUMNS: &str =
    "SELECT r.id, r.student_id, u.name AS student_name, t.id AS term_id, t.name AS term_name,
        t.starts_on, t.ends_on, c.id AS class_id, c.name AS class_name, r.status, r.published_at,
        r.pdf_key, r.data
     FROM report_cards r
     JOIN users u ON u.id = r.student_id
     JOIN terms t ON t.id = r.term_id
     JOIN classes c ON c.id = r.class_id";

impl Row {
    fn to_card(&self) -> Result<ReportCard, ApiError> {
        Ok(ReportCard {
            id: self.id,
            student_id: self.student_id,
            term: Term {
                id: self.term_id,
                name: self.term_name.clone(),
                starts_on: self.starts_on,
                ends_on: self.ends_on,
            },
            class: ClassRef {
                id: self.class_id,
                name: self.class_name.clone(),
            },
            status: self
                .status
                .parse()
                .map_err(|e: domain::UnknownValue| ApiError::Internal(e.into()))?,
            published_at: self.published_at,
            pdf_ready: self.pdf_key.is_some(),
            // A snapshot that no longer parses (older format) is shown as
            // missing rather than failing the request.
            data: self
                .data
                .clone()
                .and_then(|d| serde_json::from_value(d).ok()),
        })
    }

    /// `rapot-sari-ganjil.pdf`.
    fn filename(&self) -> String {
        format!(
            "rapot-{}-{}.pdf",
            slug(&self.student_name),
            slug(&self.term_name)
        )
    }
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-');
    if out.is_empty() {
        "x".into()
    } else {
        out.to_owned()
    }
}

/// Published cards of the given students, newest term first.
async fn published_of(tx: &mut Tx, students: &[Uuid]) -> Result<Vec<Row>, ApiError> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{COLUMNS} WHERE r.student_id = ANY($1) AND r.status = 'published'
         ORDER BY t.starts_on DESC, u.name, r.id"
    )))
    .bind(students)
    .fetch_all(&mut **tx)
    .await?)
}

/// Students whose report cards the caller may read: themselves (students)
/// and their linked children (parents).
async fn readable_students(tx: &mut Tx, roles: &Roles) -> Result<Vec<Uuid>, ApiError> {
    let mut out = if roles.student {
        vec![roles.me]
    } else {
        vec![]
    };
    let children: Vec<Uuid> = sqlx::query_scalar(
        "SELECT g.student_id FROM guardianships g
         WHERE g.parent_id = app_current_user() AND g.status = 'active'
           AND g.school_id = app_current_school()",
    )
    .fetch_all(&mut **tx)
    .await?;
    for child in children {
        if crate::guardians::effective_student(tx, roles.me, Some(child))
            .await
            .is_ok()
        {
            out.push(child);
        }
    }
    Ok(out)
}

/// One published card the caller may read; anything else is `404`.
async fn visible(tx: &mut Tx, roles: &Roles, id: Uuid) -> Result<Row, ApiError> {
    let row: Row = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{COLUMNS} WHERE r.id = $1 AND r.status = 'published'"
    )))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ApiError::NotFound)?;
    if !readable_students(tx, roles)
        .await?
        .contains(&row.student_id)
    {
        return Err(ApiError::NotFound);
    }
    Ok(row)
}

#[derive(Debug, serde::Deserialize, utoipa::IntoParams)]
pub struct ReportCardsQuery {
    /// Only this student (the caller or a linked child).
    pub student_id: Option<Uuid>,
}

/// Published report cards of the caller (students) or their linked children
/// (parents).
#[utoipa::path(get, path = "/v1/report-cards", tag = "grades",
    security(("bearer" = [])),
    params(ReportCardsQuery),
    responses(
        (status = 200, description = "Published report cards, newest term first", body = [ReportCard]),
        (status = 403, description = "school-not-selected | not-a-member | insufficient-role", body = Problem),
    ))]
pub async fn list(
    State(state): State<AppState>,
    user: SchoolUser,
    crate::error::ApiQuery(query): crate::error::ApiQuery<ReportCardsQuery>,
) -> Result<Json<Vec<ReportCard>>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let students = match query.student_id {
        Some(id) => {
            vec![crate::guardians::effective_student(&mut tx, user.user_id, Some(id)).await?]
        }
        None => {
            let roles = Roles::load(&mut tx, user.user_id).await?;
            let students = readable_students(&mut tx, &roles).await?;
            if students.is_empty() {
                return Err(ApiError::Forbidden("insufficient-role"));
            }
            students
        }
    };
    let rows = published_of(&mut tx, &students).await?;
    tx.commit().await?;
    Ok(Json(
        rows.iter().map(Row::to_card).collect::<Result<_, _>>()?,
    ))
}

/// One published report card.
#[utoipa::path(get, path = "/v1/report-cards/{id}", tag = "grades",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Report card id")),
    responses(
        (status = 200, description = "Report card", body = ReportCard),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
        (status = 404, description = "Not found, not published or not visible", body = Problem),
    ))]
pub async fn detail(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<Json<ReportCard>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    let row = visible(&mut tx, &roles, id).await?;
    tx.commit().await?;
    Ok(Json(row.to_card()?))
}

/// Presigned download of the report card PDF.
#[utoipa::path(get, path = "/v1/report-cards/{id}/download", tag = "grades",
    security(("bearer" = [])),
    params(("id" = Uuid, Path, description = "Report card id")),
    responses(
        (status = 200, description = "Presigned GET request", body = PresignedRequest),
        (status = 403, description = "school-not-selected | not-a-member", body = Problem),
        (status = 404, description = "Not found, not published or not visible", body = Problem),
        (status = 409, description = "pdf-not-ready", body = Problem),
        (status = 503, description = "storage-not-configured", body = Problem),
    ))]
pub async fn download(
    State(state): State<AppState>,
    user: SchoolUser,
    Path(id): Path<Uuid>,
) -> Result<Json<PresignedRequest>, ApiError> {
    let mut tx = db::scoped(&state.db, Some(user.user_id), Some(user.school_id)).await?;
    let roles = Roles::load(&mut tx, user.user_id).await?;
    let row = visible(&mut tx, &roles, id).await?;
    tx.commit().await?;
    let key = row
        .pdf_key
        .as_deref()
        .ok_or(ApiError::Conflict("pdf-not-ready"))?;
    Ok(Json(state.storage.presign_get(
        key,
        &row.filename(),
        state.config.upload_url_ttl,
        Utc::now(),
    )?))
}

#[cfg(test)]
mod tests {
    use super::slug;

    #[test]
    fn slugs_are_ascii_and_dashed() {
        assert_eq!(slug("Sari Dewi"), "sari-dewi");
        assert_eq!(
            slug("  Semester  Ganjil 2026/2027 "),
            "semester-ganjil-2026-2027"
        );
        assert_eq!(slug("Ñoño"), "o-o");
        assert_eq!(slug("--"), "x");
    }
}
