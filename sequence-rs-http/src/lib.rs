//! HTTP layer for `sequence-rs`: a `reqwest` client with per-request retry
//! classes, `Retry-After`-aware backoff, and client-side rate limiting.

mod common;
mod reqwest;
mod retry;

pub use self::reqwest::{DEFAULT_REQUEST_TIMEOUT, HttpClient, HttpError};
pub use ::reqwest::{Method, StatusCode};
pub use common::{Headers, HttpRequest, HttpResponse, Query, RetryClass};
pub use retry::{DEFAULT_RATE_LIMIT_PER_MINUTE, RateLimit, RetryPolicy};
