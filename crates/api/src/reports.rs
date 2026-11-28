use crate::client::ApiClient;
use anyhow::Result;
use corevia_core::reports::{server_message, AnnualReportData, GenerateOutcome};
use serde_json::{json, Value};
use std::time::Duration;

const ANNUAL_QUERY: &str = "query($year: Int!) { annualReport(year: $year) { id year totalClients newClients totalOrders completedOrders cancelledOrders openOrders totalOrderAmount completedOrderAmount averageOrderAmount mostExpensiveOrderNumber mostExpensiveOrderAmount cheapestOrderNumber cheapestOrderAmount createdAt updatedAt } }";
const MONTHLY_QUERY: &str = "query($year: Int!) { annualMonthlyReports(year: $year) { id annualReportId year month totalClients newClients totalOrders newOrders completedOrders cancelledOrders openOrders totalOrderAmount completedOrderAmount averageOrderAmount mostExpensiveOrderNumber mostExpensiveOrderAmount cheapestOrderNumber cheapestOrderAmount createdAt updatedAt } }";

impl ApiClient {
    pub async fn load_annual_report(&self, year: i32) -> Result<AnnualReportData> {
        let data = self.graphql(ANNUAL_QUERY, json!({ "year": year })).await?;

        let annual = data
            .get("annualReport")
            .filter(|value| !value.is_null())
            .cloned();

        let Some(annual) = annual else {
            return Ok(AnnualReportData::default());
        };

        let monthly = self.graphql(MONTHLY_QUERY, json!({ "year": year })).await?;

        let monthly = monthly
            .get("annualMonthlyReports")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        Ok(AnnualReportData::new(Some(annual), monthly))
    }

    pub async fn generate_annual_report(&self, year: i32, regenerate: bool) -> GenerateOutcome {
        let path = if regenerate {
            format!("/api/reports/annual/{year}/regenerate")
        } else {
            format!("/api/reports/annual/{year}")
        };

        let (status, body) = match self.post_for_status(&path).await {
            Ok(response) => response,
            Err(error) => return GenerateOutcome::Failed(error.to_string()),
        };

        match status {
            200..=299 => {
                tokio::time::sleep(Duration::from_millis(500)).await;
                match self.load_annual_report(year).await {
                    Ok(report) => GenerateOutcome::Done(report),
                    Err(error) => GenerateOutcome::Failed(error.to_string()),
                }
            }
            401 => GenerateOutcome::Failed(corevia_core::i18n::t("reports.session_expired_please_sign_in_again").into()),
            403 => GenerateOutcome::Failed(corevia_core::i18n::t("reports.insufficient_permissions_to_generate_a_report").into()),
            409 if !regenerate => GenerateOutcome::Exists(
                server_message(&body).unwrap_or_else(|| {
                    corevia_core::i18n::tf(
                        "reports.report_for_already_exists_regenerate_it_current",
                        &[&year.to_string()],
                    )
                }),
            ),
            404 if regenerate => {
                GenerateOutcome::Failed(corevia_core::i18n::tf("reports.report_for_not_found", &[&year.to_string()]))
            }
            _ => GenerateOutcome::Failed(server_message(&body).unwrap_or_else(|| {
                if regenerate {
                    corevia_core::i18n::t("reports.failed_to_regenerate_report").into()
                } else {
                    corevia_core::i18n::t("reports.failed_to_start_report_generation").into()
                }
            })),
        }
    }
}
