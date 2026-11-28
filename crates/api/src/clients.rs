use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::clients::{
    build_agreement_payload, build_client_payload, parse_agreement, parse_client,
    parse_client_advance_rest, parse_client_agreements, parse_client_orders, parse_clients,
    translate_client_error, AgreementFormInput, ClientAgreementEntry, ClientEntry, ClientFormInput,
    ClientOrderEntry,
};
use reqwest::Method;
use serde_json::json;

const CLIENTS_QUERY: &str = "query { clients { id name vatId registrationNumber country address email phone signatory createdAt updatedAt } }";
const CLIENT_ORDERS_QUERY: &str = "query ClientOrders($id: ID!) { client(id: $id) { id orders { id orderNumber status totalAmount createdAt } } }";

impl ApiClient {
    pub async fn clients(&self) -> Result<Vec<ClientEntry>> {
        let data = self
            .graphql(CLIENTS_QUERY, json!({}))
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(parse_clients(&data))
    }

    pub async fn create_client(&self, input: &ClientFormInput) -> Result<ClientEntry> {
        let payload = build_client_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        let value = self
            .send_authenticated(Method::POST, "/api/clients", Some(payload))
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(parse_client(&value))
    }

    pub async fn update_client(&self, id: &str, input: &ClientFormInput) -> Result<ClientEntry> {
        let payload = build_client_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        let value = self
            .send_authenticated(Method::PUT, &format!("/api/clients/{id}"), Some(payload))
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(parse_client(&value))
    }

    pub async fn delete_client(&self, id: &str) -> Result<()> {
        self.send_authenticated(Method::DELETE, &format!("/api/clients/{id}"), None)
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(())
    }

    pub async fn client_advance_eur(&self, client_id: &str) -> Result<f64> {
        let value = self
            .send_authenticated(
                Method::GET,
                &format!("/api/payments/clients/{client_id}/advance?currency=EUR"),
                None,
            )
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(parse_client_advance_rest(&value))
    }

    pub async fn client_agreements(&self, client_id: &str) -> Result<Vec<ClientAgreementEntry>> {
        let value = self
            .send_authenticated(
                Method::GET,
                &format!("/api/clients/{client_id}/agreements"),
                None,
            )
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(parse_client_agreements(&value))
    }

    pub async fn client_orders(&self, client_id: &str) -> Result<Vec<ClientOrderEntry>> {
        let data = self
            .graphql(CLIENT_ORDERS_QUERY, json!({ "id": client_id }))
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(parse_client_orders(&data))
    }

    pub async fn create_client_agreement(
        &self,
        client_id: &str,
        input: &AgreementFormInput,
    ) -> Result<ClientAgreementEntry> {
        let payload = build_agreement_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        let value = self
            .send_authenticated(
                Method::POST,
                &format!("/api/clients/{client_id}/agreements"),
                Some(payload),
            )
            .await
            .map_err(|e| anyhow!("{}", translate_client_error(&e.to_string())))?;
        Ok(parse_agreement(&value))
    }
}
