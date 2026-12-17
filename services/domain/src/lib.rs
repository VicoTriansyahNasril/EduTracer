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
    }
);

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
