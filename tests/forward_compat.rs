//! Values the API adds later must degrade to `Unknown` instead of failing the
//! whole response, and `Unknown` must never be sent back as a filter.

// clippy's allow-*-in-tests covers #[test] fns, not the shared helpers here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod helpers;

use helpers::*;
use rstest::rstest;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use sequence_rs::model::account::{
    AccountType, BeneficiaryType, DateAttribution, ExternalAccountType,
};
use sequence_rs::model::audit_log::{AuditOutcome, SequenceApiAction, SequenceApiResourceType};
use sequence_rs::model::common::{ExecutionMode, HoldReason};
use sequence_rs::model::financial_profile::{
    ConfidenceLevel, FinancialProfileCategoryBucketKey, InsightDomain, RecurringChargeStatus,
};
use sequence_rs::model::rule::{
    PercentageTarget, RuleActionKind, RuleConditionFact, RuleConditionOperator,
    RuleConditionValueFact, RuleExecutionStatus, RuleStatus, ScheduleType, TransferCapPeriod,
    Trigger, TriggerDetails,
};
use sequence_rs::model::transaction::{CardTransactionSubtype, CardType};
use sequence_rs::model::transfer::{
    TransferDirection, TransferOrigin, TransferParticipantType, TransferStatus,
};
use sequence_rs::prelude::*;
use wiremock::MockServer;

fn parses_unknown<T: DeserializeOwned + Default + PartialEq + std::fmt::Debug>(v: Value) {
    let parsed: T = serde_json::from_value(v).expect("unknown value must parse");
    assert_eq!(parsed, T::default(), "{}", std::any::type_name::<T>());
}

#[test]
fn every_response_enum_has_an_unknown_fallback() {
    let s = json!("A_VALUE_FROM_THE_FUTURE");
    parses_unknown::<AccountType>(s.clone());
    parses_unknown::<ExternalAccountType>(s.clone());
    parses_unknown::<BeneficiaryType>(s.clone());
    parses_unknown::<DateAttribution>(s.clone());
    parses_unknown::<HoldReason>(s.clone());
    parses_unknown::<TransferDirection>(s.clone());
    parses_unknown::<TransferOrigin>(s.clone());
    parses_unknown::<TransferParticipantType>(s.clone());
    parses_unknown::<TransferStatus>(s.clone());
    parses_unknown::<CardType>(s.clone());
    parses_unknown::<CardTransactionSubtype>(s.clone());
    parses_unknown::<RuleStatus>(s.clone());
    parses_unknown::<RuleExecutionStatus>(s.clone());
    parses_unknown::<ScheduleType>(s.clone());
    parses_unknown::<PercentageTarget>(s.clone());
    parses_unknown::<TransferCapPeriod>(s.clone());
    parses_unknown::<RuleConditionFact>(s.clone());
    parses_unknown::<RuleConditionOperator>(s.clone());
    parses_unknown::<RuleConditionValueFact>(s.clone());
    parses_unknown::<SequenceApiAction>(s.clone());
    parses_unknown::<SequenceApiResourceType>(s.clone());
    parses_unknown::<AuditOutcome>(s.clone());
    parses_unknown::<FinancialProfileCategoryBucketKey>(s.clone());
    parses_unknown::<InsightDomain>(s.clone());
    parses_unknown::<ConfidenceLevel>(s.clone());
    parses_unknown::<RecurringChargeStatus>(s.clone());
    // `ExecutionMode` defaults to LIVE (what an absent field means), so check directly.
    let mode: ExecutionMode = serde_json::from_value(s).unwrap();
    assert_eq!(mode, ExecutionMode::Unknown);
}

#[test]
fn tagged_unions_have_an_unknown_fallback() {
    let t: Trigger = serde_json::from_value(json!({ "type": "ON_WEBHOOK", "url": "x" })).unwrap();
    assert_eq!(t, Trigger::Unknown);
    let d: TriggerDetails = serde_json::from_value(json!({ "type": "SOMETHING" })).unwrap();
    assert_eq!(d, TriggerDetails::Unknown);
    let k: RuleActionKind = serde_json::from_value(json!({ "type": "SPLIT_EVENLY" })).unwrap();
    assert_eq!(k, RuleActionKind::Unknown);
}

#[rstest]
#[case::account_type(ListAccountsParams { account_type: Some(AccountType::Unknown), ..Default::default() })]
#[tokio::test]
async fn unknown_account_filter_is_not_sent(#[case] params: ListAccountsParams) {
    let server = MockServer::start().await;
    let err = client(&server.uri()).accounts(&params).await.unwrap_err();
    assert!(matches!(err, ClientError::InvalidParameter(_)), "{err:?}");
    assert_eq!(request_count(&server).await, 0);
}

#[tokio::test]
async fn unknown_filters_are_not_sent() {
    let server = MockServer::start().await;
    let client = client(&server.uri());

    let exec = ListRuleExecutionsParams {
        status: Some(RuleExecutionStatus::Unknown),
        ..Default::default()
    };
    assert!(
        client
            .rule_executions(&RULE_ID.into(), &exec)
            .await
            .is_err()
    );

    let audit = ListAuditLogParams {
        action: Some(SequenceApiAction::Unknown),
        ..Default::default()
    };
    assert!(client.audit_logs(&audit).await.is_err());

    let transfers = ListAccountTransfersParams {
        direction: Some(TransferDirection::Unknown),
        ..Default::default()
    };
    assert!(
        client
            .account_transfers(&ACCOUNT_ID.into(), &transfers)
            .await
            .is_err()
    );

    assert_eq!(request_count(&server).await, 0);
}
