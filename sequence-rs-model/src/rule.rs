use jiff::Timestamp;
use serde::de::{self, DeserializeOwned, Deserializer};
use serde::{Deserialize, Serialize};

pub use crate::account::AccountNode;
use crate::account::AccountType;
use crate::common::{Cents, Paginated};
pub use crate::common::{ExecutionMode, HoldReason, Patch, RuleExecutionListMode};
use crate::error::{ModelError, ModelResult};
pub use crate::ids::{AccountId, RuleExecutionId, RuleId, TransferId};

/// Compact rule shape from `GET /rules`; see [`Rule`] for the full shape.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleSummary {
    pub id: RuleId,
    pub name: Option<String>,
    pub description: Option<String>,
    pub status: RuleStatus,
    /// `false` for rules this API version can't represent; `GET /rules/{id}`
    /// then returns `INVALID_RULE`.
    pub is_supported: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
}

/// Full rule (`GET /rules/{id}`, `POST /rules`, `PATCH /rules/{id}`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: RuleId,
    pub name: Option<String>,
    pub description: Option<String>,
    pub status: RuleStatus,
    pub trigger: Trigger,
    pub steps: Vec<RuleStep>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum RuleStatus {
    Enabled,
    Disabled,
    #[default]
    #[serde(other)]
    Unknown,
}

// ----- Trigger -------------------------------------------------------------

/// How a rule fires, discriminated on `type`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "SCREAMING_SNAKE_CASE",
    rename_all_fields = "camelCase"
)]
#[non_exhaustive]
pub enum Trigger {
    /// Fires when money lands in `account_id`.
    OnFundsTransferred { account_id: AccountId },
    Scheduled {
        schedule_type: ScheduleType,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start_date: Option<Timestamp>,
        account_id: Option<AccountId>,
    },
    /// Fires on demand (`POST /rules/{id}/trigger` or the app).
    Manual { account_id: AccountId },
    /// A trigger type added after this crate version. Can't be sent.
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum ScheduleType {
    OneTime,
    Daily,
    Weekly,
    BiWeekly,
    Monthly,
    EveryOtherWeek,
    #[default]
    #[serde(other)]
    Unknown,
}

// ----- Steps, actions, conditions ------------------------------------------

/// Steps run in order; the first whose conditions pass executes its actions and
/// the rule stops (first match wins). `conditions: None` is a catch-all.
///
/// `N` is the account reference type: [`AccountNode`] in responses,
/// [`CreateRuleAccountNode`] in create/update requests.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(serialize = "N: Serialize", deserialize = "N: DeserializeOwned"))]
pub struct RuleStep<N = AccountNode> {
    pub conditions: Option<ChainableRuleCondition>,
    pub actions: Vec<RuleAction<N>>,
}

/// A step in a `POST /rules` or `PATCH /rules/{id}` body.
pub type CreateRuleStep = RuleStep<CreateRuleAccountNode>;

/// A rule action: shared [`RuleActionBase`] plus a type-specific
/// [`RuleActionKind`]. On the wire both flatten into one object with the `type`
/// tag, e.g. `{ "type": "FIXED", "source": {…}, "amountInCents": 5000 }`.
///
/// `Deserialize` is hand-written so parsing doesn't rely on `flatten` (the two
/// halves are each serde-safe alone); serialization stays derived.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(bound(serialize = "N: Serialize"))]
pub struct RuleAction<N = AccountNode> {
    #[serde(flatten)]
    pub base: RuleActionBase<N>,
    #[serde(flatten)]
    pub kind: RuleActionKind<N>,
}

/// An action in a create/update request.
pub type CreateRuleAction = RuleAction<CreateRuleAccountNode>;

impl<'de, N: DeserializeOwned> Deserialize<'de> for RuleAction<N> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        // Parse the flat object two ways; each half ignores the other's fields.
        let value = serde_json::Value::deserialize(deserializer)?;
        let kind = RuleActionKind::<N>::deserialize(&value).map_err(de::Error::custom)?;
        let base = RuleActionBase::<N>::deserialize(value).map_err(de::Error::custom)?;
        Ok(RuleAction { base, kind })
    }
}

