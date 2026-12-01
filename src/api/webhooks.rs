use sequence_rs_model::external_transaction::ExternalTransaction;
use sequence_rs_model::transaction::Transaction;
use sequence_rs_model::transfer::Transfer;
use sequence_rs_model::webhook::{WebhookEvent, WebhookResourceType};

use crate::{ClientError, ClientResult, Sequence};

/// The current state of the resource a webhook event points at.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum WebhookResourceData {
    Transfer(Box<Transfer>),
    CardTransaction(Box<Transaction>),
    ExternalTransaction(Box<ExternalTransaction>),
}

impl Sequence {
    /// Fetch the resource behind a verified webhook event. Payloads carry ids
    /// only, so this is the usual next step in a handler.
    pub async fn fetch_webhook_resource(
        &self,
        event: &WebhookEvent,
    ) -> ClientResult<WebhookResourceData> {
        let id = event.resource.id.as_str();
        Ok(match event.resource.resource_type {
            WebhookResourceType::Transfer => {
                WebhookResourceData::Transfer(Box::new(self.transfer(&id.into()).await?))
            }
            WebhookResourceType::CardTransaction => WebhookResourceData::CardTransaction(Box::new(
                self.card_transaction(&id.into()).await?,
            )),
            WebhookResourceType::ExternalTransaction => WebhookResourceData::ExternalTransaction(
                Box::new(self.external_transaction(&id.into()).await?),
            ),
            _ => {
                return Err(ClientError::InvalidParameter(format!(
                    "webhook resource type not supported by this crate version: {id}"
                )));
            }
        })
    }
}
