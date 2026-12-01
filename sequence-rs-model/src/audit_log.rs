use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::common::Paginated;
pub use crate::ids::{ApiKeyId, AuditLogId};

/// One API audit-log entry (`GET /audit-logs`): a single platform API call made
/// with one of the organization's keys, and its outcome.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogEntry {
    pub id: AuditLogId,
    pub created_at: Timestamp,
    pub api_key_id: ApiKeyId,
    pub api_key_name: String,
    /// HTTP request path, e.g. `/platform/v1/accounts`.
    pub path: String,
    /// `None` when the request didn't map to a known action.
    pub action: Option<SequenceApiAction>,
    /// The caller's `x-called-reason`, when sent.
    pub reason: Option<String>,
    pub request_id: String,
    pub outcome: AuditOutcome,
    /// Sequence error code on failure, e.g. `NOT_FOUND`, `ACCESS_DENIED`.
    pub error_code: Option<String>,
    pub resource_type: Option<SequenceApiResourceType>,
    pub resource_id: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum AuditOutcome {
    Success,
    Failure,
    #[default]
    #[serde(other)]
    Unknown,
}

/// The semantic action recorded for an audited call; also the `action` filter
/// for `GET /audit-logs`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum SequenceApiAction {
    GetAccount,
    GetAccountBalanceHistory,
    ListAccounts,
    CreateAccount,
    ListBeneficiaries,
    ListTransfers,
    GetTransfer,
    CreateTransfer,
    TriggerRule,
    ListRules,
    GetRule,
    ListRuleExecutions,
    GetRuleExecution,
    ListAuditLogs,
    CreateRule,
    UpdateRule,
    GetFinancialProfile,
    /// An action added after this crate version. Rejected as a filter value.
    #[default]
    #[serde(other)]
    Unknown,
}

/// The kind of resource an audited call touched.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum SequenceApiResourceType {
    Account,
    Rule,
    RuleExecution,
    Transfer,
    CardTransaction,
    ExternalTransaction,
    #[default]
    #[serde(other)]
    Unknown,
}

pub type AuditLogData = Paginated<AuditLogEntry>;
