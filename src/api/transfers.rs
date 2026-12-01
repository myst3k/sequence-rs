use sequence_rs_http::Query;
use sequence_rs_model::ids::AccountId;
use sequence_rs_model::transfer::{CreateTransferRequest, Transfer, TransferId, TransfersData};

use super::QueryBuilder;
use crate::params::ListTransfersParams;
use crate::{ClientResult, Sequence};

impl Sequence {
    /// `GET /transfers`: transfers where any of `account_ids` is the source or
    /// destination, newest first. Requires `READ_TRANSFERS` on every id.
    /// `account_ids` must not be empty.
    pub async fn transfers(
        &self,
        account_ids: &[AccountId],
        params: &ListTransfersParams,
    ) -> ClientResult<TransfersData> {
        let query = QueryBuilder::new()
            .many("accountIds", account_ids)?
            .opt_enum("direction", params.direction)?
            .opt_enum("status", params.status)?
            .opt_enum("executionMode", params.execution_mode)?
            .opt_enum("origin", params.origin)?
            .opt("from", params.from)
            .opt("to", params.to)
            .opt("ruleExecutionId", params.rule_execution_id.as_ref())
            .page(params.page, params.page_size)
            .build();
        self.get(&["transfers"], &query).await
    }

    /// `GET /transfers/{id}`. Right after `create_transfer` this can briefly
    /// answer `404 TRANSFER_NOT_FOUND`; retry shortly.
    pub async fn transfer(&self, id: &TransferId) -> ClientResult<Transfer> {
        self.get(&["transfers", id], &Query::new()).await
    }

    /// `POST /transfers`: move money between two accounts. Requires
    /// `MANUAL_TRANSFER` for the {source, destination} pair. Validated
    /// client-side first.
    ///
    /// Asynchronous: the transfer comes back `PROCESSING` (or on hold for
    /// approval); poll it or use [`wait_for_transfer`](Self::wait_for_transfer).
    /// Pass a stable `idempotency_key` (at most 36 characters) to dedupe
    /// repeated calls for 24 hours; with `None`, a one-off key protects this
    /// call's own retries only.
    pub async fn create_transfer(
        &self,
        request: &CreateTransferRequest,
        idempotency_key: Option<&str>,
    ) -> ClientResult<Transfer> {
        request.validate()?;
        self.write_keyed(&["transfers"], request, idempotency_key)
            .await
    }
}
