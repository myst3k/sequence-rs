use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub type ModelResult<T> = Result<T, ModelError>;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ModelError {
    #[error("json parse error: {0}")]
    ParseJson(#[from] serde_json::Error),

    /// A request failed client-side validation before being sent.
    #[error("validation error: {0}")]
    Validation(String),
}

/// Body of a non-2xx response: `{ "error": { code, message }, "requestId" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiErrorEnvelope {
    pub error: ApiErrorBody,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
}

/// The `error` object of an [`ApiErrorEnvelope`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiErrorBody {
    pub code: ApiErrorCode,
    pub message: String,
    /// API reference URL; sent with `ROUTE_NOT_FOUND`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
    /// OpenAPI document URL; sent with `ROUTE_NOT_FOUND`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openapi: Option<String>,
}

/// A typed API failure: the HTTP status plus the parsed error envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    pub status: u16,
    pub code: ApiErrorCode,
    pub message: String,
    /// Include it when reporting an issue to Sequence.
    pub request_id: Option<String>,
    pub docs: Option<String>,
    pub openapi: Option<String>,
}

impl ApiError {
    pub fn from_envelope(status: u16, envelope: ApiErrorEnvelope) -> Self {
        Self {
            status,
            code: envelope.error.code,
            message: envelope.error.message,
            request_id: envelope.request_id,
            docs: envelope.error.docs,
            openapi: envelope.error.openapi,
        }
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}: {}", self.status, self.code, self.message)?;
        if let Some(id) = &self.request_id {
            write!(f, " (request {id})")?;
        }
        Ok(())
    }
}

impl std::error::Error for ApiError {}

macro_rules! error_codes {
    ($($(#[$meta:meta])* $variant:ident => $wire:literal,)+) => {
        /// The stable, machine-readable `error.code`. Codes this crate doesn't
        /// know yet arrive as [`ApiErrorCode::Other`] with the raw string kept.
        #[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(from = "String", into = "String")]
        #[non_exhaustive]
        pub enum ApiErrorCode {
            $($(#[$meta])* $variant,)+
            Other(String),
        }

        impl ApiErrorCode {
            pub fn as_str(&self) -> &str {
                match self {
                    $(ApiErrorCode::$variant => $wire,)+
                    ApiErrorCode::Other(code) => code,
                }
            }
        }

        impl From<String> for ApiErrorCode {
            fn from(code: String) -> Self {
                match code.as_str() {
                    $($wire => ApiErrorCode::$variant,)+
                    _ => ApiErrorCode::Other(code),
                }
            }
        }
    };
}

error_codes! {
    /// 400: the request failed schema or business validation.
    InvalidParameters => "INVALID_PARAMETERS",
    /// 400: the transfer's source account doesn't exist.
    TransferSourceNotFound => "TRANSFER_SOURCE_NOT_FOUND",
    /// 400: the transfer's destination account doesn't exist.
    TransferDestinationNotFound => "TRANSFER_DESTINATION_NOT_FOUND",
    /// 400: the account is a one-time recipient; save it to the map in the app first.
    OneTimeRecipient => "ONE_TIME_RECIPIENT",
    /// 400: the idempotency key was reused with a different body.
    IdempotencyKeyMismatch => "IDEMPOTENCY_KEY_MISMATCH",
    /// 400: the account has no data provider, so it has no balance history.
    BalanceHistoryNotSupported => "BALANCE_HISTORY_NOT_SUPPORTED",
    /// 401: missing or unresolvable bearer token.
    Unauthorized => "UNAUTHORIZED",
    /// 403: the key lacks the permission or the resource is outside its scope.
    AccessDenied => "ACCESS_DENIED",
    /// 403: `POST /accounts` would exceed 500 pods and income sources.
    AccountLimitExceeded => "ACCOUNT_LIMIT_EXCEEDED",
    /// 403: the organization hasn't finished identity verification.
    KycRequired => "KYC_REQUIRED",
    /// 403: the amount exceeds the permission's `max_amount`.
    MaximumAmountExceeded => "MAXIMUM_AMOUNT_EXCEEDED",
    /// 403: live trigger of a rule that's disabled in the app.
    RuleDeactivated => "RULE_DEACTIVATED",
    /// 403: the rule can't be represented in the API, or was deleted.
    InvalidRule => "INVALID_RULE",
    /// 404
    AccountNotFound => "ACCOUNT_NOT_FOUND",
    /// 404
    RuleNotFound => "RULE_NOT_FOUND",
    /// 404; transient right after the trigger that created it.
    RuleExecutionNotFound => "RULE_EXECUTION_NOT_FOUND",
    /// 404; transient right after the POST that created it.
    TransferNotFound => "TRANSFER_NOT_FOUND",
    /// 404: no endpoint matches the method and path.
    RouteNotFound => "ROUTE_NOT_FOUND",
    /// 409: `PATCH /rules/{id}` on an active rule; deactivate it in the app first.
    RuleActive => "RULE_ACTIVE",
    /// 409: a request with the same idempotency key is still running.
    TransferInProgress => "TRANSFER_IN_PROGRESS",
    /// 409: a request with the same idempotency key is still running.
    RuleExecutionInProgress => "RULE_EXECUTION_IN_PROGRESS",
    /// 429: over 100 requests/minute for this key.
    RateLimitExceeded => "RATE_LIMIT_EXCEEDED",
    /// 500: unhandled server error.
    UnexpectedError => "UNEXPECTED_ERROR",
}

impl ApiErrorCode {
    /// Any of the `*_NOT_FOUND` codes (including `ROUTE_NOT_FOUND`).
    pub fn is_not_found(&self) -> bool {
        self.as_str().ends_with("_NOT_FOUND")
    }
}

impl From<ApiErrorCode> for String {
    fn from(code: ApiErrorCode) -> Self {
        match code {
            ApiErrorCode::Other(raw) => raw,
            known => known.as_str().to_owned(),
        }
    }
}

impl From<&str> for ApiErrorCode {
    fn from(code: &str) -> Self {
        Self::from(code.to_owned())
    }
}

impl fmt::Display for ApiErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl PartialEq<str> for ApiErrorCode {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for ApiErrorCode {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_codes_roundtrip() {
        let code: ApiErrorCode = serde_json::from_str("\"KYC_REQUIRED\"").unwrap();
        assert_eq!(code, ApiErrorCode::KycRequired);
        assert_eq!(serde_json::to_string(&code).unwrap(), "\"KYC_REQUIRED\"");
    }

    #[test]
    fn unknown_code_keeps_raw_string() {
        let code: ApiErrorCode = serde_json::from_str("\"SOMETHING_NEW\"").unwrap();
        assert_eq!(code, ApiErrorCode::Other("SOMETHING_NEW".into()));
        assert_eq!(serde_json::to_string(&code).unwrap(), "\"SOMETHING_NEW\"");
    }

    #[test]
    fn not_found_family() {
        assert!(ApiErrorCode::TransferNotFound.is_not_found());
        assert!(ApiErrorCode::from("CARD_TRANSACTION_NOT_FOUND").is_not_found());
        assert!(!ApiErrorCode::AccessDenied.is_not_found());
    }
}
