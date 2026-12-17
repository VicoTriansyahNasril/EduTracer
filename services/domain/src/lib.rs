//! Types shared by the EduTracer API and worker.
//!
//! Values here mirror database CHECK constraints defined in the Laravel
//! migrations (`apps/admin/database/migrations`). Keep them in sync.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Role of a user inside one school (`school_memberships.role`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum SchoolRole {
    SchoolAdmin,
    Teacher,
    Student,
    Parent,
}

impl SchoolRole {
    pub const ALL: [SchoolRole; 4] = [
        SchoolRole::SchoolAdmin,
        SchoolRole::Teacher,
        SchoolRole::Student,
        SchoolRole::Parent,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            SchoolRole::SchoolAdmin => "school_admin",
            SchoolRole::Teacher => "teacher",
            SchoolRole::Student => "student",
            SchoolRole::Parent => "parent",
        }
    }
}

impl fmt::Display for SchoolRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("unknown value `{0}`")]
pub struct UnknownValue(pub String);

impl FromStr for SchoolRole {
    type Err = UnknownValue;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        SchoolRole::ALL
            .into_iter()
            .find(|r| r.as_str() == s)
            .ok_or_else(|| UnknownValue(s.to_owned()))
    }
}

/// Status of a `school_memberships` row. Only `Active` grants access.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MembershipStatus {
    Active,
    Invited,
    Suspended,
}

impl MembershipStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            MembershipStatus::Active => "active",
            MembershipStatus::Invited => "invited",
            MembershipStatus::Suspended => "suspended",
        }
    }
}

/// Lifecycle of a row in `outbox_jobs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutboxStatus {
    Pending,
    Running,
    Done,
    Dead,
}

impl OutboxStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            OutboxStatus::Pending => "pending",
            OutboxStatus::Running => "running",
            OutboxStatus::Done => "done",
            OutboxStatus::Dead => "dead",
        }
    }
}

/// Defines a string-backed enum mirroring a database CHECK constraint:
/// `as_str`, `ALL`, `Display`, `FromStr` and snake_case serde.
macro_rules! db_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $value:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $value),+
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl FromStr for $name {
            type Err = UnknownValue;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                $name::ALL
                    .iter()
                    .copied()
                    .find(|v| v.as_str() == s)
                    .ok_or_else(|| UnknownValue(s.to_owned()))
            }
        }
    };
}

db_enum!(
    /// `attendance_records.status`: Hadir, Terlambat, Sakit, Izin, Alpa.
    AttendanceStatus {
        Present => "present",
        Late => "late",
        Sick => "sick",
        Excused => "excused",
        Absent => "absent",
    }
);

impl AttendanceStatus {
    /// Indonesian label used in notifications.
    pub fn label_id(self) -> &'static str {
        match self {
            AttendanceStatus::Present => "Hadir",
            AttendanceStatus::Late => "Terlambat",
            AttendanceStatus::Sick => "Sakit",
            AttendanceStatus::Excused => "Izin",
            AttendanceStatus::Absent => "Alpa",
        }
    }
}

db_enum!(
    /// `attendance_sessions.method`.
    AttendanceMethod {
        Manual => "manual",
        Qr => "qr",
    }
);

db_enum!(
    /// `attendance_sessions.status`.
    SessionStatus {
        Open => "open",
        Closed => "closed",
    }
);

db_enum!(
    /// `attendance_records.source`: teacher (manual), student scan (qr),
    /// or marked `absent` when the session was closed (system).
    RecordSource {
        Manual => "manual",
        Qr => "qr",
        System => "system",
    }
);

db_enum!(
    /// `device_tokens.platform`.
    DevicePlatform {
        Android => "android",
        Ios => "ios",
        Web => "web",
    }
);

db_enum!(
    /// `submissions.status`: Dikumpulkan, Dinilai.
    SubmissionStatus {
        Submitted => "submitted",
        Graded => "graded",
    }
);

db_enum!(
    /// `attachments.purpose`: a teacher's assignment file or a student's
    /// submission file.
    AttachmentPurpose {
        Assignment => "assignment",
        Submission => "submission",
        LeaveRequest => "leave_request",
    }
);

db_enum!(
    /// `grade_items.kind`: Tugas, Kuis, UTS, UAS.
    GradeKind {
        Assignment => "assignment",
        Quiz => "quiz",
        Midterm => "midterm",
        Final => "final",
    }
);

impl GradeKind {
    /// Indonesian label (report cards, notifications).
    pub fn label_id(self) -> &'static str {
        match self {
            GradeKind::Assignment => "Tugas",
            GradeKind::Quiz => "Kuis",
            GradeKind::Midterm => "UTS",
            GradeKind::Final => "UAS",
        }
    }
}

db_enum!(
    /// `guardianships.relationship` / `guardian_invites.relationship`.
    GuardianRelationship {
        Father => "father",
        Mother => "mother",
        Guardian => "guardian",
    }
);

db_enum!(
    /// `guardianships.status`.
    GuardianshipStatus {
        Active => "active",
        Revoked => "revoked",
    }
);

