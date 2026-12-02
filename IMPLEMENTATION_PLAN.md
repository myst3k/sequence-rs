# sequence-rs: status and design notes

Covers every operation and webhook in the live spec (`scripts/fetch_openapi.py` fetches it into
the gitignored `docs/`). `tests/spec_conformance.rs` keeps it that way.

## Crates

| Crate | Purpose |
|---|---|
| `sequence-rs` (root) | `Sequence` client (one `impl` block per resource in `src/api/`), `Config`, `Credentials`, `ClientError`, list params, `*_stream` paginators, polling, webhook resource fetch. |
| `sequence-rs-http` | `HttpClient` over reqwest: `RetryClass`, `RetryPolicy`, token-bucket `RateLimit`, request tracing. Non-2xx becomes `HttpError::Status`. |
| `sequence-rs-model` | Request/response types, id newtypes, envelopes, `ApiError`/`ApiErrorCode`, and the `webhooks` feature. No reqwest or tokio, so a webhook receiver can depend on it alone. |

## Design notes

- **Retry classes.** The server dedupes `POST /transfers` and `POST /rules/{id}/trigger` by
  `idempotency-key`, and ignores it on `POST /accounts`, `POST /rules` and `PATCH /rules/{id}`.
  So each endpoint declares a `RetryClass`: *Safe* (reads), *Keyed* (also retries `409
  *_IN_PROGRESS` with the same key), *Unsafe* (only `429` and connect errors, where the request
  never ran). Keyed calls without a caller key get a generated UUID v4.
- **Forward compatibility.** Every response enum is `#[non_exhaustive]` with
  `#[serde(other)] Unknown`, including the tagged unions (`Trigger`, `TriggerDetails`,
  `RuleActionKind`). One new value no longer fails a whole page. `QueryBuilder::opt_enum` refuses
  to send `Unknown`. Filter-only enums (`TransferStatusFilter`, `TransferOriginFilter`,
  `TriggerType`, ...) have no `Unknown`.
- **Lenient where the spec's examples are.** The examples omit some fields the schemas mark
  required (`canBeDestination`, `oneTimeRecipient`, most of `linkedAccount`, `upToEnabled` in
  rule bodies). Those parse with defaults or as `Option`.
- **Envelope.** `{ data, requestId, warnings }` is unwrapped in `src/api/mod.rs`. Each distinct
  warning goes to `tracing::warn!` once per client (clones share the record), repeats to
  `debug`: every response still containing `APPROVAL_PENDING` repeats the same `DEPRECATION`. Errors keep status, typed code and `requestId`. `GET /financial-profile` has
  its own envelope (`status` beside a nullable `data`).
- **`RuleAction<N>`** is `{ base, kind }`, generic over the account-node type: `AccountNode` in
  responses, `CreateRuleAccountNode` (no `name`) in create/update bodies. Serialization is
  derived with two `#[serde(flatten)]`s; deserialization is a hand-written two-pass split over a
  buffered `serde_json::Value`. `CreateRuleRequest::from(&Rule)` copies a rule.
- **Types.** Ids are `String` newtypes (several spec ids aren't UUIDs). Timestamps use `jiff`.
- **Validation.** `CreateTransferRequest`, `CreateAccountRequest`, `CreateRuleRequest`,
  `UpdateRuleRequest` and `TriggerRuleRequest` check the spec's rules before anything is sent.
- **No panics in library code.** Constructors are fallible (bad base URL, control characters in
  headers, TLS init). The one `expect` (HMAC key setup, infallible) carries
  `#[expect(clippy::expect_used, reason = ...)]`.

## Tests

- Wiremock suites per resource (`tests/*.rs`): method, path, query (including exploded
  `accountIds`), headers, bodies, parsed shapes.
- `tests/retry.rs`: the retry matrix per class, key reuse, budget deadline, throttle burst.
- `tests/forward_compat.rs`: every response enum and union falls back to `Unknown`.
- `tests/spec_conformance.rs`: operation coverage, example round-trips, a synthetic instance of
  every schema, and every enum value. Skips without `docs/openapi.json` unless
  `SEQUENCE_SPEC_REQUIRED=1`.
- `tests/live.rs` (ignored): read-only calls against the real API, plus opt-in dry runs.

Gates: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets [--all-features] -- -D
warnings`, `cargo test --workspace [--all-features]`, rustdoc with `-D warnings`, MSRV 1.89
check. CI runs all of them and a weekly spec-drift job.

## Not covered

- The MCP server and its dashboard-only "guided tools" (deleting rules or accounts, issuing
  cards, adding users): the REST API has no endpoints for them.
- Publishing to crates.io: deferred. Add a CHANGELOG entry and `cargo publish` in order
  `sequence-rs-http`, `sequence-rs-model`, `sequence-rs`.
