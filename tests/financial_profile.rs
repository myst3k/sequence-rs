mod helpers;

use helpers::client;
use sequence_rs::model::financial_profile::{
    ConfidenceLevel, FinancialProfileStatus, InsightDomain, RecurringChargeStatus,
};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn completed() -> serde_json::Value {
    json!({
        "status": "COMPLETED",
        "requestId": "req-7001",
        "data": {
            "organizationId": "org_01HXYZEXAMPLE",
            "createdAt": "2026-07-28T14:32:00Z",
            "windowMonths": 6,
            "insights": {
                "kpis": { "monthsAnalyzed": 6, "accountsCount": 3, "transactionsCount": 412 },
                "typicalMonth": { "domain": "CASHFLOW", "months": [
                    { "year": 2026, "month": 2, "inflowCents": 420000, "outflowCents": 310000 }
                ] },
                "moneyIn": { "domain": "INCOME", "bySource": [
                    { "name": "Acme Corp Payroll", "frequency": "BIWEEKLY", "amountInCents": 245000, "percentage": 58 }
                ] },
                "moneyOut": { "domain": "CASHFLOW", "byMerchant": [
                    { "name": "Whole Foods", "count": 14, "avgAmountInCents": 6250, "totalAmountInCents": 87500 }
                ] },
                "recurringCharges": { "domain": "BILLS", "charges": [
                    { "name": "Netflix", "frequency": "MONTHLY", "amountInCents": 1549, "status": "MATURE" }
                ] },
                "categoryBreakdown": { "domain": "DISCRETIONARY_SPEND", "totalMonthlySpendingInCents": 340000, "buckets": [
                    { "key": "RENT_AND_UTILITIES", "label": "Rent and utilities", "amountInCents": 195000, "percentage": 57 }
                ] },
                "vitals": {
                    "incomeStability": { "percentage": 78, "domain": "INCOME" },
                    "savingsRate": { "percentage": 12, "domain": "SAVINGS" },
                    "emergencyRunway": { "months": 2.4, "domain": "BALANCE" },
                    "shortTermDebt": { "percentage": 18, "domain": "BILLS" },
                    "cashFlowCushion": { "multiple": 1.3, "domain": "CASHFLOW" }
                },
                "opportunities": {
                    "feesTotal": { "cents": 14500, "domain": "FEES" },
                    "unearnedInterestPerYear": { "cents": 5800, "domain": "SAVINGS" },
                    "monthlySavings": { "cents": 42000, "domain": "SAVINGS" },
                    "recurringMonthlyTotal": { "cents": 24548, "domain": "BILLS" },
                    "recurring": { "count": 8, "domain": "BILLS" },
                    "cancelTwoSubscriptions": { "value": ["Gym Membership", "Spotify"], "domain": "BILLS" },
                    "cancelTwoAnnualSavings": { "cents": 18700, "domain": "BILLS" }
                },
                "balanceAsOf": "2026-07-27T05:14:00Z",
                "confidences": [
                    { "domain": "CASHFLOW", "level": "HIGH" },
                    { "domain": "SAVINGS", "level": "MEDIUM" }
                ]
            }
        }
    })
}

#[tokio::test]
async fn completed_profile_is_ready() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/financial-profile"))
        .respond_with(ResponseTemplate::new(200).set_body_json(completed()))
        .mount(&server)
        .await;

    let FinancialProfileStatus::Ready(profile) =
        client(&server.uri()).financial_profile().await.unwrap()
    else {
        panic!("expected a ready profile");
    };
    let insights = &profile.insights;
    assert_eq!(profile.window_months, 6);
    assert_eq!(insights.vitals.emergency_runway.months, 2.4);
    assert_eq!(
        insights.recurring_charges.charges[0].status,
        RecurringChargeStatus::Mature
    );
    assert_eq!(
        insights.confidence(insights.vitals.savings_rate.domain),
        Some(ConfidenceLevel::Medium)
    );
    assert_eq!(insights.confidence(InsightDomain::Fees), None);
}

#[tokio::test]
async fn processing_profile_has_no_data() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/financial-profile"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "PROCESSING", "requestId": "req-7002", "data": null
        })))
        .mount(&server)
        .await;

    let status = client(&server.uri()).financial_profile().await.unwrap();
    assert_eq!(status, FinancialProfileStatus::Processing);
}
