//! `report_card.render` jobs: compute the snapshot, render the PDF, store it
//! and — on the first render of a published card — notify the student.
//!
//! The worker connects as the owner role (RLS bypassed), so every query is
//! pinned to the card's own `school_id`; the payload only names the card.
//! The object key is `{school_id}/report_card/{card_id}/v{version}.pdf`
//! (server-generated, no user input). Previous versions stay in storage
//! until the M7 cleanup.

use chrono::{DateTime, NaiveDate, Utc};
use domain::grading::{self, Scored};
use domain::report_card::{AttendanceCounts, Snapshot, SubjectScore};
use domain::{PushItem, PushNotify, ReportCardRender, ReportCardStatus, job_kind};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::outbox::Outcome;
use crate::pdf::{self, Document, Font, Page};
use crate::storage::{ObjectWriter, WriteError};

/// Notification kind (mirrors `api::realtime::kind::REPORT_CARD_PUBLISHED`).
pub const NOTIFICATION_KIND: &str = "report_card.published";

#[derive(Debug, sqlx::FromRow)]
struct CardRow {
    id: Uuid,
    school_id: Uuid,
    student_id: Uuid,
    class_id: Uuid,
    term_id: Uuid,
    status: String,
    version: i32,
    data: Option<serde_json::Value>,
    homeroom_note: Option<String>,
    school_name: String,
    student_name: String,
    class_name: String,
    homeroom_teacher: Option<String>,
    year_name: String,
    term_name: String,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
}

/// Handles one job; never panics on bad input.
pub async fn render(
    db: &PgPool,
    objects: &dyn ObjectWriter,
    payload: &serde_json::Value,
) -> Outcome {
    let job: ReportCardRender = match serde_json::from_value(payload.clone()) {
        Ok(j) => j,
        Err(e) => return Outcome::Dead(format!("invalid payload: {e}")),
    };
    match run(db, objects, &job).await {
        Ok(outcome) => outcome,
        Err(e) => Outcome::Retry(format!("database error: {e}")),
    }
}

async fn run(
    db: &PgPool,
    objects: &dyn ObjectWriter,
    job: &ReportCardRender,
) -> Result<Outcome, sqlx::Error> {
    let Some(card) = load(db, job.report_card_id).await? else {
        // Deleted since the job was queued (class or school removed).
        return Ok(Outcome::Done);
    };
    let status: ReportCardStatus = match card.status.parse() {
        Ok(s) => s,
        Err(e) => return Ok(Outcome::Dead(format!("unknown status: {e}"))),
    };
    let stored: Option<Snapshot> = card
        .data
        .clone()
        .and_then(|d| serde_json::from_value(d).ok());
    let snapshot = match stored {
        Some(s) if status == ReportCardStatus::Published && !job.refresh => s,
        _ => compute(db, &card).await?,
    };
    let bytes = render_pdf(&snapshot, status == ReportCardStatus::Draft);
    let version = card.version + 1;
    let key = format!("{}/report_card/{}/v{version}.pdf", card.school_id, card.id);
    match objects.put(&key, "application/pdf", bytes).await {
        Ok(()) => {}
        Err(WriteError::Transient(e)) => return Ok(Outcome::Retry(e)),
        Err(WriteError::Permanent(e)) => {
            sqlx::query(
                "UPDATE report_cards SET render_error = $2, updated_at = now() WHERE id = $1",
            )
            .bind(card.id)
            .bind(&e)
            .execute(db)
            .await?;
            return Ok(Outcome::Dead(e));
        }
    }

    let mut tx = db.begin().await?;
    let current: Option<(String, i32, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT status, version, notified_at FROM report_cards WHERE id = $1 AND school_id = $2 FOR UPDATE",
    )
    .bind(card.id)
    .bind(card.school_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((now_status, now_version, notified_at)) = current else {
        return Ok(Outcome::Done);
    };
    if now_version != card.version || now_status != card.status {
        // Another render or a publish/revert won the race: render again
        // from the current state.
        return Ok(Outcome::Retry("report card changed while rendering".into()));
    }
    sqlx::query(
        "UPDATE report_cards SET data = $2, version = $3, pdf_key = $4, rendered_at = now(),
                render_error = NULL, updated_at = now()
         WHERE id = $1",
    )
    .bind(card.id)
    .bind(serde_json::to_value(&snapshot).unwrap_or_default())
    .bind(version)
    .bind(&key)
    .execute(&mut *tx)
    .await?;
    if status == ReportCardStatus::Published && notified_at.is_none() {
        notify(&mut tx, &card).await?;
        sqlx::query("UPDATE report_cards SET notified_at = now() WHERE id = $1")
            .bind(card.id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Outcome::Done)
}

async fn load(db: &PgPool, id: Uuid) -> Result<Option<CardRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT r.id, r.school_id, r.student_id, r.class_id, r.term_id, r.status, r.version, r.data,
                r.homeroom_note, s.name AS school_name, u.name AS student_name, c.name AS class_name,
                h.name AS homeroom_teacher, ay.name AS year_name, t.name AS term_name,
                t.starts_on, t.ends_on
         FROM report_cards r
         JOIN schools s ON s.id = r.school_id
         JOIN users u ON u.id = r.student_id
         JOIN classes c ON c.id = r.class_id AND c.school_id = r.school_id
         LEFT JOIN users h ON h.id = c.homeroom_teacher_id
         JOIN terms t ON t.id = r.term_id AND t.school_id = r.school_id
         JOIN academic_years ay ON ay.id = t.academic_year_id AND ay.school_id = r.school_id
         WHERE r.id = $1",
    )
    .bind(id)
    .fetch_optional(db)
    .await
}

