//! AWS Signature Version 4 query-string presigning for S3-compatible stores
//! (AWS S3, RustFS, MinIO, Cloudflare R2, ...), path-style addressing.
//!
//! Only URLs are produced here; the API never talks to the store. The PUT
//! signature covers `content-length` and `content-type`, so the store rejects
//! an upload whose size or type differs from what the API validated.
//! See <https://docs.aws.amazon.com/AmazonS3/latest/API/sigv4-query-string-auth.html>.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use aws_lc_rs::{digest, hmac};
use chrono::{DateTime, Utc};

use super::{ObjectStore, PresignedRequest, StorageError};

/// Longest validity S3 accepts for a presigned URL (7 days).
pub const MAX_TTL: Duration = Duration::from_secs(7 * 86_400);

/// Connection settings; all from the environment, never from the repo.
#[derive(Clone)]
pub struct S3Config {
    /// Base URL clients use to reach the store, e.g. `http://localhost:9100`
    /// or `https://s3.ap-southeast-3.amazonaws.com` (signed: it must be the
    /// host the device connects to).
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: String,
}

impl fmt::Debug for S3Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("S3Config")
            .field("endpoint", &self.endpoint)
            .field("region", &self.region)
            .field("bucket", &self.bucket)
            .field("access_key", &"<redacted>")
            .field("secret_key", &"<redacted>")
            .finish()
    }
}

/// Presigns S3 requests with SigV4.
#[derive(Debug, Clone)]
pub struct S3Presigner {
    config: S3Config,
    /// `http://host:port` without a trailing slash.
    origin: String,
    /// `host[:port]` as sent in the `Host` header (default ports omitted).
    host: String,
    /// Path prefix of the endpoint (usually empty), without a trailing slash.
    prefix: String,
}

impl S3Presigner {
    pub fn new(config: S3Config) -> anyhow::Result<Self> {
        let endpoint = config.endpoint.trim().trim_end_matches('/');
        let (scheme, rest) = endpoint
            .split_once("://")
            .filter(|(s, _)| *s == "http" || *s == "https")
            .ok_or_else(|| anyhow::anyhow!("S3_ENDPOINT must start with http:// or https://"))?;
        let (authority, prefix) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, ""),
        };
        if authority.is_empty() {
            anyhow::bail!("S3_ENDPOINT has no host");
        }
        let host = match (scheme, authority.rsplit_once(':')) {
            ("http", Some((h, "80"))) | ("https", Some((h, "443"))) => h.to_owned(),
            _ => authority.to_owned(),
        };
        for (name, value) in [
            ("S3_BUCKET", &config.bucket),
            ("S3_REGION", &config.region),
            ("S3_ACCESS_KEY", &config.access_key),
            ("S3_SECRET_KEY", &config.secret_key),
        ] {
            if value.trim().is_empty() {
                anyhow::bail!("{name} is required when S3_ENDPOINT is set");
            }
        }
        Ok(Self {
            origin: format!("{scheme}://{host}"),
            host,
            prefix: prefix.trim_end_matches('/').to_owned(),
            config,
        })
    }

    /// Builds a presigned request for `key` in the configured bucket.
    fn presign(
        &self,
        method: &str,
        key: &str,
        query: Vec<(String, String)>,
        headers: Vec<(String, String)>,
        ttl: Duration,
        now: DateTime<Utc>,
    ) -> PresignedRequest {
        let ttl = ttl.clamp(Duration::from_secs(1), MAX_TTL);
        let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
        let date = now.format("%Y%m%d").to_string();
        let scope = format!("{date}/{}/s3/aws4_request", self.config.region);

        let mut signed: BTreeMap<String, String> = headers
            .iter()
            .map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_owned()))
            .collect();
        signed.insert("host".into(), self.host.clone());
        let signed_names = signed.keys().cloned().collect::<Vec<_>>().join(";");

        let mut params = query;
        params.extend([
            ("X-Amz-Algorithm".into(), "AWS4-HMAC-SHA256".into()),
            (
                "X-Amz-Credential".into(),
                format!("{}/{scope}", self.config.access_key),
            ),
            ("X-Amz-Date".into(), amz_date.clone()),
            ("X-Amz-Expires".into(), ttl.as_secs().to_string()),
            ("X-Amz-SignedHeaders".into(), signed_names.clone()),
        ]);
        let canonical_query = canonical_query(&params);
        let path = format!(
            "{}/{}/{}",
            self.prefix,
            uri_encode(&self.config.bucket, true),
            uri_encode(key, false)
        );
        let canonical_headers: String = signed.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
        let canonical_request = format!(
            "{method}\n{path}\n{canonical_query}\n{canonical_headers}\n{signed_names}\nUNSIGNED-PAYLOAD"
        );
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
            hex::encode(digest::digest(
                &digest::SHA256,
                canonical_request.as_bytes()
            ))
        );
        let signature = hex::encode(sign(
            &signing_key(&self.config.secret_key, &date, &self.config.region),
            string_to_sign.as_bytes(),
        ));

        PresignedRequest {
            method: method.to_owned(),
            url: format!(
                "{}{path}?{canonical_query}&X-Amz-Signature={signature}",
                self.origin
            ),
            headers: headers
                .into_iter()
                .map(|(k, v)| (k.to_ascii_lowercase(), v))
                .collect(),
            expires_at: now
                + chrono::Duration::from_std(ttl).unwrap_or_else(|_| chrono::Duration::zero()),
        }
    }
}

