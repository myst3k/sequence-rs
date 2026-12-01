mod helpers;

use helpers::*;
use sequence_rs::jiff::Timestamp;
use sequence_rs::jiff::civil::date;
use sequence_rs::model::account::{
    AccountState, AccountType, BeneficiaryType, CreateAccountRequest, CreateAccountType,
    DateAttribution,
};
use sequence_rs::model::common::RuleExecutionListMode;
use sequence_rs::model::transfer::TransferStatusFilter;
use sequence_rs::prelude::*;
use serde_json::json;
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn list_accounts_parses_summaries() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/accounts"))
        .and(header("authorization", "Bearer seq_test_key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(
            json!([account_summary(ACCOUNT_ID)]),
            1,
            10,
            false,
        )))
        .expect(1)
        .mount(&server)
        .await;

    let page = client(&server.uri())
        .accounts(&ListAccountsParams::default())
        .await
        .unwrap();
    let a = &page.items[0];
    assert_eq!(a.id, ACCOUNT_ID);
    assert_eq!(a.account_type, AccountType::Pod);
    assert_eq!(a.can_be_destination, Some(true));
    assert!(!a.one_time_recipient);
    assert_eq!(
        a.created_at,
        "2024-02-01T09:00:00Z".parse::<Timestamp>().unwrap()
    );
}

#[tokio::test]
async fn list_accounts_sends_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/accounts"))
        .and(query_param("type", "POD"))
        .and(query_param("state", "ALL"))
        .and(query_param("pageSize", "50"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(json!([]), 1, 50, false)))
        .expect(1)
        .mount(&server)
        .await;

    let params = ListAccountsParams {
        account_type: Some(AccountType::Pod),
        state: Some(AccountState::All),
        page_size: Some(50),
        ..Default::default()
    };
    client(&server.uri()).accounts(&params).await.unwrap();
}

#[tokio::test]
async fn get_account_returns_full_shape_with_linked_account() {
    let server = MockServer::start().await;
    let mut body = account(ACCOUNT_ID);
    body["linkedAccount"] = account("aaaa1111-0000-0000-0000-000000000000");
    body["linkedAccount"]["type"] = json!("EXTERNAL_ACCOUNT");
    body["linkedAccount"]["externalAccountType"] = json!("LIABILITY");
    Mock::given(method("GET"))
        .and(path(format!("/accounts/{ACCOUNT_ID}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(envelope(body)))
        .mount(&server)
        .await;

    let account = client(&server.uri())
        .account(&ACCOUNT_ID.into())
        .await
        .unwrap();
    assert_eq!(account.summary.name, "Emergency Fund");
    assert_eq!(account.savings_target_in_cents, Some(500000));
    let balance = account.balance.unwrap();
    assert_eq!(balance.hold_in_cents, Some(10000));
    assert_eq!(balance.last_statement_date, Some(date(2024, 3, 1)));
    let linked = account.summary.linked_account.unwrap();
    assert_eq!(linked.account_type, AccountType::ExternalAccount);
    assert_eq!(linked.balance.unwrap().balance_in_cents, Some(250000));
}

#[tokio::test]
async fn path_segments_are_percent_encoded() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(envelope(account("x"))))
        .mount(&server)
        .await;

    let _ = client(&server.uri()).account(&"a b/c".into()).await;
    let req = &server.received_requests().await.unwrap()[0];
    assert_eq!(req.url.path(), "/accounts/a%20b%2Fc");
}

#[tokio::test]
async fn called_reason_header_is_sent() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/accounts"))
        .and(header("x-called-reason", "test/agent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(json!([]), 1, 10, false)))
        .expect(1)
        .mount(&server)
        .await;

    let mut cfg = config(&server.uri(), RetryPolicy::none(), None);
    cfg.called_reason = Some("test/agent".into());
    let client = Sequence::with_config(Credentials::new(TEST_KEY), cfg).unwrap();
    client
        .accounts(&ListAccountsParams::default())
        .await
        .unwrap();
}

#[tokio::test]
async fn balance_history_sends_window_and_parses_snapshots() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/accounts/{ACCOUNT_ID}/history")))
        .and(query_param("from", "2026-05-01T00:00:00Z"))
        .and(query_param("to", "2026-05-03T00:00:00Z"))
        .respond_with(ResponseTemplate::new(200).set_body_json(envelope(json!({
            "balances": [
                { "date": "2026-05-01", "dateAttribution": "BANK_DATE", "balance": balance(), "error": null },
                { "date": "2026-05-02", "dateAttribution": "BANK_DATE", "balance": null,
                  "error": { "code": "BALANCE_SNAPSHOT_MISSING", "message": "No snapshot recorded" } }
            ]
        }))))
        .expect(1)
        .mount(&server)
        .await;

    let params = BalanceHistoryParams {
        from: Some("2026-05-01T00:00:00Z".parse().unwrap()),
        to: Some("2026-05-03T00:00:00Z".parse().unwrap()),
    };
    let history = client(&server.uri())
        .account_balance_history(&ACCOUNT_ID.into(), &params)
        .await
        .unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].date, date(2026, 5, 1));
    assert_eq!(history[0].date_attribution, DateAttribution::BankDate);
    assert!(history[1].balance.is_none());
    assert!(history[1].error.is_some());
}

