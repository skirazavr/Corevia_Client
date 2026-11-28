use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::companies::{
    build_company_payload, parse_companies, parse_company, translate_company_error, CompanyEntry,
    CompanyFormInput,
};
use reqwest::Method;
use serde_json::json;

const COMPANIES_QUERY: &str = "query { companySettings { id name registrationNumber vatId registrationAddress phone email bankName bankAccount bankAddress bic signatory country } }";

impl ApiClient {
    pub async fn companies(&self) -> Result<Vec<CompanyEntry>> {
        let data = self
            .graphql(COMPANIES_QUERY, json!({}))
            .await
            .map_err(|e| anyhow!("{}", translate_company_error(&e.to_string())))?;
        Ok(parse_companies(&data))
    }

    pub async fn create_company(&self, input: &CompanyFormInput) -> Result<CompanyEntry> {
        let payload = build_company_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        let value = self
            .send_authenticated(Method::POST, "/api/company-settings", Some(payload))
            .await
            .map_err(|e| anyhow!("{}", translate_company_error(&e.to_string())))?;
        Ok(parse_company(&value))
    }

    pub async fn update_company(
        &self,
        id: &str,
        input: &CompanyFormInput,
    ) -> Result<CompanyEntry> {
        let payload = build_company_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        let value = self
            .send_authenticated(
                Method::PUT,
                &format!("/api/company-settings/{id}"),
                Some(payload),
            )
            .await
            .map_err(|e| anyhow!("{}", translate_company_error(&e.to_string())))?;
        Ok(parse_company(&value))
    }

    pub async fn delete_company(&self, id: &str) -> Result<()> {
        self.send_authenticated(
            Method::DELETE,
            &format!("/api/company-settings/{id}"),
            None,
        )
        .await
        .map_err(|e| anyhow!("{}", translate_company_error(&e.to_string())))?;
        Ok(())
    }
}
