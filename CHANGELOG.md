# Changelog

## Unreleased

### Changed

- Each distinct response warning logs at `warn` once per client; repeats log at `debug`. A
  `DEPRECATION` warning for `APPROVAL_PENDING` rode on every page that contained one.

## 0.4.0

### Added

- The 9 missing operations: `create_account`, `account_balance_history`, `beneficiaries`,
  `create_rule`, `update_rule`, `transfers`, `card_transaction`, `external_transaction`,
  `financial_profile`, plus `beneficiaries_stream` and `transfers_stream`.
- `webhooks` feature: `WebhookEvent`, `verify_signature` / `construct_event` / `sign`, and
  `Sequence::fetch_webhook_resource`.
- `wait_for_transfer` / `wait_for_rule_execution` with `PollOptions`.
- `ON_HOLD` + `HoldReason` on transfers, executions and trigger responses; `is_terminal()` /
  `is_on_hold()`.
- Missing fields: `Transfer` (`execution_mode`, `hold_reason`, `description`, `addenda`,
  `reason_for_approval`, `approval_url`), `AccountSummary` (`can_be_destination`,
  `one_time_recipient`, `linked_account`), `Balance.hold_in_cents`, `AuditLogEntry` (`reason`,
  `resource_type`, `resource_id`), `ExternalTransaction` (`merchant_name`, `category`),
  `Paginated.window`, `ApiResponse.warnings`.
- Request fields: `simulation`, `simulated_source_balance`, `reason_for_approval` on transfers;
  `simulated_source_balance`, `simulated_incoming_funds`, `reason_for_approval` on triggers;
  `execution_mode` on transfer lists.
- `ApiErrorCode`, and `status` / `request_id` / `docs` / `openapi` on `ApiError`.
- `Config.request_timeout`; `tests/spec_conformance.rs`; ignored live suite in `tests/live.rs`.

### Changed

- Edition 2024, MSRV 1.89, all three crates versioned 0.4.0, dependencies at latest.
- Retries are decided per endpoint (`RetryClass`). Writes the server doesn't dedupe are never
  retried after they may have run; keyed writes also retry `409 *_IN_PROGRESS`.
- Generated idempotency keys are UUID v4 (the spec's format), not v7.
- `account_transfers` sends `ruleExecutionId` instead of the deprecated `rule_execution_id`.
- Response enums are `#[non_exhaustive]` with an `Unknown` fallback; filters reject `Unknown`.
- `RuleActionKind` percentages are `f64` (were `f32`, which lost precision on re-serialization).

### Fixed

- Rule executions, trigger responses and audit entries with values added since 0.3 (`ON_HOLD`,
  `CREATE_RULE`, ...) failed to parse. A failed parse of a `202` trigger response invited a
  duplicate trigger.
- A control character in `called_reason` panicked; it's now `ClientError::InvalidConfig`.
- No `unwrap`/`expect` left in library code (`clippy::unwrap_used` / `expect_used` warn).

### Migrating from 0.3

- `Sequence::new` / `with_config` and `Credentials::from_env` return `Result`. Add `?`.
- The `BaseClient` trait is gone; methods are inherent on `Sequence`. `use sequence_rs::prelude::*`
  still works and now brings the params, ids, `PollOptions` and `TryStreamExt`.
- Ids are newtypes: pass `&"id".into()` or `&AccountId::from(s)` where a `&String` used to go.
- Timestamps are `jiff::Timestamp` (dates `jiff::civil::Date`); `from` / `to` params take
  `Timestamp`. Drop any string parsing.
- `match` on response enums needs a wildcard arm. Handle `OnHold` next to `ApprovalPending`.
- `TriggerRuleResponse.status` is a plain `RuleExecutionStatus` (`Unknown` when absent).
- `ClientError::Api` holds a `Box<ApiError>`; compare `code` with `ApiErrorCode` or a `&str`.
- Struct literals for models need the new fields; `..Default::default()` covers them.
