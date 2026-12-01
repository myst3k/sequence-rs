//! Retry behaviour per endpoint class: reads and keyed writes retry transient
//! failures; writes the server can't dedupe only retry when the request
//! provably never ran.

// clippy's allow-*-in-tests covers #[test] fns, not the shared helpers here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod helpers;

use std::time::{Duration, Instant};

use helpers::*;
use sequence_rs::model::account::{CreateAccountRequest, CreateAccountType};
use sequence_rs::model::rule::{TriggerRuleRequest, UpdateRuleRequest};
use sequence_rs::model::transfer::CreateTransferRequest;
use sequence_rs::prelude::*;
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Fail with `status` `fails` times, then answer `success`.
async fn flaky(
    server: &MockServer,
    verb: &str,
    route: &str,
    status: u16,
    fails: u64,
    success: ResponseTemplate,
) {
    Mock::given(method(verb))
        .and(path(route))
        .respond_with(ResponseTemplate::new(status).set_body_json(error_envelope("X", "transient")))
        .up_to_n_times(fails)
        .with_priority(1)
        .mount(server)
        .await;
    Mock::given(method(verb))
        .and(path(route))
        .respond_with(success)
        .with_priority(2)
        .mount(server)
        .await;
}

fn ok_accounts() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(page(json!([]), 1, 10, false))
}

fn ok_transfer() -> ResponseTemplate {
    ResponseTemplate::new(201).set_body_json(envelope(transfer(TRANSFER_ID, "PROCESSING")))
}

async fn idempotency_keys(server: &MockServer) -> Vec<String> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| r.headers["idempotency-key"].to_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn reads_retry_429_and_5xx() {
    for status in [429, 500, 503] {
        let server = MockServer::start().await;
        flaky(&server, "GET", "/accounts", status, 2, ok_accounts()).await;
        client_with(&server.uri(), fast_retry(3), None)
            .accounts(&ListAccountsParams::default())
            .await
            .unwrap();
        assert_eq!(request_count(&server).await, 3, "status {status}");
    }
}

#[tokio::test]
async fn keyed_writes_retry_5xx_and_409_with_the_same_key() {
    for status in [500, 409] {
        let server = MockServer::start().await;
        flaky(&server, "POST", "/transfers", status, 2, ok_transfer()).await;
        client_with(&server.uri(), fast_retry(3), None)
            .create_transfer(
                &CreateTransferRequest::new("a", "b", 500),
                Some("stable-key"),
            )
            .await
            .unwrap();
        assert_eq!(
            idempotency_keys(&server).await,
            ["stable-key"; 3],
            "status {status}"
        );
    }
}

#[tokio::test]
async fn trigger_rule_generated_key_is_stable_across_retries() {
    let server = MockServer::start().await;
    let route = format!("/rules/{RULE_ID}/trigger");
    flaky(
        &server,
        "POST",
        &route,
        503,
        2,
        ResponseTemplate::new(202).set_body_json(envelope(json!({ "executionId": EXECUTION_ID }))),
    )
    .await;
    client_with(&server.uri(), fast_retry(3), None)
        .trigger_rule(&RULE_ID.into(), &TriggerRuleRequest::default(), None)
        .await
        .unwrap();
    let keys = idempotency_keys(&server).await;
    assert_eq!(keys.len(), 3);
    assert!(keys.iter().all(|k| k == &keys[0]), "{keys:?}");
}

#[tokio::test]
async fn unsafe_writes_do_not_retry_5xx() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/accounts"))
        .respond_with(
            ResponseTemplate::new(500).set_body_json(error_envelope("UNEXPECTED_ERROR", "boom")),
        )
        .mount(&server)
        .await;
    Mock::given(method("PATCH"))
        .respond_with(
            ResponseTemplate::new(503).set_body_json(error_envelope("UNEXPECTED_ERROR", "boom")),
        )
        .mount(&server)
        .await;

    let client = client_with(&server.uri(), fast_retry(5), None);
    let req = CreateAccountRequest::new(CreateAccountType::Pod, "Taxes");
    assert!(client.create_account(&req).await.is_err());
    assert_eq!(
        request_count(&server).await,
        1,
        "POST /accounts must not be retried"
    );

    let patch = UpdateRuleRequest::default();
    assert!(client.update_rule(&RULE_ID.into(), &patch).await.is_err());
    assert_eq!(
        request_count(&server).await,
        2,
        "PATCH /rules must not be retried"
    );
}