impl S3Presigner {
    /// Deletion of `key` (used by the worker's cleanup; S3 answers `204`
    /// whether or not the object exists).
    pub fn presign_delete(&self, key: &str, ttl: Duration, now: DateTime<Utc>) -> PresignedRequest {
        self.presign("DELETE", key, vec![], vec![], ttl, now)
    }
}

impl ObjectStore for S3Presigner {
    fn presign_put(
        &self,
        key: &str,
        content_type: &str,
        size: u64,
        ttl: Duration,
        now: DateTime<Utc>,
    ) -> Result<PresignedRequest, StorageError> {
        Ok(self.presign(
            "PUT",
            key,
            vec![],
            vec![
                ("content-length".into(), size.to_string()),
                ("content-type".into(), content_type.to_owned()),
            ],
            ttl,
            now,
        ))
    }

    fn presign_get(
        &self,
        key: &str,
        filename: &str,
        ttl: Duration,
        now: DateTime<Utc>,
    ) -> Result<PresignedRequest, StorageError> {
        Ok(self.presign(
            "GET",
            key,
            vec![(
                "response-content-disposition".into(),
                super::content_disposition(filename),
            )],
            vec![],
            ttl,
            now,
        ))
    }
}

fn sign(key: &[u8], msg: &[u8]) -> Vec<u8> {
    hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, key), msg)
        .as_ref()
        .to_vec()
}

fn signing_key(secret: &str, date: &str, region: &str) -> Vec<u8> {
    let k_date = sign(format!("AWS4{secret}").as_bytes(), date.as_bytes());
    let k_region = sign(&k_date, region.as_bytes());
    let k_service = sign(&k_region, b"s3");
    sign(&k_service, b"aws4_request")
}

