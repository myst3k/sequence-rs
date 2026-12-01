//! Shared test scaffolding: build a `Sequence` pointed at a wiremock server.
// Each integration-test binary uses a different subset of these helpers.
#![allow(dead_code)]
// clippy's allow-*-in-tests covers #[test] fns, not these helpers.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use sequence_rs::{Config, Credentials, RateLimit, RetryPolicy, Sequence};
use serde_json::{Value, json};
use wiremock::MockServer;

pub const TEST_KEY: &str = "seq_test_key";

/// A client pointed at `base_url`, with throttling and retries disabled so
/// tests are deterministic and fast. Use [`client_with`] to override.
pub fn client(base_url: &str) -> Sequence {
    client_with(base_url, RetryPolicy::none(), None)
}

/// A client with an explicit retry policy and rate limit.
pub fn client_with(base_url: &str, retry: RetryPolicy, rate_limit: Option<RateLimit>) -> Sequence {
    Sequence::with_config(
        Credentials::new(TEST_KEY),
        config(base_url, retry, rate_limit),
    )
    .expect("test config is valid")
}

pub fn config(base_url: &str, retry: RetryPolicy, rate_limit: Option<RateLimit>) -> Config {
    Config {
        api_base_url: format!("{}/", base_url.trim_end_matches('/')),
        rate_limit,
        retry,
        ..Default::default()
    }
}

/// Retries with ~no backoff, so retry tests don't sleep.
pub fn fast_retry(max_attempts: u32) -> RetryPolicy {
    RetryPolicy {
        max_attempts,
        initial_backoff: Duration::from_millis(1),
        max_backoff: Duration::from_millis(5),
        multiplier: 2.0,
        respect_retry_after: false,
        jitter: false,
        max_elapsed_time: None,
    }
}

/// Wrap a `data` body in the success envelope.
pub fn envelope(data: Value) -> Value {
    json!({ "data": data, "requestId": "req-test" })
}

/// A paginated success envelope.
pub fn page(items: Value, page: u32, page_size: u32, has_next: bool) -> Value {
    envelope(json!({
        "items": items,
        "pagination": { "page": page, "pageSize": page_size, "hasNextPage": has_next }
    }))
}

/// The `{ error: { code, message }, requestId }` envelope.
pub fn error_envelope(code: &str, message: &str) -> Value {
    json!({ "error": { "code": code, "message": message }, "requestId": "req-err" })
}

/// The JSON body of the `n`th request the server received.
pub async fn request_body(server: &MockServer, n: usize) -> Value {
    let reqs = server.received_requests().await.expect("recording enabled");
    serde_json::from_slice(&reqs[n].body).expect("json body")
}