/// Averages per subject of the class in the card's term, and the student's
/// attendance over the term's dates — all within the card's school.
async fn compute(db: &PgPool, card: &CardRow) -> Result<Snapshot, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        cs_id: Uuid,
        code: String,
        name: String,
        teacher: Option<String>,
        weight: Option<i16>,
        max_score: Option<i32>,
        score: Option<i32>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT cs.id AS cs_id, sub.code, sub.name, t.name AS teacher, g.weight, g.max_score, gr.score
         FROM class_subjects cs
         JOIN subjects sub ON sub.id = cs.subject_id
         LEFT JOIN users t ON t.id = cs.teacher_id
         LEFT JOIN grade_items g ON g.class_subject_id = cs.id AND g.term_id = $3 AND g.school_id = $1
         LEFT JOIN grades gr ON gr.grade_item_id = g.id AND gr.student_id = $4 AND gr.school_id = $1
         WHERE cs.school_id = $1 AND cs.class_id = $2
         ORDER BY sub.name, cs.id",
    )
    .bind(card.school_id)
    .bind(card.class_id)
    .bind(card.term_id)
    .bind(card.student_id)
    .fetch_all(db)
    .await?;
    let mut subjects: Vec<(Uuid, SubjectScore, Vec<Scored>)> = Vec::new();
    for r in rows {
        if subjects.last().is_none_or(|s| s.0 != r.cs_id) {
            subjects.push((
                r.cs_id,
                SubjectScore {
                    code: r.code,
                    name: r.name,
                    teacher: r.teacher,
                    average: None,
                    items: 0,
                },
                vec![],
            ));
        }
        if let (Some(weight), Some(max_score), Some(score), Some(s)) =
            (r.weight, r.max_score, r.score, subjects.last_mut())
        {
            s.2.push(Scored {
                score,
                max_score,
                weight: i32::from(weight),
            });
        }
    }
    let subjects: Vec<SubjectScore> = subjects
        .into_iter()
        .map(|(_, mut s, scored)| {
            s.average = grading::weighted_average(&scored);
            s.items = scored.len() as i64;
            s
        })
        .collect();
    let average = grading::overall_average(&subjects.iter().map(|s| s.average).collect::<Vec<_>>());

    let counts: Vec<(String, i64)> = sqlx::query_as(
        "SELECT r.status, count(*) FROM attendance_records r
         JOIN attendance_sessions s ON s.id = r.session_id AND s.school_id = $1
         WHERE r.school_id = $1 AND r.student_id = $2 AND s.session_date BETWEEN $3 AND $4
         GROUP BY r.status",
    )
    .bind(card.school_id)
    .bind(card.student_id)
    .bind(card.starts_on)
    .bind(card.ends_on)
    .fetch_all(db)
    .await?;
    let mut attendance = AttendanceCounts::default();
    for (status, n) in counts {
        match status.as_str() {
            "present" => attendance.present = n,
            "late" => attendance.late = n,
            "sick" => attendance.sick = n,
            "excused" => attendance.excused = n,
            "absent" => attendance.absent = n,
            _ => {}
        }
    }

    Ok(Snapshot {
        school_name: card.school_name.clone(),
        student_name: card.student_name.clone(),
        class_name: card.class_name.clone(),
        academic_year: card.year_name.clone(),
        term_name: card.term_name.clone(),
        term_starts_on: card.starts_on.to_string(),
        term_ends_on: card.ends_on.to_string(),
        homeroom_teacher: card.homeroom_teacher.clone(),
        subjects,
        average,
        attendance,
        homeroom_note: card.homeroom_note.clone(),
        generated_at: Utc::now().to_rfc3339(),
    })
}

