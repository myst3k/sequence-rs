use std::env;
use std::sync::Arc;
use std::time::Duration;

use secrecy::{ExposeSecret, SecretBox};
use sequence_rs_http::{DEFAULT_REQUEST_TIMEOUT, RateLimit, RetryPolicy};

use crate::{ClientError, ClientResult};

/// Production base URL (the spec's `production` server).
pub const DEFAULT_API_BASE_URL: &str = "https://api.getsequence.io/platform/v1/";

/// Default page size for the `*_stream` helpers (the API maximum, for fewer round-trips).
pub const DEFAULT_PAGE_SIZE: u32 = 100;

/// The environment variable [`Credentials::from_env`] reads.
pub const API_KEY_ENV: &str = "SEQUENCE_API_KEY";

#[derive(Debug, Clone)]
pub struct Config {
    pub api_base_url: String,
    /// Page size used by the `*_stream` auto-paginators (clamped to 1 to 100).
    pub default_page_size: u32,
    /// Client-side rate limiting. `None` disables it.
    pub rate_limit: Option<RateLimit>,
    /// How transient failures are retried. Which failures count depends on the
    /// endpoint; see [`sequence_rs_http::RetryClass`].
    pub retry: RetryPolicy,
    /// Bound on each HTTP attempt.
    pub request_timeout: Duration,
    /// Sent as `x-called-reason`: a short description of what your code is
    /// doing. Recorded in the audit log.
    pub called_reason: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            api_base_url: String::from(DEFAULT_API_BASE_URL),
            default_page_size: DEFAULT_PAGE_SIZE,
            rate_limit: Some(RateLimit::default()),
            retry: RetryPolicy::default(),
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            called_reason: None,
        }
    }
}

impl Config {
    /// Disable retries: one attempt, the typed error returned immediately.
    /// Composes, e.g. `Config::default().no_retries()`.
    pub fn no_retries(mut self) -> Self {
        self.retry = RetryPolicy::none();
        self
    }
}

#[derive(Debug, Clone)]
pub struct Credentials {
    // `Arc` so a cloned `Credentials`/`Sequence` shares one zeroizable secret
    // (secrecy 0.10 doesn't make `SecretBox<String>` itself `Clone`).
    api_key: Arc<SecretBox<String>>,
}

impl Credentials {
    /// Build credentials from a raw API key.
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: Arc::new(SecretBox::new(Box::new(api_key.into()))),
        }
    }

    /// Read `SEQUENCE_API_KEY`. With the `env-file` feature, a local `.env` is
    /// loaded first.
    pub fn from_env() -> ClientResult<Self> {
        #[cfg(feature = "env-file")]
        {
            let _ = dotenvy::dotenv();
        }
        match env::var(API_KEY_ENV) {
            Ok(key) if !key.trim().is_empty() => Ok(Self::new(key)),
            _ => Err(ClientError::MissingCredentials(API_KEY_ENV)),
        }
    }

    pub fn api_key(&self) -> &SecretBox<String> {
        &self.api_key
    }

    /// The `Authorization: Bearer …` header pair.
    pub(crate) fn auth_header(&self) -> (String, String) {
        (
            "Authorization".to_owned(),
            format!("Bearer {}", self.api_key.expose_secret()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_header_is_bearer() {
        let creds = Credentials::new("seq_test_123");
        assert_eq!(creds.api_key().expose_secret(), "seq_test_123");
        assert_eq!(
            creds.auth_header(),
            ("Authorization".to_owned(), "Bearer seq_test_123".to_owned())
        );
    }

    #[test]
    fn debug_never_prints_the_key() {
        let creds = Credentials::new("seq_test_123");
        assert!(!format!("{creds:?}").contains("seq_test_123"));
    }

    #[test]
    fn default_base_url_matches_spec() {
        assert_eq!(
            Config::default().api_base_url,
            "https://api.getsequence.io/platform/v1/"
        );
    }
}
