use sequence_rs_http::{Method, Query, RetryClass};
use sequence_rs_model::financial_profile::{FinancialProfileResponse, FinancialProfileStatus};

use crate::{ClientResult, Sequence};

impl Sequence {
    /// `GET /financial-profile`: income, spending and recurring-bill figures
    /// derived from connected accounts. Requires `READ_FINANCIAL_PROFILE`.
    /// Returns [`FinancialProfileStatus::Processing`] until the report exists.
    pub async fn financial_profile(&self) -> ClientResult<FinancialProfileStatus> {
        // This endpoint's envelope differs: `status` sits beside a nullable `data`.
        let body = self
            .execute(
                Method::GET,
                &["financial-profile"],
                &Query::new(),
                None,
                RetryClass::Safe,
                None,
            )
            .await?;
        let resp: FinancialProfileResponse = serde_json::from_str(&body)?;
        Ok(match resp.data {
            Some(profile) => FinancialProfileStatus::Ready(Box::new(profile)),
            None => FinancialProfileStatus::Processing,
        })
    }
}
