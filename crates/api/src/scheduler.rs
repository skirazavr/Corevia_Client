//! System background-task scheduler configuration endpoints on `ApiClient`.
//!
//! Reads and updates `SystemTaskSettings` at `/api/system/task-settings`. Both operations
//! call `SystemTaskSettings::normalized` on the deserialized server payload so cron/interval
//! bounds and defaults remain consistent with the desktop UI.

use crate::client::ApiClient;
use anyhow::Result;
use corevia_core::scheduler::SystemTaskSettings;
use reqwest::Method;

/// REST endpoint path for reading and updating system background-task schedules.
const SETTINGS_PATH: &str = "/api/system/task-settings";

impl ApiClient {
    /// Fetches the current `SystemTaskSettings` (`GET /api/system/task-settings`) and normalizes it.
    pub async fn get_task_settings(&self) -> Result<SystemTaskSettings> {
        let value = self.get_json(SETTINGS_PATH).await?;
        let settings: SystemTaskSettings = serde_json::from_value(value)?;
        Ok(settings.normalized())
    }

    /// Persists updated `SystemTaskSettings` (`PUT /api/system/task-settings`) and returns the
    /// normalized server response.
    pub async fn update_task_settings(
        &self,
        settings: &SystemTaskSettings,
    ) -> Result<SystemTaskSettings> {
        let value = self
            .send_authenticated(
                Method::PUT,
                SETTINGS_PATH,
                Some(serde_json::to_value(settings)?),
            )
            .await?;
        let updated: SystemTaskSettings = serde_json::from_value(value)?;
        Ok(updated.normalized())
    }
}
