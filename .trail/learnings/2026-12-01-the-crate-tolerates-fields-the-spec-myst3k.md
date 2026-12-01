---
title: The crate tolerates fields the spec marks required but its own examples omit
author: Myst3k
date: 2026-12-01
branch: v0.4
cost: { minutes: 51, tokens: 899124 }
id: l-0801f3fc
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
- Sequence's examples are less complete than its schemas: `listAccounts` items lack `canBeDestination`, `getAccount` lacks `oneTimeRecipient`, the list example's `linkedAccount` is a slim object, and rule create/update bodies omit `upToEnabled`. Real responses may match the examples, so these parse with `#[serde(default)]` / `Option` instead of failing the whole response.
- `can_be_destination` is `Option<bool>` (absent is unknown, not false); `one_time_recipient` defaults to `false`, which is what absent means.
- Every response enum has a `#[serde(other)] Unknown`; query builders reject `Unknown` so it is never sent.
- The drift test (`tests/spec_conformance.rs`) reads `docs/openapi.json`, which `scripts/fetch_openapi.py` writes via `yq`. The spec stays uncommitted. Example checks ignore fields the crate adds with a default; synthetic-schema checks don't.

## Watch out
- A failing `examples_roundtrip` with "parse: missing field" usually means another example-vs-schema gap, not a crate bug: make the field lenient rather than editing the test.

## In the code:
- `sequence-rs-model/src/account.rs` `AccountSummary`, `LinkedAccount`; `sequence-rs-model/src/rule.rs` `RuleActionBase`
- `src/api/mod.rs` `QueryBuilder::opt_enum`; `tests/spec_conformance.rs` `example_ok`
