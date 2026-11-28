use crate::client::ApiClient;
use anyhow::Result;
use corevia_core::scheduler::SystemTaskSettings;
use reqwest::Method;

const SETTINGS_PATH: &str = "/api/system/task-settings";

impl ApiClient {
    pub async fn get_task_settings(&self) -> Result<SystemTaskSettings> {
        let value = self.get_json(SETTINGS_PATH).await?;
        let settings: SystemTaskSettings = serde_json::from_value(value)?;
        Ok(settings.normalized())
    }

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
