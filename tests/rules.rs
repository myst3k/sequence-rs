mod helpers;

use helpers::*;
use sequence_rs::model::account::AccountType;
use sequence_rs::model::common::{HoldReason, Patch, RuleExecutionListMode};
use sequence_rs::model::error::ApiErrorCode;
use sequence_rs::model::rule::{
    CreateRuleAccountNode, CreateRuleAction, CreateRuleRequest, CreateRuleStep, RuleAction,
    RuleActionBase, RuleActionKind, RuleExecutionStatus, RuleStatus, ScheduleType, Trigger,
    TriggerDetails, TriggerRuleRequest, TriggerType, UpdateRuleRequest,
};
use sequence_rs::prelude::*;
use serde_json::json;
use wiremock::matchers::{body_json, header, header_exists, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn fixed_action(amount: i64) -> CreateRuleAction {
    RuleAction {
        base: RuleActionBase {
            source: CreateRuleAccountNode::new(ACCOUNT_ID, AccountType::IncomeSource),
            destination: CreateRuleAccountNode::new("fae66a7b", AccountType::Pod),
            group_index: 0,
            up_to_enabled: false,
            is_direct_deposit: false,
            limit: None,
            ach_description: None,
        },
        kind: RuleActionKind::Fixed {
            amount_in_cents: amount,
        },
    }
}

fn create_request() -> CreateRuleRequest {
    CreateRuleRequest {
        name: Some("Weekly sweep".into()),
        trigger: Trigger::Scheduled {
            schedule_type: ScheduleType::Weekly,
            start_date: None,
            account_id: Some(ACCOUNT_ID.into()),
        },
        steps: vec![CreateRuleStep {
            conditions: None,
            actions: vec![fixed_action(5000)],
        }],
    }
}

#[tokio::test]
async fn list_and_get_rules() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rules"))
        .and(query_param("sourceId", ACCOUNT_ID))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(
            json!([rule_summary(RULE_ID)]),
            1,
            10,
            false,
        )))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/rules/{RULE_ID}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(envelope(full_rule(RULE_ID))))
        .expect(1)
        .mount(&server)
        .await;

    let client = client(&server.uri());
    let params = ListRulesParams {
        source_id: Some(ACCOUNT_ID.into()),
        ..Default::default()
    };
    let rules = client.rules(&params).await.unwrap();
    assert!(rules.items[0].is_supported);
    let rule = client.rule(&RULE_ID.into()).await.unwrap();
    assert!(matches!(rule.trigger, Trigger::OnFundsTransferred { .. }));
    assert_eq!(rule.status, RuleStatus::Disabled);
}

