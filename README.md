# sequence-rs

[![CI](https://github.com/myst3k/sequence-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/myst3k/sequence-rs/actions/workflows/ci.yml)

Rust client for the [Sequence Platform API](https://app.getsequence.io/api/platform/): every
operation in the spec, typed models, webhook verification, auto-pagination, polling, retries
that respect what the server dedupes, and client-side rate limiting.

> **Unofficial.** A community project, not affiliated with or endorsed by Sequence.

## Install

```toml
[dependencies]
sequence-rs = { git = "https://github.com/myst3k/sequence-rs" }
# with webhook verification:
# sequence-rs = { git = "https://github.com/myst3k/sequence-rs", features = ["webhooks"] }
```

Current stable Rust (edition 2024) and a Tokio runtime.

## Quick start

```rust
use sequence_rs::prelude::*;

let client = Sequence::new(Credentials::from_env()?)?; // SEQUENCE_API_KEY

let page = client.accounts(&ListAccountsParams::default()).await?;        // one page
let all: Vec<_> = client.accounts_stream(&ListAccountsParams::default())  // every page, lazily
    .try_collect().await?;
```

```bash
cp .env.example .env  # add your SEQUENCE_API_KEY
cargo run --example playground --features env-file
```

## Endpoints

| Method | Endpoint | Returns | Retries |
|---|---|---|---|
| `accounts` / `accounts_stream` | `GET /accounts` | `AccountSummary` | safe |
| `account` | `GET /accounts/{id}` | `Account` | safe |
| `account_balance_history` | `GET /accounts/{id}/history` | `Vec<BalanceSnapshot>` | safe |
| `create_account` | `POST /accounts` | `Account` | unsafe |
| `beneficiaries` / `beneficiaries_stream` | `GET /beneficiaries` | `Beneficiary` | safe |
| `account_transfers` / `account_transfers_stream` | `GET /accounts/{id}/transfers` | `Transfer` | safe |
| `transfers` / `transfers_stream` | `GET /transfers` | `Transfer` | safe |
| `transfer` | `GET /transfers/{id}` | `Transfer` | safe |
| `create_transfer` | `POST /transfers` | `Transfer` | keyed |
| `rules` / `rules_stream` | `GET /rules` | `RuleSummary` | safe |
| `rule` | `GET /rules/{id}` | `Rule` | safe |
| `create_rule` | `POST /rules` | `Rule` | unsafe |
| `update_rule` | `PATCH /rules/{id}` | `Rule` | unsafe |
| `trigger_rule` | `POST /rules/{id}/trigger` | `TriggerRuleResponse` | keyed |
| `rule_executions` / `rule_executions_stream` | `GET /rules/{id}/executions` | `RuleExecutionSummary` | safe |
| `rule_execution` | `GET /rules/{id}/executions/{id}` | `RuleExecution` | safe |
| `card_transactions` / `card_transactions_stream` | `GET /card-transactions` | `Transaction` | safe |
| `card_transaction` | `GET /card-transactions/{id}` | `Transaction` | safe |
| `external_transactions` / `external_transactions_stream` | `GET /external-transactions` | `ExternalTransaction` | safe |
| `external_transaction` | `GET /external-transactions/{id}` | `ExternalTransaction` | safe |
| `audit_logs` / `audit_logs_stream` | `GET /audit-logs` | `AuditLogEntry` | safe |
| `financial_profile` | `GET /financial-profile` | `FinancialProfileStatus` | safe |

Helpers: `wait_for_transfer`, `wait_for_rule_execution`, and (with `webhooks`)
`fetch_webhook_resource`.

## Behavior

- **Retries** follow what the server does with a repeat. *Safe* (reads): `429`, `5xx`,
  timeouts and connect errors. *Keyed* (`create_transfer`, `trigger_rule`): the same plus
  `409 *_IN_PROGRESS`, resending the same idempotency key. *Unsafe* (`create_account`,
  `create_rule`, `update_rule`, which the server doesn't dedupe): only `429` and connect
  errors, never after the request may have run. Backoff is full-jitter exponential and honours
  `Retry-After`; `Config::default().no_retries()` turns retries off.
- **Idempotency**: keyed methods take `Option<&str>` (at most 36 characters). A stable key
  dedupes repeated calls for 24 hours. With `None`, a one-off UUID v4 protects that call's own
  retries only.
- **Approval and holds**: money movement can come back `ON_HOLD` (or the deprecated
  `APPROVAL_PENDING`) with `hold_reason` and `approval_url`. `is_on_hold()` and `is_terminal()`
  on the status enums cover both.
- **Dry runs**: `simulation: Some(true)` on `create_transfer` / `trigger_rule`, with
  `simulated_source_balance` and `simulated_incoming_funds`. List endpoints hide dry runs unless
  `execution_mode` asks for `SIMULATION` or `ALL`.
- **Polling**: `wait_for_*` back off until a terminal status, stop on hold by default, and retry
  the brief `404` a just-created resource can return.
- **Errors**: `ClientError::Api` carries the HTTP status, a typed `ApiErrorCode` (unknown codes
  keep their raw string), the message and `request_id`. Validation failures
  (`ClientError::Model`) send nothing.
- **Forward compatibility**: response enums are `#[non_exhaustive]` and map values added later to
  `Unknown` instead of failing the response. Filters reject `Unknown` before sending.
- **Warnings**: each distinct response warning (e.g. `DEPRECATION`) is logged once per client
  with `tracing::warn!` and the request id; repeats go to `debug`. Clones share this.
- **Rate limiting**: token bucket, default 100 req/min (the per-key server limit), burstable;
  `Config.rate_limit = None` disables it.
- **Types**: ids are newtypes (`AccountId`, `RuleId`, ...); timestamps are `jiff::Timestamp`,
  dates `jiff::civil::Date` (re-exported as `sequence_rs::jiff`).

## Webhooks

Enable the `webhooks` feature. Verify against the raw body, then fetch the resource, since
payloads carry ids only. Dedupe on `event.id` (`X-Sequence-Event-Id`): delivery is at-least-once.

```rust
use sequence_rs::webhook;

let event = webhook::construct_event(secret, signature_header, raw_body)?; // 5-minute tolerance
let resource = client.fetch_webhook_resource(&event).await?;
```

`webhook::verify_signature` takes an explicit clock and tolerance; `webhook::sign` produces a
header for testing your own handler.

## Configuration

```rust
use sequence_rs::{Config, Credentials, RateLimit, Sequence};

let client = Sequence::with_config(
    Credentials::from_env()?,
    Config {
        called_reason: Some("my-service/nightly-sweep".into()), // x-called-reason, shown in the audit log
        rate_limit: Some(RateLimit { requests_per_minute: 60 }),
        ..Default::default()
    },
)?;
```

`api_base_url` can point at the spec's `dev` / `staging` servers.

## Features

| Feature | Adds |
|---|---|
| `env-file` | Loads a local `.env` before `Credentials::from_env()` |
| `webhooks` | `sequence_rs::webhook` (payload types, signature verification) and `fetch_webhook_resource` |

## Development

Crates: `sequence-rs` (client, streams, polling) · `sequence-rs-http` (reqwest, retry classes,
rate limiting) · `sequence-rs-model` (types; usable without reqwest/tokio, e.g. in a webhook
receiver).

```bash
python3 scripts/fetch_openapi.py      # docs/openapi.{yaml,json}, gitignored; needs yq for the JSON
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
SEQUENCE_SPEC_REQUIRED=1 cargo test --all-features --test spec_conformance
SEQUENCE_API_KEY=... cargo test --test live -- --ignored --nocapture reads_parse   # real API, read-only
SEQUENCE_LIVE_SIM_SOURCE=... SEQUENCE_LIVE_SIM_DEST=... SEQUENCE_LIVE_SIM_RULE=... \
  cargo test --test live -- --ignored --nocapture   # plus dry runs; key needs those permissions
```

`spec_conformance` fails when the spec gains an operation, a field the models drop, or an enum
value they don't know. CI runs it weekly against the live spec. See `IMPLEMENTATION_PLAN.md` for
design notes and `CHANGELOG.md` for migration notes.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
