use std::time::Duration;

use sequence_rs_http::HttpError;
use sequence_rs_model::error::{ApiError, ApiErrorCode, ApiErrorEnvelope, ModelError};
use thiserror::Error;

pub type ClientResult<T> = Result<T, ClientError>;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ClientError {
    /// A `2xx` body didn't match the expected shape.
    #[error("json parse error: {0}")]
    ParseJson(#[from] serde_json::Error),

    #[error("url parse error: {0}")]
    ParseUrl(#[from] url::ParseError),

    /// Transport failure, or a non-2xx response without a Sequence error envelope.
    #[error("http error: {0}")]
    Http(Box<HttpError>),

    /// A request failed client-side validation; nothing was sent.
    #[error(transparent)]
    Model(#[from] ModelError),

    /// The API answered with a typed error envelope.
    #[error("api error: {0}")]
    Api(Box<ApiError>),

    /// The retry or polling budget ran out.
    #[error("timed out after {0:?}")]
    Timeout(Duration),

    #[error("missing credentials: set {0}")]
    MissingCredentials(&'static str),

    #[error("invalid config: {0}")]
    InvalidConfig(String),

    /// A parameter can't be sent as given (e.g. an `Unknown` enum filter).
    #[error("invalid parameter: {0}")]
    InvalidParameter(String),
}

impl ClientError {
    /// The typed API error, when the server sent one.
    pub fn api_error(&self) -> Option<&ApiError> {
        match self {
            ClientError::Api(e) => Some(e),
            _ => None,
        }
    }

    pub fn api_code(&self) -> Option<&ApiErrorCode> {
        self.api_error().map(|e| &e.code)
    }

    /// Sequence's request handle, for support tickets.
    pub fn request_id(&self) -> Option<&str> {
        self.api_error().and_then(|e| e.request_id.as_deref())
    }

    /// HTTP status of a failed response.
    pub fn status(&self) -> Option<u16> {
        match self {
            ClientError::Api(e) => Some(e.status),
            ClientError::Http(e) => match e.as_ref() {
                HttpError::Status { status, .. } => Some(status.as_u16()),
                _ => None,
            },
            _ => None,
        }
    }

    /// A `404`, whether or not it carried a typed code.
    pub fn is_not_found(&self) -> bool {
        self.status() == Some(404) || self.api_code().is_some_and(ApiErrorCode::is_not_found)
    }
}

impl From<HttpError> for ClientError {
    fn from(err: HttpError) -> Self {
        match err {
            // Lift the `{ error: { code, message }, requestId }` envelope to a
            // typed `Api` error; otherwise keep the raw `Http` error.
            HttpError::Status { status, body } => {
                match serde_json::from_str::<ApiErrorEnvelope>(&body) {
                    Ok(env) => {
                        ClientError::Api(Box::new(ApiError::from_envelope(status.as_u16(), env)))
                    }
                    Err(_) => ClientError::Http(Box::new(HttpError::Status { status, body })),
                }
            }
            HttpError::Timeout { after } => ClientError::Timeout(after),
            other => ClientError::Http(Box::new(other)),
        }
    }
}
