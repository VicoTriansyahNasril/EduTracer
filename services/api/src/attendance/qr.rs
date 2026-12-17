//! Rotating QR tokens for attendance sessions.
//!
//! A token is `base64url(session_id ‖ window ‖ tag)` where `window` is the
//! 30-second window number (big-endian `i64`) and `tag` the first 16 bytes of
//! `HMAC-SHA256(session secret, session_id ‖ window)`. The secret is random
//! per session and never leaves the server, so tokens cannot be forged; the
//! window makes a photographed code useless after at most two windows. The
//! current and the previous window are accepted to absorb scan latency.

use aws_lc_rs::{constant_time, hmac};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use uuid::Uuid;

/// Length of one rotation window in seconds.
pub const WINDOW_SECS: i64 = 30;
const TAG_LEN: usize = 16;
const TOKEN_LEN: usize = 16 + 8 + TAG_LEN;

/// A freshly issued token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issued {
    pub token: String,
    /// Unix seconds after which the token is no longer accepted.
    pub expires_at: i64,
    /// Seconds until the next window starts (when clients should refresh).
    pub refresh_after_secs: i64,
}

/// A token split into its parts; the tag is not verified yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub session_id: Uuid,
    window: i64,
    tag: [u8; TAG_LEN],
}

fn window_of(unix: i64) -> i64 {
    unix.div_euclid(WINDOW_SECS)
}

fn tag(secret: &[u8], session_id: Uuid, window: i64) -> [u8; TAG_LEN] {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
    let mut msg = [0u8; 24];
    msg[..16].copy_from_slice(session_id.as_bytes());
    msg[16..].copy_from_slice(&window.to_be_bytes());
    let full = hmac::sign(&key, &msg);
    let mut out = [0u8; TAG_LEN];
    out.copy_from_slice(&full.as_ref()[..TAG_LEN]);
    out
}

/// Issues the token of the window containing `now` (unix seconds).
pub fn issue(secret: &[u8], session_id: Uuid, now: i64) -> Issued {
    let window = window_of(now);
    let mut raw = [0u8; TOKEN_LEN];
    raw[..16].copy_from_slice(session_id.as_bytes());
    raw[16..24].copy_from_slice(&window.to_be_bytes());
    raw[24..].copy_from_slice(&tag(secret, session_id, window));
    let next_window_start = (window + 1) * WINDOW_SECS;
    Issued {
        token: URL_SAFE_NO_PAD.encode(raw),
        expires_at: next_window_start + WINDOW_SECS,
        refresh_after_secs: (next_window_start - now).max(1),
    }
}

/// Splits a token; `None` when it is not a well-formed token.
pub fn parse(token: &str) -> Option<Parsed> {
    let token = token.trim();
    if token.len() > 64 {
        return None;
    }
    let raw = URL_SAFE_NO_PAD.decode(token).ok()?;
    if raw.len() != TOKEN_LEN {
        return None;
    }
    let session_id = Uuid::from_slice(&raw[..16]).ok()?;
    let window = i64::from_be_bytes(raw[16..24].try_into().ok()?);
    let mut tag = [0u8; TAG_LEN];
    tag.copy_from_slice(&raw[24..]);
    Some(Parsed {
        session_id,
        window,
        tag,
    })
}

/// True when the tag matches `secret` and the window is current or previous.
pub fn verify(secret: &[u8], parsed: &Parsed, now: i64) -> bool {
    let current = window_of(now);
    if parsed.window != current && parsed.window != current - 1 {
        return false;
    }
    let expected = tag(secret, parsed.session_id, parsed.window);
    constant_time::verify_slices_are_equal(&expected, &parsed.tag).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &[u8] = b"0123456789abcdef0123456789abcdef";

    #[test]
    fn issued_tokens_verify_in_their_window() {
        let id = Uuid::now_v7();
        let issued = issue(SECRET, id, 1_000_005);
        let parsed = parse(&issued.token).unwrap();
        assert_eq!(parsed.session_id, id);
        assert!(verify(SECRET, &parsed, 1_000_005));
        assert_eq!(issued.refresh_after_secs, 1_000_020 - 1_000_005);
        assert_eq!(issued.expires_at, 1_000_050);
    }

    #[test]
    fn previous_window_is_accepted_older_is_not() {
        let id = Uuid::now_v7();
        let parsed = parse(&issue(SECRET, id, 1_000_005).token).unwrap();
        assert!(verify(SECRET, &parsed, 1_000_005 + WINDOW_SECS));
        assert!(!verify(SECRET, &parsed, 1_000_005 + 2 * WINDOW_SECS));
        assert!(
            !verify(SECRET, &parsed, 1_000_005 - WINDOW_SECS),
            "future windows are rejected"
        );
    }

    #[test]
    fn tampered_or_foreign_tokens_are_rejected() {
        let id = Uuid::now_v7();
        let token = issue(SECRET, id, 1_000_005).token;
        let parsed = parse(&token).unwrap();
        assert!(!verify(
            b"another secret of the same length",
            &parsed,
            1_000_005
        ));

        let mut raw = URL_SAFE_NO_PAD.decode(&token).unwrap();
        raw[0] ^= 1; // other session id, same tag
        let forged = parse(&URL_SAFE_NO_PAD.encode(&raw)).unwrap();
        assert!(!verify(SECRET, &forged, 1_000_005));

        let mut raw = URL_SAFE_NO_PAD.decode(&token).unwrap();
        raw[39] ^= 1; // flipped tag bit
        assert!(!verify(
            SECRET,
            &parse(&URL_SAFE_NO_PAD.encode(&raw)).unwrap(),
            1_000_005
        ));
    }

    #[test]
    fn malformed_tokens_do_not_parse() {
        assert!(parse("").is_none());
        assert!(parse("not base64 !").is_none());
        assert!(parse(&URL_SAFE_NO_PAD.encode([0u8; 10])).is_none());
        assert!(parse(&"A".repeat(500)).is_none());
    }
}
