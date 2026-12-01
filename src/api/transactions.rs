use sequence_rs_http::Query;
use sequence_rs_model::external_transaction::{
    ExternalTransaction, ExternalTransactionId, ExternalTransactionsData,
};
use sequence_rs_model::ids::AccountId;
use sequence_rs_model::transaction::{Transaction, TransactionId, TransactionsData};

use super::QueryBuilder;
use crate::params::{ListCardTransactionsParams, ListExternalTransactionsParams};
use crate::{ClientResult, Sequence};

impl Sequence {
    /// `GET /card-transactions`: settled card purchases, refunds and payouts
    /// funded by `account_id`. The only way to see card spend:
    /// [`account_transfers`](Self::account_transfers) excludes it.
    pub async fn card_transactions(
        &self,
        account_id: &AccountId,
        params: &ListCardTransactionsParams,
    ) -> ClientResult<TransactionsData> {
        let query = QueryBuilder::new()
            .push("accountId", account_id)
            .opt("cardId", params.card_id.as_ref())
            .opt("from", params.from)
            .opt("to", params.to)
            .page(params.page, params.page_size)
            .build();
        self.get(&["card-transactions"], &query).await
    }

    /// `GET /card-transactions/{id}`.
    pub async fn card_transaction(&self, id: &TransactionId) -> ClientResult<Transaction> {
        self.get(&["card-transactions", id], &Query::new()).await
    }

    /// `GET /external-transactions`: transactions on one or more connected
    /// external accounts. `account_ids` must not be empty. The page's `window`
    /// reports when `from` was clamped to 90 days.
    pub async fn external_transactions(
        &self,
        account_ids: &[AccountId],
        params: &ListExternalTransactionsParams,
    ) -> ClientResult<ExternalTransactionsData> {
        let query = QueryBuilder::new()
            .many("accountIds", account_ids)?
            .opt_enum("direction", params.direction)?
            .opt_enum("status", params.status)?
            .opt("from", params.from)
            .opt("to", params.to)
            .page(params.page, params.page_size)
            .build();
        self.get(&["external-transactions"], &query).await
    }

    /// `GET /external-transactions/{id}`.
    pub async fn external_transaction(
        &self,
        id: &ExternalTransactionId,
    ) -> ClientResult<ExternalTransaction> {
        self.get(&["external-transactions", id], &Query::new())
            .await
    }
}
