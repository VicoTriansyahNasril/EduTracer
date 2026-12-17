//! Due-date reminders: once per assignment (tracked by
//! `assignments.reminded_at`), enrolled students without a submission and
//! their active guardians get an `assignment.due_soon` notification and one
//! push job is queued per assignment. The API clears `reminded_at` when the
//! due date moves, so a moved assignment is reminded again.

use std::time::Duration;

use anyhow::Result;
use chrono::{DateTime, Datelike, NaiveDateTime, Timelike, Utc};
use domain::{PushItem, PushNotify, job_kind};
use serde_json::json;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

/// Notification kind (mirrors `realtime::kind::ASSIGNMENT_DUE_SOON` in the API).
pub const NOTIFICATION_KIND: &str = "assignment.due_soon";

const DAYS: [&str; 7] = [
    "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu",
];
const MONTHS: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];

/// `Senin, 14 Desember 2026 23.59` (wall clock in the school's timezone),
/// the same label the API uses for new assignments.
pub fn due_label(local: NaiveDateTime) -> String {
    format!(
        "{}, {} {} {} {:02}.{:02}",
        DAYS[local.weekday().num_days_from_monday() as usize],
        local.day(),
        MONTHS[local.month0() as usize],
        local.year(),
        local.hour(),
        local.minute()
    )
}

#[derive(FromRow)]
struct Due {
    id: Uuid,
    school_id: Uuid,
    title: String,
    subject_name: String,
    due_at: DateTime<Utc>,
    local_due: NaiveDateTime,
}

/// Reminds every assignment due within `lead` that was not reminded yet (at
/// most `batch` assignments). Returns the number of notifications written.
pub async fn send_due(db: &PgPool, lead: Duration, batch: i64) -> Result<u64> {
    let mut sent = 0;
    for _ in 0..batch {
        let mut tx = db.begin().await?;
        let due: Option<Due> = sqlx::query_as(
            "SELECT a.id, a.school_id, a.title, s.name AS subject_name, a.due_at,
                    a.due_at AT TIME ZONE sc.timezone AS local_due
             FROM assignments a
             JOIN class_subjects cs ON cs.id = a.class_subject_id AND cs.school_id = a.school_id
             JOIN subjects s ON s.id = cs.subject_id AND s.school_id = a.school_id
             JOIN schools sc ON sc.id = a.school_id
             WHERE a.reminded_at IS NULL
               AND a.due_at > now() AND a.due_at <= now() + make_interval(secs => $1)
             ORDER BY a.due_at
             LIMIT 1
             FOR UPDATE OF a SKIP LOCKED",
        )
        .bind(lead.as_secs_f64())
        .fetch_optional(&mut *tx)
        .await?;
        let Some(due) = due else {
            break;
        };
        sent += remind(&mut tx, &due).await?;
        sqlx::query("UPDATE assignments SET reminded_at = now() WHERE id = $1")
            .bind(due.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }
    Ok(sent)
}

/// Writes the notifications and the push job for one assignment.
async fn remind(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, due: &Due) -> Result<u64> {
    let recipients: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "WITH pending AS (
             SELECT e.student_id FROM assignments a
             JOIN class_subjects cs ON cs.id = a.class_subject_id AND cs.school_id = a.school_id
             JOIN class_enrollments e ON e.class_id = cs.class_id AND e.school_id = a.school_id
             WHERE a.id = $1
               AND NOT EXISTS (SELECT 1 FROM submissions sub
                               WHERE sub.assignment_id = a.id AND sub.student_id = e.student_id)
         )
         SELECT student_id, student_id FROM pending
         UNION ALL
         SELECT p.student_id, g.parent_id FROM pending p
         JOIN guardianships g ON g.student_id = p.student_id AND g.school_id = $2 AND g.status = 'active'
         JOIN school_memberships m ON m.user_id = g.parent_id AND m.school_id = g.school_id
              AND m.role = 'parent' AND m.status = 'active'
         ORDER BY 1, 2",
    )
    .bind(due.id)
    .bind(due.school_id)
    .fetch_all(&mut **tx)
    .await?;
    if recipients.is_empty() {
        return Ok(0);
    }
    let title = format!("Tenggat tugas {}", due.subject_name);
    let body = format!("{} · Tenggat {}", due.title, due_label(due.local_due));
    let mut items = Vec::with_capacity(recipients.len());
    for (student_id, user_id) in recipients {
        let data = json!({
            "assignment_id": due.id,
            "due_at": due.due_at,
            "student_id": student_id,
        });
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO user_notifications (id, school_id, user_id, kind, title, body, data, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, now())",
        )
        .bind(id)
        .bind(due.school_id)
        .bind(user_id)
        .bind(NOTIFICATION_KIND)
        .bind(&title)
        .bind(&body)
        .bind(&data)
        .execute(&mut **tx)
        .await?;
        let mut push_data = data.as_object().cloned().unwrap_or_default();
        push_data.insert("kind".into(), json!(NOTIFICATION_KIND));
        push_data.insert("notification_id".into(), json!(id));
        push_data.insert("school_id".into(), json!(due.school_id));
        items.push(PushItem {
            user_id,
            title: title.clone(),
            body: body.clone(),
            data: push_data,
        });
    }
    let count = items.len() as u64;
    sqlx::query(
        "INSERT INTO outbox_jobs (school_id, kind, payload, created_at, updated_at)
         VALUES ($1, $2, $3, now(), now())",
    )
    .bind(due.school_id)
    .bind(job_kind::PUSH_NOTIFY)
    .bind(serde_json::to_value(PushNotify { items })?)
    .execute(&mut **tx)
    .await?;
    Ok(count)
}
