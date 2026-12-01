//! Live checks against the real API. Ignored by default.
//!
//! ```bash
//! # reads: every GET against real data, with a report of what each returned
//! SEQUENCE_API_KEY=... cargo test --test live -- --ignored --nocapture reads_parse
//!
//! # dry runs (no money moves). The key needs a MANUAL_TRANSFER entry for
//! # SOURCE -> DEST, and the rule in its TRIGGER_RULES resources.
//! SEQUENCE_API_KEY=... SEQUENCE_LIVE_SIM_SOURCE=... SEQUENCE_LIVE_SIM_DEST=... \
//!   SEQUENCE_LIVE_SIM_RULE=... cargo test --test live -- --ignored --nocapture
//! ```
//!
//! In `reads_parse`, an empty result or a permission the key lacks is
//! reported, and a parse error fails. The dry runs fail when their ids aren't
//! set, so a pass always means they ran.

// clippy's allow-*-in-tests covers #[test] fns, not the helpers here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::env;
use std::fmt::{Display, Write as _};

use sequence_rs::model::account::{AccountSummary, AccountType};
use sequence_rs::model::common::ExecutionMode;
use sequence_rs::model::error::ApiErrorCode;
use sequence_rs::model::financial_profile::FinancialProfileStatus;
use sequence_rs::model::rule::TriggerRuleRequest;
use sequence_rs::model::transfer::CreateTransferRequest;
use sequence_rs::prelude::*;

/// Accounts tried per endpoint before reporting it empty.
const MAX_TRIES: usize = 10;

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

fn sim_env(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("not configured: set {name} (see tests/live.rs)"))
}

/// The code when the key lacks a permission or the account can't serve the
/// call; `None` for real failures.
fn skippable(e: &ClientError) -> Option<&ApiErrorCode> {
    e.api_code().filter(|c| {
        matches!(
            c,
            ApiErrorCode::AccessDenied
                | ApiErrorCode::KycRequired
                | ApiErrorCode::BalanceHistoryNotSupported
                | ApiErrorCode::InvalidRule
        )
    })
}

/// Account ids, preferred types first.
fn prefer(all: &[AccountSummary], types: &[AccountType]) -> Vec<AccountId> {
    let mut sorted: Vec<_> = all.iter().collect();
    sorted.sort_by_key(|a| {
        types
            .iter()
            .position(|t| *t == a.account_type)
            .unwrap_or(types.len())
    });
    sorted.into_iter().map(|a| a.id.clone()).collect()
}

/// One row per endpoint. Printed on drop, so a failure still shows what ran.
#[derive(Default)]
struct Report(Vec<(String, String)>);

impl Drop for Report {
    fn drop(&mut self) {
        let width = self.0.iter().map(|(w, _)| w.len()).max().unwrap_or(0);
        let mut out = String::from("\nlive report\n");
        for (what, outcome) in &self.0 {
            let _ = writeln!(out, "  {what:<width$}  {outcome}");
        }
        eprintln!("{out}");
    }
}

impl Report {
    fn row(&mut self, what: &str, outcome: String) {
        self.0.push((what.to_owned(), outcome));
    }

    fn one<T>(
        &mut self,
        what: &str,
        result: ClientResult<T>,
        len: impl Fn(&T) -> usize,
    ) -> Option<T> {
        match result {
            Ok(v) => {
                let n = len(&v);
                self.row(
                    what,
                    if n == 0 {
                        "empty".into()
                    } else {
                        format!("{n} parsed")
                    },
                );
                Some(v)
            }
            Err(e) => {
                let code = skippable(&e).unwrap_or_else(|| panic!("{what}: {e:?}"));
                self.row(what, format!("skipped: {code}"));
                None
            }
        }
    }

