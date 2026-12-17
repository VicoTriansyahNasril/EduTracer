use std::time::Duration;

use anyhow::Context;
use domain::SchoolRole;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::ApiError;

pub const ISSUER: &str = "edutracer-api";
pub const AUDIENCE: &str = "edutracer-mobile";

/// Access token claims. `sid` is the active school; absent until one is chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sid: Option<Uuid>,
    #[serde(default)]
    pub roles: Vec<SchoolRole>,
    pub iat: i64,
    pub exp: i64,
    pub iss: String,
    pub aud: String,
}

/// ES256 signing and verification keys.
pub struct JwtKeys {
    encoding: EncodingKey,
    decoding: DecodingKey,
    validation: Validation,
}

impl JwtKeys {
    /// Accepts PEM text; literal `\n` sequences (single-line env values) are unescaped.
    pub fn from_pem(private: &str, public: &str) -> anyhow::Result<Self> {
        let private = private.replace("\\n", "\n");
        let public = public.replace("\\n", "\n");
        let encoding = EncodingKey::from_ec_pem(private.as_bytes())
            .context("JWT_PRIVATE_KEY is not a valid EC (P-256) PKCS#8 PEM")?;
        let decoding = DecodingKey::from_ec_pem(public.as_bytes())
            .context("JWT_PUBLIC_KEY is not a valid EC (P-256) public key PEM")?;
        let mut validation = Validation::new(Algorithm::ES256);
        validation.set_issuer(&[ISSUER]);
        validation.set_audience(&[AUDIENCE]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        // Tokens are only verified by API instances (NTP-synced); no grace period.
        validation.leeway = 0;
        Ok(Self {
            encoding,
            decoding,
            validation,
        })
    }

    pub fn issue(
        &self,
        user: Uuid,
        school: Option<Uuid>,
        roles: Vec<SchoolRole>,
        ttl: Duration,
    ) -> anyhow::Result<String> {
        let iat = chrono::Utc::now().timestamp();
        let claims = Claims {
            sub: user,
            sid: school,
            roles,
            iat,
            exp: iat + i64::try_from(ttl.as_secs()).context("ttl too large")?,
            iss: ISSUER.into(),
            aud: AUDIENCE.into(),
        };
        jsonwebtoken::encode(&Header::new(Algorithm::ES256), &claims, &self.encoding)
            .context("cannot sign access token")
    }

    pub fn verify(&self, token: &str) -> Result<Claims, ApiError> {
        jsonwebtoken::decode::<Claims>(token, &self.decoding, &self.validation)
            .map(|data| data.claims)
            .map_err(|_| ApiError::Unauthorized("invalid-token"))
    }
}

/// Generates a fresh ES256 (P-256) key pair as PEM strings:
/// PKCS#8 private key and SPKI public key. Used by tests so no private key
/// is ever committed.
pub fn generate_pem_pair() -> anyhow::Result<(String, String)> {
    use aws_lc_rs::encoding::{AsDer, PublicKeyX509Der};
    use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};

    let pair = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING)
        .map_err(|_| anyhow::anyhow!("EC key generation failed"))?;
    let private = pair
        .to_pkcs8v1()
        .map_err(|_| anyhow::anyhow!("PKCS#8 encoding failed"))?;
    let public: PublicKeyX509Der<'static> = pair
        .public_key()
        .as_der()
        .map_err(|_| anyhow::anyhow!("SPKI encoding failed"))?;
    Ok((
        pem("PRIVATE KEY", private.as_ref()),
        pem("PUBLIC KEY", public.as_ref()),
    ))
}

fn pem(label: &str, der: &[u8]) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let b64 = STANDARD.encode(der);
    let mut out = format!("-----BEGIN {label}-----\n");
    for chunk in b64.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(chunk).unwrap_or_default());
        out.push('\n');
    }
    out.push_str(&format!("-----END {label}-----\n"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::LazyLock;

    static PAIR: LazyLock<(String, String)> = LazyLock::new(|| generate_pem_pair().unwrap());

    fn keys_from(pair: &(String, String)) -> JwtKeys {
        JwtKeys::from_pem(&pair.0, &pair.1).unwrap()
    }

    fn keys() -> JwtKeys {
        keys_from(&PAIR)
    }

    #[test]
    fn issued_token_round_trips() {
        let (user, school) = (Uuid::now_v7(), Uuid::now_v7());
        let token = keys()
            .issue(
                user,
                Some(school),
                vec![SchoolRole::Teacher],
                Duration::from_secs(900),
            )
            .unwrap();
        let claims = keys().verify(&token).unwrap();
        assert_eq!(claims.sub, user);
        assert_eq!(claims.sid, Some(school));
        assert_eq!(claims.roles, vec![SchoolRole::Teacher]);
        assert_eq!(claims.exp - claims.iat, 900);
        assert_eq!(claims.iss, ISSUER);
        assert_eq!(claims.aud, AUDIENCE);
    }

    #[test]
    fn token_without_school_omits_sid() {
        let token = keys()
            .issue(Uuid::now_v7(), None, vec![], Duration::from_secs(60))
            .unwrap();
        assert_eq!(keys().verify(&token).unwrap().sid, None);
    }

    #[test]
    fn expired_token_is_rejected() {
        let token = keys()
            .issue(Uuid::now_v7(), None, vec![], Duration::ZERO)
            .unwrap();
        std::thread::sleep(Duration::from_millis(1100));
        assert!(matches!(
            keys().verify(&token),
            Err(ApiError::Unauthorized(_))
        ));
    }

    #[test]
    fn token_signed_by_other_key_is_rejected() {
        let other = keys_from(&generate_pem_pair().unwrap());
        let token = other
            .issue(Uuid::now_v7(), None, vec![], Duration::from_secs(60))
            .unwrap();
        assert!(matches!(
            keys().verify(&token),
            Err(ApiError::Unauthorized(_))
        ));
    }

    #[test]
    fn garbage_is_rejected() {
        assert!(matches!(
            keys().verify("not.a.jwt"),
            Err(ApiError::Unauthorized(_))
        ));
    }

    #[test]
    fn escaped_newlines_in_env_values_are_accepted() {
        let escaped = PAIR.0.replace('\n', "\\n");
        let public = PAIR.1.replace('\n', "\\n");
        assert!(JwtKeys::from_pem(&escaped, &public).is_ok());
    }
}
