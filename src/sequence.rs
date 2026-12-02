use secrecy::ExposeSecret;
use sequence_rs_http::{Headers, HttpClient};
use url::Url;

use crate::api::SeenWarnings;
use crate::{ClientError, ClientResult, Config, Credentials};

/// Client for the Sequence Platform API. Cheap to clone; clones share the
/// connection pool, the rate-limit bucket and which response warnings were
/// already logged.
#[derive(Clone, Debug)]
pub struct Sequence {
    pub(crate) config: Config,
    pub(crate) creds: Credentials,
    pub(crate) http: HttpClient,
    pub(crate) base_url: Url,
    pub(crate) warnings: SeenWarnings,
}

impl Sequence {
    /// Client with the default config (production URL, retries, 100 req/min limit).
    pub fn new(creds: Credentials) -> ClientResult<Self> {
        Self::with_config(creds, Config::default())
    }

    /// Client with a custom [`Config`]. Fails on an unusable base URL, a key or
    /// `called_reason` that can't be sent as a header, or a TLS init failure.
    pub fn with_config(creds: Credentials, config: Config) -> ClientResult<Self> {
        let base_url = Url::parse(&config.api_base_url)?;
        if base_url.cannot_be_a_base() || !matches!(base_url.scheme(), "http" | "https") {
            return Err(ClientError::InvalidConfig(format!(
                "api_base_url must be an http(s) base URL: {}",
                config.api_base_url
            )));
        }
        if creds.api_key().expose_secret().trim().is_empty() {
            return Err(ClientError::InvalidConfig("api key is empty".into()));
        }
        if !header_safe(creds.api_key().expose_secret()) {
            return Err(ClientError::InvalidConfig(
                "api key contains control characters".into(),
            ));
        }
        if config
            .called_reason
            .as_deref()
            .is_some_and(|r| !header_safe(r))
        {
            return Err(ClientError::InvalidConfig(
                "called_reason contains control characters".into(),
            ));
        }
        let http = HttpClient::new(config.retry, config.rate_limit, config.request_timeout)?;
        Ok(Self {
            config,
            creds,
            http,
            base_url,
            warnings: SeenWarnings::default(),
        })
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Absolute URL for an endpoint, percent-encoding each path segment.
    pub(crate) fn url(&self, segments: &[&str]) -> String {
        let mut url = self.base_url.clone();
        // `with_config` rejected cannot-be-a-base URLs, so this always applies.
        if let Ok(mut path) = url.path_segments_mut() {
            path.pop_if_empty().extend(segments);
        }
        url.into()
    }

    /// Auth plus `x-called-reason` (when configured) and the idempotency key (when given).
    pub(crate) fn headers(&self, idempotency_key: Option<&str>) -> Headers {
        let mut headers = vec![self.creds.auth_header()];
        if let Some(reason) = &self.config.called_reason {
            headers.push(("x-called-reason".to_owned(), reason.clone()));
        }
        if let Some(key) = idempotency_key {
            headers.push(("idempotency-key".to_owned(), key.to_owned()));
        }
        headers
    }
}

/// Valid as an HTTP header value: no control characters except tab.
fn header_safe(value: &str) -> bool {
    !value.chars().any(|c| c.is_control() && c != '\t')
}