#[tokio::test]
async fn create_rule_posts_spec_shape_without_idempotency_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rules"))
        .and(body_json(json!({
            "name": "Weekly sweep",
            "trigger": { "type": "SCHEDULED", "scheduleType": "WEEKLY", "accountId": ACCOUNT_ID },
            "steps": [{
                "conditions": null,
                "actions": [{
                    "type": "FIXED", "amountInCents": 5000,
                    "source": { "id": ACCOUNT_ID, "type": "INCOME_SOURCE" },
                    "destination": { "id": "fae66a7b", "type": "POD" },
                    "groupIndex": 0, "upToEnabled": false, "isDirectDeposit": false,
                    "limit": null, "achDescription": null
                }]
            }]
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(envelope(full_rule(RULE_ID))))
        .expect(1)
        .mount(&server)
        .await;

    let rule = client(&server.uri())
        .create_rule(&create_request())
        .await
        .unwrap();
    assert_eq!(rule.id, RULE_ID);
    let reqs = server.received_requests().await.unwrap();
    assert!(reqs[0].headers.get("idempotency-key").is_none());
}

#[tokio::test]
async fn create_rule_validation_blocks_the_request() {
    let server = MockServer::start().await;
    let client = client(&server.uri());

    let mut no_steps = create_request();
    no_steps.steps.clear();
    let mut zero_amount = create_request();
    zero_amount.steps[0].actions = vec![fixed_action(0)];
    let mut unknown_trigger = create_request();
    unknown_trigger.trigger = Trigger::Unknown;
    let mut bad_top_up = create_request();
    bad_top_up.steps[0].actions[0].kind = RuleActionKind::TopUp {
        amount_in_cents: Some(100),
        next_payment_minimum_account: Some(CreateRuleAccountNode::new(
            "x",
            AccountType::ExternalAccount,
        )),
        current_balance_account: None,
        last_statement_balance_account: None,
    };

    for req in [no_steps, zero_amount, unknown_trigger, bad_top_up] {
        let err = client.create_rule(&req).await.unwrap_err();
        assert!(matches!(err, ClientError::Model(_)), "{err:?}");
    }
    assert_eq!(request_count(&server).await, 0);
}

#[tokio::test]
async fn existing_rule_converts_to_create_request() {
    let rule: sequence_rs::model::rule::Rule = serde_json::from_value(full_rule(RULE_ID)).unwrap();
    let copy = CreateRuleRequest::from(&rule);
    copy.validate().unwrap();
    let body = serde_json::to_value(&copy).unwrap();
    // Response nodes carry `name`; create nodes must not.
    assert!(
        body["steps"][0]["actions"][0]["source"]
            .get("name")
            .is_none()
    );
    assert_eq!(body["steps"][0]["actions"][0]["amountInCents"], 5000);
}

#[tokio::test]
async fn update_rule_patches_only_given_fields() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path(format!("/rules/{RULE_ID}")))
        .and(body_json(json!({ "name": null })))
        .respond_with(ResponseTemplate::new(200).set_body_json(envelope(full_rule(RULE_ID))))
        .expect(1)
        .mount(&server)
        .await;

    let req = UpdateRuleRequest {
        name: Patch::Clear,
        ..Default::default()
    };
    client(&server.uri())
        .update_rule(&RULE_ID.into(), &req)
        .await
        .unwrap();
}

#[tokio::test]
async fn update_active_rule_surfaces_rule_active() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path(format!("/rules/{RULE_ID}")))
        .respond_with(
            ResponseTemplate::new(409)
                .set_body_json(error_envelope("RULE_ACTIVE", "deactivate first")),
        )
        .mount(&server)
        .await;

    let req = UpdateRuleRequest {
        name: Patch::Set("renamed".into()),
        ..Default::default()
    };
    let err = client(&server.uri())
        .update_rule(&RULE_ID.into(), &req)
        .await
        .unwrap_err();
    assert_eq!(err.api_code(), Some(&ApiErrorCode::RuleActive));
    assert_eq!(err.status(), Some(409));
    assert_eq!(err.request_id(), Some("req-err"));
}

#[tokio::test]
async fn trigger_rule_sends_key_and_simulation_fields() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!("/rules/{RULE_ID}/trigger")))
        .and(header("idempotency-key", "my-stable-key"))
        .and(body_json(json!({
            "simulation": true, "simulatedSourceBalance": 1000000,
            "simulatedIncomingFunds": 250000, "reasonForApproval": "preview"
        })))
        .respond_with(ResponseTemplate::new(202).set_body_json(envelope(json!({
            "executionId": EXECUTION_ID, "status": "IN_PROGRESS", "holdReason": null
        }))))
        .expect(1)
        .mount(&server)
        .await;

    let req = TriggerRuleRequest {
        simulated_source_balance: Some(1_000_000),
        simulated_incoming_funds: Some(250_000),
        reason_for_approval: Some("preview".into()),
        ..TriggerRuleRequest::simulation()
    };
    let resp = client(&server.uri())
        .trigger_rule(&RULE_ID.into(), &req, Some("my-stable-key"))
        .await
        .unwrap();
    assert_eq!(resp.execution_id, EXECUTION_ID);
    assert_eq!(resp.status, RuleExecutionStatus::InProgress);
}

