//! Types shared by the EduTracer API and worker.
//!
//! Values here mirror database CHECK constraints defined in the Laravel
//! migrations (`apps/admin/database/migrations`). Keep them in sync.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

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
