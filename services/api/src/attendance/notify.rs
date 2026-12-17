//! Side effects of recorded attendance: notification rows and one push job,
//! written in the caller's transaction, plus realtime events that the caller
//! publishes after commit.
//!
//! Recipients: the student of each record and their active guardians
//! ([`crate::guardians::student_and_guardians`]). Teachers watching the
//! session get the realtime `attendance.recorded` event only.

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain::{AttendanceStatus, PushItem, PushNotify, RecordSource, job_kind};
use serde_json::json;
use uuid::Uuid;

use crate::db::Tx;
use crate::error::ApiError;
use crate::notifications::{self, NewNotification};
use crate::realtime::{Event, kind};

/// The session a change belongs to.
#[derive(Debug, Clone)]
pub struct SessionContext {
    pub school_id: Uuid,
    pub session_id: Uuid,
    pub date: NaiveDate,
    pub class_name: String,
    pub subject_name: String,
    /// Teachers who see the roster live (class subject teacher, opener).
    pub watchers: Vec<Uuid>,
}

/// A record whose status was created or changed.
#[derive(Debug, Clone)]
pub struct Change {
    pub record_id: Uuid,
    pub student_id: Uuid,
    pub status: AttendanceStatus,
    pub source: RecordSource,
    pub recorded_at: DateTime<Utc>,
}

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

/// `Senin, 14 Desember 2026`.
pub fn date_label(date: NaiveDate) -> String {
    format!(
        "{}, {} {} {}",
        DAYS[date.weekday().num_days_from_monday() as usize],
        date.day(),
        MONTHS[date.month0() as usize],
        date.year()
    )
}

/// Writes notifications + one `push.notify` outbox job for `changes` and
/// returns the realtime events to publish after commit.
pub async fn attendance_recorded(
    tx: &mut Tx,
    ctx: &SessionContext,
    changes: &[Change],
) -> Result<Vec<Event>, ApiError> {
    if changes.is_empty() {
        return Ok(vec![]);
    }
    let title = format!("Presensi {}", ctx.subject_name);
    let mut recipients = std::collections::HashMap::new();
    for change in changes {
        if let std::collections::hash_map::Entry::Vacant(e) = recipients.entry(change.student_id) {
            e.insert(crate::guardians::student_and_guardians(tx, change.student_id).await?);
        }
    }
    let mut new = Vec::new();
    for change in changes {
        let body = format!(
            "{} · {} · Kelas {}",
            change.status.label_id(),
            date_label(ctx.date),
            ctx.class_name
        );
        let mut data = serde_json::Map::new();
        data.insert("session_id".into(), json!(ctx.session_id));
        data.insert("record_id".into(), json!(change.record_id));
        data.insert("student_id".into(), json!(change.student_id));
        data.insert("status".into(), json!(change.status));
        data.insert("date".into(), json!(ctx.date));
        for &user_id in &recipients[&change.student_id] {
            new.push(NewNotification {
                user_id,
                kind: kind::ATTENDANCE_RECORDED,
                title: title.clone(),
                body: body.clone(),
                data: data.clone(),
            });
        }
    }
    let created = notifications::insert(tx, new).await?;

    let payload = PushNotify {
        items: created
            .iter()
            .map(|(user_id, n)| {
                let mut data = n.data.as_object().cloned().unwrap_or_default();
                data.insert("kind".into(), json!(n.kind));
                data.insert("notification_id".into(), json!(n.id));
                data.insert("school_id".into(), json!(ctx.school_id));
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

    let mut events = Vec::new();
    for change in changes {
        let data = json!({
            "session_id": ctx.session_id,
            "record": {
                "id": change.record_id,
                "student_id": change.student_id,
                "status": change.status,
                "source": change.source,
                "recorded_at": change.recorded_at,
            },
        });
        let mut targets = recipients[&change.student_id].clone();
        for w in &ctx.watchers {
            if !targets.contains(w) {
                targets.push(*w);
            }
        }
        for user_id in targets {
            events.push(Event {
                kind: kind::ATTENDANCE_RECORDED,
                school_id: ctx.school_id,
                user_id,
                data: data.clone(),
            });
        }
    }
    for (user_id, n) in created {
        events.push(Event {
            kind: kind::NOTIFICATION_CREATED,
            school_id: ctx.school_id,
            user_id,
            data: serde_json::to_value(&n).map_err(|e| ApiError::Internal(e.into()))?,
        });
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_labelled_in_indonesian() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        assert_eq!(date_label(d), "Senin, 14 Desember 2026");
        let d = NaiveDate::from_ymd_opt(2027, 1, 3).unwrap();
        assert_eq!(date_label(d), "Minggu, 3 Januari 2027");
    }
}
