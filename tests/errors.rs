mod helpers;

use helpers::*;
use rstest::rstest;
use sequence_rs::model::error::ApiErrorCode;
use sequence_rs::prelude::*;
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[rstest]
#[case(400, "IDEMPOTENCY_KEY_MISMATCH", ApiErrorCode::IdempotencyKeyMismatch)]
#[case(401, "UNAUTHORIZED", ApiErrorCode::Unauthorized)]
#[case(403, "KYC_REQUIRED", ApiErrorCode::KycRequired)]
#[case(404, "ACCOUNT_NOT_FOUND", ApiErrorCode::AccountNotFound)]
#[case(409, "TRANSFER_IN_PROGRESS", ApiErrorCode::TransferInProgress)]
#[case(429, "RATE_LIMIT_EXCEEDED", ApiErrorCode::RateLimitExceeded)]
#[case(500, "UNEXPECTED_ERROR", ApiErrorCode::UnexpectedError)]
#[case(418, "SOMETHING_NEW", ApiErrorCode::Other("SOMETHING_NEW".into()))]
#[tokio::test]
async fn error_envelope_maps_to_typed_api_error(
    #[case] status: u16,
    #[case] code: &str,
    #[case] expected: ApiErrorCode,
) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/accounts"))
        .respond_with(ResponseTemplate::new(status).set_body_json(error_envelope(code, "boom")))
        .mount(&server)
        .await;

    let err = client(&server.uri())
        .accounts(&ListAccountsParams::default())
        .await
        .unwrap_err();
    let api = err.api_error().expect("typed api error");
    assert_eq!(api.code, expected);
    assert_eq!(api.code, code);
    assert_eq!(api.message, "boom");
    assert_eq!(api.status, status);
    assert_eq!(err.request_id(), Some("req-err"));
    assert_eq!(err.status(), Some(status));
}

#[tokio::test]
async fn route_not_found_carries_doc_links() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({
            "error": {
                "code": "ROUTE_NOT_FOUND", "message": "no route",
                "docs": "https://app.getsequence.io/api/platform/",
                "openapi": "https://app.getsequence.io/api/platform/v1/openapi"
            },
            "requestId": "req-404"
        })))
        .mount(&server)
        .await;

    let err = client(&server.uri())
        .accounts(&ListAccountsParams::default())
        .await
        .unwrap_err();
    assert!(err.is_not_found());
    let api = err.api_error().unwrap();
    assert!(api.docs.is_some() && api.openapi.is_some());
}

#[tokio::test]
async fn non_envelope_body_falls_back_to_http_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/accounts"))
        .respond_with(ResponseTemplate::new(502).set_body_string("<html>bad gateway</html>"))
        .mount(&server)
        .await;

    let err = client(&server.uri())
        .accounts(&ListAccountsParams::default())
        .await
        .unwrap_err();
    assert!(matches!(err, ClientError::Http(_)), "{err:?}");
    assert_eq!(err.status(), Some(502));
}

#[test]
fn invalid_config_is_an_error_not_a_panic() {
    let bad_reason = Config {
        called_reason: Some("line\nbreak".into()),
        ..Default::default()
    };
    assert!(matches!(
        Sequence::with_config(Credentials::new("k"), bad_reason),
        Err(ClientError::InvalidConfig(_))
    ));

    let bad_url = Config {
        api_base_url: "mailto:someone@example.com".into(),
        ..Default::default()
    };
    assert!(matches!(
        Sequence::with_config(Credentials::new("k"), bad_url),
        Err(ClientError::InvalidConfig(_))
    ));

    assert!(matches!(
        Sequence::new(Credentials::new("")),
        Err(ClientError::InvalidConfig(_))
    ));
}

#[test]
fn non_ascii_called_reason_is_accepted() {
    let cfg = Config {
        called_reason: Some("café sweep".into()),
        ..Default::default()
    };
    assert!(Sequence::with_config(Credentials::new("k"), cfg).is_ok());
}
