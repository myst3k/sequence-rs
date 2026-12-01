// clippy's allow-*-in-tests covers #[test] fns, not the shared helpers here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod helpers;

use std::time::Duration;

use helpers::*;
use sequence_rs::model::rule::RuleExecutionStatus;
use sequence_rs::model::transfer::TransferStatus;
use sequence_rs::prelude::*;
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn fast() -> PollOptions {
    PollOptions {
        initial_interval: Duration::from_millis(1),
        max_interval: Duration::from_millis(5),
        timeout: Some(Duration::from_secs(5)),
        not_found_grace: Duration::from_secs(5),
        ..Default::default()
    }
}

/// Answer `responses` in order, repeating the last one.
async fn sequence_of(server: &MockServer, route: &str, responses: Vec<ResponseTemplate>) {
    let last = responses.len() - 1;
    for (i, resp) in responses.into_iter().enumerate() {
        let mock = Mock::given(method("GET"))
            .and(path(route))
            .respond_with(resp);
        let mock = if i == last {
            mock
        } else {
            mock.up_to_n_times(1)
        };
        mock.with_priority(u8::try_from(i + 1).unwrap())
            .mount(server)
            .await;
    }
}

#[tokio::test]
async fn transfer_poll_tolerates_early_404_then_waits_for_terminal() {
    let server = MockServer::start().await;
    let route = format!("/transfers/{TRANSFER_ID}");
    sequence_of(
        &server,
        &route,
        vec![
            ResponseTemplate::new(404)
                .set_body_json(error_envelope("TRANSFER_NOT_FOUND", "not yet")),
            ResponseTemplate::new(200).set_body_json(envelope(transfer(TRANSFER_ID, "PROCESSING"))),
            ResponseTemplate::new(200).set_body_json(envelope(transfer(TRANSFER_ID, "COMPLETE"))),
        ],
    )
    .await;

    let t = client(&server.uri())
        .wait_for_transfer(&TRANSFER_ID.into(), &fast())
        .await
        .unwrap();
    assert_eq!(t.status, TransferStatus::Complete);
    assert_eq!(request_count(&server).await, 3);
}

#[tokio::test]
async fn transfer_poll_gives_up_on_404_after_grace() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(404).set_body_json(error_envelope("TRANSFER_NOT_FOUND", "gone")),
        )
        .mount(&server)
        .await;

    let opts = PollOptions {
        not_found_grace: Duration::ZERO,
        ..fast()
    };
    let err = client(&server.uri())
        .wait_for_transfer(&TRANSFER_ID.into(), &opts)
        .await
        .unwrap_err();
    assert!(err.is_not_found());
}

#[tokio::test]
async fn execution_poll_returns_early_when_on_hold() {
    let server = MockServer::start().await;
    let route = format!("/rules/{RULE_ID}/executions/{EXECUTION_ID}");
    let mut held = execution(EXECUTION_ID, "ON_HOLD");
    held["holdReason"] = json!("APPROVAL");
    sequence_of(
        &server,
        &route,
        vec![
            ResponseTemplate::new(200)
                .set_body_json(envelope(execution(EXECUTION_ID, "IN_PROGRESS"))),
            ResponseTemplate::new(200).set_body_json(envelope(held)),
        ],
    )
    .await;

    let e = client(&server.uri())
        .wait_for_rule_execution(&RULE_ID.into(), &EXECUTION_ID.into(), &fast())
        .await
        .unwrap();
    assert_eq!(e.summary.status, RuleExecutionStatus::OnHold);
}

#[tokio::test]
async fn poll_times_out() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(envelope(transfer(TRANSFER_ID, "PROCESSING"))),
        )
        .mount(&server)
        .await;

    let opts = PollOptions {
        timeout: Some(Duration::from_millis(50)),
        ..fast()
    };
    let err = client(&server.uri())
        .wait_for_transfer(&TRANSFER_ID.into(), &opts)
        .await
        .unwrap_err();
    assert!(matches!(err, ClientError::Timeout(_)), "{err:?}");
}
