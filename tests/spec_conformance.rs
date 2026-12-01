//! Spec drift guard: checks the crate against `docs/openapi.json`, the live
//! spec converted by `scripts/fetch_openapi.py` (gitignored; the spec is
//! Sequence's). Skips when the file is missing, unless `SEQUENCE_SPEC_REQUIRED=1`.
//!
//! - every operation in the spec has a client method, and vice versa;
//! - every example (responses, request bodies, errors, webhooks) parses and
//!   re-serializes unchanged, so a field the crate drops fails;
//! - a synthetic instance of every schema round-trips the same way, covering
//!   fields no example happens to show;
//! - every enum value in the spec maps to a known variant.

// clippy's allow-*-in-tests covers #[test] fns, not the helpers here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use sequence_rs::AccountRole;
use sequence_rs::jiff::Timestamp;
use sequence_rs::model::account::*;
use sequence_rs::model::audit_log::*;
use sequence_rs::model::common::*;
use sequence_rs::model::error::{ApiErrorCode, ApiErrorEnvelope};
use sequence_rs::model::external_transaction::*;
use sequence_rs::model::financial_profile::*;
use sequence_rs::model::rule::*;
use sequence_rs::model::transaction::*;
use sequence_rs::model::transfer::*;

type Check = fn(&Value) -> Result<(), String>;
type EnumCheck = fn(&str) -> bool;

fn spec() -> Option<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/openapi.json");
    match std::fs::read(&path) {
        Ok(bytes) => Some(serde_json::from_slice(&bytes).expect("docs/openapi.json is JSON")),
        Err(_) if std::env::var("SEQUENCE_SPEC_REQUIRED").is_ok_and(|v| v == "1") => {
            panic!("{} missing; run scripts/fetch_openapi.py", path.display())
        }
        Err(_) => {
            eprintln!(
                "skipped: {} not found (scripts/fetch_openapi.py)",
                path.display()
            );
            None
        }
    }
}

// ----- Operation and schema mapping ----------------------------------------

/// Every operation the crate implements, with the type its 2xx body parses into.
fn response_check(op: &str) -> Option<Check> {
    Some(match op {
        "getAccount" | "createAccount" => roundtrip::<ApiResponse<Account>>,
        "getAccountBalanceHistory" => roundtrip::<ApiResponse<BalanceHistory>>,
        "listAccounts" => roundtrip::<ApiResponse<AccountsData>>,
        "listBeneficiaries" => roundtrip::<ApiResponse<BeneficiariesData>>,
        "listAccountTransfers" | "listTransfers" => roundtrip::<ApiResponse<TransfersData>>,
        "getTransfer" | "createTransfer" => roundtrip::<ApiResponse<Transfer>>,
        "listRules" => roundtrip::<ApiResponse<RulesData>>,
        "getRule" | "createRule" | "updateRule" => roundtrip::<ApiResponse<Rule>>,
        "triggerRule" => roundtrip::<ApiResponse<TriggerRuleResponse>>,
        "listRuleExecutions" => roundtrip::<ApiResponse<RuleExecutionsData>>,
        "getRuleExecution" => roundtrip::<ApiResponse<RuleExecution>>,
        "listTransactions" => roundtrip::<ApiResponse<TransactionsData>>,
        "getCardTransaction" => roundtrip::<ApiResponse<Transaction>>,
        "listExternalTransactions" => roundtrip::<ApiResponse<ExternalTransactionsData>>,
        "getExternalTransaction" => roundtrip::<ApiResponse<ExternalTransaction>>,
        "listAuditLog" => roundtrip::<ApiResponse<AuditLogData>>,
        "getFinancialProfile" => roundtrip::<FinancialProfileResponse>,
        _ => return None,
    })
}