#[tokio::test]
async fn unsafe_writes_do_not_retry_timeouts() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/accounts"))
        .respond_with(
            ResponseTemplate::new(201)
                .set_body_json(envelope(account(ACCOUNT_ID)))
                .set_delay(Duration::from_millis(500)),
        )
        .mount(&server)
        .await;

    let mut cfg = config(&server.uri(), fast_retry(5), None);
    cfg.request_timeout = Duration::from_millis(50);
    let client = Sequence::with_config(Credentials::new(TEST_KEY), cfg).unwrap();
    let req = CreateAccountRequest::new(CreateAccountType::Pod, "Taxes");
    assert!(client.create_account(&req).await.is_err());
    assert_eq!(request_count(&server).await, 1);
}

#[tokio::test]
async fn unsafe_writes_retry_429() {
    let server = MockServer::start().await;
    flaky(
        &server,
        "POST",
        "/accounts",
        429,
        1,
        ResponseTemplate::new(201).set_body_json(envelope(account(ACCOUNT_ID))),
    )
    .await;
    client_with(&server.uri(), fast_retry(3), None)
        .create_account(&CreateAccountRequest::new(CreateAccountType::Pod, "Taxes"))
        .await
        .unwrap();
    assert_eq!(request_count(&server).await, 2);
}

#[tokio::test]
async fn reads_do_not_retry_409_or_4xx() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(409).set_body_json(error_envelope("X", "conflict")))
        .mount(&server)
        .await;
    let err = client_with(&server.uri(), fast_retry(3), None)
        .accounts(&ListAccountsParams::default())
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(409));
    assert_eq!(request_count(&server).await, 1);
}

#[tokio::test]
async fn no_retries_makes_a_single_attempt() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(429).set_body_json(error_envelope("RATE_LIMIT_EXCEEDED", "slow")),
        )
        .mount(&server)
        .await;

    let cfg = config(&server.uri(), RetryPolicy::default(), None).no_retries();
    let err = Sequence::with_config(Credentials::new(TEST_KEY), cfg)
        .unwrap()
        .accounts(&ListAccountsParams::default())
        .await
        .unwrap_err();
    assert_eq!(
        err.api_code().map(|c| c.as_str()),
        Some("RATE_LIMIT_EXCEEDED")
    );
    assert_eq!(request_count(&server).await, 1);
}

#[tokio::test]
async fn retry_budget_is_a_hard_deadline() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(429).set_body_json(error_envelope("RATE_LIMIT_EXCEEDED", "slow")),
        )
        .mount(&server)
        .await;

    let policy = RetryPolicy {
        max_attempts: 100,
        initial_backoff: Duration::from_millis(40),
        max_backoff: Duration::from_secs(1),
        multiplier: 2.0,
        respect_retry_after: false,
        jitter: false,
        max_elapsed_time: Some(Duration::from_millis(120)),
    };
    let err = client_with(&server.uri(), policy, None)
        .accounts(&ListAccountsParams::default())
        .await
        .unwrap_err();
    assert!(matches!(err, ClientError::Timeout(_)), "{err:?}");
    assert!(request_count(&server).await < 10);
}

#[tokio::test]
async fn rate_limit_allows_burst_under_capacity() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ok_accounts())
        .mount(&server)
        .await;

    let client = client_with(
        &server.uri(),
        RetryPolicy::none(),
        Some(RateLimit {
            requests_per_minute: 60,
        }),
    );
    let start = Instant::now();
    for _ in 0..5 {
        client
            .accounts(&ListAccountsParams::default())
            .await
            .unwrap();
    }
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "{:?}",
        start.elapsed()
    );
}
