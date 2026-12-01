mod helpers;

use helpers::*;
use sequence_rs::model::audit_log::{AuditOutcome, SequenceApiAction, SequenceApiResourceType};
use sequence_rs::prelude::*;
use serde_json::json;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn audit_logs_parse_new_actions_and_window() {
    // A `CREATE_RULE` entry used to fail the whole page.
    let server = MockServer::start().await;
    let mut failure = audit_entry("a2", json!(null));
    failure["outcome"] = json!("FAILURE");
    failure["errorCode"] = json!("ACCESS_DENIED");
    failure["reason"] = json!(null);
    Mock::given(method("GET"))
        .and(path("/audit-logs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(envelope(json!({
            "items": [audit_entry("a1", json!("CREATE_RULE")), failure],
            "pagination": { "page": 1, "pageSize": 10, "hasNextPage": false },
            "window": { "from": "2026-03-03T00:00:00Z", "to": "2026-06-01T00:00:00Z", "truncated": false }
        }))))
        .expect(1)
        .mount(&server)
        .await;

    let res = client(&server.uri())
        .audit_logs(&ListAuditLogParams::default())
        .await
        .unwrap();
    let ok = &res.items[0];
    assert_eq!(ok.action, Some(SequenceApiAction::CreateRule));
    assert_eq!(ok.reason.as_deref(), Some("nightly sweep"));
    assert_eq!(ok.resource_type, Some(SequenceApiResourceType::Rule));
    assert_eq!(ok.resource_id.as_deref(), Some(RULE_ID));

    let bad = &res.items[1];
    assert_eq!(bad.outcome, AuditOutcome::Failure);
    assert!(bad.action.is_none());
    assert!(!res.window.unwrap().truncated);
}

#[tokio::test]
async fn audit_logs_send_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/audit-logs"))
        .and(query_param("apiKeyId", "key-9"))
        .and(query_param("action", "GET_FINANCIAL_PROFILE"))
        .and(query_param("from", "2026-06-01T00:00:00Z"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(json!([]), 1, 10, false)))
        .expect(1)
        .mount(&server)
        .await;

    let params = ListAuditLogParams {
        api_key_id: Some("key-9".into()),
        action: Some(SequenceApiAction::GetFinancialProfile),
        from: Some("2026-06-01T00:00:00Z".parse().unwrap()),
        ..Default::default()
    };
    client(&server.uri()).audit_logs(&params).await.unwrap();
}