/// RFC 3986 encoding as SigV4 requires: unreserved characters stay, the rest
/// is `%XX` (uppercase). `/` is kept only when `encode_slash` is false.
pub fn uri_encode(s: &str, encode_slash: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b'/' if !encode_slash => out.push('/'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn canonical_query(params: &[(String, String)]) -> String {
    let mut encoded: Vec<(String, String)> = params
        .iter()
        .map(|(k, v)| (uri_encode(k, true), uri_encode(v, true)))
        .collect();
    encoded.sort();
    encoded
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn presigner(endpoint: &str) -> S3Presigner {
        S3Presigner::new(S3Config {
            endpoint: endpoint.into(),
            region: "us-east-1".into(),
            bucket: "edutracer".into(),
            access_key: "change-me-access".into(),
            secret_key: "change-me-secret".into(),
        })
        .unwrap()
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 17, 8, 30, 0).unwrap()
    }

    fn query_of(url: &str) -> BTreeMap<String, String> {
        url.split_once('?')
            .unwrap()
            .1
            .split('&')
            .map(|kv| {
                let (k, v) = kv.split_once('=').unwrap();
                (k.to_owned(), v.to_owned())
            })
            .collect()
    }

    #[test]
    fn encodes_like_sigv4() {
        assert_eq!(uri_encode("a b/c~d_e.f-g", false), "a%20b/c~d_e.f-g");
        assert_eq!(uri_encode("a/b", true), "a%2Fb");
        assert_eq!(uri_encode("é+=&", true), "%C3%A9%2B%3D%26");
        assert_eq!(
            canonical_query(&[("b".into(), "2".into()), ("a".into(), "1 1".into())]),
            "a=1%201&b=2"
        );
    }

    #[test]
    fn put_url_signs_type_length_and_host() {
        let p = presigner("http://localhost:9100/");
        let req = p
            .presign_put(
                "s1/assignment/a1",
                "application/pdf",
                1234,
                Duration::from_secs(900),
                now(),
            )
            .unwrap();
        assert_eq!(req.method, "PUT");
        assert!(
            req.url
                .starts_with("http://localhost:9100/edutracer/s1/assignment/a1?"),
            "{}",
            req.url
        );
        let q = query_of(&req.url);
        assert_eq!(q["X-Amz-Algorithm"], "AWS4-HMAC-SHA256");
        assert_eq!(
            q["X-Amz-Credential"],
            "change-me-access%2F20261217%2Fus-east-1%2Fs3%2Faws4_request"
        );
        assert_eq!(q["X-Amz-Date"], "20261217T083000Z");
        assert_eq!(q["X-Amz-Expires"], "900");
        assert_eq!(
            q["X-Amz-SignedHeaders"],
            "content-length%3Bcontent-type%3Bhost"
        );
        assert_eq!(q["X-Amz-Signature"].len(), 64);
        assert_eq!(req.headers["content-type"], "application/pdf");
        assert_eq!(req.headers["content-length"], "1234");
        assert_eq!(req.expires_at, now() + chrono::Duration::seconds(900));
        assert!(!req.url.contains("change-me-secret"));
    }

    #[test]
    fn signature_depends_on_every_signed_input() {
        let p = presigner("http://localhost:9100");
        let ttl = Duration::from_secs(900);
        let sig = |r: PresignedRequest| query_of(&r.url)["X-Amz-Signature"].clone();
        let base = sig(p.presign_put("k", "image/png", 10, ttl, now()).unwrap());
        assert_eq!(
            base,
            sig(p.presign_put("k", "image/png", 10, ttl, now()).unwrap()),
            "deterministic"
        );
        assert_ne!(
            base,
            sig(p.presign_put("k", "image/png", 11, ttl, now()).unwrap())
        );
        assert_ne!(
            base,
            sig(p.presign_put("k", "image/jpeg", 10, ttl, now()).unwrap())
        );
        assert_ne!(
            base,
            sig(p.presign_put("k2", "image/png", 10, ttl, now()).unwrap())
        );
        let other_host = presigner("http://127.0.0.1:9100");
        assert_ne!(
            base,
            sig(other_host
                .presign_put("k", "image/png", 10, ttl, now())
                .unwrap())
        );
    }

    #[test]
    fn get_url_sets_download_name_and_signs_host_only() {
        let p = presigner("https://s3.example.test:443/base");
        let req = p
            .presign_get(
                "s1/submission/x",
                "Tugas Bab 1.pdf",
                Duration::from_secs(60),
                now(),
            )
            .unwrap();
        assert!(
            req.url
                .starts_with("https://s3.example.test/base/edutracer/s1/submission/x?"),
            "{}",
            req.url
        );
        let q = query_of(&req.url);
        assert_eq!(q["X-Amz-SignedHeaders"], "host");
        assert_eq!(
            q["response-content-disposition"],
            uri_encode(&super::super::content_disposition("Tugas Bab 1.pdf"), true)
        );
        assert!(req.headers.is_empty());
    }

    /// Shared with apps/admin `tests/Unit/S3PresignerTest.php` (PHP presigner).
    #[test]
    fn get_url_matches_the_shared_vector() {
        let req = presigner("http://localhost:9100")
            .presign_get(
                "s1/report_card/c1/v1.pdf",
                "rapot-sari-ganjil.pdf",
                Duration::from_secs(900),
                now(),
            )
            .unwrap();
        assert_eq!(
            req.url,
            "http://localhost:9100/edutracer/s1/report_card/c1/v1.pdf\
             ?X-Amz-Algorithm=AWS4-HMAC-SHA256\
             &X-Amz-Credential=change-me-access%2F20261217%2Fus-east-1%2Fs3%2Faws4_request\
             &X-Amz-Date=20261217T083000Z&X-Amz-Expires=900&X-Amz-SignedHeaders=host\
             &response-content-disposition=attachment%3B%20filename%3D%22rapot-sari-ganjil.pdf%22%3B%20filename%2A%3DUTF-8%27%27rapot-sari-ganjil.pdf\
             &X-Amz-Signature=483dfe24b46514c475727e243328af846306cc492c34d3bca0694f2c393e1ba3"
        );
    }

    #[test]
    fn ttl_is_clamped_to_seven_days() {
        let p = presigner("http://localhost:9100");
        let req = p
            .presign_get("k", "a.pdf", Duration::from_secs(30 * 86_400), now())
            .unwrap();
        assert_eq!(query_of(&req.url)["X-Amz-Expires"], "604800");
    }

    #[test]
    fn rejects_bad_endpoints_and_missing_settings() {
        let cfg = |endpoint: &str, secret: &str| S3Config {
            endpoint: endpoint.into(),
            region: "us-east-1".into(),
            bucket: "b".into(),
            access_key: "a".into(),
            secret_key: secret.into(),
        };
        assert!(S3Presigner::new(cfg("localhost:9100", "s")).is_err());
        assert!(S3Presigner::new(cfg("ftp://x", "s")).is_err());
        assert!(S3Presigner::new(cfg("http://", "s")).is_err());
        assert!(S3Presigner::new(cfg("http://x", " ")).is_err());
        let debug = format!("{:?}", cfg("http://x", "very-secret"));
        assert!(!debug.contains("very-secret"));
    }
}
