//! Typed request/response models for the Sequence Platform API.
//!
//! `common` holds the response envelope, pagination and shared enums; `error`
//! the typed API error; `ids` the id newtypes. Response enums are
//! `#[non_exhaustive]` and map values this crate doesn't know yet to an
//! `Unknown` variant instead of failing the whole response.

pub mod account;
pub mod audit_log;
pub mod common;
pub mod error;
pub mod external_transaction;
pub mod financial_profile;
pub mod ids;
pub mod rule;
pub mod transaction;
pub mod transfer;
#[cfg(feature = "webhooks")]
pub mod webhook;

pub use jiff;
