//! Notifications about assignments, written in the caller's transaction:
//! `user_notifications` rows plus one `push.notify` outbox job, and the
//! `notification.created` realtime events the caller publishes after commit.
//!
//! Recipients in M4: students (parents join in M6 through guardianships).

use chrono::{NaiveDateTime, Timelike};
use domain::{PushItem, PushNotify, job_kind};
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
    queue(tx, a.school_id, items).await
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
    queue(tx, a.school_id, vec![item]).await
}

/// Inserts the notifications and one push job; returns realtime events.
async fn queue(
    tx: &mut Tx,
    school_id: Uuid,
    items: Vec<NewNotification>,
) -> Result<Vec<Event>, ApiError> {
    let created = notifications::insert(tx, items).await?;
    if created.is_empty() {
        return Ok(vec![]);
    }
    let payload = PushNotify {
        items: created
            .iter()
            .map(|(user_id, n)| {
                let mut data = n.data.as_object().cloned().unwrap_or_default();
                data.insert("kind".into(), json!(n.kind));
                data.insert("notification_id".into(), json!(n.id));
                data.insert("school_id".into(), json!(school_id));
                PushItem {
                    user_id: *user_id,
                    title: n.title.clone(),
                    body: n.body.clone(),
                    data,
                }
            })
            .collect(),
    };
    sqlx::query(
        "INSERT INTO outbox_jobs (school_id, kind, payload, created_at, updated_at)
         VALUES (app_current_school(), $1, $2, now(), now())",
    )
    .bind(job_kind::PUSH_NOTIFY)
    .bind(serde_json::to_value(&payload).map_err(|e| ApiError::Internal(e.into()))?)
    .execute(&mut **tx)
    .await?;
    created
        .into_iter()
        .map(|(user_id, n)| {
            Ok(Event {
                kind: kind::NOTIFICATION_CREATED,
                school_id,
                user_id,
                data: serde_json::to_value(&n).map_err(|e| ApiError::Internal(e.into()))?,
            })
        })
        .collect()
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
