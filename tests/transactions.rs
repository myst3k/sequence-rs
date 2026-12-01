mod helpers;

use helpers::*;
use sequence_rs::model::external_transaction::ExternalTransactionStatusFilter;
use sequence_rs::model::financial_profile::FinancialProfileCategoryBucketKey;
use sequence_rs::model::transaction::{CardTransactionSubtype, CardType};
use sequence_rs::model::transfer::{TransferDirection, TransferStatus};
use sequence_rs::prelude::*;
use serde_json::json;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const CARD_TX: &str = "c1a2b3d4-0000-0000-0000-000000000010";
const EXT_TX: &str = "e5f6a7b8-0000-0000-0000-000000000020";

#[tokio::test]
async fn card_transactions_list_and_get() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/card-transactions"))
        .and(query_param("accountId", ACCOUNT_ID))
        .and(query_param("cardId", "card-9"))
        .and(query_param("from", "2026-06-01T00:00:00Z"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(
            json!([card_transaction("a")]),
            1,
            10,
            false,
        )))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/card-transactions/{CARD_TX}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(envelope(card_transaction(CARD_TX))))
        .expect(1)
        .mount(&server)
        .await;

    let client = client(&server.uri());
    let params = ListCardTransactionsParams {
        card_id: Some("card-9".into()),
        from: Some("2026-06-01T00:00:00Z".parse().unwrap()),
        ..Default::default()
    };
    let page = client
        .card_transactions(&ACCOUNT_ID.into(), &params)
        .await
        .unwrap();
    let t = &page.items[0];
    assert_eq!(t.card_type, CardType::DebitCard);
    assert_eq!(t.subtype, CardTransactionSubtype::Purchase);
    assert_eq!(t.direction, TransferDirection::MoneyOut);

    let one = client.card_transaction(&CARD_TX.into()).await.unwrap();
    assert_eq!(one.id, CARD_TX);
}

#[tokio::test]
async fn card_transactions_stream_paginates() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/card-transactions"))
        .and(query_param("page", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(
            json!([card_transaction("a"), card_transaction("b")]),
            1,
            2,
            true,
        )))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/card-transactions"))
        .and(query_param("page", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(
            json!([card_transaction("c")]),
            2,
            2,
            false,
        )))
        .expect(1)
        .mount(&server)
        .await;

    let account: AccountId = ACCOUNT_ID.into();
    let params = ListCardTransactionsParams {
        page_size: Some(2),
        ..Default::default()
    };
    let all: Vec<_> = client(&server.uri())
        .card_transactions_stream(&account, &params)
        .try_collect()
        .await
        .unwrap();
    assert_eq!(all.len(), 3);
}

#[tokio::test]
async fn external_transactions_list_window_and_get() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/external-transactions"))
        .and(query_param("direction", "MONEY_OUT"))
        .and(query_param("status", "PENDING"))
        .respond_with(ResponseTemplate::new(200).set_body_json(envelope(json!({
            "items": [external_transaction(EXT_TX)],
            "pagination": { "page": 1, "pageSize": 10, "hasNextPage": false },
            "window": { "from": "2026-03-03T00:00:00Z", "to": "2026-06-01T00:00:00Z", "truncated": true }
        }))))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/external-transactions/{EXT_TX}")))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(envelope(external_transaction(EXT_TX))),
        )
        .mount(&server)
        .await;

    let client = client(&server.uri());
    let params = ListExternalTransactionsParams {
        direction: Some(TransferDirection::MoneyOut),
        status: Some(ExternalTransactionStatusFilter::Pending),
        ..Default::default()
    };
    let ids = [AccountId::from("ext-1"), AccountId::from("ext-2")];
    let res = client.external_transactions(&ids, &params).await.unwrap();
    assert!(res.window.unwrap().truncated);
    assert_eq!(
        query_values(&server, 0, "accountIds").await,
        ["ext-1", "ext-2"]
    );
    let t = &res.items[0];
    assert_eq!(t.status, TransferStatus::Complete);
    assert_eq!(t.merchant_name.as_deref(), Some("Acme Corp"));
    assert_eq!(t.category, Some(FinancialProfileCategoryBucketKey::Other));

    let one = client.external_transaction(&EXT_TX.into()).await.unwrap();
    assert_eq!(one.id, EXT_TX);
}

#[tokio::test]
async fn external_transactions_require_an_account_id() {
    let server = MockServer::start().await;
    let err = client(&server.uri())
        .external_transactions(&[], &ListExternalTransactionsParams::default())
        .await
        .unwrap_err();
    assert!(matches!(err, ClientError::InvalidParameter(_)));
    assert_eq!(request_count(&server).await, 0);
}
