//! HTTP client methods for CRM flexibility features: universal colored tags,
//! custom fields, 30-day recycle bin (trash), and AI 360-degree client summaries.
//!
//! All requests route through `ApiClient::dispatch` so session expiry events are handled
//! consistently, and mutating requests automatically attach the Spring Security CSRF header
//! returned by `ApiClient::csrf_header`.

use crate::client::{describe_http_error, ApiClient};
use corevia_core::flexibility::{
    ClientAiSummary, CustomFieldDefinitionEntry, CustomFieldValueEntry, TagEntry, TrashItemEntry,
};
use reqwest::header::ACCEPT;
use serde_json::{json, Value};
use std::collections::HashMap;

fn friendly_http_err(status: reqwest::StatusCode, body: &str) -> String {
    corevia_core::log_error!("api", "HTTP {}: {}", status.as_u16(), body);
    describe_http_error(status.as_u16(), body).to_string()
}

fn friendly_net_err(context: &str, err: impl std::fmt::Display) -> String {
    corevia_core::log_error!("api", "{context}: {err}");
    corevia_core::i18n::t("client.operation_failed_please_try_again_later").to_string()
}

impl ApiClient {
    /// Lists all available colored tags (`GET /api/tags`).
    pub async fn list_tags(&self) -> Result<Vec<TagEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/tags", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load tags", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<TagEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid tags response", e))
    }

    /// Creates a new colored tag (`POST /api/tags`).
    pub async fn create_tag(&self, name: &str, color_hex: &str) -> Result<TagEntry, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/tags", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({ "name": name.trim(), "colorHex": color_hex.trim() })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to create tag", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<TagEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid tag response", e))
    }

    /// Deletes a tag permanently (`DELETE /api/tags/{id}`).
    pub async fn delete_tag(&self, tag_id: i64) -> Result<(), String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .delete(format!("{}/api/tags/{tag_id}", self.base_url))
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to delete tag", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        Ok(())
    }

    /// Lists tags attached to a specific entity (`GET /api/tags/entity`).
    pub async fn list_entity_tags(
        &self,
        entity_type: &str,
        entity_id: i64,
    ) -> Result<Vec<TagEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!(
                        "{}/api/tags/entity?entityType={entity_type}&entityId={entity_id}",
                        self.base_url
                    ))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load entity tags", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<TagEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid entity tags response", e))
    }

    /// Assigns a tag to an entity (`POST /api/tags/assign`).
    pub async fn assign_tag(
        &self,
        tag_id: i64,
        entity_type: &str,
        entity_id: i64,
    ) -> Result<Vec<TagEntry>, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/tags/assign", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({
                        "tagId": tag_id,
                        "entityType": entity_type,
                        "entityId": entity_id,
                    })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to assign tag", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<TagEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid assign tag response", e))
    }

    /// Removes a tag from an entity (`DELETE /api/tags/assign`).
    pub async fn unassign_tag(
        &self,
        tag_id: i64,
        entity_type: &str,
        entity_id: i64,
    ) -> Result<Vec<TagEntry>, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .delete(format!(
                        "{}/api/tags/assign?tagId={tag_id}&entityType={entity_type}&entityId={entity_id}",
                        self.base_url
                    ))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to remove tag", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<TagEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid remove tag response", e))
    }

    /// Lists custom field definitions, optionally filtered by `entity_type`.
    pub async fn list_custom_field_definitions(
        &self,
        entity_type: Option<&str>,
    ) -> Result<Vec<CustomFieldDefinitionEntry>, String> {
        let path = match entity_type {
            Some(et) if !et.trim().is_empty() => {
                format!("{}/api/custom-fields/definitions?entityType={}", self.base_url, et.trim())
            }
            _ => format!("{}/api/custom-fields/definitions", self.base_url),
        };
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(client.get(path).header(ACCEPT, "application/json"))
            .await
            .map_err(|e| friendly_net_err("Failed to load custom field definitions", e))?;
        if !resp.status().is_success() {
            return Err(format!(
                "Failed to load custom field definitions (HTTP {})",
                resp.status()
            ));
        }
        resp.json::<Vec<CustomFieldDefinitionEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid custom field definitions response", e))
    }

    /// Creates a new custom field definition (`POST /api/custom-fields/definitions`).
    pub async fn create_custom_field_definition(
        &self,
        entity_type: &str,
        field_key: &str,
        label: &str,
        field_type: &str,
        options: Option<&str>,
        required: bool,
    ) -> Result<CustomFieldDefinitionEntry, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/custom-fields/definitions", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({
                        "entityType": entity_type,
                        "fieldKey": field_key.trim(),
                        "label": label.trim(),
                        "fieldType": field_type,
                        "options": options.map(str::trim).filter(|s| !s.is_empty()),
                        "required": required,
                        "sortOrder": 0,
                    })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to create custom field", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<CustomFieldDefinitionEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid custom field definition response", e))
    }

    /// Deletes a custom field definition (`DELETE /api/custom-fields/definitions/{id}`).
    pub async fn delete_custom_field_definition(&self, id: i64) -> Result<(), String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .delete(format!(
                        "{}/api/custom-fields/definitions/{id}",
                        self.base_url
                    ))
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to delete custom field", e))?;
        if !resp.status().is_success() {
            return Err(format!(
                "Failed to delete custom field (HTTP {})",
                resp.status()
            ));
        }
        Ok(())
    }

    /// Loads merged custom field values for a specific entity (`GET /api/custom-fields/values`).
    pub async fn list_custom_field_values(
        &self,
        entity_type: &str,
        entity_id: i64,
    ) -> Result<Vec<CustomFieldValueEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!(
                        "{}/api/custom-fields/values?entityType={entity_type}&entityId={entity_id}",
                        self.base_url
                    ))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load custom field values", e))?;
        if !resp.status().is_success() {
            return Err(format!(
                "Failed to load custom field values (HTTP {})",
                resp.status()
            ));
        }
        resp.json::<Vec<CustomFieldValueEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid custom field values response", e))
    }

    /// Saves custom field values for an entity (`PUT /api/custom-fields/values`).
    pub async fn save_custom_field_values(
        &self,
        entity_type: &str,
        entity_id: i64,
        values: &HashMap<i64, String>,
    ) -> Result<Vec<CustomFieldValueEntry>, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .put(format!("{}/api/custom-fields/values", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({
                        "entityType": entity_type,
                        "entityId": entity_id,
                        "values": values,
                    })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to save custom field values", e))?;
        if !resp.status().is_success() {
            return Err(format!(
                "Failed to save custom field values (HTTP {})",
                resp.status()
            ));
        }
        resp.json::<Vec<CustomFieldValueEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid save custom field values response", e))
    }

    /// Lists all items currently in the administrator recycle bin (`GET /api/trash`).
    pub async fn list_trash(&self) -> Result<Vec<TrashItemEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/trash", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load recycle bin", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<TrashItemEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid recycle bin response", e))
    }

    /// Restores a deleted item from the recycle bin (`POST /api/trash/{id}/restore`).
    pub async fn restore_trash_item(&self, trash_id: i64) -> Result<String, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/trash/{trash_id}/restore", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to restore item", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        let body: Value = resp.json().await.unwrap_or(Value::Null);
        let name = body
            .get("displayName")
            .and_then(Value::as_str)
            .unwrap_or("Record");
        Ok(name.to_string())
    }

    /// Permanently deletes a single entry from the recycle bin (`DELETE /api/trash/{id}`).
    pub async fn delete_trash_item(&self, trash_id: i64) -> Result<(), String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .delete(format!("{}/api/trash/{trash_id}", self.base_url))
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to delete trash item", e))?;
        if !resp.status().is_success() {
            return Err(format!(
                "Failed to delete trash item (HTTP {})",
                resp.status()
            ));
        }
        Ok(())
    }

    /// Permanently purges all entries from the recycle bin (`DELETE /api/trash/purge`).
    pub async fn purge_trash(&self) -> Result<(), String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .delete(format!("{}/api/trash/purge", self.base_url))
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to purge recycle bin", e))?;
        if !resp.status().is_success() {
            return Err(format!(
                "Failed to purge recycle bin (HTTP {})",
                resp.status()
            ));
        }
        Ok(())
    }

    /// Requests a concise 360-degree AI executive summary for a client
    /// (`POST /api/ai/clients/{id}/summary?lang=...`).
    pub async fn summarize_client(
        &self,
        client_id: i64,
        lang: &str,
    ) -> Result<ClientAiSummary, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!(
                        "{}/api/ai/clients/{client_id}/summary?lang={lang}",
                        self.base_url
                    ))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to generate client summary", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<ClientAiSummary>()
            .await
            .map_err(|e| friendly_net_err("Invalid client summary response", e))
    }

    /// Loads the enabled module feature map (`GET /api/features`).
    pub async fn get_enabled_features(&self) -> Result<HashMap<String, bool>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/features", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load feature flags", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<HashMap<String, bool>>()
            .await
            .map_err(|e| friendly_net_err("Invalid feature flags response", e))
    }

    /// Lists all configurable module flags (`GET /api/admin/features`).
    pub async fn list_module_flags(
        &self,
    ) -> Result<Vec<corevia_core::flexibility::ModuleFlagEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/admin/features", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load module flags", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<corevia_core::flexibility::ModuleFlagEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid module flags response", e))
    }

    /// Toggles an optional platform module (`PUT /api/admin/features/{moduleKey}`).
    pub async fn set_module_flag(
        &self,
        module_key: &str,
        enabled: bool,
    ) -> Result<corevia_core::flexibility::ModuleFlagEntry, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .put(format!("{}/api/admin/features/{module_key}", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({ "enabled": enabled })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to update module flag", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::ModuleFlagEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid module flag response", e))
    }

    /// Lists all available granular RBAC permissions (`GET /api/admin/rbac/permissions`).
    pub async fn list_rbac_permissions(
        &self,
    ) -> Result<Vec<corevia_core::flexibility::PermissionDescriptor>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/admin/rbac/permissions", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load permissions", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<corevia_core::flexibility::PermissionDescriptor>>()
            .await
            .map_err(|e| friendly_net_err("Invalid permissions response", e))
    }

    /// Lists all system and custom RBAC roles (`GET /api/admin/rbac/roles`).
    pub async fn list_rbac_roles(
        &self,
    ) -> Result<Vec<corevia_core::flexibility::CustomRoleEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/admin/rbac/roles", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load roles", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<corevia_core::flexibility::CustomRoleEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid roles response", e))
    }

    /// Creates a custom RBAC role (`POST /api/admin/rbac/roles`).
    pub async fn create_rbac_role(
        &self,
        code: &str,
        name: &str,
        description: &str,
        permissions: &[String],
    ) -> Result<corevia_core::flexibility::CustomRoleEntry, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/admin/rbac/roles", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({
                        "code": code,
                        "name": name,
                        "description": description,
                        "permissions": permissions,
                    })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to create role", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::CustomRoleEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid role response", e))
    }

    /// Deletes a custom RBAC role (`DELETE /api/admin/rbac/roles/{id}`).
    pub async fn delete_rbac_role(&self, id: i64) -> Result<(), String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .delete(format!("{}/api/admin/rbac/roles/{id}", self.base_url))
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to delete role", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        Ok(())
    }

    /// Lists all document and email templates (`GET /api/admin/templates`).
    pub async fn list_templates(
        &self,
    ) -> Result<Vec<corevia_core::flexibility::DocumentTemplateEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/admin/templates", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load templates", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<corevia_core::flexibility::DocumentTemplateEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid templates response", e))
    }

    /// Resets a binary DOCX/XLSX template back to its built-in default
    /// (`DELETE /api/admin/templates/{code}/binary`).
    pub async fn reset_template_binary(&self, code: &str) -> Result<(), String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .delete(format!("{}/api/admin/templates/{code}/binary", self.base_url))
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to reset template", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        Ok(())
    }

    /// Lists file attachments for an entity (`GET /api/attachments`).
    pub async fn list_attachments(
        &self,
        entity_type: &str,
        entity_id: i64,
    ) -> Result<Vec<corevia_core::flexibility::AttachmentEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!(
                        "{}/api/attachments?entityType={entity_type}&entityId={entity_id}",
                        self.base_url
                    ))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load attachments", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<corevia_core::flexibility::AttachmentEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid attachments response", e))
    }

    /// Deletes an attachment (`DELETE /api/attachments/{id}`).
    pub async fn delete_attachment(&self, id: i64) -> Result<(), String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .delete(format!("{}/api/attachments/{id}", self.base_url))
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to delete attachment", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        Ok(())
    }

    /// Loads the current user's TOTP 2FA status (`GET /api/account/mfa`).
    pub async fn get_mfa_status(&self) -> Result<corevia_core::flexibility::MfaStatus, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/account/mfa", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load 2FA status", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<corevia_core::flexibility::MfaStatus>()
            .await
            .map_err(|e| friendly_net_err("Invalid 2FA status response", e))
    }

    /// Lists all event-driven automation rules (`GET /api/admin/automation/rules`).
    pub async fn list_automation_rules(
        &self,
    ) -> Result<Vec<corevia_core::flexibility::AutomationRuleEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/admin/automation/rules", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load automation rules", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<corevia_core::flexibility::AutomationRuleEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid automation rules response", e))
    }

    /// Creates a new automation rule (`POST /api/admin/automation/rules`).
    pub async fn create_automation_rule(
        &self,
        name: &str,
        trigger_event: &str,
        condition_contains: Option<&str>,
        action_type: &str,
    ) -> Result<corevia_core::flexibility::AutomationRuleEntry, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/admin/automation/rules", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({
                        "name": name,
                        "description": "",
                        "triggerEvent": trigger_event,
                        "conditionContains": condition_contains,
                        "actionType": action_type,
                        "actionConfig": "{}",
                    })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to create automation rule", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::AutomationRuleEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid automation rule response", e))
    }

    /// Enables or disables an automation rule (`PUT /api/admin/automation/rules/{id}/toggle`).
    pub async fn toggle_automation_rule(&self, id: i64, enabled: bool) -> Result<(), String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .put(format!("{}/api/admin/automation/rules/{id}/toggle", self.base_url))
                    .header(h_name, h_val)
                    .json(&json!({ "enabled": enabled })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to toggle automation rule", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        Ok(())
    }

    /// Triggers a manual test run for an automation rule (`POST /api/admin/automation/rules/{id}/test`).
    pub async fn test_automation_rule(&self, id: i64) -> Result<(), String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/admin/automation/rules/{id}/test", self.base_url))
                    .header(h_name, h_val)
                    .json(&json!({})),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to test automation rule", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        Ok(())
    }

    /// Deletes an automation rule (`DELETE /api/admin/automation/rules/{id}`).
    pub async fn delete_automation_rule(&self, id: i64) -> Result<(), String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .delete(format!("{}/api/admin/automation/rules/{id}", self.base_url))
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to delete automation rule", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        Ok(())
    }

    /// Lists Hibernate Envers historical revisions for a client
    /// (`GET /api/admin/revisions/clients/{id}`).
    pub async fn list_client_revisions(
        &self,
        client_id: i64,
    ) -> Result<Vec<corevia_core::flexibility::ClientRevisionEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!(
                        "{}/api/admin/revisions/clients/{client_id}",
                        self.base_url
                    ))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load client revisions", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<corevia_core::flexibility::ClientRevisionEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid client revisions response", e))
    }

    /// Restores a client to a historical Envers revision
    /// (`POST /api/admin/revisions/clients/{id}/restore/{rev}`).
    pub async fn restore_client_revision(&self, client_id: i64, revision: i64) -> Result<(), String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!(
                        "{}/api/admin/revisions/clients/{client_id}/restore/{revision}",
                        self.base_url
                    ))
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to restore client revision", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        Ok(())
    }

    /// Lists Hibernate Envers historical revisions for an order
    /// (`GET /api/admin/revisions/orders/{id}`).
    pub async fn list_order_revisions(
        &self,
        order_id: i64,
    ) -> Result<Vec<corevia_core::flexibility::OrderRevisionEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!(
                        "{}/api/admin/revisions/orders/{order_id}",
                        self.base_url
                    ))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load order revisions", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<corevia_core::flexibility::OrderRevisionEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid order revisions response", e))
    }

    /// Checks whether PGVector RAG semantic search is active (`GET /api/ai/rag/status`).
    pub async fn get_rag_status(&self) -> Result<corevia_core::flexibility::RagStatus, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/ai/rag/status", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to check RAG status", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<corevia_core::flexibility::RagStatus>()
            .await
            .map_err(|e| friendly_net_err("Invalid RAG status response", e))
    }

    /// Initiates TOTP 2FA setup (`POST /api/account/mfa/setup`).
    pub async fn begin_mfa_setup(
        &self,
    ) -> Result<corevia_core::flexibility::MfaSetupResponse, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/account/mfa/setup", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to start 2FA setup", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<corevia_core::flexibility::MfaSetupResponse>()
            .await
            .map_err(|e| friendly_net_err("Invalid 2FA setup response", e))
    }

    /// Confirms TOTP 2FA setup (`POST /api/account/mfa/confirm`).
    pub async fn confirm_mfa_setup(
        &self,
        code: &str,
    ) -> Result<corevia_core::flexibility::MfaConfirmResponse, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/account/mfa/confirm", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({ "code": code.trim() })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to confirm 2FA", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::MfaConfirmResponse>()
            .await
            .map_err(|e| friendly_net_err("Invalid 2FA confirm response", e))
    }

    /// Disables TOTP 2FA (`POST /api/account/mfa/disable`).
    pub async fn disable_mfa(&self, code: &str) -> Result<(), String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/account/mfa/disable", self.base_url))
                    .header(h_name, h_val)
                    .json(&json!({ "code": code.trim() })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to disable 2FA", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        Ok(())
    }

    /// Returns the configured backend base URL (origin for WebAuthn `clientDataJSON`).
    pub fn origin_url(&self) -> &str {
        self.base_url.trim_end_matches('/')
    }

    /// Lists current user's registered FIDO2 / WebAuthn passkeys (`GET /api/account/passkeys`).
    pub async fn list_passkeys(
        &self,
    ) -> Result<Vec<corevia_core::flexibility::PasskeyEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/account/passkeys", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load passkeys", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<corevia_core::flexibility::PasskeyEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid passkeys response", e))
    }

    /// Begins FIDO2 / WebAuthn passkey registration (`POST /api/account/passkeys/register/options`).
    pub async fn begin_passkey_register(
        &self,
    ) -> Result<corevia_core::flexibility::PasskeyRegisterOptions, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!(
                        "{}/api/account/passkeys/register/options",
                        self.base_url
                    ))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to start passkey registration", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::PasskeyRegisterOptions>()
            .await
            .map_err(|e| friendly_net_err("Invalid passkey options response", e))
    }

    /// Completes FIDO2 / WebAuthn passkey registration (`POST /api/account/passkeys/register`).
    pub async fn finish_passkey_register(
        &self,
        request_id: &str,
        label: &str,
        created: &corevia_core::webauthn::CreatedPasskey,
    ) -> Result<corevia_core::flexibility::PasskeyEntry, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/account/passkeys/register", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({
                        "requestId": request_id,
                        "label": label,
                        "credentialId": created.credential_id_b64url,
                        "clientDataJson": created.client_data_json_b64url,
                        "attestationObject": created.attestation_object_b64url,
                    })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to register passkey", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::PasskeyEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid passkey registration response", e))
    }

    /// Deletes a registered passkey (`DELETE /api/account/passkeys/{credentialId}`).
    pub async fn delete_passkey(&self, credential_id: &str) -> Result<(), String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .delete(format!(
                        "{}/api/account/passkeys/{}",
                        self.base_url, credential_id
                    ))
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to delete passkey", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        Ok(())
    }

    /// Begins unauthenticated passkey / FIDO2 login (`POST /api/auth/passkey/options`).
    pub async fn begin_passkey_login(
        &self,
        username: &str,
    ) -> Result<corevia_core::flexibility::PasskeyAssertionOptions, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/auth/passkey/options", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({ "username": username.trim() })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to start passkey sign-in", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::PasskeyAssertionOptions>()
            .await
            .map_err(|e| friendly_net_err("Invalid passkey sign-in options", e))
    }

    /// Completes FIDO2 / WebAuthn passkey login (`POST /api/auth/passkey/login`).
    pub async fn finish_passkey_login(
        &self,
        request_id: &str,
        assertion: &corevia_core::webauthn::PasskeyAssertion,
    ) -> Result<corevia_core::session::Session, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/auth/passkey/login", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({
                        "requestId": request_id,
                        "credentialId": assertion.credential_id_b64url,
                        "clientDataJson": assertion.client_data_json_b64url,
                        "authenticatorData": assertion.authenticator_data_b64url,
                        "signature": assertion.signature_b64url,
                        "userHandle": assertion.user_handle_b64url,
                    })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to complete passkey sign-in", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        let user_json = resp
            .json::<serde_json::Value>()
            .await
            .map_err(|e| friendly_net_err("Invalid passkey login response", e))?;
        Ok(corevia_core::session::Session::from_user_json(&user_json))
    }

    /// Lists all configured OIDC/SSO providers (`GET /api/admin/security/oidc`).
    pub async fn list_admin_oidc_providers(
        &self,
    ) -> Result<Vec<corevia_core::flexibility::AdminOidcProviderEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/admin/security/oidc", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load OIDC providers", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<corevia_core::flexibility::AdminOidcProviderEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid OIDC providers response", e))
    }

    /// Upserts an OIDC/SSO provider (`POST /api/admin/security/oidc`).
    pub async fn upsert_oidc_provider(
        &self,
        code: &str,
        display_name: &str,
        issuer_uri: &str,
        client_id: &str,
        enabled: bool,
    ) -> Result<corevia_core::flexibility::AdminOidcProviderEntry, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/admin/security/oidc", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({
                        "code": code,
                        "displayName": display_name,
                        "issuerUri": issuer_uri,
                        "clientId": client_id,
                        "scopes": "openid profile email",
                        "enabled": enabled,
                        "autoProvisionUsers": false,
                    })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to save OIDC provider", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::AdminOidcProviderEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid OIDC provider response", e))
    }

    /// Deletes an OIDC/SSO provider (`DELETE /api/admin/security/oidc/{id}`).
    pub async fn delete_oidc_provider(&self, id: i64) -> Result<(), String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .delete(format!("{}/api/admin/security/oidc/{id}", self.base_url))
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to delete OIDC provider", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        Ok(())
    }

    /// Uploads a file attachment for an entity (`POST /api/attachments`).
    pub async fn upload_attachment(
        &self,
        entity_type: &str,
        entity_id: i64,
        file_name: String,
        bytes: Vec<u8>,
    ) -> Result<corevia_core::flexibility::AttachmentEntry, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let part = reqwest::multipart::Part::bytes(bytes).file_name(file_name);
        let form = reqwest::multipart::Form::new()
            .text("entityType", entity_type.to_string())
            .text("entityId", entity_id.to_string())
            .part("file", part);
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/attachments", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .multipart(form),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to upload attachment", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::AttachmentEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid attachment response", e))
    }

    /// Downloads an attachment's raw bytes (`GET /api/attachments/{id}/download`).
    pub async fn download_attachment(&self, id: i64) -> Result<Vec<u8>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(client.get(format!("{}/api/attachments/{id}/download", self.base_url)))
            .await
            .map_err(|e| friendly_net_err("Failed to download attachment", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| friendly_net_err("Failed to read attachment bytes", e))
    }

    /// Restores an order to a specific Hibernate Envers revision
    /// (`POST /api/admin/revisions/orders/{order_id}/restore/{revision}`).
    pub async fn restore_order_revision(&self, order_id: i64, revision: i64) -> Result<String, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!(
                        "{}/api/admin/revisions/orders/{order_id}/restore/{revision}",
                        self.base_url
                    ))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to restore order revision", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        Ok(format!("Restored order #{order_id} to revision #{revision}"))
    }

    /// Uploads a custom binary DOCX/XLSX template (`POST /api/admin/templates/{code}/upload`).
    pub async fn upload_template_binary(
        &self,
        code: &str,
        file_name: String,
        bytes: Vec<u8>,
    ) -> Result<corevia_core::flexibility::DocumentTemplateEntry, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let part = reqwest::multipart::Part::bytes(bytes).file_name(file_name);
        let form = reqwest::multipart::Form::new().part("file", part);
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/admin/templates/{code}/upload", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .multipart(form),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to upload template", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::DocumentTemplateEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid template response", e))
    }

    /// Renders a template preview with optional draft overrides and sample variables
    /// (`POST /api/admin/templates/{code}/preview`).
    pub async fn preview_template(
        &self,
        code: &str,
        subject_draft: Option<&str>,
        body_draft: Option<&str>,
        variables: &std::collections::HashMap<String, String>,
    ) -> Result<corevia_core::flexibility::RenderedTemplatePreview, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let mut payload = serde_json::Map::new();
        if let Some(s) = subject_draft {
            payload.insert("subjectTemplate".to_string(), serde_json::Value::String(s.to_string()));
        }
        if let Some(b) = body_draft {
            payload.insert("bodyTemplate".to_string(), serde_json::Value::String(b.to_string()));
        }
        if !variables.is_empty() {
            payload.insert(
                "variables".to_string(),
                serde_json::to_value(variables).unwrap_or(serde_json::Value::Null),
            );
        }
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/admin/templates/{code}/preview", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&serde_json::Value::Object(payload)),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to preview template", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::RenderedTemplatePreview>()
            .await
            .map_err(|e| friendly_net_err("Invalid template preview response", e))
    }

    /// Creates or updates a template's subject and body (`POST /api/admin/templates`).
    #[allow(clippy::too_many_arguments)]
    pub async fn upsert_template(
        &self,
        code: &str,
        name: &str,
        kind: &str,
        subject_template: Option<&str>,
        body_template: Option<&str>,
        available_variables: &str,
    ) -> Result<corevia_core::flexibility::DocumentTemplateEntry, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let body = serde_json::json!({
            "code": code,
            "name": name,
            "kind": kind,
            "subjectTemplate": subject_template,
            "bodyTemplate": body_template,
            "availableVariables": available_variables,
            "active": true,
        });
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/admin/templates", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&body),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to save template", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::DocumentTemplateEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid template response", e))
    }

    /// Downloads the active DOCX/XLSX template binary (`GET /api/admin/templates/{code}/download`).
    pub async fn download_template_binary(&self, code: &str) -> Result<Vec<u8>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(client.get(format!("{}/api/admin/templates/{code}/download", self.base_url)))
            .await
            .map_err(|e| friendly_net_err("Failed to download template", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| friendly_net_err("Failed to read template bytes", e))
    }

    /// Generates and downloads a filled sample DOCX/XLSX document (`GET /api/admin/templates/{code}/test-render`).
    pub async fn test_render_template_binary(&self, code: &str) -> Result<Vec<u8>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(client.get(format!("{}/api/admin/templates/{code}/test-render", self.base_url)))
            .await
            .map_err(|e| friendly_net_err("Failed to test-render template", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| friendly_net_err("Failed to read rendered template bytes", e))
    }

    /// Fetches live server diagnostics (`GET /api/admin/diagnostics`).
    pub async fn system_diagnostics(&self) -> Result<corevia_core::flexibility::SystemDiagnostics, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/admin/diagnostics", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load diagnostics", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::SystemDiagnostics>()
            .await
            .map_err(|e| friendly_net_err("Invalid diagnostics response", e))
    }

    /// Uploads and chunks a knowledge-base text/markdown file into PGVector RAG
    /// (`POST /api/ai/rag/upload`).
    pub async fn rag_upload_file(
        &self,
        file_name: String,
        bytes: Vec<u8>,
        title: Option<String>,
    ) -> Result<String, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let part = reqwest::multipart::Part::bytes(bytes).file_name(file_name.clone());
        let mut form = reqwest::multipart::Form::new().part("file", part);
        if let Some(t) = title.filter(|s| !s.trim().is_empty()) {
            form = form.text("title", t);
        }
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/ai/rag/upload", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .multipart(form),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to upload RAG document", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        Ok(file_name)
    }

    /// Runs semantic search across PGVector RAG documents (`POST /api/ai/rag/search`).
    pub async fn rag_search(
        &self,
        query: &str,
        top_k: u32,
    ) -> Result<Vec<corevia_core::flexibility::RagSearchHit>, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/ai/rag/search", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({ "query": query, "topK": top_k })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to search RAG", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<Vec<corevia_core::flexibility::RagSearchHit>>()
            .await
            .map_err(|e| friendly_net_err("Invalid RAG search response", e))
    }

    /// Lists enabled public OIDC/SSO providers for the login screen
    /// (`GET /api/auth/oidc/providers`).
    pub async fn list_public_oidc_providers(
        &self,
    ) -> Result<Vec<corevia_core::flexibility::OidcProviderEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/auth/oidc/providers", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load OIDC providers", e))?;
        if !resp.status().is_success() {
            return Ok(Vec::new());
        }
        resp.json::<Vec<corevia_core::flexibility::OidcProviderEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid public OIDC providers response", e))
    }

    /// Lists inventory balances for all catalog products (`GET /api/inventory/summary`).
    pub async fn list_inventory_summary(
        &self,
    ) -> Result<Vec<corevia_core::flexibility::InventoryItemEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/inventory/summary", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load inventory", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<corevia_core::flexibility::InventoryItemEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid inventory response", e))
    }

    /// Adjusts stock quantity for a product (`POST /api/inventory/products/{id}/adjust`).
    pub async fn adjust_stock(
        &self,
        product_id: i64,
        delta: f64,
        movement_type: &str,
        reason: &str,
    ) -> Result<corevia_core::flexibility::InventoryItemEntry, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/inventory/products/{product_id}/adjust", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({
                        "delta": delta,
                        "type": movement_type,
                        "reason": reason,
                    })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to adjust stock", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::InventoryItemEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid inventory adjust response", e))
    }

    /// Updates inventory tracking settings for a product (`PUT /api/inventory/products/{id}/settings`).
    pub async fn update_inventory_settings(
        &self,
        product_id: i64,
        track_inventory: bool,
        low_stock_threshold: f64,
    ) -> Result<corevia_core::flexibility::InventoryItemEntry, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .put(format!("{}/api/inventory/products/{product_id}/settings", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({
                        "trackInventory": track_inventory,
                        "lowStockThreshold": low_stock_threshold,
                    })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to update inventory settings", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<corevia_core::flexibility::InventoryItemEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid inventory settings response", e))
    }

    /// Retrieves active multi-currency settings (`GET /api/currency/settings`).
    pub async fn get_currency_settings(
        &self,
    ) -> Result<corevia_core::flexibility::CurrencySettingsEntry, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/currency/settings", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load currency settings", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<corevia_core::flexibility::CurrencySettingsEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid currency settings response", e))
    }

    /// Updates base currency and selectable exchange rate source (`PUT /api/currency/settings`).
    pub async fn update_currency_settings(
        &self,
        base_currency: &str,
        rate_source: &str,
        auto_sync_enabled: bool,
    ) -> Result<corevia_core::flexibility::CurrencySettingsEntry, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .put(format!("{}/api/currency/settings", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({
                        "baseCurrency": base_currency,
                        "rateSource": rate_source,
                        "autoSyncEnabled": auto_sync_enabled,
                    })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to save currency settings", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::CurrencySettingsEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid currency settings response", e))
    }

    /// Lists all stored exchange rate pairs (`GET /api/currency/rates`).
    pub async fn list_exchange_rates(
        &self,
    ) -> Result<Vec<corevia_core::flexibility::ExchangeRateEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/currency/rates", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load exchange rates", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<corevia_core::flexibility::ExchangeRateEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid exchange rates response", e))
    }

    /// Upserts a manual exchange rate pair (`POST /api/currency/rates`).
    pub async fn upsert_manual_rate(
        &self,
        base_currency: &str,
        target_currency: &str,
        rate: f64,
    ) -> Result<corevia_core::flexibility::ExchangeRateEntry, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/currency/rates", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(&json!({
                        "baseCurrency": base_currency,
                        "targetCurrency": target_currency,
                        "rate": rate,
                    })),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to save exchange rate", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<corevia_core::flexibility::ExchangeRateEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid exchange rate response", e))
    }

    /// Deletes a stored exchange rate pair (`DELETE /api/currency/rates/{id}`).
    pub async fn delete_exchange_rate(&self, id: i64) -> Result<(), String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .delete(format!("{}/api/currency/rates/{id}", self.base_url))
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to delete exchange rate", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        Ok(())
    }

    /// Triggers immediate rate sync from the configured provider (`POST /api/currency/sync`).
    pub async fn sync_currency_rates(
        &self,
    ) -> Result<Vec<corevia_core::flexibility::ExchangeRateEntry>, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/currency/sync", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to sync exchange rates", e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_http_err(status, &text));
        }
        resp.json::<Vec<corevia_core::flexibility::ExchangeRateEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid sync rates response", e))
    }

    /// Converts an amount between currencies (`GET /api/currency/convert`).
    pub async fn convert_currency(
        &self,
        amount: f64,
        from: &str,
        to: &str,
    ) -> Result<corevia_core::flexibility::ConvertedAmountEntry, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!(
                        "{}/api/currency/convert?amount={amount}&from={from}&to={to}",
                        self.base_url
                    ))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to convert currency", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<corevia_core::flexibility::ConvertedAmountEntry>()
            .await
            .map_err(|e| friendly_net_err("Invalid conversion response", e))
    }

    /// Lists recent automation rule executions (`GET /api/admin/automation/executions`).
    pub async fn list_automation_executions(
        &self,
    ) -> Result<Vec<corevia_core::flexibility::AutomationExecutionEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/admin/automation/executions", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load automation executions", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<corevia_core::flexibility::AutomationExecutionEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid automation executions response", e))
    }

    /// Lists unified deadlines across tasks, unpaid invoices, and active quotes
    /// (`GET /api/calendar/deadlines`).
    pub async fn list_calendar_deadlines(
        &self,
    ) -> Result<Vec<corevia_core::flexibility::DeadlineEventEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/calendar/deadlines", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load calendar deadlines", e))?;
        if !resp.status().is_success() {
            return Err(friendly_http_err(resp.status(), ""));
        }
        resp.json::<Vec<corevia_core::flexibility::DeadlineEventEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid calendar deadlines response", e))
    }

    /// Lists customer portal comments for an order (`GET /api/portal/orders/{orderId}/comments`).
    pub async fn list_order_portal_comments(
        &self,
        order_id: i64,
    ) -> Result<Vec<corevia_core::flexibility::PortalCommentEntry>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .get(format!("{}/api/portal/orders/{order_id}/comments", self.base_url))
                    .header(ACCEPT, "application/json"),
            )
            .await
            .map_err(|e| friendly_net_err("Failed to load portal comments", e))?;
        if !resp.status().is_success() {
            return Ok(Vec::new());
        }
        resp.json::<Vec<corevia_core::flexibility::PortalCommentEntry>>()
            .await
            .map_err(|e| friendly_net_err("Invalid portal comments response", e))
    }
}
