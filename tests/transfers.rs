mod helpers;

use helpers::*;
use sequence_rs::model::common::{ExecutionMode, HoldReason, RuleExecutionListMode};
use sequence_rs::model::transfer::{
    CreateTransferRequest, TransferDirection, TransferOrigin, TransferOriginFilter, TransferStatus,
};
use sequence_rs::prelude::*;
use serde_json::json;
use wiremock::matchers::{body_json, header_exists, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn list_transfers_explodes_account_ids() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/transfers"))
        .and(query_param("direction", "MONEY_OUT"))
        .and(query_param("origin", "EXTERNAL_PULL"))
        .and(query_param("executionMode", "SIMULATION"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(
            json!([transfer(TRANSFER_ID, "COMPLETE")]),
            1,
            10,
            false,
        )))
        .expect(1)
        .mount(&server)
        .await;

    let params = ListTransfersParams {
        direction: Some(TransferDirection::MoneyOut),
        origin: Some(TransferOriginFilter::ExternalPull),
        execution_mode: Some(RuleExecutionListMode::Simulation),
        ..Default::default()
    };
    let ids = [AccountId::from("a1"), AccountId::from("a2")];
    let res = client(&server.uri())
        .transfers(&ids, &params)
        .await
        .unwrap();
    assert_eq!(res.items.len(), 1);
    assert_eq!(query_values(&server, 0, "accountIds").await, ["a1", "a2"]);
}

#[tokio::test]
async fn list_transfers_requires_an_account_id() {
    let server = MockServer::start().await;
    let err = client(&server.uri())
        .transfers(&[], &ListTransfersParams::default())
        .await
        .unwrap_err();
    assert!(matches!(err, ClientError::InvalidParameter(_)), "{err:?}");
    assert_eq!(request_count(&server).await, 0);
}

#[tokio::test]
async fn transfers_stream_paginates() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/transfers"))
        .and(query_param("page", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(
            json!([transfer("t1", "COMPLETE")]),
            1,
            10,
            true,
        )))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/transfers"))
        .and(query_param("page", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(
            json!([transfer("t2", "COMPLETE")]),
            2,
            10,
            false,
        )))
        .mount(&server)
        .await;

    let ids = [AccountId::from(ACCOUNT_ID)];
    let params = ListTransfersParams::default();
    let all: Vec<_> = client(&server.uri())
        .transfers_stream(&ids, &params)
        .try_collect()
        .await
        .unwrap();
    assert_eq!(all.len(), 2);
}

#[tokio::test]
async fn get_transfer_parses_hold_and_approval_fields() {
    let server = MockServer::start().await;
    let mut body = transfer(TRANSFER_ID, "ON_HOLD");
    body["holdReason"] = json!("APPROVAL");
    body["executionMode"] = json!("SIMULATION");
    body["description"] = json!("Rent");
    body["addenda"] = json!("INV 4471");
    body["reasonForApproval"] = json!("Vendor invoice #4471");
    body["approvalUrl"] = json!("https://app.getsequence.io/?approvalTransferId=x");
    Mock::given(method("GET"))
        .and(path(format!("/transfers/{TRANSFER_ID}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(envelope(body)))
        .mount(&server)
        .await;

    let t = client(&server.uri())
        .transfer(&TRANSFER_ID.into())
        .await
        .unwrap();
    assert_eq!(t.status, TransferStatus::OnHold);
    assert!(t.status.is_on_hold() && !t.status.is_terminal());
    assert_eq!(t.hold_reason, Some(HoldReason::Approval));
    assert_eq!(t.execution_mode, ExecutionMode::Simulation);
    assert_eq!(t.addenda.as_deref(), Some("INV 4471"));
    assert!(t.approval_url.is_some());
}

#[tokio::test]
async fn unknown_status_and_origin_degrade_to_unknown() {
    let server = MockServer::start().await;
    let mut body = transfer(TRANSFER_ID, "SOME_FUTURE_STATUS");
    body["origin"] = json!("SOME_FUTURE_ORIGIN");
    Mock::given(method("GET"))
        .and(path(format!("/transfers/{TRANSFER_ID}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(envelope(body)))
        .mount(&server)
        .await;

    let t = client(&server.uri())
        .transfer(&TRANSFER_ID.into())
        .await
        .unwrap();
    assert_eq!(t.status, TransferStatus::Unknown);
    assert_eq!(t.origin, TransferOrigin::Unknown);
}

#[tokio::test]
async fn create_transfer_sends_simulation_and_approval_fields() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/transfers"))
        .and(header_exists("idempotency-key"))
        .and(body_json(json!({
            "sourceAccountId": "a", "destinationAccountId": "b", "amountInCents": 50000,
            "simulation": true, "simulatedSourceBalance": 1000000,
            "reasonForApproval": "payroll sizing"
        })))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(envelope(transfer(TRANSFER_ID, "COMPLETE"))),
        )
        .expect(1)
        .mount(&server)
        .await;

    let mut req = CreateTransferRequest::new("a", "b", 50000);
    req.simulation = Some(true);
    req.simulated_source_balance = Some(1_000_000);
    req.reason_for_approval = Some("payroll sizing".into());
    client(&server.uri())
        .create_transfer(&req, None)
        .await
        .unwrap();
}

#[tokio::test]
async fn create_transfer_validation_blocks_the_request() {
    let server = MockServer::start().await;
    let client = client(&server.uri());

    let below_minimum = CreateTransferRequest::new("a", "b", 99);
    let mut balance_without_simulation = CreateTransferRequest::new("a", "b", 500);
    balance_without_simulation.simulated_source_balance = Some(100);
    let mut bad_description = CreateTransferRequest::new("a", "b", 500);
    bad_description.description = Some("Rent-May".into());

    for req in [below_minimum, balance_without_simulation, bad_description] {
        let err = client.create_transfer(&req, None).await.unwrap_err();
        assert!(matches!(err, ClientError::Model(_)), "{err:?}");
    }
    assert_eq!(request_count(&server).await, 0);
}

#[tokio::test]
async fn idempotency_key_over_36_chars_is_rejected() {
    let server = MockServer::start().await;
    let key = "k".repeat(37);
    let err = client(&server.uri())
        .create_transfer(&CreateTransferRequest::new("a", "b", 500), Some(&key))
        .await
        .unwrap_err();
    assert!(matches!(err, ClientError::InvalidParameter(_)), "{err:?}");
    assert_eq!(request_count(&server).await, 0);
}

#[tokio::test]
async fn generated_idempotency_key_is_a_uuid_v4() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/transfers"))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(envelope(transfer(TRANSFER_ID, "PROCESSING"))),
        )
        .mount(&server)
        .await;

    client(&server.uri())
        .create_transfer(&CreateTransferRequest::new("a", "b", 500), None)
        .await
        .unwrap();
    let reqs = server.received_requests().await.unwrap();
    let key = reqs[0].headers["idempotency-key"].to_str().unwrap();
    assert_eq!(key.len(), 36);
    assert_eq!(key.as_bytes()[14], b'4', "version nibble of {key}");
}
