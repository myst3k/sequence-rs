#![cfg(feature = "webhooks")]
// clippy's allow-*-in-tests covers #[test] fns, not the shared helpers here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod helpers;

use helpers::*;
use sequence_rs::WebhookResourceData;
use sequence_rs::jiff::Timestamp;
use sequence_rs::webhook::{self, WebhookEventType};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SECRET: &[u8] = b"whsec_integration";

fn delivery(event_type: &str, resource_type: &str, id: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "id": "b3f1c2a4-0000-0000-0000-000000000000",
        "type": event_type,
        "resource": { "type": resource_type, "id": id },
        "created_at": "2024-04-23T09:15:04Z"
    }))
    .unwrap()
}

#[tokio::test]
async fn verified_event_fetches_its_resource() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/transfers/{TRANSFER_ID}")))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(envelope(transfer(TRANSFER_ID, "COMPLETE"))),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/card-transactions/c1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(envelope(card_transaction("c1"))))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/external-transactions/e1"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(envelope(external_transaction("e1"))),
        )
        .mount(&server)
        .await;

    let client = client(&server.uri());
    let cases = [
        ("transfer.changed", "transfer", TRANSFER_ID),
        ("card_transaction.changed", "card_transaction", "c1"),
        ("external_transaction.changed", "external_transaction", "e1"),
    ];
    for (event_type, resource_type, id) in cases {
        let body = delivery(event_type, resource_type, id);
        let header = webhook::sign(SECRET, Timestamp::now(), &body);
        let event = webhook::construct_event(SECRET, &header, &body).unwrap();
        let data = client.fetch_webhook_resource(&event).await.unwrap();
        let matched = match (event.event_type, data) {
            (WebhookEventType::TransferChanged, WebhookResourceData::Transfer(t)) => t.id == id,
            (WebhookEventType::CardTransactionChanged, WebhookResourceData::CardTransaction(t)) => {
                t.id == id
            }
            (
                WebhookEventType::ExternalTransactionChanged,
                WebhookResourceData::ExternalTransaction(t),
            ) => t.id == id,
            _ => false,
        };
        assert!(matched, "{event_type}");
    }
}

#[test]
fn forged_delivery_is_rejected() {
    let body = delivery("transfer.changed", "transfer", TRANSFER_ID);
    let header = webhook::sign(b"someone-else", Timestamp::now(), &body);
    assert!(matches!(
        webhook::construct_event(SECRET, &header, &body),
        Err(webhook::WebhookError::SignatureMismatch)
    ));
}