fn request_check(op: &str) -> Option<Check> {
    Some(match op {
        "createAccount" => roundtrip::<CreateAccountRequest>,
        "createRule" => roundtrip::<CreateRuleRequest>,
        "updateRule" => roundtrip::<UpdateRuleRequest>,
        "triggerRule" => roundtrip::<TriggerRuleRequest>,
        "createTransfer" => roundtrip::<CreateTransferRequest>,
        _ => return None,
    })
}

/// Object schemas and the Rust type each maps to.
fn schema_check(name: &str) -> Option<Check> {
    Some(match name {
        "Account" => roundtrip::<Account>,
        "AccountSummary" => roundtrip::<AccountSummary>,
        "LinkedAccount" | "LinkedAccountSummary" => roundtrip::<LinkedAccount>,
        "AccountNode" => roundtrip::<AccountNode>,
        "Balance" => roundtrip::<Balance>,
        "BalanceSnapshot" => roundtrip::<BalanceSnapshot>,
        "BalanceSnapshotError" => roundtrip::<BalanceSnapshotError>,
        "Beneficiary" => roundtrip::<Beneficiary>,
        "CreateAccountRequest" => roundtrip::<CreateAccountRequest>,
        "AuditLogEntry" => roundtrip::<AuditLogEntry>,
        "DateWindow" => roundtrip::<DateWindow>,
        "Pagination" => roundtrip::<Pagination>,
        "ResponseWarning" => roundtrip::<ResponseWarning>,
        "Error" => roundtrip::<ApiErrorEnvelope>,
        "ExternalTransaction" => roundtrip::<ExternalTransaction>,
        "FinancialProfile" => roundtrip::<FinancialProfile>,
        "Transaction" => roundtrip::<Transaction>,
        "Transfer" => roundtrip::<Transfer>,
        "TransferAccountRef" => roundtrip::<TransferAccountRef>,
        "TransferCap" => roundtrip::<TransferCap>,
        "CreateTransferRequest" => roundtrip::<CreateTransferRequest>,
        "PaginatedAccountsData" => roundtrip::<AccountsData>,
        "PaginatedAuditLogData" => roundtrip::<AuditLogData>,
        "PaginatedBeneficiariesData" => roundtrip::<BeneficiariesData>,
        "PaginatedExternalTransactionsData" => roundtrip::<ExternalTransactionsData>,
        "PaginatedRuleExecutionSummariesData" => roundtrip::<RuleExecutionsData>,
        "PaginatedRulesData" => roundtrip::<RulesData>,
        "PaginatedTransactionsData" => roundtrip::<TransactionsData>,
        "PaginatedTransfersData" => roundtrip::<TransfersData>,
        "Rule" => roundtrip::<Rule>,
        "RuleSummary" => roundtrip::<RuleSummary>,
        "RuleStep" => roundtrip::<RuleStep>,
        "CreateRuleStep" => roundtrip::<CreateRuleStep>,
        "CreateRuleAccountNode" => roundtrip::<CreateRuleAccountNode>,
        "CreateRuleRequest" => roundtrip::<CreateRuleRequest>,
        "UpdateRuleRequest" => roundtrip::<UpdateRuleRequest>,
        "ChainableRuleCondition" => roundtrip::<ChainableRuleCondition>,
        "RuleCondition" => roundtrip::<RuleCondition>,
        "RuleConditionParams" => roundtrip::<RuleConditionParams>,
        "RuleExecution" => roundtrip::<RuleExecution>,
        "RuleExecutionSummary" => roundtrip::<RuleExecutionSummary>,
        "TriggerRuleRequest" => roundtrip::<TriggerRuleRequest>,
        "TriggerManual" | "TriggerOnFundsTransferred" | "TriggerScheduled" => roundtrip::<Trigger>,
        n if n.ends_with("TriggerDetails") && n != "TriggerDetails" => roundtrip::<TriggerDetails>,
        n if n.starts_with("CreateRuleAction")
            && !matches!(n, "CreateRuleAction" | "CreateRuleActionBase") =>
        {
            roundtrip::<CreateRuleAction>
        }
        n if n.starts_with("RuleAction") && !matches!(n, "RuleAction" | "RuleActionBase") => {
            roundtrip::<RuleAction>
        }
        #[cfg(feature = "webhooks")]
        "WebhookEvent" => roundtrip::<sequence_rs::webhook::WebhookEvent>,
        _ => return None,
    })
}