impl<N> RuleAction<N> {
    /// Convert every account reference, e.g. response nodes into request nodes.
    pub fn map_nodes<M>(self, mut f: impl FnMut(N) -> M) -> RuleAction<M> {
        RuleAction {
            base: RuleActionBase {
                source: f(self.base.source),
                destination: f(self.base.destination),
                group_index: self.base.group_index,
                up_to_enabled: self.base.up_to_enabled,
                is_direct_deposit: self.base.is_direct_deposit,
                limit: self.base.limit,
                ach_description: self.base.ach_description,
            },
            kind: self.kind.map_nodes(f),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleActionBase<N = AccountNode> {
    pub source: N,
    pub destination: N,
    /// Actions sharing a `group_index` run as a unit and share one `limit`.
    pub group_index: i32,
    /// Transfer up to the available balance instead of failing on shortfall.
    /// Optional in create/update bodies (defaults to `false`).
    #[serde(default)]
    pub up_to_enabled: bool,
    /// Send as a direct deposit (ACH classified as payroll). Optional in
    /// create/update bodies.
    #[serde(default)]
    pub is_direct_deposit: bool,
    #[serde(default)]
    pub limit: Option<TransferCap>,
    #[serde(default)]
    pub ach_description: Option<String>,
}

/// Type-specific payload of a [`RuleAction`], discriminated on `type`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "SCREAMING_SNAKE_CASE",
    rename_all_fields = "camelCase"
)]
#[non_exhaustive]
pub enum RuleActionKind<N = AccountNode> {
    Fixed {
        amount_in_cents: Cents,
    },
    Percentage {
        /// 0 to 100.
        percentage_value: f64,
        percentage_target: PercentageTarget,
    },
    /// Top the destination up to a target; exactly one target field is set.
    TopUp {
        amount_in_cents: Option<Cents>,
        next_payment_minimum_account: Option<N>,
        current_balance_account: Option<N>,
        last_statement_balance_account: Option<N>,
    },
    RoundDown {
        amount_in_cents: Cents,
    },
    NextPaymentMinimum,
    TotalAmountDue,
    LastStatementBalance,
    PercentageLiabilityBalance {
        /// 0 to 100.
        percentage_value: f64,
    },
    /// An action type added after this crate version. Can't be sent.
    #[default]
    #[serde(other)]
    Unknown,
}

impl<N> RuleActionKind<N> {
    pub fn map_nodes<M>(self, mut f: impl FnMut(N) -> M) -> RuleActionKind<M> {
        match self {
            Self::Fixed { amount_in_cents } => RuleActionKind::Fixed { amount_in_cents },
            Self::Percentage {
                percentage_value,
                percentage_target,
            } => RuleActionKind::Percentage {
                percentage_value,
                percentage_target,
            },
            Self::TopUp {
                amount_in_cents,
                next_payment_minimum_account,
                current_balance_account,
                last_statement_balance_account,
            } => RuleActionKind::TopUp {
                amount_in_cents,
                next_payment_minimum_account: next_payment_minimum_account.map(&mut f),
                current_balance_account: current_balance_account.map(&mut f),
                last_statement_balance_account: last_statement_balance_account.map(&mut f),
            },
            Self::RoundDown { amount_in_cents } => RuleActionKind::RoundDown { amount_in_cents },
            Self::NextPaymentMinimum => RuleActionKind::NextPaymentMinimum,
            Self::TotalAmountDue => RuleActionKind::TotalAmountDue,
            Self::LastStatementBalance => RuleActionKind::LastStatementBalance,
            Self::PercentageLiabilityBalance { percentage_value } => {
                RuleActionKind::PercentageLiabilityBalance { percentage_value }
            }
            Self::Unknown => RuleActionKind::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum PercentageTarget {
    IncomingAmount,
    SourceAccount,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferCap {
    pub period: TransferCapPeriod,
    pub amount_in_cents: Cents,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum TransferCapPeriod {
    PerTransfer,
    PerWeek,
    PerMonth,
    PerYear,
    #[default]
    #[serde(other)]
    Unknown,
}

/// A condition tree: exactly one of a leaf `condition`, `any` (OR), or `all`
/// (AND); nesting is supported.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ChainableRuleCondition {
    Condition { condition: RuleCondition },
    Any { any: Vec<ChainableRuleCondition> },
    All { all: Vec<ChainableRuleCondition> },
}

/// Compares `fact` against a literal `value` or another `value_fact`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleCondition {
    pub fact: RuleConditionFact,
    pub operator: RuleConditionOperator,
    pub value: Option<f64>,
    pub value_fact: Option<RuleConditionValueFact>,
    pub params: Option<RuleConditionParams>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleConditionParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<AccountId>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum RuleConditionFact {
    TransferAmount,
    Balance,
    Date,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum RuleConditionValueFact {
    TransferAmount,
    Balance,
    Date,
    LastDayOfMonth,
    NextPaymentMinimumAmount,
    LastStatementBalance,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum RuleConditionOperator {
    Equals,
    NotEquals,
    GreaterThan,
    LessThan,
    GreaterThanOrEqual,
    LessThanOrEqual,
    #[default]
    #[serde(other)]
    Unknown,
}

// ----- Create / update -----------------------------------------------------

/// An account reference in a create/update request: [`AccountNode`] without
/// the display name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRuleAccountNode {
    pub id: AccountId,
    #[serde(rename = "type")]
    pub account_type: AccountType,
}

impl CreateRuleAccountNode {
    pub fn new(id: impl Into<AccountId>, account_type: AccountType) -> Self {
        Self {
            id: id.into(),
            account_type,
        }
    }
}

impl From<AccountNode> for CreateRuleAccountNode {
    fn from(node: AccountNode) -> Self {
        Self {
            id: node.id,
            account_type: node.account_type,
        }
    }
}

/// Body for `POST /rules`. The rule is always created `DISABLED`; a human
/// activates it in the Sequence app.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRuleRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub trigger: Trigger,
    pub steps: Vec<CreateRuleStep>,
}

impl CreateRuleRequest {
    /// Check the spec's structural rules before sending.
    pub fn validate(&self) -> ModelResult<()> {
        validate_trigger(&self.trigger)?;
        validate_steps(&self.steps)
    }
}

impl From<&Rule> for CreateRuleRequest {
    /// A create request reproducing `rule`, e.g. to copy it.
    fn from(rule: &Rule) -> Self {
        Self {
            name: rule.name.clone(),
            trigger: rule.trigger.clone(),
            steps: rule
                .steps
                .iter()
                .cloned()
                .map(|step| RuleStep {
                    conditions: step.conditions,
                    actions: step
                        .actions
                        .into_iter()
                        .map(|a| a.map_nodes(CreateRuleAccountNode::from))
                        .collect(),
                })
                .collect(),
        }
    }
}

/// Body for `PATCH /rules/{id}`. Only the fields provided change; `trigger`
/// and `steps` are replaced wholesale. The rule must be inactive
/// (`409 RULE_ACTIVE` otherwise).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateRuleRequest {
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub name: Patch<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<Trigger>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<CreateRuleStep>>,
}

impl UpdateRuleRequest {
    pub fn validate(&self) -> ModelResult<()> {
        if let Some(trigger) = &self.trigger {
            validate_trigger(trigger)?;
        }
        if let Some(steps) = &self.steps {
            validate_steps(steps)?;
        }
        Ok(())
    }
}

fn invalid(msg: impl Into<String>) -> ModelError {
    ModelError::Validation(msg.into())
}

fn validate_trigger(trigger: &Trigger) -> ModelResult<()> {
    match trigger {
        Trigger::Unknown => Err(invalid("trigger type is Unknown")),
        Trigger::Scheduled {
            schedule_type: ScheduleType::Unknown,
            ..
        } => Err(invalid("schedule_type is Unknown")),
        _ => Ok(()),
    }
}

fn validate_steps(steps: &[CreateRuleStep]) -> ModelResult<()> {
    if steps.is_empty() {
        return Err(invalid("a rule needs at least one step"));
    }
    for (i, step) in steps.iter().enumerate() {
        if step.actions.is_empty() {
            return Err(invalid(format!("step {i} has no actions")));
        }
        if let Some(cond) = &step.conditions {
            validate_condition(cond).map_err(|e| invalid(format!("step {i}: {e}")))?;
        }
        for (j, action) in step.actions.iter().enumerate() {
            validate_action(action).map_err(|e| invalid(format!("step {i} action {j}: {e}")))?;
        }
    }
    Ok(())
}

fn validate_condition(cond: &ChainableRuleCondition) -> Result<(), String> {
    match cond {
        ChainableRuleCondition::Condition { condition } => {
            if condition.fact == RuleConditionFact::Unknown
                || condition.operator == RuleConditionOperator::Unknown
                || condition.value_fact == Some(RuleConditionValueFact::Unknown)
            {
                return Err("condition uses an Unknown value".into());
            }
            Ok(())
        }
        ChainableRuleCondition::Any { any: list } | ChainableRuleCondition::All { all: list } => {
            if list.is_empty() {
                return Err("any/all needs at least one condition".into());
            }
            list.iter().try_for_each(validate_condition)
        }
    }
}

fn validate_action(action: &CreateRuleAction) -> Result<(), String> {
    let nodes_known = [&action.base.source, &action.base.destination]
        .iter()
        .all(|n| n.account_type != AccountType::Unknown);
    if !nodes_known {
        return Err("source/destination type is Unknown".into());
    }
    if action
        .base
        .limit
        .as_ref()
        .is_some_and(|l| l.amount_in_cents < 0 || l.period == TransferCapPeriod::Unknown)
    {
        return Err("limit needs a known period and amount >= 0".into());
    }
    let pct_ok = |p: f64| (0.0..=100.0).contains(&p);
    match &action.kind {
        RuleActionKind::Fixed { amount_in_cents }
        | RuleActionKind::RoundDown { amount_in_cents }
            if *amount_in_cents < 1 =>
        {
            Err("amount_in_cents must be >= 1".into())
        }
        RuleActionKind::Percentage {
            percentage_value,
            percentage_target,
        } => {
            if !pct_ok(*percentage_value) {
                Err("percentage_value must be within 0 to 100".into())
            } else if *percentage_target == PercentageTarget::Unknown {
                Err("percentage_target is Unknown".into())
            } else {
                Ok(())
            }
        }
        RuleActionKind::PercentageLiabilityBalance { percentage_value }
            if !pct_ok(*percentage_value) =>
        {
            Err("percentage_value must be within 0 to 100".into())
        }
        RuleActionKind::TopUp {
            amount_in_cents,
            next_payment_minimum_account,
            current_balance_account,
            last_statement_balance_account,
        } => {
            let targets = usize::from(amount_in_cents.is_some())
                + usize::from(next_payment_minimum_account.is_some())
                + usize::from(current_balance_account.is_some())
                + usize::from(last_statement_balance_account.is_some());
            if targets != 1 {
                Err("TOP_UP needs exactly one target".into())
            } else if amount_in_cents.is_some_and(|a| a < 0) {
                Err("TOP_UP amount_in_cents must be >= 0".into())
            } else {
                Ok(())
            }
        }
        RuleActionKind::Unknown => Err("action type is Unknown".into()),
        _ => Ok(()),
    }
}

// ----- Executions ----------------------------------------------------------

/// Execution shape from `GET /rules/{id}/executions`; see [`RuleExecution`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleExecutionSummary {
    pub id: RuleExecutionId,
    pub rule_id: RuleId,
    pub status: RuleExecutionStatus,
    /// Set while the execution is on hold.
    pub hold_reason: Option<HoldReason>,
    /// Older responses omit it; defaults to `LIVE`.
    #[serde(default)]
    pub execution_mode: ExecutionMode,
    pub created_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_for_approval: Option<String>,
    /// Opens the approve/deny prompt while on hold for approval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_url: Option<String>,
}

/// Full execution (`GET /rules/{ruleId}/executions/{id}`). Reports what the
/// rule did, never amounts: fetch each of `transfer_ids` for those.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleExecution {
    #[serde(flatten)]
    pub summary: RuleExecutionSummary,
    pub trigger_details: TriggerDetails,
    pub step_index_matched: Option<i32>,
    pub conditions_not_met: bool,
    /// What the engine calculated; can exceed `transfer_ids.len()` when an
    /// amount came out to zero and no transfer was created.
    pub transfers_attempted: i32,
    pub transfers_completed: i32,
    pub transfers_failed: i32,
    pub transfers_pending: i32,
    pub transfer_ids: Vec<TransferId>,
    pub error_message: Option<String>,
    pub next_attempt_at: Option<Timestamp>,
}

/// Rule execution status; also the `status` filter for executions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum RuleExecutionStatus {
    Executed,
    Partial,
    InProgress,
    Failed,
    /// Deprecated in favour of `OnHold` + [`HoldReason::Approval`]; still
    /// sent during the transition.
    ApprovalPending,
    /// Waiting on something before it runs; see `hold_reason`.
    OnHold,
    /// Denied, or the approval request expired after 72 hours. Never runs.
    ApprovalDenied,
    /// A status added after this crate version. Rejected as a filter value.
    #[default]
    #[serde(other)]
    Unknown,
}

impl RuleExecutionStatus {
    /// A final state: the execution will not change further.
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Executed | Self::Partial | Self::Failed | Self::ApprovalDenied
        )
    }

    /// Waiting on a hold (approval or funds), including the deprecated
    /// `APPROVAL_PENDING`.
    pub fn is_on_hold(self) -> bool {
        matches!(self, Self::OnHold | Self::ApprovalPending)
    }
}