    /// Tries each candidate until one returns items, so a single empty or
    /// unsupported account doesn't stand in for the endpoint.
    async fn first_with_items<I: Display + Clone, T>(
        &mut self,
        what: &str,
        candidates: &[I],
        fetch: impl AsyncFn(&I) -> ClientResult<T>,
        len: impl Fn(&T) -> usize,
    ) -> Option<(I, T)> {
        let tried = candidates.len().min(MAX_TRIES);
        let (mut empty, mut skipped, mut code) = (0, 0, None);
        for id in &candidates[..tried] {
            match fetch(id).await {
                Ok(v) if len(&v) > 0 => {
                    self.row(what, format!("{} parsed", len(&v)));
                    return Some((id.clone(), v));
                }
                Ok(_) => empty += 1,
                Err(e) => {
                    let c = skippable(&e).unwrap_or_else(|| panic!("{what} {id}: {e:?}"));
                    code = Some(c.to_string());
                    skipped += 1;
                }
            }
        }
        let mut parts = Vec::new();
        if empty > 0 {
            parts.push(format!("empty on {empty}"));
        }
        if let Some(code) = code {
            parts.push(format!("skipped on {skipped} ({code})"));
        }
        let outcome = if parts.is_empty() {
            "nothing to try".into()
        } else {
            format!("{} of {tried} tried", parts.join(", "))
        };
        self.row(what, outcome);
        None
    }
}

#[tokio::test]
#[ignore = "hits the real API; needs SEQUENCE_API_KEY"]
async fn reads_parse() {
    let client = live_client();
    let mut report = Report::default();

    let all: Vec<_> = client
        .accounts_stream(&ListAccountsParams::default())
        .try_collect()
        .await
        .expect("list accounts");
    report.row("accounts", format!("{} parsed", all.len()));

    // One detail call per account type: their shapes differ (linkedAccount, balances).
    let mut types: Vec<AccountType> = Vec::new();
    for a in &all {
        if !types.contains(&a.account_type) {
            types.push(a.account_type);
            report.one(
                &format!("account ({:?})", a.account_type),
                client.account(&a.id).await,
                |_| 1,
            );
        }
    }

    let money = prefer(&all, &[AccountType::Pod, AccountType::IncomeSource]);
    let params = BalanceHistoryParams::default();
    report
        .first_with_items(
            "balance history",
            &money,
            async |id: &AccountId| client.account_balance_history(id, &params).await,
            Vec::len,
        )
        .await;

    let params = ListAccountTransfersParams::default();
    report
        .first_with_items(
            "account transfers",
            &money,
            async |id: &AccountId| client.account_transfers(id, &params).await,
            |p| p.items.len(),
        )
        .await;

    let ids: Vec<_> = money.iter().take(MAX_TRIES).cloned().collect();
    let transfers = report.one(
        "transfers",
        client
            .transfers(&ids, &ListTransfersParams::default())
            .await,
        |p| p.items.len(),
    );
    if let Some(t) = transfers.as_ref().and_then(|p| p.items.first()) {
        report.one("transfer", client.transfer(&t.id).await, |_| 1);
    }

    let pods = prefer(&all, &[AccountType::Pod]);
    let params = ListCardTransactionsParams::default();
    let cards = report
        .first_with_items(
            "card transactions",
            &pods,
            async |id: &AccountId| client.card_transactions(id, &params).await,
            |p| p.items.len(),
        )
        .await;
    if let Some(t) = cards.as_ref().and_then(|(_, p)| p.items.first()) {
        report.one(
            "card transaction",
            client.card_transaction(&t.id).await,
            |_| 1,
        );
    }

    let external: Vec<AccountId> = all
        .iter()
        .filter(|a| a.account_type == AccountType::ExternalAccount)
        .map(|a| a.id.clone())
        .take(20)
        .collect();
    if external.is_empty() {
        report.row("external transactions", "no external accounts".into());
    } else {
        let page = report.one(
            "external transactions",
            client
                .external_transactions(&external, &ListExternalTransactionsParams::default())
                .await,
            |p| p.items.len(),
        );
        if let Some(t) = page.as_ref().and_then(|p| p.items.first()) {
            report.one(
                "external transaction",
                client.external_transaction(&t.id).await,
                |_| 1,
            );
        }
    }

    report.one(
        "beneficiaries",
        client
            .beneficiaries(&ListBeneficiariesParams::default())
            .await,
        |p| p.items.len(),
    );

    if let Some(rules) = report.one(
        "rules",
        client.rules(&ListRulesParams::default()).await,
        |p| p.items.len(),
    ) {
        let supported: Vec<RuleId> = rules
            .items
            .iter()
            .filter(|r| r.is_supported)
            .map(|r| r.id.clone())
            .take(MAX_TRIES)
            .collect();
        let (mut parsed, mut skipped) = (0, 0);
        for id in &supported {
            match client.rule(id).await {
                Ok(_) => parsed += 1,
                Err(e) if skippable(&e).is_some() => skipped += 1,
                Err(e) => panic!("rule {id}: {e:?}"),
            }
        }
        report.row(
            "rule",
            format!(
                "{parsed} parsed, {skipped} skipped of {} supported",
                supported.len()
            ),
        );

        let params = ListRuleExecutionsParams::default();
        let found = report
            .first_with_items(
                "rule executions",
                &supported,
                async |id: &RuleId| client.rule_executions(id, &params).await,
                |p| p.items.len(),
            )
            .await;
        if let Some((rule_id, page)) = found {
            report.one(
                "rule execution",
                client.rule_execution(&rule_id, &page.items[0].id).await,
                |_| 1,
            );
        }
    }

    report.one(
        "audit logs",
        client.audit_logs(&ListAuditLogParams::default()).await,
        |p| p.items.len(),
    );
    if let Some(status) = report.one("financial profile", client.financial_profile().await, |_| 1) {
        let state = match status {
            FinancialProfileStatus::Ready(_) => "ready",
            FinancialProfileStatus::Processing => "processing",
        };
        report.row("financial profile state", state.into());
    }
}