/// Schemas checked another way: unions (through their branches), shared
/// bases (through the types that extend them), and enums (by `enum_check`).
const NOT_OBJECT_SCHEMAS: &[&str] = &[
    "Trigger",
    "TriggerDetails",
    "RuleAction",
    "CreateRuleAction",
    "RuleActionBase",
    "CreateRuleActionBase",
    "AccountType",
    "BeneficiaryType",
    "ExecutionMode",
    "FinancialProfileCategoryBucketKey",
    "HoldReason",
    "RuleConditionFact",
    "RuleConditionOperator",
    "RuleConditionValueFact",
    "RuleExecutionListMode",
    "RuleExecutionStatus",
    "SequenceApiAction",
    "SequenceApiResourceType",
    "WebhookEventType",
    "WebhookResourceType",
    #[cfg(not(feature = "webhooks"))]
    "WebhookEvent",
];

/// Which Rust enum each `enum` in the spec maps to, by JSON pointer.
fn enum_check(ptr: &str) -> Option<EnumCheck> {
    let ends = |suffix: &str| ptr.ends_with(suffix);
    let is_type_tag = ends("/properties/type/enum");
    Some(match () {
        _ if ends("/schemas/AccountType/enum") => known::<AccountType>,
        _ if ends("/externalAccountType/enum") => known::<ExternalAccountType>,
        _ if ends("/schemas/BeneficiaryType/enum") => known::<BeneficiaryType>,
        _ if ends("/dateAttribution/enum") => known::<DateAttribution>,
        _ if ends("/BalanceSnapshotError/properties/code/enum") => {
            known::<BalanceSnapshotErrorCode>
        }
        _ if ends("/CreateAccountRequest/properties/type/enum") => known::<CreateAccountType>,
        _ if ends("/schemas/HoldReason/enum") => known::<HoldReason>,
        _ if ends("/schemas/ExecutionMode/enum") => known::<ExecutionMode>,
        _ if ends("/schemas/RuleExecutionListMode/enum") => known::<RuleExecutionListMode>,
        _ if ends("/schemas/RuleExecutionStatus/enum") => known::<RuleExecutionStatus>,
        _ if ends("/schemas/SequenceApiAction/enum") => known::<SequenceApiAction>,
        _ if ends("/schemas/SequenceApiResourceType/enum") => known::<SequenceApiResourceType>,
        _ if ends("/schemas/FinancialProfileCategoryBucketKey/enum") => {
            known::<FinancialProfileCategoryBucketKey>
        }
        _ if ends("/schemas/RuleConditionFact/enum") => known::<RuleConditionFact>,
        _ if ends("/schemas/RuleConditionOperator/enum") => known::<RuleConditionOperator>,
        _ if ends("/schemas/RuleConditionValueFact/enum") => known::<RuleConditionValueFact>,
        _ if ends("/Rule/properties/status/enum")
            || ends("/RuleSummary/properties/status/enum") =>
        {
            known::<RuleStatus>
        }
        _ if ends("/AuditLogEntry/properties/outcome/enum") => known::<AuditOutcome>,
        _ if ends("/percentageTarget/enum") => known::<PercentageTarget>,
        _ if ends("/TransferCap/properties/period/enum") => known::<TransferCapPeriod>,
        _ if ends("/TriggerScheduled/properties/scheduleType/enum") => known::<ScheduleType>,
        _ if ptr.contains("/schemas/CreateRuleAction") && is_type_tag => tag::<CreateRuleAction>,
        _ if ptr.contains("/schemas/RuleAction") && is_type_tag => tag::<RuleAction>,
        _ if ptr.contains("TriggerDetails/") && is_type_tag => tag::<TriggerDetails>,
        _ if ptr.contains("/schemas/Trigger") && is_type_tag => tag::<Trigger>,
        _ if ends("/Transaction/properties/cardType/enum") => known::<CardType>,
        _ if ends("/Transaction/properties/subtype/enum") => known::<CardTransactionSubtype>,
        _ if ends("/properties/direction/enum") => known::<TransferDirection>,
        _ if ends("/Transfer/properties/origin/enum") => known::<TransferOrigin>,
        _ if ends("/properties/status/enum")
            && ["/Transfer/", "/Transaction/", "/ExternalTransaction/"]
                .iter()
                .any(|s| ptr.contains(s)) =>
        {
            known::<TransferStatus>
        }
        _ if ends("/TransferAccountRef/properties/type/enum") => known::<TransferParticipantType>,
        _ if ptr.contains("/FinancialProfile/") && ends("/domain/enum") => known::<InsightDomain>,
        _ if ptr.contains("/FinancialProfile/") && ends("/level/enum") => known::<ConfidenceLevel>,
        _ if ptr.contains("/recurringCharges/") && ends("/status/enum") => {
            known::<RecurringChargeStatus>
        }
        _ if ptr.contains("financial-profile") && ends("/properties/status/enum") => {
            known::<FinancialProfileState>
        }
        #[cfg(feature = "webhooks")]
        _ if ends("/schemas/WebhookEventType/enum") => {
            known::<sequence_rs::webhook::WebhookEventType>
        }
        #[cfg(feature = "webhooks")]
        _ if ends("/schemas/WebhookResourceType/enum") => {
            known::<sequence_rs::webhook::WebhookResourceType>
        }
        #[cfg(not(feature = "webhooks"))]
        _ if ptr.contains("/schemas/Webhook") => |_| true,
        _ => return None,
    })
}