/// Notifications for the student and their active guardians plus one push
/// job, in `tx` (owner role: every query is pinned to the card's school).
async fn notify(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card: &CardRow,
) -> Result<(), sqlx::Error> {
    let title = "Rapot terbit".to_owned();
    let body = format!(
        "Rapot {} kelas {} sudah bisa diunduh.",
        card.term_name, card.class_name
    );
    let data = json!({
        "report_card_id": card.id,
        "term_id": card.term_id,
        "student_id": card.student_id,
    });
    let mut recipients = vec![card.student_id];
    recipients.extend(
        sqlx::query_scalar::<_, Uuid>(
            "SELECT g.parent_id FROM guardianships g
             JOIN school_memberships p ON p.user_id = g.parent_id AND p.school_id = g.school_id
                  AND p.role = 'parent' AND p.status = 'active'
             WHERE g.student_id = $1 AND g.school_id = $2 AND g.status = 'active'
             ORDER BY g.parent_id",
        )
        .bind(card.student_id)
        .bind(card.school_id)
        .fetch_all(&mut **tx)
        .await?,
    );
    let mut items = Vec::new();
    for user_id in recipients {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO user_notifications (id, school_id, user_id, kind, title, body, data, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, now())",
        )
        .bind(id)
        .bind(card.school_id)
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
        push_data.insert("school_id".into(), json!(card.school_id));
        items.push(PushItem {
            user_id,
            title: title.clone(),
            body: body.clone(),
            data: push_data,
        });
    }
    sqlx::query(
        "INSERT INTO outbox_jobs (school_id, kind, payload, created_at, updated_at)
         VALUES ($1, $2, $3, now(), now())",
    )
    .bind(card.school_id)
    .bind(job_kind::PUSH_NOTIFY)
    .bind(serde_json::to_value(PushNotify { items }).unwrap_or_default())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

fn fmt_score(v: Option<f64>) -> String {
    v.map_or_else(|| "-".into(), |v| format!("{v:.2}").replace('.', ","))
}

