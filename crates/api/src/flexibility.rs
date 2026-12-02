//! HTTP client methods for CRM flexibility features: universal colored tags,
//! custom fields, 30-day recycle bin (trash), and AI 360-degree client summaries.
//!
//! All requests route through `ApiClient::dispatch` so session expiry events are handled
//! consistently, and mutating requests automatically attach the Spring Security CSRF header
//! returned by `ApiClient::csrf_header`.

use crate::client::ApiClient;
use corevia_core::flexibility::{
    ClientAiSummary, CustomFieldDefinitionEntry, CustomFieldValueEntry, TagEntry, TrashItemEntry,
};
use reqwest::header::ACCEPT;
use serde_json::{json, Value};
use std::collections::HashMap;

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
            .map_err(|e| format!("Failed to load tags: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load tags (HTTP {})", resp.status()));
        }
        resp.json::<Vec<TagEntry>>()
            .await
            .map_err(|e| format!("Invalid tags response: {e}"))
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
            .map_err(|e| format!("Failed to create tag: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to create tag (HTTP {status}): {text}"));
        }
        resp.json::<TagEntry>()
            .await
            .map_err(|e| format!("Invalid tag response: {e}"))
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
            .map_err(|e| format!("Failed to delete tag: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to delete tag (HTTP {})", resp.status()));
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
            .map_err(|e| format!("Failed to load entity tags: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load entity tags (HTTP {})", resp.status()));
        }
        resp.json::<Vec<TagEntry>>()
            .await
            .map_err(|e| format!("Invalid entity tags response: {e}"))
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
            .map_err(|e| format!("Failed to assign tag: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to assign tag (HTTP {})", resp.status()));
        }
        resp.json::<Vec<TagEntry>>()
            .await
            .map_err(|e| format!("Invalid assign tag response: {e}"))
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
            .map_err(|e| format!("Failed to remove tag: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to remove tag (HTTP {})", resp.status()));
        }
        resp.json::<Vec<TagEntry>>()
            .await
            .map_err(|e| format!("Invalid remove tag response: {e}"))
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
            .map_err(|e| format!("Failed to load custom field definitions: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "Failed to load custom field definitions (HTTP {})",
                resp.status()
            ));
        }
        resp.json::<Vec<CustomFieldDefinitionEntry>>()
            .await
            .map_err(|e| format!("Invalid custom field definitions response: {e}"))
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
            .map_err(|e| format!("Failed to create custom field: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to create custom field (HTTP {status}): {text}"));
        }
        resp.json::<CustomFieldDefinitionEntry>()
            .await
            .map_err(|e| format!("Invalid custom field definition response: {e}"))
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
            .map_err(|e| format!("Failed to delete custom field: {e}"))?;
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
            .map_err(|e| format!("Failed to load custom field values: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "Failed to load custom field values (HTTP {})",
                resp.status()
            ));
        }
        resp.json::<Vec<CustomFieldValueEntry>>()
            .await
            .map_err(|e| format!("Invalid custom field values response: {e}"))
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
            .map_err(|e| format!("Failed to save custom field values: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "Failed to save custom field values (HTTP {})",
                resp.status()
            ));
        }
        resp.json::<Vec<CustomFieldValueEntry>>()
            .await
            .map_err(|e| format!("Invalid save custom field values response: {e}"))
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
            .map_err(|e| format!("Failed to load recycle bin: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load recycle bin (HTTP {})", resp.status()));
        }
        resp.json::<Vec<TrashItemEntry>>()
            .await
            .map_err(|e| format!("Invalid recycle bin response: {e}"))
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
            .map_err(|e| format!("Failed to restore item: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to restore item (HTTP {status}): {text}"));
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
            .map_err(|e| format!("Failed to delete trash item: {e}"))?;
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
            .map_err(|e| format!("Failed to purge recycle bin: {e}"))?;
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
            .map_err(|e| format!("Failed to generate client summary: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to generate client summary (HTTP {status}): {text}"));
        }
        resp.json::<ClientAiSummary>()
            .await
            .map_err(|e| format!("Invalid client summary response: {e}"))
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
            .map_err(|e| format!("Failed to load feature flags: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load feature flags (HTTP {})", resp.status()));
        }
        resp.json::<HashMap<String, bool>>()
            .await
            .map_err(|e| format!("Invalid feature flags response: {e}"))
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
            .map_err(|e| format!("Failed to load module flags: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load module flags (HTTP {})", resp.status()));
        }
        resp.json::<Vec<corevia_core::flexibility::ModuleFlagEntry>>()
            .await
            .map_err(|e| format!("Invalid module flags response: {e}"))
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
            .map_err(|e| format!("Failed to update module flag: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to update module flag (HTTP {status}): {text}"));
        }
        resp.json::<corevia_core::flexibility::ModuleFlagEntry>()
            .await
            .map_err(|e| format!("Invalid module flag response: {e}"))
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
            .map_err(|e| format!("Failed to load permissions: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load permissions (HTTP {})", resp.status()));
        }
        resp.json::<Vec<corevia_core::flexibility::PermissionDescriptor>>()
            .await
            .map_err(|e| format!("Invalid permissions response: {e}"))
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
            .map_err(|e| format!("Failed to load roles: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load roles (HTTP {})", resp.status()));
        }
        resp.json::<Vec<corevia_core::flexibility::CustomRoleEntry>>()
            .await
            .map_err(|e| format!("Invalid roles response: {e}"))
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
            .map_err(|e| format!("Failed to create role: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to create role (HTTP {status}): {text}"));
        }
        resp.json::<corevia_core::flexibility::CustomRoleEntry>()
            .await
            .map_err(|e| format!("Invalid role response: {e}"))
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
            .map_err(|e| format!("Failed to delete role: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to delete role (HTTP {status}): {text}"));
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
            .map_err(|e| format!("Failed to load templates: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load templates (HTTP {})", resp.status()));
        }
        resp.json::<Vec<corevia_core::flexibility::DocumentTemplateEntry>>()
            .await
            .map_err(|e| format!("Invalid templates response: {e}"))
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
            .map_err(|e| format!("Failed to reset template: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to reset template (HTTP {})", resp.status()));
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
            .map_err(|e| format!("Failed to load attachments: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load attachments (HTTP {})", resp.status()));
        }
        resp.json::<Vec<corevia_core::flexibility::AttachmentEntry>>()
            .await
            .map_err(|e| format!("Invalid attachments response: {e}"))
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
            .map_err(|e| format!("Failed to delete attachment: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to delete attachment (HTTP {})", resp.status()));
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
            .map_err(|e| format!("Failed to load 2FA status: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load 2FA status (HTTP {})", resp.status()));
        }
        resp.json::<corevia_core::flexibility::MfaStatus>()
            .await
            .map_err(|e| format!("Invalid 2FA status response: {e}"))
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
            .map_err(|e| format!("Failed to load automation rules: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load automation rules (HTTP {})", resp.status()));
        }
        resp.json::<Vec<corevia_core::flexibility::AutomationRuleEntry>>()
            .await
            .map_err(|e| format!("Invalid automation rules response: {e}"))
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
            .map_err(|e| format!("Failed to create automation rule: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to create automation rule (HTTP {status}): {text}"));
        }
        resp.json::<corevia_core::flexibility::AutomationRuleEntry>()
            .await
            .map_err(|e| format!("Invalid automation rule response: {e}"))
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
            .map_err(|e| format!("Failed to toggle automation rule: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to toggle automation rule (HTTP {})", resp.status()));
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
            .map_err(|e| format!("Failed to test automation rule: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to test automation rule (HTTP {})", resp.status()));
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
            .map_err(|e| format!("Failed to delete automation rule: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to delete automation rule (HTTP {})", resp.status()));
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
            .map_err(|e| format!("Failed to load client revisions: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load client revisions (HTTP {})", resp.status()));
        }
        resp.json::<Vec<corevia_core::flexibility::ClientRevisionEntry>>()
            .await
            .map_err(|e| format!("Invalid client revisions response: {e}"))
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
            .map_err(|e| format!("Failed to restore client revision: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to restore client revision (HTTP {status}): {text}"));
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
            .map_err(|e| format!("Failed to load order revisions: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load order revisions (HTTP {})", resp.status()));
        }
        resp.json::<Vec<corevia_core::flexibility::OrderRevisionEntry>>()
            .await
            .map_err(|e| format!("Invalid order revisions response: {e}"))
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
            .map_err(|e| format!("Failed to check RAG status: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to check RAG status (HTTP {})", resp.status()));
        }
        resp.json::<corevia_core::flexibility::RagStatus>()
            .await
            .map_err(|e| format!("Invalid RAG status response: {e}"))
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
            .map_err(|e| format!("Failed to start 2FA setup: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to start 2FA setup (HTTP {})", resp.status()));
        }
        resp.json::<corevia_core::flexibility::MfaSetupResponse>()
            .await
            .map_err(|e| format!("Invalid 2FA setup response: {e}"))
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
            .map_err(|e| format!("Failed to confirm 2FA: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Invalid 2FA code (HTTP {status}): {text}"));
        }
        resp.json::<corevia_core::flexibility::MfaConfirmResponse>()
            .await
            .map_err(|e| format!("Invalid 2FA confirm response: {e}"))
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
            .map_err(|e| format!("Failed to disable 2FA: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Invalid 2FA code (HTTP {})", resp.status()));
        }
        Ok(())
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
            .map_err(|e| format!("Failed to load OIDC providers: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load OIDC providers (HTTP {})", resp.status()));
        }
        resp.json::<Vec<corevia_core::flexibility::AdminOidcProviderEntry>>()
            .await
            .map_err(|e| format!("Invalid OIDC providers response: {e}"))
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
            .map_err(|e| format!("Failed to save OIDC provider: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to save OIDC provider (HTTP {status}): {text}"));
        }
        resp.json::<corevia_core::flexibility::AdminOidcProviderEntry>()
            .await
            .map_err(|e| format!("Invalid OIDC provider response: {e}"))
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
            .map_err(|e| format!("Failed to delete OIDC provider: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to delete OIDC provider (HTTP {})", resp.status()));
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
            .map_err(|e| format!("Failed to upload attachment: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to upload attachment (HTTP {status}): {text}"));
        }
        resp.json::<corevia_core::flexibility::AttachmentEntry>()
            .await
            .map_err(|e| format!("Invalid attachment response: {e}"))
    }

    /// Downloads an attachment's raw bytes (`GET /api/attachments/{id}/download`).
    pub async fn download_attachment(&self, id: i64) -> Result<Vec<u8>, String> {
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(client.get(format!("{}/api/attachments/{id}/download", self.base_url)))
            .await
            .map_err(|e| format!("Failed to download attachment: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to download attachment (HTTP {})", resp.status()));
        }
        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| format!("Failed to read attachment bytes: {e}"))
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
            .map_err(|e| format!("Failed to restore order revision: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to restore order revision (HTTP {status}): {text}"));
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
            .map_err(|e| format!("Failed to upload template: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to upload template (HTTP {status}): {text}"));
        }
        resp.json::<corevia_core::flexibility::DocumentTemplateEntry>()
            .await
            .map_err(|e| format!("Invalid template response: {e}"))
    }

    /// Renders a template preview with sample variables (`POST /api/admin/templates/{code}/preview`).
    pub async fn preview_template(
        &self,
        code: &str,
        variables: &std::collections::HashMap<String, String>,
    ) -> Result<corevia_core::flexibility::RenderedTemplatePreview, String> {
        let (h_name, h_val) = self.csrf_header().await.map_err(|e| e.to_string())?;
        let client = self.client().map_err(|e| e.to_string())?;
        let resp = self
            .dispatch(
                client
                    .post(format!("{}/api/admin/templates/{code}/preview", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(h_name, h_val)
                    .json(variables),
            )
            .await
            .map_err(|e| format!("Failed to preview template: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to preview template (HTTP {status}): {text}"));
        }
        resp.json::<corevia_core::flexibility::RenderedTemplatePreview>()
            .await
            .map_err(|e| format!("Invalid template preview response: {e}"))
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
            .map_err(|e| format!("Failed to upload RAG document: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to upload RAG document (HTTP {status}): {text}"));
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
            .map_err(|e| format!("Failed to search RAG: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("RAG search failed (HTTP {status}): {text}"));
        }
        resp.json::<Vec<corevia_core::flexibility::RagSearchHit>>()
            .await
            .map_err(|e| format!("Invalid RAG search response: {e}"))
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
            .map_err(|e| format!("Failed to load OIDC providers: {e}"))?;
        if !resp.status().is_success() {
            return Ok(Vec::new());
        }
        resp.json::<Vec<corevia_core::flexibility::OidcProviderEntry>>()
            .await
            .map_err(|e| format!("Invalid public OIDC providers response: {e}"))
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
            .map_err(|e| format!("Failed to load inventory: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load inventory (HTTP {})", resp.status()));
        }
        resp.json::<Vec<corevia_core::flexibility::InventoryItemEntry>>()
            .await
            .map_err(|e| format!("Invalid inventory response: {e}"))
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
            .map_err(|e| format!("Failed to adjust stock: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to adjust stock (HTTP {status}): {text}"));
        }
        resp.json::<corevia_core::flexibility::InventoryItemEntry>()
            .await
            .map_err(|e| format!("Invalid inventory adjust response: {e}"))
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
            .map_err(|e| format!("Failed to update inventory settings: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to update inventory settings (HTTP {})", resp.status()));
        }
        resp.json::<corevia_core::flexibility::InventoryItemEntry>()
            .await
            .map_err(|e| format!("Invalid inventory settings response: {e}"))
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
            .map_err(|e| format!("Failed to load currency settings: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load currency settings (HTTP {})", resp.status()));
        }
        resp.json::<corevia_core::flexibility::CurrencySettingsEntry>()
            .await
            .map_err(|e| format!("Invalid currency settings response: {e}"))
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
            .map_err(|e| format!("Failed to save currency settings: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to save currency settings (HTTP {status}): {text}"));
        }
        resp.json::<corevia_core::flexibility::CurrencySettingsEntry>()
            .await
            .map_err(|e| format!("Invalid currency settings response: {e}"))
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
            .map_err(|e| format!("Failed to load exchange rates: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load exchange rates (HTTP {})", resp.status()));
        }
        resp.json::<Vec<corevia_core::flexibility::ExchangeRateEntry>>()
            .await
            .map_err(|e| format!("Invalid exchange rates response: {e}"))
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
            .map_err(|e| format!("Failed to save exchange rate: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to save exchange rate (HTTP {status}): {text}"));
        }
        resp.json::<corevia_core::flexibility::ExchangeRateEntry>()
            .await
            .map_err(|e| format!("Invalid exchange rate response: {e}"))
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
            .map_err(|e| format!("Failed to delete exchange rate: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to delete exchange rate (HTTP {})", resp.status()));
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
            .map_err(|e| format!("Failed to sync exchange rates: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Rate sync failed (HTTP {status}): {text}"));
        }
        resp.json::<Vec<corevia_core::flexibility::ExchangeRateEntry>>()
            .await
            .map_err(|e| format!("Invalid sync rates response: {e}"))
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
            .map_err(|e| format!("Failed to convert currency: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Currency conversion failed (HTTP {})", resp.status()));
        }
        resp.json::<corevia_core::flexibility::ConvertedAmountEntry>()
            .await
            .map_err(|e| format!("Invalid conversion response: {e}"))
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
            .map_err(|e| format!("Failed to load automation executions: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load automation executions (HTTP {})", resp.status()));
        }
        resp.json::<Vec<corevia_core::flexibility::AutomationExecutionEntry>>()
            .await
            .map_err(|e| format!("Invalid automation executions response: {e}"))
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
            .map_err(|e| format!("Failed to load calendar deadlines: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to load calendar deadlines (HTTP {})", resp.status()));
        }
        resp.json::<Vec<corevia_core::flexibility::DeadlineEventEntry>>()
            .await
            .map_err(|e| format!("Invalid calendar deadlines response: {e}"))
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
            .map_err(|e| format!("Failed to load portal comments: {e}"))?;
        if !resp.status().is_success() {
            return Ok(Vec::new());
        }
        resp.json::<Vec<corevia_core::flexibility::PortalCommentEntry>>()
            .await
            .map_err(|e| format!("Invalid portal comments response: {e}"))
    }
}