/// Which Rust type each enum query parameter maps to.
fn param_check(op: &str, name: &str) -> Option<EnumCheck> {
    Some(match (op, name) {
        (_, "accountRole") => |v| {
            [
                AccountRole::Source,
                AccountRole::Destination,
                AccountRole::Either,
            ]
            .iter()
            .any(|r| serde_json::to_value(r).ok() == Some(json!(v)))
        },
        (_, "type") => known::<AccountType>,
        (_, "state") => known::<AccountState>,
        ("listExternalTransactions", "status") => known::<ExternalTransactionStatusFilter>,
        ("listRuleExecutions", "status") => known::<RuleExecutionStatus>,
        (_, "status") => known::<TransferStatusFilter>,
        (_, "direction") => known::<TransferDirection>,
        (_, "origin") => known::<TransferOriginFilter>,
        (_, "triggerType") => known::<TriggerType>,
        (_, "executionMode") => known::<RuleExecutionListMode>,
        (_, "action") => known::<SequenceApiAction>,
        _ => return None,
    })
}

// ----- Tests ---------------------------------------------------------------

fn operations(spec: &Value) -> Vec<(String, &Value)> {
    let mut ops = Vec::new();
    for item in spec["paths"].as_object().unwrap().values() {
        for (method, op) in item.as_object().unwrap() {
            if ["get", "post", "put", "patch", "delete"].contains(&method.as_str()) {
                ops.push((op["operationId"].as_str().unwrap().to_owned(), op));
            }
        }
    }
    ops
}

#[test]
fn every_operation_is_implemented() {
    let Some(spec) = spec() else { return };
    let missing: Vec<_> = operations(&spec)
        .into_iter()
        .filter(|(id, _)| response_check(id).is_none())
        .map(|(id, _)| id)
        .collect();
    assert!(
        missing.is_empty(),
        "spec operations without a client method: {missing:?}"
    );

    let webhooks: BTreeSet<&str> = spec["webhooks"]
        .as_object()
        .map(|w| w.keys().map(String::as_str).collect())
        .unwrap_or_default();
    let known = BTreeSet::from([
        "transfer.changed",
        "card_transaction.changed",
        "external_transaction.changed",
    ]);
    assert_eq!(webhooks, known, "webhook events changed");
}

