---
title: "Writes the server doesn't dedupe are never retried once they may have run"
author: Myst3k
date: 2026-12-01
branch: v0.4
cost: { minutes: 51, tokens: 899124 }
id: l-453ee599
scope: repo
status: active
src: agent
touches:
  - Cargo.toml
  - clippy.toml
  - examples/playground.rs
  - sequence-rs-http/Cargo.toml
  - sequence-rs-http/src/common.rs
  - sequence-rs-http/src/lib.rs
  - sequence-rs-http/src/reqwest.rs
  - sequence-rs-http/src/retry.rs
  - sequence-rs-model/Cargo.toml
  - sequence-rs-model/src/account.rs
---

## Decided
- Retries are chosen per endpoint by what the server does with a repeat, not by HTTP method. `POST /transfers` and `POST /rules/{id}/trigger` dedupe on `idempotency-key` (24h), so they retry 5xx, timeouts and 409 (`*_IN_PROGRESS` only) with the same key. `POST /accounts`, `POST /rules` and `PATCH /rules/{id}` ignore the key (spec: "a retried POST /accounts creates a second account"), so they retry only 429 and connect errors, where the request provably never ran.
- With no caller key, keyed writes get a generated UUID v4 so the client's own retries can't double-apply; separate calls still run independently.

## Tried and ruled out
- The v0.3 rule "retry decision is independent of the idempotency key": safe while only keyed writes existed, wrong once unkeyed writes were added.

## In the code:
- `sequence-rs-http/src/common.rs` `RetryClass`; `sequence-rs-http/src/reqwest.rs` `HttpClient::is_retryable`
- `src/api/mod.rs` `write_keyed` / `write_unsafe`; tests in `tests/retry.rs`
