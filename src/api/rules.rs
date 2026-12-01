use sequence_rs_http::{Method, Query};
use sequence_rs_model::rule::{
    CreateRuleRequest, Rule, RuleExecution, RuleExecutionId, RuleExecutionsData, RuleId, RulesData,
    TriggerRuleRequest, TriggerRuleResponse, UpdateRuleRequest,
};

use super::QueryBuilder;
use crate::params::{ListRuleExecutionsParams, ListRulesParams};
use crate::{ClientResult, Sequence};

impl Sequence {
    /// `GET /rules`. Requires `READ_RULES`.
    pub async fn rules(&self, params: &ListRulesParams) -> ClientResult<RulesData> {
        let query = QueryBuilder::new()
            .opt("sourceId", params.source_id.as_ref())
            .page(params.page, params.page_size)
            .build();
        self.get(&["rules"], &query).await
    }

    /// `GET /rules/{id}`: the full rule with steps, conditions and actions.
    /// Rules the API can't represent answer `403 INVALID_RULE`.
    pub async fn rule(&self, id: &RuleId) -> ClientResult<Rule> {
        self.get(&["rules", id], &Query::new()).await
    }

    /// `POST /rules`: create a rule. It lands `DISABLED` until a human
    /// activates it in the app. Requires `CREATE_AND_EDIT_RULES`.
    ///
    /// Not deduped by the server, so never retried after it may have arrived.
    pub async fn create_rule(&self, request: &CreateRuleRequest) -> ClientResult<Rule> {
        request.validate()?;
        self.write_unsafe(Method::POST, &["rules"], request).await
    }

    /// `PATCH /rules/{id}`: update an inactive rule. An active one answers
    /// `409 RULE_ACTIVE`: deactivate it in the app, update, then reactivate.
    pub async fn update_rule(
        &self,
        id: &RuleId,
        request: &UpdateRuleRequest,
    ) -> ClientResult<Rule> {
        request.validate()?;
        self.write_unsafe(Method::PATCH, &["rules", id], request)
            .await
    }

    /// `POST /rules/{id}/trigger`: run a rule now. Requires `TRIGGER_RULES`.
    ///
    /// Asynchronous: poll the returned `execution_id` (see
    /// [`wait_for_rule_execution`](Self::wait_for_rule_execution)). With
    /// approval required, the status comes back on hold with an `approval_url`.
    ///
    /// Pass a stable `idempotency_key` (at most 36 characters) to dedupe
    /// repeated calls for the same intent for 24 hours. With `None`, a one-off
    /// key protects this call's own retries only.
    pub async fn trigger_rule(
        &self,
        id: &RuleId,
        request: &TriggerRuleRequest,
        idempotency_key: Option<&str>,
    ) -> ClientResult<TriggerRuleResponse> {
        request.validate()?;
        self.write_keyed(&["rules", id, "trigger"], request, idempotency_key)
            .await
    }

    /// `GET /rules/{ruleId}/executions`. Dry runs are hidden unless
    /// `execution_mode` asks for them.
    pub async fn rule_executions(
        &self,
        rule_id: &RuleId,
        params: &ListRuleExecutionsParams,
    ) -> ClientResult<RuleExecutionsData> {
        let query = QueryBuilder::new()
            .opt_enum("status", params.status)?
            .opt_enum("triggerType", params.trigger_type)?
            .opt_enum("executionMode", params.execution_mode)?
            .opt("from", params.from)
            .opt("to", params.to)
            .page(params.page, params.page_size)
            .build();
        self.get(&["rules", rule_id, "executions"], &query).await
    }

    /// `GET /rules/{ruleId}/executions/{id}`. Right after a trigger this can
    /// briefly answer `404 RULE_EXECUTION_NOT_FOUND`; retry shortly.
    pub async fn rule_execution(
        &self,
        rule_id: &RuleId,
        execution_id: &RuleExecutionId,
    ) -> ClientResult<RuleExecution> {
        self.get(
            &["rules", rule_id, "executions", execution_id],
            &Query::new(),
        )
        .await
    }
}
