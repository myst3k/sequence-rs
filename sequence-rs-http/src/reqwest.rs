use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderName, HeaderValue, RETRY_AFTER};
use reqwest::{RequestBuilder, StatusCode};

use super::retry::Throttle;
use super::{Headers, HttpRequest, HttpResponse, RateLimit, RetryClass, RetryPolicy};

/// Per-attempt timeout when none is configured.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(thiserror::Error, Debug)]
#[non_exhaustive]
pub enum HttpError {
    #[error("request: {0}")]
    Client(#[from] reqwest::Error),

    /// Non-2xx response. `body` is the raw payload, for Sequence a JSON error
    /// envelope (`sequence-rs-model::error::ApiErrorEnvelope`).
    #[error("status {status}: {body}")]
    Status { status: StatusCode, body: String },

    /// The retry budget (`RetryPolicy::max_elapsed_time`) elapsed; the in-flight
    /// request was cancelled.
    #[error("timed out after {after:?}")]
    Timeout { after: Duration },

    /// A header name or value isn't valid HTTP (e.g. a newline in `x-called-reason`).
    #[error("invalid header: {name}")]
    InvalidHeader { name: String },
}

/// `reqwest` client with retries and an optional client-side rate limit. Cheap
/// to clone; clones share the connection pool and the rate-limit bucket.
#[derive(Debug, Clone)]
pub struct HttpClient {
    client: reqwest::Client,
    retry: RetryPolicy,
    throttle: Option<Arc<Throttle>>,
}

impl HttpClient {
    /// `rate_limit: None` disables proactive throttling. `request_timeout`
    /// bounds each attempt; `retry.max_elapsed_time` bounds the whole call.
    pub fn new(
        retry: RetryPolicy,
        rate_limit: Option<RateLimit>,
        request_timeout: Duration,
    ) -> Result<Self, HttpError> {
        let client = reqwest::ClientBuilder::new()
            .timeout(request_timeout)
            .user_agent(concat!("sequence-rs/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            client,
            retry,
            throttle: rate_limit.map(|rl| Arc::new(Throttle::new(rl.requests_per_minute))),
        })
    }

    /// Whether `err` is worth another attempt for a request of class `class`.
    fn is_retryable(class: RetryClass, err: &HttpError) -> bool {
        match err {
            HttpError::Client(e) => match class {
                RetryClass::Safe | RetryClass::Keyed => e.is_timeout() || e.is_connect(),
                // A connect error means no bytes reached the server. A timeout
                // after sending may have been processed.
                RetryClass::Unsafe => e.is_connect() && !e.is_timeout(),
            },
            HttpError::Status { status, .. } => match status.as_u16() {
                // Rejected by the rate limiter before any processing.
                429 => true,
                500 | 502..=504 => class != RetryClass::Unsafe,
                // Only `*_IN_PROGRESS` on keyed endpoints: same key still running.
                409 => class == RetryClass::Keyed,
                _ => false,
            },
            HttpError::Timeout { .. } | HttpError::InvalidHeader { .. } => false,
        }
    }

    /// Send `req`, retrying per its [`RetryClass`] and the client's policy.
    pub async fn send(&self, req: &HttpRequest<'_>) -> Result<HttpResponse, HttpError> {
        let headers = header_map(req.headers)?;
        let run = async {
            let mut attempt: u32 = 1;
            loop {
                // Proactive throttle gate (also paces retries).
                if let Some(throttle) = &self.throttle {
                    throttle.acquire().await;
                }

                let (result, retry_after) = self.send_once(req, headers.clone()).await;
                match result {
                    Ok(resp) => return Ok(resp),
                    Err(err)
                        if attempt < self.retry.max_attempts
                            && Self::is_retryable(req.retry, &err) =>
                    {
                        let delay = self.retry.backoff(attempt, retry_after);
                        tracing::debug!(
                            method = %req.method, url = req.url, attempt, ?delay, retry_after,
                            error = %err,
                            "retrying request after transient failure"
                        );
                        tokio::time::sleep(delay).await;
                        attempt += 1;
                    }
                    Err(err) => return Err(err),
                }
            }
        };

        // `max_elapsed_time` is a hard deadline over the whole operation
        // (attempts, backoffs, throttle waits): on expiry the in-flight request
        // is cancelled and a `Timeout` returned.
        match self.retry.max_elapsed_time {
            Some(budget) => tokio::time::timeout(budget, run)
                .await
                .unwrap_or(Err(HttpError::Timeout { after: budget })),
            None => run.await,
        }
    }

