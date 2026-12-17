//! Notifications about assignments, written in the caller's transaction:
//! `user_notifications` rows plus one `push.notify` outbox job, and the
//! `notification.created` realtime events the caller publishes after commit.
//!
//! Recipients in M4: students (parents join in M6 through guardianships).

use chrono::{NaiveDateTime, Timelike};
use serde_json::json;
use uuid::Uuid;

use crate::attendance::notify::date_label;
use crate::db::Tx;
use crate::error::ApiError;
use crate::notifications::{self, NewNotification};
use crate::realtime::{Event, kind};

use super::access::AssignmentRow;

/// `Senin, 14 Desember 2026 23.59` (wall clock in the school's timezone).
pub fn due_label(local: NaiveDateTime) -> String {
    format!(
        "{} {:02}.{:02}",
        date_label(local.date()),
        local.hour(),
        local.minute()
    )
}

/// The due date of `a` in the current school's timezone.
pub async fn local_due(tx: &mut Tx, a: &AssignmentRow) -> Result<NaiveDateTime, ApiError> {
    Ok(sqlx::query_scalar(
        "SELECT $1::timestamptz AT TIME ZONE timezone FROM schools WHERE id = app_current_school()",
    )
    .bind(a.due_at)
    .fetch_one(&mut **tx)
    .await?)
}

/// Tells every enrolled student about a new assignment.
pub async fn assignment_created(tx: &mut Tx, a: &AssignmentRow) -> Result<Vec<Event>, ApiError> {
    let students: Vec<Uuid> =
        sqlx::query_scalar("SELECT student_id FROM class_enrollments WHERE class_id = $1")
            .bind(a.class_id)
            .fetch_all(&mut **tx)
            .await?;
    let due = due_label(local_due(tx, a).await?);
    let mut data = serde_json::Map::new();
    data.insert("assignment_id".into(), json!(a.id));
    data.insert("due_at".into(), json!(a.due_at));
    let items = students
        .into_iter()
        .map(|user_id| NewNotification {
            user_id,
            kind: kind::ASSIGNMENT_CREATED,
            title: format!("Tugas baru {}", a.subject_name),
            body: format!("{} · Tenggat {due}", a.title),
            data: data.clone(),
        })
        .collect();
    notifications::queue(tx, a.school_id, items).await
}

/// Tells the student their submission was graded.
pub async fn assignment_graded(
    tx: &mut Tx,
    a: &AssignmentRow,
    submission_id: Uuid,
    student_id: Uuid,
    score: i32,
) -> Result<Vec<Event>, ApiError> {
    let mut data = serde_json::Map::new();
    data.insert("assignment_id".into(), json!(a.id));
    data.insert("submission_id".into(), json!(submission_id));
    data.insert("score".into(), json!(score));
    data.insert("max_score".into(), json!(a.max_score));
    let item = NewNotification {
        user_id: student_id,
        kind: kind::ASSIGNMENT_GRADED,
        title: format!("Nilai {}", a.subject_name),
        body: format!("{} · Nilai {score}/{}", a.title, a.max_score),
        data,
    };
    notifications::queue(tx, a.school_id, vec![item]).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn due_dates_are_labelled_in_indonesian() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 14)
            .unwrap()
            .and_hms_opt(23, 59, 0)
            .unwrap();
        assert_eq!(due_label(d), "Senin, 14 Desember 2026 23.59");
    }
}