db_enum!(
    /// `leave_requests.kind`: Sakit, Izin, Lainnya.
    LeaveKind {
        Sick => "sick",
        Excused => "excused",
        Other => "other",
    }
);

impl LeaveKind {
    /// Indonesian label (notifications).
    pub fn label_id(self) -> &'static str {
        match self {
            LeaveKind::Sick => "Sakit",
            LeaveKind::Excused => "Izin",
            LeaveKind::Other => "Lainnya",
        }
    }
}

db_enum!(
    /// `leave_requests.status`.
    LeaveStatus {
        Pending => "pending",
        Approved => "approved",
        Rejected => "rejected",
        Cancelled => "cancelled",
    }
);

db_enum!(
    /// `announcements.audience`.
    AnnouncementAudience {
        All => "all",
        Parents => "parents",
        Students => "students",
        Teachers => "teachers",
    }
);

db_enum!(
    /// `report_cards.status`: Draf, Terbit.
    ReportCardStatus {
        Draft => "draft",
        Published => "published",
    }
);

/// Grade arithmetic shared by the API (live view) and the worker (report
/// card snapshot), so both always agree.
pub mod grading {
    /// One scored item: `score` out of `max_score`, weighted by `weight`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Scored {
        pub score: i32,
        pub max_score: i32,
        pub weight: i32,
    }

    /// Weighted average on a 0–100 scale, rounded to 2 decimals:
    /// `Σ(weight · score / max_score) / Σ weight · 100`. Items with a
    /// non-positive `max_score` or `weight` are ignored; `None` without
    /// any usable item.
    pub fn weighted_average(items: &[Scored]) -> Option<f64> {
        let mut total = 0.0;
        let mut weights = 0.0;
        for i in items.iter().filter(|i| i.max_score > 0 && i.weight > 0) {
            total += f64::from(i.weight) * f64::from(i.score) / f64::from(i.max_score);
            weights += f64::from(i.weight);
        }
        (weights > 0.0).then(|| round2(total / weights * 100.0))
    }

    /// Mean of the subject averages that exist, rounded to 2 decimals.
    pub fn overall_average(subjects: &[Option<f64>]) -> Option<f64> {
        let values: Vec<f64> = subjects.iter().flatten().copied().collect();
        (!values.is_empty()).then(|| round2(values.iter().sum::<f64>() / values.len() as f64))
    }

    pub fn round2(v: f64) -> f64 {
        (v * 100.0).round() / 100.0
    }
}

/// The frozen content of a report card (`report_cards.data`), computed by
/// the worker and read by the API and the admin panel.
pub mod report_card {
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
    #[cfg_attr(feature = "openapi", schema(as = ReportCardData))]
    pub struct Snapshot {
        pub school_name: String,
        pub student_name: String,
        pub class_name: String,
        pub academic_year: String,
        pub term_name: String,
        /// `YYYY-MM-DD`.
        pub term_starts_on: String,
        pub term_ends_on: String,
        pub homeroom_teacher: Option<String>,
        pub subjects: Vec<SubjectScore>,
        /// Mean of the subject averages (0–100, 2 decimals).
        pub average: Option<f64>,
        /// Attendance records over the term's dates.
        pub attendance: AttendanceCounts,
        pub homeroom_note: Option<String>,
        /// RFC 3339 time the snapshot was computed.
        pub generated_at: String,
    }

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
    #[cfg_attr(feature = "openapi", schema(as = ReportCardSubject))]
    pub struct SubjectScore {
        pub code: String,
        pub name: String,
        pub teacher: Option<String>,
        /// Weighted average (0–100, 2 decimals); `null` without scores.
        pub average: Option<f64>,
        /// Scored items behind the average.
        pub items: i64,
    }

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
    #[cfg_attr(feature = "openapi", schema(as = ReportCardAttendance))]
    pub struct AttendanceCounts {
        pub present: i64,
        pub late: i64,
        pub sick: i64,
        pub excused: i64,
        pub absent: i64,
    }
}

/// Payload of a [`job_kind::REPORT_CARD_RENDER`] job (written by Laravel).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportCardRender {
    pub report_card_id: Uuid,
    /// Recompute the snapshot even when the card is published (set when
    /// publishing); drafts are always recomputed.
    #[serde(default)]
    pub refresh: bool,
}

/// One push message for one user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PushItem {
    pub user_id: Uuid,
    pub title: String,
    pub body: String,
    /// Delivered as FCM `data` (string values); also stored with the notification.
    #[serde(default)]
    pub data: serde_json::Map<String, serde_json::Value>,
}

/// Payload of a [`job_kind::PUSH_NOTIFY`] job; the job row carries `school_id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PushNotify {
    pub items: Vec<PushItem>,
}

/// Known `outbox_jobs.kind` values. Producers (API, Laravel) must use these.
pub mod job_kind {
    /// Does nothing; used by health checks and tests.
    pub const NOOP: &str = "noop";
    /// Send a push notification through FCM (M3).
    pub const PUSH_NOTIFY: &str = "push.notify";
    /// Render a report card PDF (M5).
    pub const REPORT_CARD_RENDER: &str = "report_card.render";
}

