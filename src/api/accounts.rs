use sequence_rs_http::{Method, Query};
use sequence_rs_model::account::{
    Account, AccountId, AccountsData, BalanceHistory, BalanceSnapshot, BeneficiariesData,
    CreateAccountRequest,
};
use sequence_rs_model::transfer::TransfersData;

use super::QueryBuilder;
use crate::params::{
    BalanceHistoryParams, ListAccountTransfersParams, ListAccountsParams, ListBeneficiariesParams,
};
use crate::{ClientResult, Sequence};

impl Sequence {
    /// `GET /accounts`: income sources, pods and connected external accounts.
    /// Requires `READ_ACCOUNTS`. Summaries carry no balances or account numbers;
    /// use [`account`](Self::account) for those.
    pub async fn accounts(&self, params: &ListAccountsParams) -> ClientResult<AccountsData> {
        let query = QueryBuilder::new()
            .opt_enum("type", params.account_type)?
            .opt_enum("state", params.state)?
            .page(params.page, params.page_size)
            .build();
        self.get(&["accounts"], &query).await
    }

    /// `GET /accounts/{id}`: one account with balance and (masked) account
    /// numbers. Requires `READ_ACCOUNTS` on the account.
    pub async fn account(&self, id: &AccountId) -> ClientResult<Account> {
        self.get(&["accounts", id], &Query::new()).await
    }

    /// `GET /accounts/{id}/history`: one balance snapshot per day, oldest first.
    /// Never triggers a live refresh; history starts the day Sequence first
    /// saw the account. Manual accounts answer `400 BALANCE_HISTORY_NOT_SUPPORTED`.
    pub async fn account_balance_history(
        &self,
        id: &AccountId,
        params: &BalanceHistoryParams,
    ) -> ClientResult<Vec<BalanceSnapshot>> {
        let query = QueryBuilder::new()
            .opt("from", params.from)
            .opt("to", params.to)
            .build();
        let history: BalanceHistory = self.get(&["accounts", id, "history"], &query).await?;
        Ok(history.balances)
    }

    /// `POST /accounts`: create a pod or income source. Requires `CREATE_ACCOUNTS`.
    ///
    /// The server ignores idempotency keys here, so this call is never retried
    /// after it may have reached the server (a retry would create a second
    /// account). On a timeout or `5xx`, list accounts before trying again.
    pub async fn create_account(&self, request: &CreateAccountRequest) -> ClientResult<Account> {
        request.validate()?;
        self.write_unsafe(Method::POST, &["accounts"], request)
            .await
    }

    /// `GET /beneficiaries`: the legal entities that own accounts, for
    /// `CreateAccountRequest::beneficiary_id`. Needs no permission.
    pub async fn beneficiaries(
        &self,
        params: &ListBeneficiariesParams,
    ) -> ClientResult<BeneficiariesData> {
        let query = QueryBuilder::new()
            .page(params.page, params.page_size)
            .build();
        self.get(&["beneficiaries"], &query).await
    }

    /// `GET /accounts/{accountId}/transfers`: transfers in or out of one
    /// account, newest first. Requires `READ_TRANSFERS` on the account.
    pub async fn account_transfers(
        &self,
        account_id: &AccountId,
        params: &ListAccountTransfersParams,
    ) -> ClientResult<TransfersData> {
        let query = QueryBuilder::new()
            .opt_enum("accountRole", params.account_role)?
            .opt_enum("direction", params.direction)?
            .opt_enum("status", params.status)?
            .opt_enum("executionMode", params.execution_mode)?
            .opt_enum("origin", params.origin)?
            .opt("from", params.from)
            .opt("to", params.to)
            .opt("ruleExecutionId", params.rule_execution_id.as_ref())
            .page(params.page, params.page_size)
            .build();
        self.get(&["accounts", account_id, "transfers"], &query)
            .await
    }
}
