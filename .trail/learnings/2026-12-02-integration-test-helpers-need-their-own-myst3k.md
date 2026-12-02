---
title: Integration-test helpers need their own unwrap allow; no MSRV and Cargo.lock is committed
author: Myst3k
date: 2026-12-02
branch: drop-msrv-commit-lock
cost: { minutes: 36, tokens: 255374 }
id: l-d5b5d4b5
scope: repo
status: active
replaces: l-3c31081a
src: agent
touches:
  - ".forgejo/rust.sh"
  - ".forgejo/workflows/ci.yml"
  - renovate.json
  - README.md
  - tests/live.rs
  - CHANGELOG.md
  - IMPLEMENTATION_PLAN.md
  - Cargo.toml
---

## Decided
- Workspace lints set `unwrap_used`/`expect_used` to warn and `clippy.toml` allows them in tests, but that allowance only covers `#[test]` fns and `#[cfg(test)]` modules. Non-test helper fns in `tests/*.rs` still trip it under `cargo clippy --all-targets -- -D warnings`, so those files carry a file-level `#![allow(clippy::unwrap_used, clippy::expect_used)]`.
- No `rust-version` and no msrv CI job (Chris, 2026-12-01): the crate is not on crates.io and its only consumer, sequence-maestro, builds on current stable, so an MSRV protects nobody. Add both back if it is ever published.
- `Cargo.lock` is committed so CI is repeatable and Renovate updates the lock instead of bumping `Cargo.toml` ranges. sequence-maestro keeps its own lock, so this does not change what it resolves.

## Tried and ruled out
- MSRV 1.89 with the lock uncommitted: it followed the newest deps (`uuid` 1.29 needs 1.89, the `icu` crates behind `url` need 1.86; 1.85 failed to resolve), so it moved whenever a dependency did.

## In the code:
- `Cargo.toml` `[workspace.lints.clippy]`; `clippy.toml`; `tests/helpers/mod.rs` and other `tests/*.rs` headers
- `.gitignore` no longer lists `Cargo.lock`; CI is `.forgejo/workflows/ci.yml` on the Forgejo mirror
