use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::common::{Cents, Paginated};
use crate::financial_profile::FinancialProfileCategoryBucketKey;
pub use crate::ids::{AccountId, ExternalTransactionId};
use crate::transfer::{TransferDirection, TransferStatus};

/// A transaction on a connected `EXTERNAL_ACCOUNT` (`GET /external-transactions`):
/// money moving in or out of an account outside Sequence. Visibility only.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalTransaction {
    pub id: ExternalTransactionId,
    pub account_id: AccountId,
    /// Always a positive integer; `direction` gives the sign.
    pub amount_in_cents: Cents,
    /// `MONEY_IN` or `MONEY_OUT`.
    pub direction: TransferDirection,
    /// `PENDING` or `COMPLETE`.
    pub status: TransferStatus,
    pub description: String,
    /// When the transaction occurred.
    pub transaction_date: Timestamp,
    pub merchant_name: Option<String>,
    pub category: Option<FinancialProfileCategoryBucketKey>,
}

/// `status` filter for `GET /external-transactions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ExternalTransactionStatusFilter {
    Pending,
    Complete,
}

pub type ExternalTransactionsData = Paginated<ExternalTransaction>;
