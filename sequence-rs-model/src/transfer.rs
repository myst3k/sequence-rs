use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::common::{Cents, Paginated};
pub use crate::common::{ExecutionMode, HoldReason};
use crate::error::{ModelError, ModelResult};
pub use crate::ids::{AccountId, RuleExecutionId, RuleId, TransferId};

/// A money movement where a Sequence account is a party: rule- or
/// user-initiated, incoming deposits, or external pulls. Card transactions are
/// excluded (see [`crate::transaction::Transaction`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transfer {
    pub id: TransferId,
    pub amount_in_cents: Cents,
    pub direction: TransferDirection,
    pub origin: TransferOrigin,
    pub source: Option<TransferAccountRef>,
    pub destination: Option<TransferAccountRef>,
    pub status: TransferStatus,
    /// Why the transfer is on hold; set with `ON_HOLD` (and the deprecated
    /// `APPROVAL_PENDING`).
    pub hold_reason: Option<HoldReason>,
    /// Older responses omit it; defaults to `LIVE`.
    #[serde(default)]
    pub execution_mode: ExecutionMode,
    pub rule_id: Option<RuleId>,
    pub rule_execution_id: Option<RuleExecutionId>,
    pub error_code: Option<String>,
    pub created_at: Timestamp,
    pub completed_at: Option<Timestamp>,
    /// Memo attached to the transfer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// ACH addenda attached to the transfer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub addenda: Option<String>,
    /// Echo of the `reason_for_approval` sent with the request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_for_approval: Option<String>,
    /// Opens the approve/deny prompt in the Sequence app while on hold for approval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_url: Option<String>,
}

/// A transfer participant. `id` and `is_deleted` are `None` for `EXTERNAL_ENTITY`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferAccountRef {
    pub id: Option<AccountId>,
    pub name: String,
    #[serde(rename = "type")]
    pub participant_type: TransferParticipantType,
    pub is_deleted: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum TransferParticipantType {
    IncomeSource,
    Pod,
    ExternalAccount,
    /// External participant with no Sequence record (ATM, external pull).
    ExternalEntity,
    #[default]
    #[serde(other)]
    Unknown,
}

/// Direction relative to your Sequence accounts. Also the `direction` filter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum TransferDirection {
    /// Funds entering a Sequence account from outside.
    MoneyIn,
    /// Funds leaving to an external account.
    MoneyOut,
    /// Between two Sequence accounts.
    Internal,
    /// A direction added after this crate version. Rejected as a filter value.
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum TransferOrigin {
    DirectDeposit,
    CheckDeposit,
    Cashback,
    UserPull,
    Rule,
    User,
    ExternalPull,
    /// The API's own `UNKNOWN`, and any origin added after this crate version.
    #[default]
    #[serde(other)]
    Unknown,
}

/// `origin` filter values: [`TransferOrigin`] minus the response-only `UNKNOWN`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TransferOriginFilter {
    DirectDeposit,
    CheckDeposit,
    Cashback,
    UserPull,
    Rule,
    User,
    ExternalPull,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum TransferStatus {
    /// Deprecated in favour of `OnHold` + [`HoldReason::Approval`]; still sent
    /// during the transition. No money has moved.
    ApprovalPending,
    /// Waiting on something before it runs; see the transfer's `hold_reason`.
    OnHold,
    Processing,
    Pending,
    Complete,
    Incomplete,
    Error,
    Cancelled,
    /// Denied, or the approval request expired after 72 hours. Never runs.
    ApprovalDenied,
    /// A status added after this crate version. Treat as not settled.
    #[default]
    #[serde(other)]
    Unknown,
}

impl TransferStatus {
    /// A final state: nothing further will happen to this transfer.
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Complete
                | Self::Incomplete
                | Self::Error
                | Self::Cancelled
                | Self::ApprovalDenied
        )
    }

    /// Waiting on a hold (approval or funds), including the deprecated
    /// `APPROVAL_PENDING`.
    pub fn is_on_hold(self) -> bool {
        matches!(self, Self::OnHold | Self::ApprovalPending)
    }
}

/// `status` filter values: [`TransferStatus`] minus the client-side `Unknown`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TransferStatusFilter {
    ApprovalPending,
    OnHold,
    Processing,
    Pending,
    Complete,
    Incomplete,
    Error,
    Cancelled,
    ApprovalDenied,
}

/// Body for `POST /transfers`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTransferRequest {
    pub source_account_id: AccountId,
    pub destination_account_id: AccountId,
    /// At least 100 ($1.00).
    pub amount_in_cents: Cents,
    /// Up to 10 letters, digits, and spaces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Dry run: runs the real checks and returns a `SIMULATION` transfer, but
    /// never touches the banking rails. Never approval-gated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simulation: Option<bool>,
    /// Dry-run only: stands in for the source's real balance. Rejected with
    /// `400` unless `simulation` is `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simulated_source_balance: Option<Cents>,
    /// Shown to the human approver when the key requires approval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_for_approval: Option<String>,
}

impl CreateTransferRequest {
    pub fn new(
        source_account_id: impl Into<AccountId>,
        destination_account_id: impl Into<AccountId>,
        amount_in_cents: Cents,
    ) -> Self {
        Self {
            source_account_id: source_account_id.into(),
            destination_account_id: destination_account_id.into(),
            amount_in_cents,
            ..Self::default()
        }
    }

    /// Check the API's input rules before sending.
    pub fn validate(&self) -> ModelResult<()> {
        if self.amount_in_cents < 100 {
            return Err(ModelError::Validation(format!(
                "amount_in_cents must be at least 100 ($1.00); got {}",
                self.amount_in_cents
            )));
        }
        if let Some(desc) = &self.description {
            let len = desc.chars().count();
            if len > 10 {
                return Err(ModelError::Validation(format!(
                    "description must be at most 10 characters; got {len}"
                )));
            }
            if !desc.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ') {
                return Err(ModelError::Validation(
                    "description may contain only letters, digits, and spaces".into(),
                ));
            }
        }
        if let Some(balance) = self.simulated_source_balance {
            if self.simulation != Some(true) {
                return Err(ModelError::Validation(
                    "simulated_source_balance requires simulation = true".into(),
                ));
            }
            if balance < 0 {
                return Err(ModelError::Validation(
                    "simulated_source_balance must be >= 0".into(),
                ));
            }
        }
        Ok(())
    }
}

pub type TransfersData = Paginated<Transfer>;
