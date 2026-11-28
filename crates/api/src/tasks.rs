use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::tasks::{
    build_create_payload, build_detail, parse_board, parse_comments, parse_orders, parse_people,
    CommentEntry, CreateTaskInput, OrderOption, PersonOption, TaskBoard, TaskDetail,
};
use reqwest::Method;
use serde_json::{json, Value};

const TASK_FIELDS: &str = "id title description status priority dueDate createdAt updatedAt completedAt orderId orderNumber clientName companyName totalAmount createdById createdByName assignedToId assignedToName";

impl ApiClient {
    pub async fn my_tasks_board(&self) -> Result<TaskBoard> {
        let query = format!(
            "query {{ myTasks {{ active {{ {TASK_FIELDS} }} upcoming {{ {TASK_FIELDS} }} overdue {{ {TASK_FIELDS} }} }} }}"
        );
        let data = self.graphql(&query, json!({})).await?;
        Ok(parse_board(&data))
    }

    pub async fn task_people(&self) -> Result<Vec<PersonOption>> {
        let data = self
            .graphql(
                "query { users { id username firstName lastName hasAvatar } }",
                json!({}),
            )
            .await?;
        Ok(parse_people(&data))
    }

    pub async fn task_orders(&self) -> Result<Vec<OrderOption>> {
        let data = self
            .graphql("query { orders { id orderNumber clientName } }", json!({}))
            .await?;
        Ok(parse_orders(&data))
    }

    pub async fn get_task_detail(
        &self,
        id: &str,
        my_id: &str,
        is_admin: bool,
    ) -> Result<TaskDetail> {
        let task = self.get_json(&format!("/api/tasks/{id}")).await?;
        Ok(build_detail(&task, my_id, is_admin))
    }

    pub async fn change_task_status(&self, id: &str, status: &str) -> Result<()> {
        self.send_authenticated(
            Method::PATCH,
            &format!("/api/tasks/{id}/status?status={status}"),
            None,
        )
        .await?;
        Ok(())
    }

    pub async fn change_task_priority(
        &self,
        id: &str,
        priority: &str,
        my_id: &str,
        is_admin: bool,
    ) -> Result<TaskDetail> {
        let task = self
            .send_authenticated(
                Method::PATCH,
                &format!("/api/tasks/{id}/priority?priority={priority}"),
                None,
            )
            .await?;
        Ok(build_detail(&task, my_id, is_admin))
    }

    pub async fn reassign_task(
        &self,
        id: &str,
        user_id: &str,
        my_id: &str,
        is_admin: bool,
    ) -> Result<TaskDetail> {
        let task = self
            .send_authenticated(
                Method::PATCH,
                &format!("/api/tasks/{id}/assignee?userId={user_id}"),
                None,
            )
            .await?;
        Ok(build_detail(&task, my_id, is_admin))
    }

    pub async fn delete_task(&self, id: &str) -> Result<()> {
        self.send_authenticated(Method::DELETE, &format!("/api/tasks/{id}"), None)
            .await?;
        Ok(())
    }

    pub async fn create_task(&self, input: &CreateTaskInput) -> Result<()> {
        let payload = build_create_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        self.send_authenticated(Method::POST, "/api/tasks", Some(payload))
            .await?;
        Ok(())
    }

    pub async fn load_task_comments(&self, task_id: &str) -> Result<Vec<CommentEntry>> {
        let query = "query($taskId: ID!) { taskComments(taskId: $taskId) { id authorId authorName text createdAt } }";
        let data = self
            .graphql(query, json!({ "taskId": task_id }))
            .await?;

        let list = data
            .get("taskComments")
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("{}", corevia_core::i18n::t("tasks.graphql_returned_no_comments")))?;

        Ok(parse_comments(list))
    }

    pub async fn add_task_comment(
        &self,
        task_id: &str,
        text: &str,
    ) -> Result<Vec<CommentEntry>> {
        self.send_authenticated(
            Method::POST,
            &format!("/api/tasks/{task_id}/comments"),
            Some(json!({ "text": text })),
        )
        .await?;

        self.load_task_comments(task_id).await
    }
}
