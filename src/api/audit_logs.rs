use sequence_rs_model::audit_log::AuditLogData;

use super::QueryBuilder;
use crate::params::ListAuditLogParams;
use crate::{ClientResult, Sequence};

impl Sequence {
    /// `GET /audit-logs`: API calls made with the organization's keys.
    /// Requires `READ_AUDIT_LOGS`. `from` is clamped to 90 days ago; the page's
    /// `window.truncated` says when.
    pub async fn audit_logs(&self, params: &ListAuditLogParams) -> ClientResult<AuditLogData> {
        let query = QueryBuilder::new()
            .opt("apiKeyId", params.api_key_id.as_ref())
            .opt_enum("action", params.action)?
            .opt("from", params.from)
            .opt("to", params.to)
            .page(params.page, params.page_size)
            .build();
        self.get(&["audit-logs"], &query).await
    }
}