/// What triggered an execution, discriminated on `type`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "SCREAMING_SNAKE_CASE",
    rename_all_fields = "camelCase"
)]
#[non_exhaustive]
pub enum TriggerDetails {
    Manual {
        amount_in_cents: Option<Cents>,
    },
    SequenceApi {
        amount_in_cents: Option<Cents>,
    },
    Scheduled {
        scheduled_time: Option<Timestamp>,
    },
    OnFundsTransferred {
        amount_in_cents: Option<Cents>,
    },
    RemoteApi,
    #[default]
    #[serde(other)]
    Unknown,
}

/// `triggerType` filter values for `GET /rules/{id}/executions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TriggerType {
    Manual,
    SequenceApi,
    Scheduled,
    OnFundsTransferred,
    RemoteApi,
}

// ----- Trigger request/response --------------------------------------------

/// Body for `POST /rules/{id}/trigger`.
///
/// `execute_amount` injects a synthetic `TRANSFER_AMOUNT` fact and means the
/// same thing live or simulated. The `simulated_*` fields only apply with
/// `simulation: Some(true)` (a live trigger ignores them).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerRuleRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execute_amount: Option<Cents>,
    /// Dry run: the execution and its transfers are marked `SIMULATION` and no
    /// money moves. Works on deactivated rules; never approval-gated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simulation: Option<bool>,
    /// Dry-run only: replaces the source's real balance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simulated_source_balance: Option<Cents>,
    /// Dry-run only: added to the balance, modelling a deposit that hasn't
    /// landed (how to preview an `ON_FUNDS_TRANSFERRED` rule).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simulated_incoming_funds: Option<Cents>,
    /// Shown to the human approver when approval is required.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_for_approval: Option<String>,
}

