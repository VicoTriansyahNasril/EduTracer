//! Argon2id verification compatible with PHP `password_hash(PASSWORD_ARGON2ID)`.

use argon2::{Algorithm, Argon2, Params, PasswordHasher, PasswordVerifier, Version};

/// Same cost as Laravel's argon2id driver defaults (64 MiB, 4 iterations), so an
/// unknown email costs as much as a real check.
const DUMMY_HASH: &str = "$argon2id$v=19$m=65536,t=4,p=1$dnh0dU8zZ3NWRkhHZGpzeA$k/Jrf4+SRlybcgNwmy+VIzx6/vXyP/nzKVLGqMYcR4E";

/// Verifies `password` against a PHC hash on a blocking thread.
/// `None` (unknown user) verifies against a dummy hash so timing does not reveal
/// whether the email exists.
pub async fn verify(hash: Option<String>, password: String) -> bool {
    let known = hash.is_some();
    let hash = hash.unwrap_or_else(|| DUMMY_HASH.to_owned());
    let ok = tokio::task::spawn_blocking(move || {
        Argon2::default()
            .verify_password(password.as_bytes(), hash.as_str())
            .is_ok()
    })
    .await
    .unwrap_or(false);
    known && ok
}

/// Hashes with Argon2id using the Laravel-compatible cost
/// (used by tests and future self-service password changes).
pub fn hash(password: &str) -> anyhow::Result<String> {
    let params = Params::new(65_536, 4, 1, None).map_err(|e| anyhow::anyhow!(e))?;
    let hasher = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let phc = hasher
        .hash_password(password.as_bytes())
        .map_err(|e| anyhow::anyhow!(e))?;
    Ok(phc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Produced by PHP 8.5 `password_hash('secret-password', PASSWORD_ARGON2ID)`
    /// in the admin container (Laravel's argon2id driver).
    const PHP_HASH: &str = "$argon2id$v=19$m=65536,t=4,p=1$LktidFlRZ0FwSi91MDFwdA$XSEim9SZWCQL90iUith47qJvgipKv6WiEZmRvcHejYE";

    #[tokio::test]
    async fn verify_accepts_php_argon2id_hash() {
        assert!(verify(Some(PHP_HASH.into()), "secret-password".into()).await);
    }

    #[tokio::test]
    async fn verify_rejects_wrong_password() {
        assert!(!verify(Some(PHP_HASH.into()), "wrong".into()).await);
    }

    #[tokio::test]
    async fn verify_with_missing_user_is_false() {
        assert!(!verify(None, "secret-password".into()).await);
    }

    #[tokio::test]
    async fn verify_with_malformed_hash_is_false() {
        assert!(!verify(Some("not-a-hash".into()), "x".into()).await);
    }

    #[test]
    fn dummy_hash_is_a_real_argon2id_hash() {
        // A malformed dummy would fail fast and leak whether an email exists.
        assert!(argon2::password_hash::phc::PasswordHash::new(DUMMY_HASH).is_ok());
    }

    #[tokio::test]
    async fn hash_round_trips() {
        let h = hash("pa55word!").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify(Some(h), "pa55word!".into()).await);
    }
}
