//! Parent ↔ student links (guardianships) and child access.
//!
//! A parent reads a child's data only with an `active` guardianship whose
//! student is still an active student of the current school, and only while
//! holding the `parent` role there. Every child read goes through
//! [`effective_student`], which answers `404` for anything else.

use domain::SchoolRole;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::db::Tx;
use crate::error::ApiError;
use crate::routes::school::current_roles;

/// Uppercase without separators; must match Laravel `InviteCodes::normalize`.
pub fn normalize_code(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// `sha256(normalize(code))` as lowercase hex (the stored `code_hash`).
pub fn hash_code(code: &str) -> String {
    hex::encode(Sha256::digest(normalize_code(code).as_bytes()))
}

/// Whether `parent` may read `student` in the current school.
pub async fn is_guardian_of(tx: &mut Tx, parent: Uuid, student: Uuid) -> Result<bool, ApiError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM guardianships g
            JOIN school_memberships p ON p.user_id = g.parent_id AND p.school_id = g.school_id
                 AND p.role = 'parent' AND p.status = 'active'
            JOIN school_memberships s ON s.user_id = g.student_id AND s.school_id = g.school_id
                 AND s.role = 'student' AND s.status = 'active'
            WHERE g.parent_id = $1 AND g.student_id = $2 AND g.status = 'active'
              AND g.school_id = app_current_school())",
    )
    .bind(parent)
    .bind(student)
    .fetch_one(&mut **tx)
    .await?)
}

/// The student whose data a "student" endpoint shows: the caller (a student)
/// without `requested`, or a linked child of the caller (a parent).
/// Not a student and nothing requested → `403 insufficient-role`; a child
/// the caller may not read → `404`.
pub async fn effective_student(
    tx: &mut Tx,
    me: Uuid,
    requested: Option<Uuid>,
) -> Result<Uuid, ApiError> {
    let roles = current_roles(tx).await?;
    match requested {
        None => {
            if roles.contains(&SchoolRole::Student) {
                Ok(me)
            } else {
                Err(ApiError::Forbidden("insufficient-role"))
            }
        }
        Some(id) if id == me && roles.contains(&SchoolRole::Student) => Ok(me),
        Some(id) => {
            if roles.contains(&SchoolRole::Parent) && is_guardian_of(tx, me, id).await? {
                Ok(id)
            } else {
                Err(ApiError::NotFound)
            }
        }
    }
}

/// Active guardians (with an active parent membership) of `student` in the
/// current school.
pub async fn guardians_of(tx: &mut Tx, student: Uuid) -> Result<Vec<Uuid>, ApiError> {
    Ok(sqlx::query_scalar(
        "SELECT g.parent_id FROM guardianships g
         JOIN school_memberships p ON p.user_id = g.parent_id AND p.school_id = g.school_id
              AND p.role = 'parent' AND p.status = 'active'
         WHERE g.student_id = $1 AND g.status = 'active' AND g.school_id = app_current_school()
         ORDER BY g.parent_id",
    )
    .bind(student)
    .fetch_all(&mut **tx)
    .await?)
}

/// `student` followed by their active guardians (notification recipients).
pub async fn student_and_guardians(tx: &mut Tx, student: Uuid) -> Result<Vec<Uuid>, ApiError> {
    let mut out = vec![student];
    out.extend(guardians_of(tx, student).await?);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_normalize_like_laravel() {
        assert_eq!(normalize_code(" abcd-2345 "), "ABCD2345");
        assert_eq!(hash_code("abcd-2345"), hash_code("ABCD2345"));
        assert_eq!(
            hash_code("ABCD-2345"),
            hex::encode(Sha256::digest(b"ABCD2345"))
        );
    }
}