impl TriggerRuleRequest {
    /// A dry run with no balance overrides.
    pub fn simulation() -> Self {
        Self {
            simulation: Some(true),
            ..Self::default()
        }
    }

    pub fn validate(&self) -> ModelResult<()> {
        let negative = [
            ("execute_amount", self.execute_amount),
            ("simulated_source_balance", self.simulated_source_balance),
            ("simulated_incoming_funds", self.simulated_incoming_funds),
        ]
        .into_iter()
        .find(|(_, v)| v.is_some_and(|v| v < 0));
        match negative {
            Some((field, _)) => Err(invalid(format!("{field} must be >= 0"))),
            None => Ok(()),
        }
    }
}

/// `202` data of `POST /rules/{id}/trigger`. Execution is asynchronous: poll
/// `execution_id` for the outcome.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerRuleResponse {
    pub execution_id: RuleExecutionId,
    /// `Unknown` when absent, so a missing field can never turn an accepted
    /// trigger into a client error.
    #[serde(default)]
    pub status: RuleExecutionStatus,
    #[serde(default)]
    pub hold_reason: Option<HoldReason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_for_approval: Option<String>,
    /// Set while on hold for approval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_url: Option<String>,
}

pub type RulesData = Paginated<RuleSummary>;
pub type RuleExecutionsData = Paginated<RuleExecutionSummary>;