/// Lays out the report card on A4 pages.
pub fn render_pdf(s: &Snapshot, draft: bool) -> Vec<u8> {
    const LEFT: f32 = 50.0;
    const RIGHT: f32 = pdf::PAGE_WIDTH - 50.0;
    const BOTTOM: f32 = 70.0;
    let mut doc = Document::new(&format!("Rapot {} - {}", s.student_name, s.term_name));
    let mut page = Page::default();
    let mut y = pdf::PAGE_HEIGHT - 60.0;

    page.text(
        LEFT,
        y,
        15.0,
        Font::Bold,
        &pdf::truncate(&s.school_name, 15.0, RIGHT - LEFT),
    );
    y -= 20.0;
    page.text(LEFT, y, 12.0, Font::Bold, "LAPORAN HASIL BELAJAR (RAPOT)");
    if draft {
        page.text(RIGHT - 60.0, y, 12.0, Font::Bold, "DRAF");
    }
    y -= 10.0;
    page.line(LEFT, y, RIGHT, y, 1.0);
    y -= 22.0;
    for (label, value) in [
        ("Nama", s.student_name.as_str()),
        ("Kelas", s.class_name.as_str()),
        ("Tahun ajaran", s.academic_year.as_str()),
        ("Semester", s.term_name.as_str()),
    ] {
        page.text(LEFT, y, 10.5, Font::Regular, label);
        page.text(
            LEFT + 90.0,
            y,
            10.5,
            Font::Regular,
            &format!(": {}", pdf::truncate(value, 10.5, 350.0)),
        );
        y -= 15.0;
    }
    page.text(
        LEFT + 90.0,
        y,
        9.0,
        Font::Regular,
        &format!(
            "  {} s.d. {}",
            indonesian_date(&s.term_starts_on),
            indonesian_date(&s.term_ends_on)
        ),
    );
    y -= 26.0;

    // Columns: No, Mata pelajaran, Guru, Item, Nilai.
    let cols = [
        LEFT + 4.0,
        LEFT + 30.0,
        LEFT + 230.0,
        LEFT + 390.0,
        LEFT + 440.0,
    ];
    let header = |page: &mut Page, y: f32| {
        page.shade(LEFT, y - 5.0, RIGHT - LEFT, 18.0);
        for (x, title) in cols
            .iter()
            .zip(["No", "Mata pelajaran", "Guru", "Item", "Nilai"])
        {
            page.text(*x, y, 10.0, Font::Bold, title);
        }
    };
    header(&mut page, y);
    y -= 20.0;
    for (i, subject) in s.subjects.iter().enumerate() {
        if y < BOTTOM + 40.0 {
            doc.pages.push(std::mem::take(&mut page));
            y = pdf::PAGE_HEIGHT - 60.0;
            header(&mut page, y);
            y -= 20.0;
        }
        page.text(cols[0], y, 10.0, Font::Regular, &(i + 1).to_string());
        page.text(
            cols[1],
            y,
            10.0,
            Font::Regular,
            &pdf::truncate(&subject.name, 10.0, 190.0),
        );
        page.text(
            cols[2],
            y,
            10.0,
            Font::Regular,
            &pdf::truncate(subject.teacher.as_deref().unwrap_or("-"), 10.0, 150.0),
        );
        page.text(cols[3], y, 10.0, Font::Regular, &subject.items.to_string());
        page.text(cols[4], y, 10.0, Font::Bold, &fmt_score(subject.average));
        page.line(LEFT, y - 6.0, RIGHT, y - 6.0, 0.3);
        y -= 18.0;
    }
    if s.subjects.is_empty() {
        page.text(cols[1], y, 10.0, Font::Regular, "Belum ada mata pelajaran.");
        y -= 18.0;
    }

    let mut ensure = |page: &mut Page, y: &mut f32, needed: f32| {
        if *y - needed < BOTTOM {
            doc.pages.push(std::mem::take(page));
            *y = pdf::PAGE_HEIGHT - 60.0;
        }
    };
    ensure(&mut page, &mut y, 90.0);
    y -= 6.0;
    page.text(
        LEFT,
        y,
        11.0,
        Font::Bold,
        &format!("Rata-rata: {}", fmt_score(s.average)),
    );
    y -= 26.0;
    page.text(LEFT, y, 11.0, Font::Bold, "Kehadiran");
    y -= 16.0;
    let a = &s.attendance;
    page.text(
        LEFT,
        y,
        10.0,
        Font::Regular,
        &format!(
            "Hadir {}   Terlambat {}   Sakit {}   Izin {}   Alpa {}",
            a.present, a.late, a.sick, a.excused, a.absent
        ),
    );
    y -= 26.0;
    let note = s.homeroom_note.as_deref().unwrap_or("-");
    let lines = pdf::wrap(note, 10.0, RIGHT - LEFT);
    ensure(&mut page, &mut y, 30.0 + 14.0 * lines.len().min(4) as f32);
    page.text(LEFT, y, 11.0, Font::Bold, "Catatan wali kelas");
    y -= 16.0;
    for line in lines {
        ensure(&mut page, &mut y, 14.0);
        page.text(LEFT, y, 10.0, Font::Regular, &line);
        y -= 14.0;
    }
    ensure(&mut page, &mut y, 60.0);
    y -= 30.0;
    page.text(RIGHT - 170.0, y, 10.0, Font::Regular, "Wali kelas,");
    y -= 40.0;
    page.text(
        RIGHT - 170.0,
        y,
        10.0,
        Font::Bold,
        &pdf::truncate(s.homeroom_teacher.as_deref().unwrap_or("-"), 10.0, 170.0),
    );
    page.text(
        LEFT,
        40.0,
        8.0,
        Font::Regular,
        &format!(
            "Dibuat oleh EduTracer pada {}",
            indonesian_date(&s.generated_at)
        ),
    );
    doc.pages.push(page);
    doc.to_bytes()
}

/// `2026-12-17` or an RFC 3339 timestamp → `17 Desember 2026` (UTC date);
/// anything else is returned unchanged.
fn indonesian_date(value: &str) -> String {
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
    let date = NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .ok()
        .or_else(|| {
            DateTime::parse_from_rfc3339(value)
                .ok()
                .map(|d| d.with_timezone(&Utc).date_naive())
        });
    match date {
        Some(d) => {
            use chrono::Datelike;
            format!("{} {} {}", d.day(), MONTHS[d.month0() as usize], d.year())
        }
        None => value.to_owned(),
    }
}

#[cfg(test)]
mod date_tests {
    use super::indonesian_date;

    #[test]
    fn formats_dates_in_indonesian() {
        assert_eq!(indonesian_date("2026-07-13"), "13 Juli 2026");
        assert_eq!(
            indonesian_date("2026-12-17T11:48:42.5529+00:00"),
            "17 Desember 2026"
        );
        assert_eq!(indonesian_date("kemarin"), "kemarin");
    }
}
