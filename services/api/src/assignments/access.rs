//! Who may see and change assignments, submissions and their files.
//!
//! Roles are re-read from the database per request:
//! - manage (edit, delete, grade): school admin, the class subject's teacher
//!   or the assignment's creator (a teacher);
//! - review (submissions roster, any submission, read only): managers and
//!   the class's homeroom teacher;
//! - student: a student enrolled in the assignment's class (sees it and
//!   submits);
//! - parents see a linked child's assignments as that student, read only
//!   (`Roles::as_child`, via `student_id`).

use chrono::{DateTime, Utc};
use domain::SchoolRole;
use uuid::Uuid;

use crate::db::Tx;
use crate::error::ApiError;
use crate::routes::school::current_roles;

/// The caller's roles in the current school.
#[derive(Debug, Clone, Copy)]
pub struct Roles {
    pub me: Uuid,
    pub admin: bool,
    pub teacher: bool,
    pub student: bool,
}

impl Roles {
    pub async fn load(tx: &mut Tx, me: Uuid) -> Result<Self, ApiError> {
        let roles = current_roles(tx).await?;
        Ok(Self {
            me,
            admin: roles.contains(&SchoolRole::SchoolAdmin),
            teacher: roles.contains(&SchoolRole::Teacher),
            student: roles.contains(&SchoolRole::Student),
        })
    }

    /// Read-only student view of `student` (a parent following a child).
    pub fn as_child(student: Uuid) -> Self {
        Self {
            me: student,
            admin: false,
            teacher: false,
            student: true,
        }
    }

    pub fn can_manage(&self, a: &AssignmentRow) -> bool {
        self.admin
            || (self.teacher && (a.cs_teacher_id == Some(self.me) || a.created_by == Some(self.me)))
    }

    pub fn can_review(&self, a: &AssignmentRow) -> bool {
        self.can_manage(a) || (self.teacher && a.homeroom_teacher_id == Some(self.me))
    }
}

/// How the caller sees one assignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Manager,
    Reviewer,
    Student,
    None,
}

impl View {
    pub fn is_staff(self) -> bool {
        matches!(self, View::Manager | View::Reviewer)
    }
}

/// An assignment with the class/subject/teacher fields needed for access
/// checks and responses.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AssignmentRow {
    pub id: Uuid,
    pub school_id: Uuid,
    pub class_subject_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub due_at: DateTime<Utc>,
    pub max_score: i32,
    pub allow_late: bool,
    pub created_by: Option<Uuid>,
    pub creator_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub class_id: Uuid,
    pub class_name: String,
    pub homeroom_teacher_id: Option<Uuid>,
    pub subject_id: Uuid,
    pub subject_code: String,
    pub subject_name: String,
    pub cs_teacher_id: Option<Uuid>,
    pub teacher_name: Option<String>,
}

#[macro_export]
macro_rules! assignment_columns {
    () => {
        "SELECT a.id, a.school_id, a.class_subject_id, a.title, a.description, a.due_at, a.max_score,
                a.allow_late, a.created_by, cr.name AS creator_name, a.created_at, a.updated_at,
                c.id AS class_id, c.name AS class_name, c.homeroom_teacher_id,
                sub.id AS subject_id, sub.code AS subject_code, sub.name AS subject_name,
                cs.teacher_id AS cs_teacher_id, t.name AS teacher_name
         FROM assignments a
         JOIN class_subjects cs ON cs.id = a.class_subject_id
         JOIN classes c ON c.id = cs.class_id
         JOIN subjects sub ON sub.id = cs.subject_id
         LEFT JOIN users t ON t.id = cs.teacher_id
         LEFT JOIN users cr ON cr.id = a.created_by"
    };
}

pub async fn load_assignment(
    tx: &mut Tx,
    id: Uuid,
    for_update: bool,
) -> Result<Option<AssignmentRow>, ApiError> {
    let sql = if for_update {
        concat!(assignment_columns!(), " WHERE a.id = $1 FOR UPDATE OF a")
    } else {
        concat!(assignment_columns!(), " WHERE a.id = $1")
    };
    Ok(sqlx::query_as(sql)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?)
}

/// Whether `student` is enrolled in `class_id`.
pub async fn is_enrolled(tx: &mut Tx, class_id: Uuid, student: Uuid) -> Result<bool, ApiError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM class_enrollments WHERE class_id = $1 AND student_id = $2)",
    )
    .bind(class_id)
    .bind(student)
    .fetch_one(&mut **tx)
    .await?)
}

pub async fn view_of(tx: &mut Tx, roles: &Roles, a: &AssignmentRow) -> Result<View, ApiError> {
    if roles.can_manage(a) {
        return Ok(View::Manager);
    }
    if roles.can_review(a) {
        return Ok(View::Reviewer);
    }
    if roles.student && is_enrolled(tx, a.class_id, roles.me).await? {
        return Ok(View::Student);
    }
    Ok(View::None)
}

/// The fields of an `attachments` row needed to authorize a download.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct FileRow {
    pub id: Uuid,
    pub uploaded_by: Uuid,
    pub assignment_id: Option<Uuid>,
    pub submission_id: Option<Uuid>,
    pub leave_request_id: Option<Uuid>,
    pub object_key: String,
    pub filename: String,
}

/// Uploader, anyone who sees the assignment (assignment files), or the
/// submitting student and staff reviewing it (submission files), or anyone
/// who sees the leave request (leave request files).
pub async fn can_download(tx: &mut Tx, me: Uuid, file: &FileRow) -> Result<bool, ApiError> {
    if file.uploaded_by == me {
        return Ok(true);
    }
    if let Some(leave_request_id) = file.leave_request_id {
        return crate::routes::leave_requests::is_visible(tx, me, leave_request_id).await;
    }
    let roles = Roles::load(tx, me).await?;
    if let Some(assignment_id) = file.assignment_id {
        let Some(a) = load_assignment(tx, assignment_id, false).await? else {
            return Ok(false);
        };
        return Ok(view_of(tx, &roles, &a).await? != View::None);
    }
    if let Some(submission_id) = file.submission_id {
        let Some((assignment_id, student_id)): Option<(Uuid, Uuid)> =
            sqlx::query_as("SELECT assignment_id, student_id FROM submissions WHERE id = $1")
                .bind(submission_id)
                .fetch_optional(&mut **tx)
                .await?
        else {
            return Ok(false);
        };
        if student_id == me {
            return Ok(true);
        }
        let Some(a) = load_assignment(tx, assignment_id, false).await? else {
            return Ok(false);
        };
        return Ok(view_of(tx, &roles, &a).await?.is_staff());
    }
    Ok(false)
}
