use jiff::Timestamp;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Money amounts in the Sequence API are integer cents.
pub type Cents = i64;

/// Pagination metadata. The API exposes no `total`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pagination {
    pub page: u32,
    pub page_size: u32,
    /// Whether another page exists. Older responses omit it, so it defaults to
    /// `false`; the `*_stream` helpers then fall back to "a full page continues".
    #[serde(default)]
    pub has_next_page: bool,
}

/// The `data` of a paginated list response.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Paginated<T> {
    pub items: Vec<T>,
    pub pagination: Pagination,
    /// The date range actually queried. Only the audit-log and
    /// external-transaction lists send it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<DateWindow>,
}

/// The date range a time-bounded list actually queried. A `from` older than
/// the 90-day limit is clamped rather than rejected; `truncated` says so.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DateWindow {
    pub from: Timestamp,
    pub to: Timestamp,
    /// `true` when `from` was clamped to 90 days ago and older records were left out.
    pub truncated: bool,
}

/// Envelope wrapping every successful response.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiResponse<T> {
    pub data: T,
    /// Handle for the request; include it when reporting an issue.
    pub request_id: String,
    /// Non-fatal notices, e.g. a `DEPRECATION` for a status being phased out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<ResponseWarning>,
}

/// A non-fatal notice about a response. New codes may appear as the API evolves.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResponseWarning {
    pub code: String,
    pub message: String,
}

/// Why a transfer or rule execution is on hold.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum HoldReason {
    /// Waiting for a human to approve or deny it in the Sequence app.
    Approval,
    /// Scheduled or deposit-triggered rule executions only: the source was
    /// empty when the execution was planned. It runs once a deposit covers it,
    /// and fails if none does within 72 hours.
    AwaitingFunds,
    /// A reason added after this crate version.
    #[default]
    #[serde(other)]
    Unknown,
}

/// Whether a transfer or rule execution moved real money or was a dry run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum ExecutionMode {
    /// Real money movement. Also what older responses that omit the field mean.
    #[default]
    Live,
    /// Dry run; no money moved.
    Simulation,
    /// A mode added after this crate version.
    #[serde(other)]
    Unknown,
}

/// `executionMode` filter for the transfer and rule-execution lists (the spec
/// names it after rule executions but uses it for both). The API defaults to
/// `LIVE`, so dry runs stay invisible unless asked for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RuleExecutionListMode {
    /// Real executions only (the API default).
    #[default]
    Live,
    /// Dry runs only.
    Simulation,
    /// Both.
    All,
}

/// A field in a partial update: leave it alone, clear it to `null`, or set it.
///
/// Serialize with `#[serde(default, skip_serializing_if = "Patch::is_keep")]`
/// so `Keep` omits the field entirely.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Patch<T> {
    #[default]
    Keep,
    Clear,
    Set(T),
}

impl<T> Patch<T> {
    pub fn is_keep(&self) -> bool {
        matches!(self, Patch::Keep)
    }
}

impl<T> From<Option<T>> for Patch<T> {
    /// `Some` sets the field, `None` clears it.
    fn from(value: Option<T>) -> Self {
        match value {
            Some(v) => Patch::Set(v),
            None => Patch::Clear,
        }
    }
}

impl<T: Serialize> Serialize for Patch<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Patch::Set(v) => serializer.serialize_some(v),
            Patch::Keep | Patch::Clear => serializer.serialize_none(),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Patch<T> {
    /// A present field is `Set` or `Clear`; an absent one needs
    /// `#[serde(default)]` to become `Keep`.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Option::<T>::deserialize(deserializer)?.into())
    }
}