#[tokio::test]
#[ignore = "hits the real API; needs SEQUENCE_API_KEY and SEQUENCE_LIVE_SIM_SOURCE/_DEST"]
async fn simulated_transfer() {
    let source = sim_env("SEQUENCE_LIVE_SIM_SOURCE");
    let dest = sim_env("SEQUENCE_LIVE_SIM_DEST");
    let client = live_client();
    let mut req = CreateTransferRequest::new(source, dest, 100);
    req.simulation = Some(true);

    let t = client
        .create_transfer(&req, None)
        .await
        .unwrap_or_else(|e| panic!("simulated transfer: {e}"));
    assert_eq!(t.execution_mode, ExecutionMode::Simulation);
    let done = client
        .wait_for_transfer(&t.id, &PollOptions::default())
        .await
        .expect("poll simulated transfer");
    assert!(done.status.is_terminal(), "{:?}", done.status);
    eprintln!("simulated transfer {}: {:?}", t.id, done.status);
}

#[tokio::test]
#[ignore = "hits the real API; needs SEQUENCE_API_KEY and SEQUENCE_LIVE_SIM_RULE"]
async fn simulated_trigger() {
    let rule_id = RuleId::from(sim_env("SEQUENCE_LIVE_SIM_RULE"));
    let client = live_client();

    let accepted = client
        .trigger_rule(&rule_id, &TriggerRuleRequest::simulation(), None)
        .await
        .unwrap_or_else(|e| panic!("simulated trigger: {e}"));
    let exec = client
        .wait_for_rule_execution(&rule_id, &accepted.execution_id, &PollOptions::default())
        .await
        .expect("poll simulated execution");
    assert_eq!(exec.summary.execution_mode, ExecutionMode::Simulation);
    eprintln!(
        "simulated execution {}: {:?}, {} transfers",
        accepted.execution_id,
        exec.summary.status,
        exec.transfer_ids.len()
    );
}
