use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::common::{Cents, Paginated};
pub use crate::ids::{CardId, TransactionId};
use crate::transfer::{TransferAccountRef, TransferDirection, TransferStatus};

/// A settled card transaction (`GET /card-transactions`): a debit or Omni Card
/// purchase, refund, or payout. Card activity is not in
/// [`crate::transfer::Transfer`]; this is the only way to see it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
    pub id: TransactionId,
    pub card_id: CardId,
    pub card_type: CardType,
    /// The account that funded (or received) the transaction.
    pub account: TransferAccountRef,
    pub direction: TransferDirection,
    pub subtype: CardTransactionSubtype,
    /// Always `COMPLETE` today: only settled transactions are listed.
    pub status: TransferStatus,
    /// Always a positive integer; `direction` gives the sign.
    pub amount_in_cents: Cents,
    /// Human-readable, typically the merchant name; may be empty.
    pub description: String,
    pub created_at: Timestamp,
    pub completed_at: Timestamp,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum CardType {
    DebitCard,
    OmniCard,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum CardTransactionSubtype {
    Purchase,
    Refund,
    /// Incoming push-to-card payout (`MONEY_IN`); income, not a refund.
    Payout,
    #[default]
    #[serde(other)]
    Unknown,
}

pub type TransactionsData = Paginated<Transaction>;
