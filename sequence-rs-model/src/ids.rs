//! Typed identifiers. Each id is a distinct newtype over `String`, so passing a
//! `RuleId` where an `AccountId` is expected fails to compile. The inner type is
//! `String`, not `Uuid`: the spec leaves several ids (`Transfer.id`,
//! `AccountSummary.id`, `organizationId`) without `format: uuid`.

use std::borrow::Borrow;
use std::fmt;
use std::ops::Deref;

use serde::{Deserialize, Serialize};

macro_rules! id_newtype {
    ($($(#[$meta:meta])* $name:ident;)+) => {$(
        $(#[$meta])*
        #[derive(
            Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            pub fn new(id: impl Into<String>) -> Self {
                Self(id.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }

            pub fn into_inner(self) -> String {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl Deref for $name {
            type Target = str;

            fn deref(&self) -> &str {
                &self.0
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl Borrow<str> for $name {
            fn borrow(&self) -> &str {
                &self.0
            }
        }

        impl From<String> for $name {
            fn from(id: String) -> Self {
                Self(id)
            }
        }

        impl From<&str> for $name {
            fn from(id: &str) -> Self {
                Self(id.to_owned())
            }
        }

        impl From<&String> for $name {
            fn from(id: &String) -> Self {
                Self(id.clone())
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> Self {
                id.0
            }
        }

        impl PartialEq<str> for $name {
            fn eq(&self, other: &str) -> bool {
                self.0 == other
            }
        }

        impl PartialEq<&str> for $name {
            fn eq(&self, other: &&str) -> bool {
                self.0 == *other
            }
        }

        impl PartialEq<String> for $name {
            fn eq(&self, other: &String) -> bool {
                &self.0 == other
            }
        }
    )+};
}

id_newtype! {
    /// A pod, income source, or connected external account.
    AccountId;
    /// A legal entity (individual or business) that owns accounts.
    BeneficiaryId;
    /// A rule (money flow).
    RuleId;
    /// One run of a rule.
    RuleExecutionId;
    /// A transfer (money movement where a Sequence account is a party).
    TransferId;
    /// A card transaction (`GET /card-transactions`).
    TransactionId;
    /// A transaction on a connected external account.
    ExternalTransactionId;
    /// A debit card or Omni Card.
    CardId;
    /// An API audit-log entry.
    AuditLogId;
    /// An API key, as recorded in the audit log.
    ApiKeyId;
    /// The organization a financial profile belongs to.
    OrganizationId;
    /// A webhook event. Stable across delivery retries, so it doubles as a dedupe key.
    WebhookEventId;
}
