//! Rust client for the [Sequence Platform API](https://app.getsequence.io/api/platform/).
//!
//! ```no_run
//! use sequence_rs::prelude::*;
//!
//! # async fn run() -> Result<(), ClientError> {
//! let client = Sequence::new(Credentials::from_env()?)?;
//!
//! let page = client.accounts(&ListAccountsParams::default()).await?;
//! for account in &page.items {
//!     println!("{} {}", account.id, account.name);
//! }
//!
//! // Every page, fetched lazily.
//! let all: Vec<_> = client
//!     .accounts_stream(&ListAccountsParams::default())
//!     .try_collect()
//!     .await?;
//! # Ok(()) }
//! ```
//!
//! Every operation in the spec is a method on [`Sequence`]. List endpoints
//! have `*_stream` auto-paginators. Writes are retried according to what the
//! server dedupes (see [`http::RetryClass`]), and
//! [`Sequence::wait_for_transfer`] / [`Sequence::wait_for_rule_execution`]
//! poll asynchronous results.

mod api;
mod config;
mod error;
mod params;
mod poll;
mod sequence;
mod stream;

pub use sequence_rs_http as http;
pub use sequence_rs_model as model;
pub use sequence_rs_model::jiff;

#[cfg(feature = "webhooks")]
pub use api::WebhookResourceData;
pub use config::{API_KEY_ENV, Config, Credentials, DEFAULT_API_BASE_URL, DEFAULT_PAGE_SIZE};
pub use error::{ClientError, ClientResult};
pub use params::{
    AccountRole, BalanceHistoryParams, ListAccountTransfersParams, ListAccountsParams,
    ListAuditLogParams, ListBeneficiariesParams, ListCardTransactionsParams,
    ListExternalTransactionsParams, ListRuleExecutionsParams, ListRulesParams, ListTransfersParams,
};
pub use poll::PollOptions;
pub use sequence::Sequence;
pub use sequence_rs_http::{DEFAULT_RATE_LIMIT_PER_MINUTE, RateLimit, RetryPolicy};
#[cfg(feature = "webhooks")]
pub use sequence_rs_model::webhook;

/// The client, its config and errors, the list parameters, the id newtypes,
/// and the stream extension traits.
pub mod prelude {
    pub use crate::{
        AccountRole, BalanceHistoryParams, ClientError, ClientResult, Config, Credentials,
        ListAccountTransfersParams, ListAccountsParams, ListAuditLogParams,
        ListBeneficiariesParams, ListCardTransactionsParams, ListExternalTransactionsParams,
        ListRuleExecutionsParams, ListRulesParams, ListTransfersParams, PollOptions, RateLimit,
        RetryPolicy, Sequence,
    };
    pub use futures_util::{StreamExt, TryStreamExt};
    pub use sequence_rs_model::ids::*;
}