#[tokio::test]
async fn create_account_posts_body_without_idempotency_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/accounts"))
        .and(body_json(json!({
            "type": "POD", "name": "Taxes", "icon": "🧾", "savingsTargetInCents": 100000
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(envelope(account(ACCOUNT_ID))))
        .expect(1)
        .mount(&server)
        .await;

    let mut req = CreateAccountRequest::new(CreateAccountType::Pod, "Taxes");
    req.icon = Some("🧾".into());
    req.savings_target_in_cents = Some(100000);
    let created = client(&server.uri()).create_account(&req).await.unwrap();
    assert_eq!(created.summary.id, ACCOUNT_ID);

    let reqs = server.received_requests().await.unwrap();
    assert!(reqs[0].headers.get("idempotency-key").is_none());
}

#[tokio::test]
async fn create_account_validates_before_sending() {
    let server = MockServer::start().await;
    let req = CreateAccountRequest::new(CreateAccountType::Pod, "  ");
    let err = client(&server.uri())
        .create_account(&req)
        .await
        .unwrap_err();
    assert!(matches!(err, ClientError::Model(_)), "{err:?}");
    assert_eq!(request_count(&server).await, 0);
}

#[tokio::test]
async fn beneficiaries_list_and_stream() {
    let server = MockServer::start().await;
    let b = |id: &str, kind: &str| json!({ "id": id, "name": "Acme LLC", "beneficiaryType": kind });
    Mock::given(method("GET"))
        .and(path("/beneficiaries"))
        .and(query_param("page", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(
            json!([b("b1", "INDIVIDUAL"), b("b2", "BUSINESS")]),
            1,
            2,
            true,
        )))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/beneficiaries"))
        .and(query_param("page", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(
            json!([b("b3", "BUSINESS")]),
            2,
            2,
            false,
        )))
        .mount(&server)
        .await;

    let client = client(&server.uri());
    let first = client
        .beneficiaries(&ListBeneficiariesParams {
            page: Some(1),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(first.items[1].beneficiary_type, BeneficiaryType::Business);

    let params = ListBeneficiariesParams {
        page_size: Some(2),
        ..Default::default()
    };
    let all: Vec<_> = client
        .beneficiaries_stream(&params)
        .try_collect()
        .await
        .unwrap();
    assert_eq!(all.len(), 3);
}

#[tokio::test]
async fn account_transfers_sends_current_param_names() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/accounts/{ACCOUNT_ID}/transfers")))
        .and(query_param("accountRole", "source"))
        .and(query_param("status", "ON_HOLD"))
        .and(query_param("executionMode", "ALL"))
        .and(query_param("ruleExecutionId", EXECUTION_ID))
        .and(query_param("from", "2026-01-01T00:00:00Z"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(
            json!([transfer(TRANSFER_ID, "ON_HOLD")]),
            1,
            10,
            false,
        )))
        .expect(1)
        .mount(&server)
        .await;

    let params = ListAccountTransfersParams {
        account_role: Some(AccountRole::Source),
        status: Some(TransferStatusFilter::OnHold),
        execution_mode: Some(RuleExecutionListMode::All),
        rule_execution_id: Some(EXECUTION_ID.into()),
        from: Some("2026-01-01T00:00:00Z".parse().unwrap()),
        ..Default::default()
    };
    client(&server.uri())
        .account_transfers(&ACCOUNT_ID.into(), &params)
        .await
        .unwrap();
    // The deprecated snake_case parameter is no longer sent.
    assert!(
        query_values(&server, 0, "rule_execution_id")
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn accounts_stream_stops_on_short_page() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/accounts"))
        .and(query_param("page", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(envelope(json!({
            "items": [account_summary("a1"), account_summary("a2")],
            "pagination": { "page": 1, "pageSize": 2 }
        }))))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/accounts"))
        .and(query_param("page", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(envelope(json!({
            "items": [account_summary("a3")],
            "pagination": { "page": 2, "pageSize": 2 }
        }))))
        .expect(1)
        .mount(&server)
        .await;

    let params = ListAccountsParams {
        page_size: Some(2),
        ..Default::default()
    };
    let all: Vec<_> = client(&server.uri())
        .accounts_stream(&params)
        .try_collect()
        .await
        .unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(request_count(&server).await, 2);
}

#[tokio::test]
async fn accounts_stream_clamps_zero_page_size() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/accounts"))
        .and(query_param("pageSize", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(json!([]), 1, 1, false)))
        .expect(1)
        .mount(&server)
        .await;

    let params = ListAccountsParams {
        page_size: Some(0),
        ..Default::default()
    };
    let collected: Vec<_> = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        client(&server.uri())
            .accounts_stream(&params)
            .try_collect::<Vec<_>>(),
    )
    .await
    .expect("stream terminates")
    .unwrap();
    assert!(collected.is_empty());
}
