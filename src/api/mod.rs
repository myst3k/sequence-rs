//! One `impl Sequence` block per API resource, plus the shared request plumbing.

mod accounts;
mod audit_logs;
mod financial_profile;
mod rules;
mod transactions;
mod transfers;
#[cfg(feature = "webhooks")]
mod webhooks;

use std::fmt::Display;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use sequence_rs_http::{HttpRequest, Method, Query, RetryClass};
use sequence_rs_model::common::ApiResponse;

use crate::{ClientError, ClientResult, Sequence};

#[cfg(feature = "webhooks")]
pub use webhooks::WebhookResourceData;

/// The `idempotency-key` header's maximum length.
const MAX_IDEMPOTENCY_KEY_LEN: usize = 36;

impl Sequence {
    /// Send a request and return the raw `2xx` body.
    pub(crate) async fn execute(
        &self,
        method: Method,
        segments: &[&str],
        query: &Query,
        body: Option<&Value>,
        retry: RetryClass,
        idempotency_key: Option<&str>,
    ) -> ClientResult<String> {
        let url = self.url(segments);
        let headers = self.headers(idempotency_key);
        let request = HttpRequest {
            method,
            url: &url,
            headers: &headers,
            query,
            body,
            retry,
        };
        Ok(self.http.send(&request).await?.body)
    }

    /// `GET` and unwrap the `{ data, requestId, warnings }` envelope.
    pub(crate) async fn get<T: DeserializeOwned>(
        &self,
        segments: &[&str],
        query: &Query,
    ) -> ClientResult<T> {
        let body = self
            .execute(Method::GET, segments, query, None, RetryClass::Safe, None)
            .await?;
        unwrap_envelope(&body)
    }

    /// A write the server does not dedupe (`POST /accounts`, `POST /rules`,
    /// `PATCH /rules/{id}`). Sent without an idempotency key and never retried
    /// once it may have reached the server.
    pub(crate) async fn write_unsafe<T: DeserializeOwned>(
        &self,
        method: Method,
        segments: &[&str],
        payload: &impl Serialize,
    ) -> ClientResult<T> {
        let payload = serde_json::to_value(payload)?;
        let body = self
            .execute(
                method,
                segments,
                &Query::new(),
                Some(&payload),
                RetryClass::Unsafe,
                None,
            )
            .await?;
        unwrap_envelope(&body)
    }

    /// A write the server dedupes by idempotency key. With `None`, a one-off
    /// UUID v4 is generated so this call's own retries can't double-apply;
    /// separate calls still run independently.
    pub(crate) async fn write_keyed<T: DeserializeOwned>(
        &self,
        segments: &[&str],
        payload: &impl Serialize,
        idempotency_key: Option<&str>,
    ) -> ClientResult<T> {
        let generated;
        let key = match idempotency_key {
            Some(k) => {
                if k.is_empty() || k.len() > MAX_IDEMPOTENCY_KEY_LEN {
                    return Err(ClientError::InvalidParameter(format!(
                        "idempotency key must be 1 to {MAX_IDEMPOTENCY_KEY_LEN} characters"
                    )));
                }
                k
            }
            None => {
                generated = uuid::Uuid::new_v4().to_string();
                tracing::debug!(idempotency_key = %generated, "generated idempotency key");
                generated.as_str()
            }
        };
        let payload = serde_json::to_value(payload)?;
        let body = self
            .execute(
                Method::POST,
                segments,
                &Query::new(),
                Some(&payload),
                RetryClass::Keyed,
                Some(key),
            )
            .await?;
        unwrap_envelope(&body)
    }
}

/// Parse the success envelope, logging any `warnings` (e.g. `DEPRECATION`).
pub(crate) fn unwrap_envelope<T: DeserializeOwned>(body: &str) -> ClientResult<T> {
    let resp: ApiResponse<T> = serde_json::from_str(body)?;
    for warning in &resp.warnings {
        tracing::warn!(
            request_id = %resp.request_id,
            code = %warning.code,
            message = %warning.message,
            "sequence api warning"
        );
    }
    Ok(resp.data)
}

/// Builds an ordered query string, skipping `None`s.
#[derive(Debug, Default)]
pub(crate) struct QueryBuilder(Query);

impl QueryBuilder {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn push(mut self, key: &str, value: impl Display) -> Self {
        self.0.push((key.to_owned(), value.to_string()));
        self
    }

    pub(crate) fn opt(self, key: &str, value: Option<impl Display>) -> Self {
        match value {
            Some(v) => self.push(key, v),
            None => self,
        }
    }

    /// An enum filter, sent as its wire string. The forward-compat `Unknown`
    /// variant is rejected: the API would answer `400`.
    pub(crate) fn opt_enum(self, key: &str, value: Option<impl Serialize>) -> ClientResult<Self> {
        let Some(value) = value else {
            return Ok(self);
        };
        match serde_json::to_value(value)? {
            Value::String(s) if s == "UNKNOWN" => Err(ClientError::InvalidParameter(format!(
                "{key}: Unknown is a response-only value"
            ))),
            Value::String(s) => Ok(self.push(key, s)),
            other => Err(ClientError::InvalidParameter(format!(
                "{key}: expected a string enum, got {other}"
            ))),
        }
    }

    /// An exploded array: `key=a&key=b`. Errors when empty (the API requires one).
    pub(crate) fn many(mut self, key: &str, values: &[impl Display]) -> ClientResult<Self> {
        if values.is_empty() {
            return Err(ClientError::InvalidParameter(format!(
                "{key}: at least one value is required"
            )));
        }
        for v in values {
            self = self.push(key, v);
        }
        Ok(self)
    }

    pub(crate) fn page(self, page: Option<u32>, page_size: Option<u32>) -> Self {
        self.opt("page", page).opt("pageSize", page_size)
    }

    pub(crate) fn build(self) -> Query {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sequence_rs_model::account::AccountType;
    use sequence_rs_model::transfer::TransferDirection;

    #[test]
    fn query_builder_orders_and_skips_none() {
        let q = QueryBuilder::new()
            .opt("a", Some(1))
            .opt("b", None::<u32>)
            .opt_enum("type", Some(AccountType::Pod))
            .unwrap()
            .page(Some(2), None)
            .build();
        assert_eq!(
            q,
            vec![
                ("a".to_owned(), "1".to_owned()),
                ("type".to_owned(), "POD".to_owned()),
                ("page".to_owned(), "2".to_owned()),
            ]
        );
    }

    #[test]
    fn unknown_filter_is_rejected() {
        let err = QueryBuilder::new()
            .opt_enum("direction", Some(TransferDirection::Unknown))
            .unwrap_err();
        assert!(matches!(err, ClientError::InvalidParameter(_)));
    }

    #[test]
    fn empty_exploded_array_is_rejected() {
        let ids: [&str; 0] = [];
        assert!(QueryBuilder::new().many("accountIds", &ids).is_err());
    }

    #[test]
    fn envelope_with_warnings_parses() {
        let body = r#"{"data": 5, "requestId": "r", "warnings": [{"code": "DEPRECATION", "message": "m"}]}"#;
        assert_eq!(unwrap_envelope::<i32>(body).unwrap(), 5);
    }
}