#[tokio::test]
async fn trigger_rule_on_hold_parses() {
    // The response that used to fail parsing: the trigger was accepted
    // server-side, so a client error here invited a duplicate trigger.
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!("/rules/{RULE_ID}/trigger")))
        .and(header_exists("idempotency-key"))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({
            "data": {
                "executionId": EXECUTION_ID, "status": "ON_HOLD", "holdReason": "APPROVAL",
                "reasonForApproval": "large move",
                "approvalUrl": "https://app.getsequence.io/?approvalExecutionId=x"
            },
            "requestId": "req-1",
            "warnings": [{ "code": "DEPRECATION", "message": "APPROVAL_PENDING is deprecated" }]
        })))
        .mount(&server)
        .await;

    let resp = client(&server.uri())
        .trigger_rule(&RULE_ID.into(), &TriggerRuleRequest::default(), None)
        .await
        .unwrap();
    assert_eq!(resp.status, RuleExecutionStatus::OnHold);
    assert!(resp.status.is_on_hold());
    assert_eq!(resp.hold_reason, Some(HoldReason::Approval));
    assert!(resp.approval_url.is_some());
}

#[tokio::test]
async fn trigger_response_without_status_is_unknown_not_an_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!("/rules/{RULE_ID}/trigger")))
        .respond_with(
            ResponseTemplate::new(202)
                .set_body_json(envelope(json!({ "executionId": EXECUTION_ID }))),
        )
        .mount(&server)
        .await;

    let resp = client(&server.uri())
        .trigger_rule(&RULE_ID.into(), &TriggerRuleRequest::default(), None)
        .await
        .unwrap();
    assert_eq!(resp.status, RuleExecutionStatus::Unknown);
}

#[tokio::test]
async fn rule_executions_filters_and_parses_hold() {
    let server = MockServer::start().await;
    let mut on_hold = execution_summary(EXECUTION_ID, "ON_HOLD");
    on_hold["holdReason"] = json!("AWAITING_FUNDS");
    Mock::given(method("GET"))
        .and(path(format!("/rules/{RULE_ID}/executions")))
        .and(query_param("status", "ON_HOLD"))
        .and(query_param("triggerType", "SCHEDULED"))
        .and(query_param("executionMode", "ALL"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(
            json!([on_hold]),
            1,
            10,
            false,
        )))
        .expect(1)
        .mount(&server)
        .await;

    let params = ListRuleExecutionsParams {
        status: Some(RuleExecutionStatus::OnHold),
        trigger_type: Some(TriggerType::Scheduled),
        execution_mode: Some(RuleExecutionListMode::All),
        ..Default::default()
    };
    let res = client(&server.uri())
        .rule_executions(&RULE_ID.into(), &params)
        .await
        .unwrap();
    assert_eq!(res.items[0].hold_reason, Some(HoldReason::AwaitingFunds));
}

#[tokio::test]
async fn rule_execution_detail_parses() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/rules/{RULE_ID}/executions/{EXECUTION_ID}")))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(envelope(execution(EXECUTION_ID, "EXECUTED"))),
        )
        .mount(&server)
        .await;

    let exec = client(&server.uri())
        .rule_execution(&RULE_ID.into(), &EXECUTION_ID.into())
        .await
        .unwrap();
    assert!(exec.summary.status.is_terminal());
    assert_eq!(exec.transfer_ids, [TransferId::from(TRANSFER_ID)]);
    assert!(matches!(
        exec.trigger_details,
        TriggerDetails::SequenceApi { .. }
    ));
}

#[tokio::test]
async fn rules_stream_follows_has_next_page() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rules"))
        .and(query_param("page", "3"))
        .and(query_param("pageSize", "100"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(
            json!([rule_summary("r3")]),
            3,
            100,
            true,
        )))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rules"))
        .and(query_param("page", "4"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page(
            json!([rule_summary("r4")]),
            4,
            100,
            false,
        )))
        .expect(1)
        .mount(&server)
        .await;

    let params = ListRulesParams {
        page: Some(3),
        page_size: Some(500),
        ..Default::default()
    };
    let all: Vec<_> = client(&server.uri())
        .rules_stream(&params)
        .try_collect()
        .await
        .unwrap();
    assert_eq!(all.len(), 2);
}
