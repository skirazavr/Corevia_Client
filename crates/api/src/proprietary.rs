//! Proprietary platform API endpoints on `ApiClient`:
//! - Cryptographic Document Verification (`/api/documents/verifications/**`)
//! - Margin Guard (`/api/orders/margin/**`)
//! - AI Order Intake (`/api/ai/intake/order`)
//! - Proactive Deal Copilot (`/api/ai/copilot/**`)

use crate::client::ApiClient;
use anyhow::Result;
use reqwest::Method;
use serde_json::{json, Value};

impl ApiClient {
    /// Issues a cryptographic document verification token and returns the server verification view.
    pub async fn issue_document_verification(
        &self,
        document_type: &str,
        entity_id: i64,
        document_number: &str,
        client_name: &str,
        total_amount: f64,
        currency: &str,
    ) -> Result<Value> {
        self.send_authenticated(
            Method::POST,
            "/api/documents/verifications",
            Some(json!({
                "documentType": document_type,
                "entityId": entity_id,
                "documentNumber": document_number,
                "clientName": client_name,
                "totalAmount": total_amount,
                "currency": currency,
            })),
        )
        .await
    }

    /// Revokes the active cryptographic verification certificate for the given document.
    pub async fn revoke_document_verification(
        &self,
        document_type: &str,
        entity_id: i64,
    ) -> Result<Value> {
        self.send_authenticated(
            Method::POST,
            &format!("/api/documents/verifications/{document_type}/{entity_id}/revoke"),
            None,
        )
        .await
    }

    /// Lists recent document verification records.
    pub async fn list_document_verifications(&self) -> Result<Value> {
        self.send_authenticated(Method::GET, "/api/documents/verifications", None)
            .await
    }

    /// Previews live commercial margin for a draft order's line items.
    pub async fn preview_order_margin(
        &self,
        company_id: Option<i64>,
        items: Value,
    ) -> Result<Value> {
        self.send_authenticated(
            Method::POST,
            "/api/orders/margin/preview",
            Some(json!({
                "companyId": company_id,
                "items": items,
            })),
        )
        .await
    }

    /// Lists margin approval requests filtered by status (`"PENDING"`, `"ALL"`, etc.).
    pub async fn list_margin_approvals(&self, status: &str) -> Result<Value> {
        self.send_authenticated(
            Method::GET,
            &format!("/api/orders/margin/approvals?status={status}"),
            None,
        )
        .await
    }

    /// Approves or rejects a pending margin approval request.
    pub async fn decide_margin_approval(
        &self,
        approval_id: i64,
        approve: bool,
        comment: Option<&str>,
    ) -> Result<Value> {
        let action = if approve { "approve" } else { "reject" };
        self.send_authenticated(
            Method::POST,
            &format!("/api/orders/margin/approvals/{approval_id}/{action}"),
            Some(json!({ "comment": comment })),
        )
        .await
    }

    /// Parses raw customer request text into a structured pre-filled order draft.
    pub async fn intake_order_text(&self, text: &str) -> Result<Value> {
        self.send_authenticated(
            Method::POST,
            "/api/ai/intake/order",
            Some(json!({ "text": text })),
        )
        .await
    }

    /// Lists active proactive Deal Copilot insights.
    pub async fn list_copilot_insights(&self) -> Result<Value> {
        self.send_authenticated(Method::GET, "/api/ai/copilot/insights", None)
            .await
    }

    /// Triggers a fresh Deal Copilot analysis pass on the backend.
    pub async fn refresh_copilot_insights(&self) -> Result<Value> {
        self.send_authenticated(Method::POST, "/api/ai/copilot/refresh", None)
            .await
    }

    /// Dismisses a Deal Copilot insight by ID.
    pub async fn dismiss_copilot_insight(&self, insight_id: i64) -> Result<()> {
        self.send_authenticated(
            Method::POST,
            &format!("/api/ai/copilot/insights/{insight_id}/dismiss"),
            None,
        )
        .await?;
        Ok(())
    }

    /// Fetches a 1-click repeat order draft for a client based on their latest order.
    pub async fn get_repeat_order_draft(&self, client_id: i64) -> Result<Value> {
        self.send_authenticated(
            Method::GET,
            &format!("/api/ai/copilot/clients/{client_id}/repeat-draft"),
            None,
        )
        .await
    }

    /// Replays a single queued offline mutation against the backend.
    pub async fn replay_offline_mutation(
        &self,
        mutation: &corevia_core::offline_queue::QueuedMutation,
    ) -> Result<Value> {
        let method = Method::from_bytes(mutation.method.as_bytes())?;
        self.send_authenticated(method, &mutation.path, Some(mutation.payload.clone()))
            .await
    }
}
