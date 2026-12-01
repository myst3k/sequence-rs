//! `GET /financial-profile`: a server-side aggregate of income, recurring
//! bills, fees, savings, cash flow and discretionary spend. Never raw
//! transactions.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::common::Cents;
pub use crate::ids::OrganizationId;

/// What `GET /financial-profile` returns: the report once it exists, or a
/// marker that it's still being built.
#[derive(Debug, Clone, PartialEq)]
pub enum FinancialProfileStatus {
    Ready(Box<FinancialProfile>),
    /// The report is still being generated; poll again later.
    Processing,
}

/// The raw response body. Unlike every other endpoint, `status` sits beside
/// `data`, and `data` is `null` while processing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinancialProfileResponse {
    pub status: FinancialProfileState,
    pub data: Option<FinancialProfile>,
    pub request_id: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum FinancialProfileState {
    Completed,
    Processing,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinancialProfile {
    pub organization_id: OrganizationId,
    /// When the report was generated.
    pub created_at: Timestamp,
    /// Trailing months of transaction history analyzed.
    pub window_months: u32,
    pub insights: FinancialInsights,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinancialInsights {
    pub kpis: Kpis,
    pub typical_month: TypicalMonth,
    pub money_in: MoneyIn,
    pub money_out: MoneyOut,
    pub recurring_charges: RecurringCharges,
    pub category_breakdown: CategoryBreakdown,
    pub vitals: Vitals,
    pub opportunities: Opportunities,
    /// Timestamp of the balance behind `vitals.emergency_runway`; provider
    /// balances can lag 48 to 72 hours.
    pub balance_as_of: Option<Timestamp>,
    /// One entry per domain. Look up a field's confidence by matching its
    /// `domain` (see [`FinancialInsights::confidence`]).
    pub confidences: Vec<Confidence>,
}

impl FinancialInsights {
    /// Confidence for a domain, e.g. `insights.confidence(vitals.savings_rate.domain)`.
    pub fn confidence(&self, domain: InsightDomain) -> Option<ConfidenceLevel> {
        self.confidences
            .iter()
            .find(|c| c.domain == domain)
            .map(|c| c.level)
    }
}

/// The confidence domain a figure belongs to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum InsightDomain {
    Cashflow,
    Income,
    Bills,
    Fees,
    DiscretionarySpend,
    Savings,
    Balance,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum ConfidenceLevel {
    High,
    Medium,
    Low,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confidence {
    pub domain: InsightDomain,
    pub level: ConfidenceLevel,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Kpis {
    pub months_analyzed: u32,
    pub accounts_count: u32,
    pub transactions_count: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypicalMonth {
    pub domain: InsightDomain,
    pub months: Vec<MonthlyCashflow>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthlyCashflow {
    pub year: i32,
    /// 1 to 12.
    pub month: u8,
    pub inflow_cents: Cents,
    pub outflow_cents: Cents,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoneyIn {
    pub domain: InsightDomain,
    pub by_source: Vec<IncomeStream>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncomeStream {
    pub name: String,
    /// Plaid `RecurringTransactionFrequency` (e.g. `BIWEEKLY`), or `IRREGULAR`.
    pub frequency: String,
    pub amount_in_cents: Cents,
    /// Share of total money in, 0 to 100.
    pub percentage: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoneyOut {
    pub domain: InsightDomain,
    pub by_merchant: Vec<MerchantSpend>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MerchantSpend {
    pub name: String,
    pub count: u32,
    pub avg_amount_in_cents: Cents,
    pub total_amount_in_cents: Cents,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurringCharges {
    pub domain: InsightDomain,
    pub charges: Vec<RecurringCharge>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurringCharge {
    pub name: String,
    /// Plaid `RecurringTransactionFrequency`.
    pub frequency: String,
    pub amount_in_cents: Cents,
    pub status: RecurringChargeStatus,
}

/// Plaid's confidence in a recurring stream.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum RecurringChargeStatus {
    Mature,
    /// Lower confidence; deprioritize in cancellation suggestions.
    EarlyDetection,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryBreakdown {
    pub domain: InsightDomain,
    pub total_monthly_spending_in_cents: Cents,
    pub buckets: Vec<CategoryBucket>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryBucket {
    pub key: FinancialProfileCategoryBucketKey,
    pub label: String,
    pub amount_in_cents: Cents,
    pub percentage: i32,
}

/// Spend category, shared with [`crate::external_transaction::ExternalTransaction::category`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum FinancialProfileCategoryBucketKey {
    RentAndUtilities,
    FoodAndDrink,
    Shopping,
    Transportation,
    Health,
    ServicesAndSubscriptions,
    LoanPayments,
    Other,
    #[default]
    #[serde(other)]
    Unknown,
}

/// Each vital belongs to its own confidence domain (carried on the field).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vitals {
    pub income_stability: PercentageInsight,
    pub savings_rate: PercentageInsight,
    pub emergency_runway: MonthsInsight,
    pub short_term_debt: PercentageInsight,
    pub cash_flow_cushion: MultipleInsight,
}

/// Each opportunity belongs to its own confidence domain (carried on the field).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Opportunities {
    pub fees_total: CentsInsight,
    pub unearned_interest_per_year: CentsInsight,
    pub monthly_savings: CentsInsight,
    pub recurring_monthly_total: CentsInsight,
    pub recurring: CountInsight,
    pub cancel_two_subscriptions: ListInsight,
    pub cancel_two_annual_savings: CentsInsight,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PercentageInsight {
    pub percentage: i32,
    pub domain: InsightDomain,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct MonthsInsight {
    pub months: f64,
    pub domain: InsightDomain,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct MultipleInsight {
    pub multiple: f64,
    pub domain: InsightDomain,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CentsInsight {
    pub cents: Cents,
    pub domain: InsightDomain,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CountInsight {
    pub count: u32,
    pub domain: InsightDomain,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListInsight {
    pub value: Vec<String>,
    pub domain: InsightDomain,
}