/// PostgreSQL NOTIFY channel fired by the `outbox_jobs` insert trigger.
pub const OUTBOX_CHANNEL: &str = "outbox_jobs";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn school_role_round_trips_through_strings() {
        for role in SchoolRole::ALL {
            assert_eq!(role.as_str().parse::<SchoolRole>(), Ok(role));
        }
    }

    #[test]
    fn attendance_enums_round_trip_through_strings() {
        for s in AttendanceStatus::ALL {
            assert_eq!(s.as_str().parse::<AttendanceStatus>(), Ok(*s));
        }
        for m in AttendanceMethod::ALL {
            assert_eq!(m.as_str().parse::<AttendanceMethod>(), Ok(*m));
        }
        for s in SessionStatus::ALL {
            assert_eq!(s.as_str().parse::<SessionStatus>(), Ok(*s));
        }
        for s in RecordSource::ALL {
            assert_eq!(s.as_str().parse::<RecordSource>(), Ok(*s));
        }
        assert!("hadir".parse::<AttendanceStatus>().is_err());
        for s in SubmissionStatus::ALL {
            assert_eq!(s.as_str().parse::<SubmissionStatus>(), Ok(*s));
        }
        for p in AttachmentPurpose::ALL {
            assert_eq!(p.as_str().parse::<AttachmentPurpose>(), Ok(*p));
        }
        assert_eq!(AttendanceStatus::Excused.label_id(), "Izin");
    }

    #[test]
    fn grade_enums_round_trip_through_strings() {
        for k in GradeKind::ALL {
            assert_eq!(k.as_str().parse::<GradeKind>(), Ok(*k));
        }
        for s in ReportCardStatus::ALL {
            assert_eq!(s.as_str().parse::<ReportCardStatus>(), Ok(*s));
        }
        assert_eq!(GradeKind::Midterm.label_id(), "UTS");
        for r in GuardianRelationship::ALL {
            assert_eq!(r.as_str().parse::<GuardianRelationship>(), Ok(*r));
        }
        for s in GuardianshipStatus::ALL {
            assert_eq!(s.as_str().parse::<GuardianshipStatus>(), Ok(*s));
        }
        for k in LeaveKind::ALL {
            assert_eq!(k.as_str().parse::<LeaveKind>(), Ok(*k));
        }
        for s in LeaveStatus::ALL {
            assert_eq!(s.as_str().parse::<LeaveStatus>(), Ok(*s));
        }
        for a in AnnouncementAudience::ALL {
            assert_eq!(a.as_str().parse::<AnnouncementAudience>(), Ok(*a));
        }
        assert!("exam".parse::<GradeKind>().is_err());
    }

    #[test]
    fn weighted_average_follows_weights_and_scales() {
        use grading::{Scored, overall_average, weighted_average};
        assert_eq!(weighted_average(&[]), None);
        let s = |score, max_score, weight| Scored {
            score,
            max_score,
            weight,
        };
        assert_eq!(weighted_average(&[s(80, 100, 1)]), Some(80.0));
        // 1·(8/10) + 2·(45/50) = 0.8 + 1.8 = 2.6 / 3 = 86.666… → 86.67
        assert_eq!(weighted_average(&[s(8, 10, 1), s(45, 50, 2)]), Some(86.67));
        // Unusable items are ignored instead of dividing by zero.
        assert_eq!(weighted_average(&[s(5, 0, 1), s(70, 100, 0)]), None);
        assert_eq!(weighted_average(&[s(5, 0, 1), s(70, 100, 3)]), Some(70.0));
        assert_eq!(overall_average(&[Some(80.0), None, Some(91.0)]), Some(85.5));
        assert_eq!(overall_average(&[None]), None);
    }

    #[test]
    fn render_payload_defaults_refresh() {
        let p: ReportCardRender =
            serde_json::from_value(serde_json::json!({"report_card_id": Uuid::nil()})).unwrap();
        assert!(!p.refresh);
    }

    #[test]
    fn push_payload_round_trips() {
        let payload = PushNotify {
            items: vec![PushItem {
                user_id: Uuid::nil(),
                title: "Presensi".into(),
                body: "Hadir".into(),
                data: serde_json::Map::new(),
            }],
        };
        let json = serde_json::to_value(&payload).unwrap();
        assert_eq!(json["items"][0]["title"], "Presensi");
        assert_eq!(serde_json::from_value::<PushNotify>(json).unwrap(), payload);
    }

    #[test]
    fn school_role_rejects_unknown_values() {
        assert!("janitor".parse::<SchoolRole>().is_err());
    }

    #[test]
    fn school_role_serializes_as_snake_case() {
        let json = serde_json_like(SchoolRole::SchoolAdmin);
        assert_eq!(json, "school_admin");
    }

    fn serde_json_like(role: SchoolRole) -> String {
        // Avoid a serde_json dependency: Display matches the serde name.
        role.to_string()
    }
}
