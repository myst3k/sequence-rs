//! Query parameters for the list endpoints. Every field is optional; `None`
//! leaves the API default in place.

use jiff::Timestamp;
use serde::Serialize;

use sequence_rs_model::account::{AccountState, AccountType};
use sequence_rs_model::audit_log::SequenceApiAction;
use sequence_rs_model::common::RuleExecutionListMode;
use sequence_rs_model::external_transaction::ExternalTransactionStatusFilter;
use sequence_rs_model::ids::{AccountId, ApiKeyId, CardId, RuleExecutionId};
use sequence_rs_model::rule::{RuleExecutionStatus, TriggerType};
use sequence_rs_model::transfer::{TransferDirection, TransferOriginFilter, TransferStatusFilter};

/// Which side of a transfer `accountId` must be on, for
/// `GET /accounts/{accountId}/transfers`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AccountRole {
    Source,
    Destination,
    /// The API default.
    #[default]
    Either,
}

/// Pagination fields shared by every list endpoint, used by the `*_stream` helpers.
pub(crate) trait PageParams: Clone {
    fn page(&self) -> Option<u32>;
    fn page_size(&self) -> Option<u32>;
    fn with_page(&self, page: u32, page_size: u32) -> Self;
}

macro_rules! page_params {
    ($($t:ty),+ $(,)?) => {$(
        impl PageParams for $t {
            fn page(&self) -> Option<u32> {
                self.page
            }

            fn page_size(&self) -> Option<u32> {
                self.page_size
            }

            fn with_page(&self, page: u32, page_size: u32) -> Self {
                let mut next = self.clone();
                next.page = Some(page);
                next.page_size = Some(page_size);
                next
            }
        }
    )+};
}

/// `GET /accounts`.
#[derive(Debug, Default, Clone)]
pub struct ListAccountsParams {
    pub account_type: Option<AccountType>,
    /// The API defaults to `ACTIVE` (deleted accounts excluded).
    pub state: Option<AccountState>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

/// `GET /beneficiaries`.
#[derive(Debug, Default, Clone)]
pub struct ListBeneficiariesParams {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

/// `GET /accounts/{id}/history`.
#[derive(Debug, Default, Clone)]
pub struct BalanceHistoryParams {
    pub from: Option<Timestamp>,
    pub to: Option<Timestamp>,
}

/// `GET /accounts/{accountId}/transfers`.
#[derive(Debug, Default, Clone)]
pub struct ListAccountTransfersParams {
    pub account_role: Option<AccountRole>,
    pub direction: Option<TransferDirection>,
    pub status: Option<TransferStatusFilter>,
    /// The API defaults to `LIVE`; pass `SIMULATION` or `ALL` to see dry runs.
    pub execution_mode: Option<RuleExecutionListMode>,
    pub origin: Option<TransferOriginFilter>,
    pub from: Option<Timestamp>,
    pub to: Option<Timestamp>,
    /// Only transfers produced by this rule execution.
    pub rule_execution_id: Option<RuleExecutionId>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

/// `GET /transfers`. The required `accountIds` go to [`crate::Sequence::transfers`].
#[derive(Debug, Default, Clone)]
pub struct ListTransfersParams {
    pub direction: Option<TransferDirection>,
    pub status: Option<TransferStatusFilter>,
    /// The API defaults to `LIVE`; pass `SIMULATION` or `ALL` to see dry runs.
    pub execution_mode: Option<RuleExecutionListMode>,
    pub origin: Option<TransferOriginFilter>,
    pub from: Option<Timestamp>,
    pub to: Option<Timestamp>,
    pub rule_execution_id: Option<RuleExecutionId>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

/// `GET /rules`.
#[derive(Debug, Default, Clone)]
pub struct ListRulesParams {
    /// Only rules with this account as a source.
    pub source_id: Option<AccountId>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

/// `GET /rules/{ruleId}/executions`.
#[derive(Debug, Default, Clone)]
pub struct ListRuleExecutionsParams {
    pub status: Option<RuleExecutionStatus>,
    pub trigger_type: Option<TriggerType>,
    /// The API defaults to `LIVE`; pass `SIMULATION` or `ALL` to see dry runs.
    pub execution_mode: Option<RuleExecutionListMode>,
    pub from: Option<Timestamp>,
    pub to: Option<Timestamp>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

/// `GET /card-transactions`. The required `accountId` goes to
/// [`crate::Sequence::card_transactions`].
#[derive(Debug, Default, Clone)]
pub struct ListCardTransactionsParams {
    pub card_id: Option<CardId>,
    pub from: Option<Timestamp>,
    pub to: Option<Timestamp>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

/// `GET /external-transactions`. The required `accountIds` go to
/// [`crate::Sequence::external_transactions`].
#[derive(Debug, Default, Clone)]
pub struct ListExternalTransactionsParams {
    /// `MONEY_IN` or `MONEY_OUT`.
    pub direction: Option<TransferDirection>,
    pub status: Option<ExternalTransactionStatusFilter>,
    /// Clamped to 90 days ago; check the page's `window.truncated`.
    pub from: Option<Timestamp>,
    pub to: Option<Timestamp>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

/// `GET /audit-logs`.
#[derive(Debug, Default, Clone)]
pub struct ListAuditLogParams {
    pub api_key_id: Option<ApiKeyId>,
    pub action: Option<SequenceApiAction>,
    /// Clamped to 90 days ago; check the page's `window.truncated`.
    pub from: Option<Timestamp>,
    pub to: Option<Timestamp>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

page_params!(
    ListAccountsParams,
    ListBeneficiariesParams,
    ListAccountTransfersParams,
    ListTransfersParams,
    ListRulesParams,
    ListRuleExecutionsParams,
    ListCardTransactionsParams,
    ListExternalTransactionsParams,
    ListAuditLogParams,
);