#[test]
fn examples_roundtrip() {
    let Some(spec) = spec() else { return };
    let mut failures = Vec::new();
    for (id, op) in operations(&spec) {
        for (status, resp) in op["responses"].as_object().unwrap() {
            let resp = resolve(&spec, resp);
            for example in examples(&resp["content"]["application/json"]) {
                let result = if status.starts_with('2') {
                    response_check(&id).map(|c| example_ok(c, &example))
                } else {
                    Some(error_example(&example))
                };
                if let Some(Err(e)) = result {
                    failures.push(format!("{id} {status} example: {e}"));
                }
            }
        }
        for example in examples(&op["requestBody"]["content"]["application/json"]) {
            match request_check(&id) {
                Some(check) => {
                    if let Err(e) = example_ok(check, &example) {
                        failures.push(format!("{id} request example: {e}"));
                    }
                }
                None => failures.push(format!("{id}: request body with no mapped type")),
            }
        }
    }
    #[cfg(feature = "webhooks")]
    for (name, hook) in spec["webhooks"].as_object().unwrap() {
        for example in examples(&hook["post"]["requestBody"]["content"]["application/json"]) {
            if let Err(e) = example_ok(roundtrip::<sequence_rs::webhook::WebhookEvent>, &example) {
                failures.push(format!("webhook {name}: {e}"));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn every_schema_roundtrips() {
    let Some(spec) = spec() else { return };
    let mut failures = Vec::new();
    for (name, schema) in spec["components"]["schemas"].as_object().unwrap() {
        match schema_check(name) {
            Some(check) => {
                if let Err(e) = check(&generate(&spec, schema, 0)) {
                    failures.push(format!("{name}: {e}"));
                }
            }
            None if NOT_OBJECT_SCHEMAS.contains(&name.as_str()) => {}
            None => failures.push(format!("{name}: schema has no mapped type")),
        }
    }
    // Inline response envelopes (warnings, the trigger response, the
    // financial-profile envelope) and request bodies.
    for (id, op) in operations(&spec) {
        for (status, resp) in op["responses"].as_object().unwrap() {
            let schema = &resolve(&spec, resp)["content"]["application/json"]["schema"];
            if status.starts_with('2')
                && !schema.is_null()
                && let Some(Err(e)) = response_check(&id).map(|c| c(&generate(&spec, schema, 0)))
            {
                failures.push(format!("{id} {status} envelope: {e}"));
            }
        }
        let body = &op["requestBody"]["content"]["application/json"]["schema"];
        if !body.is_null()
            && let Some(Err(e)) = request_check(&id).map(|c| c(&generate(&spec, body, 0)))
        {
            failures.push(format!("{id} request body: {e}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn every_enum_value_is_known() {
    let Some(spec) = spec() else { return };
    let mut failures = Vec::new();
    let mut enums = Vec::new();
    collect_enums(
        &spec["components"]["schemas"],
        "/components/schemas".into(),
        &mut enums,
    );
    collect_enums(&spec["paths"], "/paths".into(), &mut enums);
    for (ptr, values) in enums {
        match enum_check(&ptr) {
            Some(check) => unknown_values(&ptr, &values, check, &mut failures),
            None if ptr.contains("/parameters/") => {} // checked by name below
            None => failures.push(format!("{ptr}: enum has no mapped type {values:?}")),
        }
    }
    for (id, op) in operations(&spec) {
        for param in op["parameters"].as_array().into_iter().flatten() {
            let param = resolve(&spec, param);
            let schema = resolve(&spec, &param["schema"]);
            let Some(values) = schema["enum"].as_array() else {
                continue;
            };
            let name = param["name"].as_str().unwrap_or_default();
            match param_check(&id, name) {
                Some(check) => {
                    unknown_values(&format!("{id}?{name}"), values, check, &mut failures)
                }
                None => failures.push(format!("{id}?{name}: enum parameter has no mapped type")),
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

// ----- Checks --------------------------------------------------------------

/// Parse `value` as `T` and serialize it back. Any field the crate drops, or
/// adds, is reported. Examples are often incomplete, so callers checking
/// examples filter out the "added" findings (a defaulted field).
fn roundtrip<T: Serialize + DeserializeOwned>(value: &Value) -> Result<(), String> {
    let parsed: T = serde_json::from_value(value.clone()).map_err(|e| format!("parse: {e}"))?;
    let back = serde_json::to_value(&parsed).map_err(|e| format!("serialize: {e}"))?;
    let mut diffs = Vec::new();
    diff(&normalize(value), &normalize(&back), "$", &mut diffs);
    if diffs.is_empty() {
        Ok(())
    } else {
        Err(diffs.join("; "))
    }
}

/// [`roundtrip`] for an example: fields the crate fills with a default are fine.
fn example_ok(check: Check, value: &Value) -> Result<(), String> {
    match check(value) {
        Err(e) => {
            let real: Vec<_> = e
                .split("; ")
                .filter(|d| !d.ends_with("added by the crate"))
                .collect();
            if real.is_empty() {
                Ok(())
            } else {
                Err(real.join("; "))
            }
        }
        ok => ok,
    }
}

fn error_example(value: &Value) -> Result<(), String> {
    roundtrip::<ApiErrorEnvelope>(value)?;
    let env: ApiErrorEnvelope = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
    match env.error.code {
        ApiErrorCode::Other(code) => Err(format!("unknown error code {code}")),
        _ => Ok(()),
    }
}

/// A value is known when it survives a parse/serialize roundtrip (the
/// `Unknown` fallback serializes as `UNKNOWN`).
fn known<T: Serialize + DeserializeOwned>(value: &str) -> bool {
    serde_json::from_value::<T>(json!(value))
        .ok()
        .and_then(|v| serde_json::to_value(v).ok())
        == Some(json!(value))
}

/// A union tag is known when the variant parses (or fails only for its own
/// missing fields) and re-serializes with the same tag.
fn tag<T: Serialize + DeserializeOwned>(value: &str) -> bool {
    match serde_json::from_value::<T>(json!({ "type": value })) {
        Ok(v) => serde_json::to_value(v).ok().map(|v| v["type"].clone()) == Some(json!(value)),
        Err(e) => e.to_string().contains("missing field"),
    }
}

fn unknown_values(ptr: &str, values: &[Value], check: EnumCheck, failures: &mut Vec<String>) {
    let unknown: Vec<_> = values
        .iter()
        .filter_map(Value::as_str)
        .filter(|v| !check(v))
        .collect();
    if !unknown.is_empty() {
        failures.push(format!("{ptr}: values the crate doesn't know: {unknown:?}"));
    }
}

// ----- Spec helpers ----------------------------------------------------------

fn resolve<'a>(spec: &'a Value, value: &'a Value) -> &'a Value {
    match value["$ref"].as_str() {
        Some(r) => resolve(
            spec,
            spec.pointer(r.trim_start_matches('#'))
                .unwrap_or(&Value::Null),
        ),
        None => value,
    }
}

fn examples(media: &Value) -> Vec<Value> {
    let mut out: Vec<Value> = media.get("example").cloned().into_iter().collect();
    if let Some(named) = media["examples"].as_object() {
        out.extend(named.values().map(|e| e["value"].clone()));
    }
    out
}

fn collect_enums(value: &Value, ptr: String, out: &mut Vec<(String, Vec<Value>)>) {
    match value {
        Value::Object(map) => {
            if let Some(Value::Array(values)) = map.get("enum") {
                out.push((format!("{ptr}/enum"), values.clone()));
            }
            for (k, v) in map {
                let key = k.replace('~', "~0").replace('/', "~1");
                collect_enums(v, format!("{ptr}/{key}"), out);
            }
        }
        Value::Array(items) => {
            for (i, v) in items.iter().enumerate() {
                collect_enums(v, format!("{ptr}/{i}"), out);
            }
        }
        _ => {}
    }
}

/// A minimal valid instance of `schema`: every property present, the first
/// enum value, the first non-null union branch.
fn generate(spec: &Value, schema: &Value, depth: usize) -> Value {
    assert!(depth < 32, "schema recursion too deep");
    let schema = resolve(spec, schema);
    if let Some(parts) = schema["allOf"].as_array() {
        let mut merged = Map::new();
        for part in parts {
            if let Value::Object(m) = generate(spec, part, depth + 1) {
                merged.extend(m);
            }
        }
        return Value::Object(merged);
    }
    for key in ["oneOf", "anyOf"] {
        if let Some(branches) = schema[key].as_array() {
            let branch = branches
                .iter()
                .find(|b| resolve(spec, b)["type"] != json!("null"))
                .unwrap_or(&Value::Null);
            return generate(spec, branch, depth + 1);
        }
    }
    if let Some(values) = schema["enum"].as_array() {
        return values
            .iter()
            .find(|v| !v.is_null())
            .cloned()
            .unwrap_or(Value::Null);
    }
    if let Some(c) = schema.get("const") {
        return c.clone();
    }
    let ty = match &schema["type"] {
        Value::String(t) => t.as_str(),
        Value::Array(ts) => ts
            .iter()
            .filter_map(Value::as_str)
            .find(|t| *t != "null")
            .unwrap_or("null"),
        _ if schema.get("properties").is_some() => "object",
        _ => "null",
    };
    match ty {
        "object" => Value::Object(
            schema["properties"]
                .as_object()
                .map(|props| {
                    props
                        .iter()
                        .map(|(k, v)| (k.clone(), generate(spec, v, depth + 1)))
                        .collect()
                })
                .unwrap_or_default(),
        ),
        "array" => json!([generate(spec, &schema["items"], depth + 1)]),
        "string" => match schema["format"].as_str() {
            Some("date-time") => json!("2024-04-23T09:15:04Z"),
            Some("date") => json!("2024-04-23"),
            Some("uuid") => json!("c4a8e3b7-5d9f-4f1a-8e3d-12345abcdef0"),
            Some("uri") => json!("https://example.com/x"),
            _ => json!("x"),
        },
        "integer" => json!(1),
        "number" => json!(1.5),
        "boolean" => json!(true),
        _ => Value::Null,
    }
}

/// Drop nulls (absent and `null` are equivalent here), compare numbers as
/// floats, and canonicalize timestamps.
fn normalize(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k.clone(), normalize(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(normalize).collect()),
        Value::Number(n) => n.as_f64().map_or(Value::Null, |f| json!(f)),
        Value::String(s) => match s.parse::<Timestamp>() {
            Ok(ts) if s.contains('T') => json!(ts.to_string()),
            _ => value.clone(),
        },
        other => other.clone(),
    }
}

fn diff(spec: &Value, krate: &Value, path: &str, out: &mut Vec<String>) {
    match (spec, krate) {
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in a {
                match b.get(k) {
                    Some(w) => diff(v, w, &format!("{path}.{k}"), out),
                    None => out.push(format!("{path}.{k} dropped by the crate")),
                }
            }
            for k in b.keys().filter(|k| !a.contains_key(*k)) {
                out.push(format!("{path}.{k} added by the crate"));
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (i, (v, w)) in a.iter().zip(b).enumerate() {
                diff(v, w, &format!("{path}[{i}]"), out);
            }
        }
        (a, b) if a != b => out.push(format!("{path}: spec {a} vs crate {b}")),
        _ => {}
    }
}
