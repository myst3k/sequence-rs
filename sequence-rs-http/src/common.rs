use reqwest::{Method, StatusCode};
use serde_json::Value;

/// Request headers as owned name/value pairs.
pub type Headers = Vec<(String, String)>;

/// Query parameters as owned, ordered key/value pairs. Ordered (and
/// duplicate-friendly, for exploded arrays like `accountIds`) so request URLs
/// are deterministic and testable.
pub type Query = Vec<(String, String)>;

/// Which failures a request may be retried on. Decided per endpoint by what the
/// server does with a repeated request, not by the HTTP method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryClass {
    /// Reads. Retried on `429`, `500`, `502` to `504`, timeouts, and connect errors.
    Safe,
    /// Writes the server dedupes by `idempotency-key` (`POST /transfers`,
    /// `POST /rules/{id}/trigger`). As `Safe`, plus `409`: for these endpoints
    /// that only means the same key is still in flight. The key is resent unchanged.
    Keyed,
    /// Writes the server does not dedupe (`POST /accounts`, `POST /rules`,
    /// `PATCH /rules/{id}`). Retried only when the request provably never ran:
    /// `429` and connect errors. A `5xx` or timeout may have succeeded, and a
    /// retry would create a second resource.
    Unsafe,
}

/// One logical request; the client may send it several times under its retry policy.
#[derive(Debug, Clone)]
pub struct HttpRequest<'a> {
    pub method: Method,
    pub url: &'a str,
    pub headers: &'a Headers,
    pub query: &'a Query,
    /// JSON body, if any.
    pub body: Option<&'a Value>,
    pub retry: RetryClass,
}

/// A `2xx` response.
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: StatusCode,
    pub body: String,
}
