use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::common::{Cents, Paginated};
use crate::error::{ModelError, ModelResult};
pub use crate::ids::{AccountId, BeneficiaryId};

/// Account shape from `GET /accounts`; see [`Account`] for the detail shape.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSummary {
    pub id: AccountId,
    pub name: String,
    #[serde(rename = "type")]
    pub account_type: AccountType,
    pub description: Option<String>,
    pub external_account_type: Option<ExternalAccountType>,
    pub beneficiary_name: Option<String>,
    pub institution_name: Option<String>,
    /// Whether this account can send money, in rules and `POST /transfers`.
    pub can_be_source: bool,
    /// Whether this account can receive money, in rules and `POST /transfers`.
    /// `None` when the response omits it (older shape).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub can_be_destination: Option<bool>,
    /// A recipient paid once from the app without being saved to the map.
    /// Transfers and rules using it fail with `ONE_TIME_RECIPIENT`. Absent
    /// in older responses, which means `false`.
    #[serde(default)]
    pub one_time_recipient: bool,
    /// On a pod, the card or loan it pays; on that card or loan, the pod
    /// holding money for it. The detail fields of [`LinkedAccount`] are only
    /// filled in by `GET /accounts/{id}`.
    pub linked_account: Option<LinkedAccount>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
}

/// Full account (`GET /accounts/{id}`, `POST /accounts`): [`AccountSummary`]
/// plus account numbers, balance, and savings target.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    #[serde(flatten)]
    pub summary: AccountSummary,
    /// Masked to the last 4 digits.
    pub routing_number: Option<String>,
    /// Masked to the last 4 digits.
    pub bank_account_number: Option<String>,
    pub balance: Option<Balance>,
    /// Set only for `POD` accounts.
    pub savings_target_in_cents: Option<Cents>,
}

/// The other side of a pod / card-or-loan pair. Still present after that side
/// is deleted.
///
/// Only `id`, `name` and `type` are guaranteed: the spec's examples send a
/// slim object, so everything else is optional here. `routing_number`,
/// `bank_account_number`, `balance` and `savings_target_in_cents` only come
/// with the account detail endpoints.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedAccount {
    pub id: AccountId,
    pub name: String,
    #[serde(rename = "type")]
    pub account_type: AccountType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_account_type: Option<ExternalAccountType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beneficiary_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub institution_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub can_be_source: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub can_be_destination: Option<bool>,
    #[serde(default)]
    pub one_time_recipient: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routing_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bank_account_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balance: Option<Balance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub savings_target_in_cents: Option<Cents>,
}

/// Account kind. Also the `type` filter on `GET /accounts`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum AccountType {
    IncomeSource,
    Pod,
    ExternalAccount,
    /// A type added after this crate version. Rejected as a filter value.
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum ExternalAccountType {
    Depository,
    Investment,
    Liability,
    #[default]
    #[serde(other)]
    Unknown,
}

/// `state` filter for `GET /accounts`; the API defaults to `ACTIVE`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AccountState {
    /// Excludes deleted accounts.
    #[default]
    Active,
    All,
}

/// A reference to an account inside a rule.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountNode {
    pub id: AccountId,
    #[serde(rename = "type")]
    pub account_type: AccountType,
    pub name: Option<String>,
}

/// Account balance. When it couldn't be fetched, `error` holds a reason code
/// and the numeric fields are `None`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Balance {
    pub balance_in_cents: Option<Cents>,
    pub available_balance_in_cents: Option<Cents>,
    /// Funds held against pending activity.
    pub hold_in_cents: Option<Cents>,
    pub last_statement_balance_in_cents: Option<Cents>,
    pub last_statement_date: Option<Date>,
    pub next_payment_minimum_in_cents: Option<Cents>,
    pub next_payment_due_date: Option<Date>,
    pub balance_last_updated_at: Option<Timestamp>,
    pub error: Option<String>,
    pub interest_rate_percentage: Option<f64>,
    pub original_loan_amount_in_cents: Option<Cents>,
}

/// The `data` of `GET /accounts/{id}/history`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BalanceHistory {
    /// One entry per day, oldest first, with no gaps. The first `date` is as
    /// far back as data goes: history is never backfilled.
    pub balances: Vec<BalanceSnapshot>,
}

/// One day of balance history.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BalanceSnapshot {
    pub date: Date,
    /// What `date` means; don't mix the two on one chart without saying so.
    pub date_attribution: DateAttribution,
    /// `None` when no snapshot exists for the day (see `error`). A snapshot
    /// whose provider reported a problem has `balance.error` set instead.
    pub balance: Option<Balance>,
    pub error: Option<BalanceSnapshotError>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum DateAttribution {
    /// A settled banking day closed by the partner bank (pods, income sources).
    /// The balance is final for that day.
    BankDate,
    /// The day Sequence captured the balance (external accounts).
    SyncDate,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceSnapshotError {
    pub code: BalanceSnapshotErrorCode,
    pub message: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum BalanceSnapshotErrorCode {
    /// No snapshot was recorded for the day.
    BalanceSnapshotMissing,
    #[default]
    #[serde(other)]
    Unknown,
}

/// Body for `POST /accounts`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateAccountRequest {
    #[serde(rename = "type")]
    pub account_type: CreateAccountType,
    pub name: String,
    /// Emoji shown on the money map; a default is used when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Owner of the new account; omitted means the org's default beneficiary.
    /// Discover ids with `GET /beneficiaries`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beneficiary_id: Option<BeneficiaryId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub savings_target_in_cents: Option<Cents>,
}

impl CreateAccountRequest {
    pub fn new(account_type: CreateAccountType, name: impl Into<String>) -> Self {
        Self {
            account_type,
            name: name.into(),
            icon: None,
            beneficiary_id: None,
            savings_target_in_cents: None,
        }
    }

    /// Check the spec's input rules before sending.
    pub fn validate(&self) -> ModelResult<()> {
        if self.name.trim().is_empty() {
            return Err(ModelError::Validation("name must not be empty".into()));
        }
        if let Some(target) = self.savings_target_in_cents {
            if self.account_type != CreateAccountType::Pod {
                return Err(ModelError::Validation(
                    "savings_target_in_cents is only allowed for pods".into(),
                ));
            }
            if target < 0 {
                return Err(ModelError::Validation(
                    "savings_target_in_cents must be >= 0".into(),
                ));
            }
        }
        Ok(())
    }
}

/// The account kinds `POST /accounts` can create.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CreateAccountType {
    Pod,
    IncomeSource,
}

/// A legal entity that owns accounts (`GET /beneficiaries`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Beneficiary {
    pub id: BeneficiaryId,
    pub name: String,
    pub beneficiary_type: BeneficiaryType,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum BeneficiaryType {
    Individual,
    Business,
    #[default]
    #[serde(other)]
    Unknown,
}

pub type AccountsData = Paginated<AccountSummary>;
pub type BeneficiariesData = Paginated<Beneficiary>;