/// All values of a repeated query parameter on the `n`th request.
pub async fn query_values(server: &MockServer, n: usize, key: &str) -> Vec<String> {
    let reqs = server.received_requests().await.expect("recording enabled");
    reqs[n]
        .url
        .query_pairs()
        .filter(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
        .collect()
}

pub async fn request_count(server: &MockServer) -> usize {
    server
        .received_requests()
        .await
        .expect("recording enabled")
        .len()
}

// ----- Fixtures (shapes from the live spec) --------------------------------

pub const ACCOUNT_ID: &str = "c2cb3499-2491-4185-a6f5-1a3d281b875a";
pub const RULE_ID: &str = "551ff9b6-ddf1-4110-b611-1b11044b72d4";
pub const EXECUTION_ID: &str = "4306b3e8-6e77-4c08-ab0b-bb33654af44c";
pub const TRANSFER_ID: &str = "809e5e0b-bb0b-49b2-867a-8b44d04d9179";

pub fn account_summary(id: &str) -> Value {
    json!({
        "id": id, "name": "Emergency Fund", "type": "POD",
        "description": null, "externalAccountType": null, "beneficiaryName": "John Smith",
        "institutionName": null, "canBeSource": true, "canBeDestination": true,
        "oneTimeRecipient": false, "linkedAccount": null,
        "createdAt": "2024-02-01T09:00:00Z", "updatedAt": "2024-03-10T14:30:00Z", "deletedAt": null
    })
}

pub fn balance() -> Value {
    json!({
        "balanceInCents": 250000, "availableBalanceInCents": 240000, "holdInCents": 10000,
        "lastStatementBalanceInCents": null, "lastStatementDate": "2024-03-01",
        "nextPaymentMinimumInCents": null, "nextPaymentDueDate": null,
        "balanceLastUpdatedAt": "2024-03-10T14:30:00Z", "error": null,
        "interestRatePercentage": null, "originalLoanAmountInCents": null
    })
}

pub fn account(id: &str) -> Value {
    let mut a = account_summary(id);
    a["routingNumber"] = json!("****1533");
    a["bankAccountNumber"] = json!("****4892");
    a["savingsTargetInCents"] = json!(500000);
    a["balance"] = balance();
    a
}

pub fn transfer(id: &str, status: &str) -> Value {
    json!({
        "id": id, "amountInCents": 10000, "direction": "INTERNAL", "origin": "USER",
        "source": { "id": ACCOUNT_ID, "name": "Main", "type": "INCOME_SOURCE", "isDeleted": false },
        "destination": { "id": "fae66a7b-e93b-4d24-9ee3-8f07b8970e8e", "name": "Savings", "type": "POD", "isDeleted": false },
        "status": status, "holdReason": null, "executionMode": "LIVE",
        "ruleId": null, "ruleExecutionId": null, "errorCode": null,
        "createdAt": "2024-04-23T09:15:00Z", "completedAt": null
    })
}

pub fn rule_summary(id: &str) -> Value {
    json!({
        "id": id, "name": null, "description": null, "status": "ENABLED", "isSupported": true,
        "createdAt": "2026-01-01T00:00:00Z", "updatedAt": "2026-01-01T00:00:00Z", "deletedAt": null
    })
}

pub fn full_rule(id: &str) -> Value {
    json!({
        "id": id,
        "name": "Auto-save on deposit",
        "description": "Saves 20% of every incoming deposit",
        "status": "DISABLED",
        "trigger": { "type": "ON_FUNDS_TRANSFERRED", "accountId": ACCOUNT_ID },
        "steps": [{
            "conditions": null,
            "actions": [{
                "type": "FIXED", "amountInCents": 5000,
                "source": { "id": ACCOUNT_ID, "type": "INCOME_SOURCE", "name": "Main" },
                "destination": { "id": "fae66a7b-e93b-4d24-9ee3-8f07b8970e8e", "type": "POD", "name": null },
                "groupIndex": 0, "upToEnabled": true, "isDirectDeposit": false,
                "limit": null, "achDescription": null
            }]
        }],
        "createdAt": "2024-03-01T10:00:00Z",
        "updatedAt": "2024-03-15T14:30:00Z",
        "deletedAt": null
    })
}

pub fn execution_summary(id: &str, status: &str) -> Value {
    json!({
        "id": id, "ruleId": RULE_ID, "status": status, "holdReason": null,
        "executionMode": "LIVE", "createdAt": "2024-04-23T09:15:00Z"
    })
}

pub fn execution(id: &str, status: &str) -> Value {
    let mut e = execution_summary(id, status);
    let detail = json!({
        "triggerDetails": { "type": "SEQUENCE_API", "amountInCents": null },
        "stepIndexMatched": 0, "conditionsNotMet": false,
        "transfersAttempted": 1, "transfersCompleted": 1, "transfersFailed": 0, "transfersPending": 0,
        "transferIds": [TRANSFER_ID], "errorMessage": null, "nextAttemptAt": null
    });
    for (k, v) in detail.as_object().expect("object") {
        e[k] = v.clone();
    }
    e
}

pub fn card_transaction(id: &str) -> Value {
    json!({
        "id": id, "cardId": "8f1c0f43-0000-0000-0000-000000000001", "cardType": "DEBIT_CARD",
        "account": { "id": ACCOUNT_ID, "name": "Spending", "type": "POD", "isDeleted": false },
        "direction": "MONEY_OUT", "subtype": "PURCHASE", "status": "COMPLETE",
        "amountInCents": 4299, "description": "Coffee Shop",
        "createdAt": "2026-06-01T12:00:00Z", "completedAt": "2026-06-01T12:00:05Z"
    })
}

pub fn external_transaction(id: &str) -> Value {
    json!({
        "id": id, "accountId": ACCOUNT_ID, "amountInCents": 150000,
        "direction": "MONEY_IN", "status": "COMPLETE", "description": "Payroll",
        "transactionDate": "2026-06-15T00:00:00Z",
        "merchantName": "Acme Corp", "category": "OTHER"
    })
}

pub fn audit_entry(id: &str, action: Value) -> Value {
    json!({
        "id": id, "createdAt": "2026-06-10T00:00:00Z",
        "apiKeyId": "6a1e2b3c-0000-0000-0000-000000000001", "apiKeyName": "maestro",
        "path": "/platform/v1/rules", "action": action, "reason": "nightly sweep",
        "requestId": "req-1", "outcome": "SUCCESS", "errorCode": null,
        "resourceType": "RULE", "resourceId": RULE_ID
    })
}