    /// One attempt. Returns the result plus any `Retry-After` (seconds) so the
    /// caller can honour it on a `429`.
    async fn send_once(
        &self,
        req: &HttpRequest<'_>,
        headers: HeaderMap,
    ) -> (Result<HttpResponse, HttpError>, Option<u64>) {
        let mut builder: RequestBuilder = self
            .client
            .request(req.method.clone(), req.url)
            .headers(headers);
        if !req.query.is_empty() {
            builder = builder.query(req.query);
        }
        if let Some(body) = req.body {
            builder = builder.json(body);
        }

        let response = match builder.send().await {
            Ok(resp) => resp,
            Err(e) => return (Err(HttpError::Client(e)), None),
        };

        let status = response.status();
        let retry_after = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok());

        let body = match response.text().await {
            Ok(b) => b,
            Err(e) => return (Err(HttpError::Client(e)), retry_after),
        };

        tracing::debug!(method = %req.method, url = req.url, status = status.as_u16(), "request completed");

        if status.is_success() {
            (Ok(HttpResponse { status, body }), retry_after)
        } else {
            (Err(HttpError::Status { status, body }), retry_after)
        }
    }
}

/// Build a `HeaderMap`, rejecting invalid names/values instead of panicking.
/// `Authorization` is marked sensitive so it never shows up in debug output.
fn header_map(headers: &Headers) -> Result<HeaderMap, HttpError> {
    let mut map = HeaderMap::with_capacity(headers.len());
    for (name, value) in headers {
        let invalid = || HttpError::InvalidHeader { name: name.clone() };
        let header_name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| invalid())?;
        let mut header_value = HeaderValue::from_str(value).map_err(|_| invalid())?;
        if header_name == AUTHORIZATION {
            header_value.set_sensitive(true);
        }
        map.append(header_name, header_value);
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(code: u16) -> HttpError {
        HttpError::Status {
            status: StatusCode::from_u16(code).unwrap(),
            body: String::new(),
        }
    }

    #[test]
    fn retry_matrix_by_class() {
        use RetryClass::{Keyed, Safe, Unsafe};
        let cases = [
            (429, [true, true, true]),
            (500, [true, true, false]),
            (502, [true, true, false]),
            (503, [true, true, false]),
            (504, [true, true, false]),
            (409, [false, true, false]),
            (400, [false, false, false]),
            (404, [false, false, false]),
        ];
        for (code, expect) in cases {
            for (class, want) in [Safe, Keyed, Unsafe].into_iter().zip(expect) {
                assert_eq!(
                    HttpClient::is_retryable(class, &status(code)),
                    want,
                    "{code} {class:?}"
                );
            }
        }
    }

    #[test]
    fn control_char_in_header_is_an_error_not_a_panic() {
        let headers = vec![("x-called-reason".to_owned(), "line\nbreak".to_owned())];
        assert!(matches!(
            header_map(&headers),
            Err(HttpError::InvalidHeader { .. })
        ));
    }

    #[test]
    fn authorization_is_sensitive() {
        let headers = vec![("Authorization".to_owned(), "Bearer k".to_owned())];
        let map = header_map(&headers).unwrap();
        assert!(map[AUTHORIZATION].is_sensitive());
    }
}
