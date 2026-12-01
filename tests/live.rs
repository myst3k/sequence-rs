//! Live checks against the real API: every read parses against real data.
//! Ignored by default. Run with a key:
//!
//! ```bash
//! SEQUENCE_API_KEY=... cargo test --test live -- --ignored --test-threads=1
//! ```
//!
//! Read-only, except dry runs (no money moves) when these are set:
//! `SEQUENCE_LIVE_SIM_SOURCE` + `SEQUENCE_LIVE_SIM_DEST` (simulated transfer)
//! and `SEQUENCE_LIVE_SIM_RULE` (simulated trigger). A permission the key lacks
//! is reported and skipped; a parse error fails.

// clippy's allow-*-in-tests covers #[test] fns, not the helpers here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::env;

use sequence_rs::model::account::AccountType;
use sequence_rs::model::common::ExecutionMode;
use sequence_rs::model::error::ApiErrorCode;
use sequence_rs::model::financial_profile::FinancialProfileStatus;
use sequence_rs::model::rule::TriggerRuleRequest;
use sequence_rs::model::transfer::CreateTransferRequest;
use sequence_rs::prelude::*;

fn live_client() -> Sequence {
    Sequence::with_config(
        Credentials::from_env().expect("SEQUENCE_API_KEY"),
        Config {
            called_reason: Some("sequence-rs/live-tests".into()),
            ..Default::default()
        },
    )
    .expect("valid config")
}

/// `Some` on success, `None` (logged) when the key lacks the permission or
/// the account can't serve the call; panics on anything else.
fn allowed<T>(what: &str, result: ClientResult<T>) -> Option<T> {
    match result {
        Ok(v) => Some(v),
        Err(e)
            if matches!(
                e.api_code(),
                Some(
                    ApiErrorCode::AccessDenied
                        | ApiErrorCode::KycRequired
                        | ApiErrorCode::BalanceHistoryNotSupported
                        | ApiErrorCode::InvalidRule
                )
            ) =>
        {
            eprintln!("{what}: skipped ({e})");
            None
        }
        Err(e) => panic!("{what}: {e:?}"),
    }
}

#[tokio::test]
#[ignore = "hits the real API; needs SEQUENCE_API_KEY"]
async fn reads_parse() {
    let client = live_client();
    let all: Vec<_> = client
        .accounts_stream(&ListAccountsParams::default())
        .try_collect()
        .await
        .expect("list accounts");
    eprintln!("{} accounts", all.len());

    if let Some(first) = all.first() {
        allowed("account", client.account(&first.id).await);
        allowed(
            "balance history",
            client
                .account_balance_history(&first.id, &BalanceHistoryParams::default())
                .await,
        );
        allowed(
            "account transfers",
            client
                .account_transfers(&first.id, &ListAccountTransfersParams::default())
                .await,
        );
        let ids = [first.id.clone()];
        let transfers = allowed(
            "transfers",
            client
                .transfers(&ids, &ListTransfersParams::default())
                .await,
        );
        if let Some(t) = transfers.as_ref().and_then(|p| p.items.first()) {
            allowed("transfer", client.transfer(&t.id).await);
        }
        let cards = allowed(
            "card transactions",
            client
                .card_transactions(&first.id, &ListCardTransactionsParams::default())
                .await,
        );
        if let Some(t) = cards.as_ref().and_then(|p| p.items.first()) {
            allowed("card transaction", client.card_transaction(&t.id).await);
        }
    }

    let external: Vec<AccountId> = all
        .iter()
        .filter(|a| a.account_type == AccountType::ExternalAccount)
        .map(|a| a.id.clone())
        .take(5)
        .collect();
    if !external.is_empty() {
        let page = allowed(
            "external transactions",
            client
                .external_transactions(&external, &ListExternalTransactionsParams::default())
                .await,
        );
        if let Some(t) = page.as_ref().and_then(|p| p.items.first()) {
            allowed(
                "external transaction",
                client.external_transaction(&t.id).await,
            );
        }
    }

    allowed(
        "beneficiaries",
        client
            .beneficiaries(&ListBeneficiariesParams::default())
            .await,
    );
    if let Some(rules) = allowed("rules", client.rules(&ListRulesParams::default()).await) {
        for summary in rules.items.iter().filter(|r| r.is_supported).take(3) {
            allowed("rule", client.rule(&summary.id).await);
            let execs = allowed(
                "rule executions",
                client
                    .rule_executions(&summary.id, &ListRuleExecutionsParams::default())
                    .await,
            );
            if let Some(e) = execs.as_ref().and_then(|p| p.items.first()) {
                allowed(
                    "rule execution",
                    client.rule_execution(&summary.id, &e.id).await,
                );
            }
        }
    }
    allowed(
        "audit logs",
        client.audit_logs(&ListAuditLogParams::default()).await,
    );
    if let Some(status) = allowed("financial profile", client.financial_profile().await) {
        eprintln!(
            "financial profile: {}",
            match status {
                FinancialProfileStatus::Ready(_) => "ready",
                FinancialProfileStatus::Processing => "processing",
            }
        );
    }
}

#[tokio::test]
#[ignore = "hits the real API; needs SEQUENCE_API_KEY and SEQUENCE_LIVE_SIM_SOURCE/_DEST"]
async fn simulated_transfer() {
    let (Ok(source), Ok(dest)) = (
        env::var("SEQUENCE_LIVE_SIM_SOURCE"),
        env::var("SEQUENCE_LIVE_SIM_DEST"),
    ) else {
        eprintln!("skipped: set SEQUENCE_LIVE_SIM_SOURCE and SEQUENCE_LIVE_SIM_DEST");
        return;
    };
    let client = live_client();
    let mut req = CreateTransferRequest::new(source, dest, 100);
    req.simulation = Some(true);
    if let Some(t) = allowed(
        "simulated transfer",
        client.create_transfer(&req, None).await,
    ) {
        assert_eq!(t.execution_mode, ExecutionMode::Simulation);
        let settled = client
            .wait_for_transfer(&t.id, &PollOptions::default())
            .await
            .expect("poll simulated transfer");
        assert!(settled.status.is_terminal(), "{:?}", settled.status);
    }
}

#[tokio::test]
#[ignore = "hits the real API; needs SEQUENCE_API_KEY and SEQUENCE_LIVE_SIM_RULE"]
async fn simulated_trigger() {
    let Ok(rule) = env::var("SEQUENCE_LIVE_SIM_RULE") else {
        eprintln!("skipped: set SEQUENCE_LIVE_SIM_RULE");
        return;
    };
    let client = live_client();
    let rule_id = RuleId::from(rule);
    let accepted = allowed(
        "simulated trigger",
        client
            .trigger_rule(&rule_id, &TriggerRuleRequest::simulation(), None)
            .await,
    );
    if let Some(accepted) = accepted {
        let exec = client
            .wait_for_rule_execution(&rule_id, &accepted.execution_id, &PollOptions::default())
            .await
            .expect("poll simulated execution");
        assert_eq!(exec.summary.execution_mode, ExecutionMode::Simulation);
    }
}
