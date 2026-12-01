//! Webhook payloads and `X-Sequence-Signature` verification.
//!
//! Sequence signs each delivery with `HMAC-SHA256(secret, "{t}.{raw body}")`
//! and sends `X-Sequence-Signature: t=<unix seconds>,v1=<hex>`. Verify against
//! the raw request bytes, never a re-serialized object. Delivery is
//! at-least-once: dedupe on `X-Sequence-Event-Id` (equal to [`WebhookEvent::id`]).
//! Payloads carry ids only; fetch the resource for its current state.
//!
//! ```
//! use sequence_rs_model::webhook::{self, WebhookEventType};
//!
//! fn handle(secret: &[u8], signature: &str, raw_body: &[u8]) -> Result<(), webhook::WebhookError> {
//!     let event = webhook::construct_event(secret, signature, raw_body)?;
//!     // Skip `event.id` if already processed, then respond 2xx quickly and
//!     // do the work asynchronously.
//!     match event.event_type {
//!         WebhookEventType::TransferChanged => { /* GET /transfers/{event.resource.id} */ }
//!         _ => {}
//!     }
//!     Ok(())
//! }
//! ```

use hmac::{Hmac, KeyInit, Mac};
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use thiserror::Error;

pub use crate::ids::WebhookEventId;

/// Header carrying `t=<unix seconds>,v1=<hex>`.
pub const SIGNATURE_HEADER: &str = "X-Sequence-Signature";
/// Header carrying the event id, stable across retries.
pub const EVENT_ID_HEADER: &str = "X-Sequence-Event-Id";
/// How far `t` may be from the local clock, either way, before rejecting.
pub const DEFAULT_TOLERANCE: SignedDuration = SignedDuration::from_mins(5);

/// A webhook delivery body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebhookEvent {
    pub id: WebhookEventId,
    #[serde(rename = "type")]
    pub event_type: WebhookEventType,
    pub resource: WebhookResource,
    /// Snake case on the wire, unlike the rest of the API.
    pub created_at: Timestamp,
}

