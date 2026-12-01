---
title: "Integration-test helpers need their own unwrap allow, and the MSRV follows the newest deps"
author: Myst3k
date: 2026-12-01
branch: v0.4
cost: { minutes: 52, tokens: 932129 }
id: l-3c31081a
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
- Workspace lints set `unwrap_used`/`expect_used` to warn and `clippy.toml` allows them in tests, but that allowance only covers `#[test]` fns and `#[cfg(test)]` modules. Non-test helper fns in `tests/*.rs` still trip it under `cargo clippy --all-targets -- -D warnings`, so those files carry a file-level `#![allow(clippy::unwrap_used, clippy::expect_used)]`.
- `rust-version` is 1.89: with `Cargo.lock` uncommitted, consumers resolve the newest deps, and `uuid` 1.29 needs 1.89 (the `icu` crates behind `url` need 1.86). 1.85 was tried and fails to resolve.

## In the code:
- `Cargo.toml` `[workspace.lints.clippy]`, `rust-version`; `clippy.toml`
- `tests/helpers/mod.rs` and other `tests/*.rs` headers; CI `msrv` job in `.github/workflows/ci.yml`