/// The resource the event is about. Fetch it for the current state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebhookResource {
    #[serde(rename = "type")]
    pub resource_type: WebhookResourceType,
    pub id: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum WebhookEventType {
    /// A transfer was created or its status changed.
    #[serde(rename = "transfer.changed")]
    TransferChanged,
    /// A card purchase, refund, or payout was recorded.
    #[serde(rename = "card_transaction.changed")]
    CardTransactionChanged,
    /// A connected-account transaction was first seen or settled.
    #[serde(rename = "external_transaction.changed")]
    ExternalTransactionChanged,
    /// An event type added after this crate version.
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum WebhookResourceType {
    Transfer,
    CardTransaction,
    ExternalTransaction,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum WebhookError {
    #[error("malformed {SIGNATURE_HEADER} header: {0}")]
    MalformedHeader(&'static str),

    #[error("webhook signature mismatch")]
    SignatureMismatch,

    #[error("webhook timestamp {signed_at} outside tolerance of {now}")]
    TimestampOutOfTolerance {
        signed_at: Timestamp,
        now: Timestamp,
    },

    #[error("invalid webhook body: {0}")]
    InvalidBody(#[from] serde_json::Error),
}

/// Verify a delivery and parse its body, using the local clock and
/// [`DEFAULT_TOLERANCE`].
pub fn construct_event(
    secret: &[u8],
    signature_header: &str,
    raw_body: &[u8],
) -> Result<WebhookEvent, WebhookError> {
    verify_signature(
        secret,
        signature_header,
        raw_body,
        Timestamp::now(),
        DEFAULT_TOLERANCE,
    )?;
    Ok(serde_json::from_slice(raw_body)?)
}

/// Check `X-Sequence-Signature` against the raw body. Every `v1` entry is
/// tried, so a header carrying several signatures verifies if any matches.
/// The comparison is constant-time.
pub fn verify_signature(
    secret: &[u8],
    signature_header: &str,
    raw_body: &[u8],
    now: Timestamp,
    tolerance: SignedDuration,
) -> Result<(), WebhookError> {
    let parsed = parse_header(signature_header)?;
    let mac = signed_payload_mac(secret, &parsed.timestamp, raw_body);
    if !parsed
        .signatures
        .iter()
        .any(|sig| mac.clone().verify_slice(sig).is_ok())
    {
        return Err(WebhookError::SignatureMismatch);
    }

    let seconds: i64 = parsed
        .timestamp
        .parse()
        .map_err(|_| WebhookError::MalformedHeader("t is not an integer"))?;
    let signed_at = Timestamp::from_second(seconds)
        .map_err(|_| WebhookError::MalformedHeader("t is out of range"))?;
    if now.duration_since(signed_at).abs() > tolerance.abs() {
        return Err(WebhookError::TimestampOutOfTolerance { signed_at, now });
    }
    Ok(())
}

/// Produce a header value for `raw_body` signed at `timestamp`, the way
/// Sequence does. Useful for testing your own handler.
pub fn sign(secret: &[u8], timestamp: Timestamp, raw_body: &[u8]) -> String {
    let t = timestamp.as_second().to_string();
    let digest = signed_payload_mac(secret, &t, raw_body)
        .finalize()
        .into_bytes();
    format!("t={t},v1={}", hex::encode(digest))
}

struct ParsedHeader {
    timestamp: String,
    signatures: Vec<Vec<u8>>,
}

fn parse_header(header: &str) -> Result<ParsedHeader, WebhookError> {
    let mut timestamp = None;
    let mut signatures = Vec::new();
    for part in header.split(',') {
        let Some((key, value)) = part.trim().split_once('=') else {
            continue;
        };
        match key.trim() {
            "t" => timestamp = Some(value.trim().to_owned()),
            // Unknown schemes (a future `v2`) are ignored; bad hex can't match anyway.
            "v1" => {
                if let Ok(sig) = hex::decode(value.trim()) {
                    signatures.push(sig);
                }
            }
            _ => {}
        }
    }
    let timestamp = timestamp.ok_or(WebhookError::MalformedHeader("missing t"))?;
    if signatures.is_empty() {
        return Err(WebhookError::MalformedHeader("missing v1"));
    }
    Ok(ParsedHeader {
        timestamp,
        signatures,
    })
}

fn signed_payload_mac(secret: &[u8], timestamp: &str, raw_body: &[u8]) -> Hmac<Sha256> {
    #[expect(clippy::expect_used, reason = "HMAC accepts keys of any length")]
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).expect("hmac accepts any key length");
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(raw_body);
    mac
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &[u8] = b"whsec_test_secret";
    const BODY: &str = r#"{"id":"b3f1c2a4-0000-0000-0000-000000000000","type":"transfer.changed","resource":{"type":"transfer","id":"d4e5f6a7-0000-0000-0000-000000000000"},"created_at":"2024-04-23T09:15:04Z"}"#;
    const T: i64 = 1_713_863_704;
    // Computed independently: printf '%s' "1713863704.$BODY" | openssl dgst -sha256 -hmac whsec_test_secret
    const V1: &str = "60060d718021973b043d686033b77e65b07af1f54bc07fa66f13baf1f503b683";

    fn at(seconds: i64) -> Timestamp {
        Timestamp::from_second(seconds).unwrap()
    }

    fn header() -> String {
        format!("t={T},v1={V1}")
    }

    #[test]
    fn verifies_independent_vector() {
        verify_signature(SECRET, &header(), BODY.as_bytes(), at(T), DEFAULT_TOLERANCE).unwrap();
    }

    #[test]
    fn sign_matches_independent_vector() {
        assert_eq!(sign(SECRET, at(T), BODY.as_bytes()), header());
    }

    #[test]
    fn rejects_tampered_body() {
        let tampered = BODY.replace("d4e5f6a7", "d4e5f6a8");
        let err = verify_signature(
            SECRET,
            &header(),
            tampered.as_bytes(),
            at(T),
            DEFAULT_TOLERANCE,
        )
        .unwrap_err();
        assert!(matches!(err, WebhookError::SignatureMismatch));
    }

    #[test]
    fn rejects_wrong_secret() {
        let err = verify_signature(
            b"other",
            &header(),
            BODY.as_bytes(),
            at(T),
            DEFAULT_TOLERANCE,
        )
        .unwrap_err();
        assert!(matches!(err, WebhookError::SignatureMismatch));
    }

    #[test]
    fn rejects_stale_and_future_timestamps() {
        for now in [T + 301, T - 301] {
            let err = verify_signature(
                SECRET,
                &header(),
                BODY.as_bytes(),
                at(now),
                DEFAULT_TOLERANCE,
            )
            .unwrap_err();
            assert!(matches!(err, WebhookError::TimestampOutOfTolerance { .. }));
        }
        // Inside the window either way is fine.
        for now in [T + 299, T - 299] {
            verify_signature(
                SECRET,
                &header(),
                BODY.as_bytes(),
                at(now),
                DEFAULT_TOLERANCE,
            )
            .unwrap();
        }
    }

    #[test]
    fn rejects_malformed_headers() {
        for bad in [
            "",
            "v1=abc",
            &format!("t={T}"),
            "garbage",
            &format!("t={T},v1=zz"),
        ] {
            let err = verify_signature(SECRET, bad, BODY.as_bytes(), at(T), DEFAULT_TOLERANCE)
                .unwrap_err();
            assert!(
                matches!(err, WebhookError::MalformedHeader(_)),
                "{bad:?} gave {err:?}"
            );
        }
    }

    #[test]
    fn accepts_any_matching_v1_and_ignores_unknown_schemes() {
        let h = format!("t={T}, v1={}, v2=whatever, v1={V1}", "00".repeat(32));
        verify_signature(SECRET, &h, BODY.as_bytes(), at(T), DEFAULT_TOLERANCE).unwrap();
    }

    #[test]
    fn parses_event_body() {
        let event: WebhookEvent = serde_json::from_str(BODY).unwrap();
        assert_eq!(event.event_type, WebhookEventType::TransferChanged);
        assert_eq!(event.resource.resource_type, WebhookResourceType::Transfer);
        assert_eq!(event.resource.id, "d4e5f6a7-0000-0000-0000-000000000000");
        assert_eq!(event.id, "b3f1c2a4-0000-0000-0000-000000000000");
        assert_eq!(event.created_at, at(T));
        assert_eq!(serde_json::to_string(&event).unwrap(), BODY);
    }

    #[test]
    fn unknown_event_type_parses() {
        let body = BODY.replace("transfer.changed", "rule.changed");
        let event: WebhookEvent = serde_json::from_str(&body).unwrap();
        assert_eq!(event.event_type, WebhookEventType::Unknown);
    }
}
