//! Task board, task lifecycle, assignee/order lookups, and task comment endpoints on `ApiClient`.
//!
//! Combines GraphQL queries for the categorized `myTasks` board (`active`, `upcoming`, `overdue`),
//! assignable users, linked orders, and comment threads with authenticated REST endpoints under
//! `/api/tasks` for creating, mutating, and deleting tasks or posting comments.

use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::tasks::{
    build_create_payload, build_detail, parse_board, parse_comments, parse_orders, parse_people,
    CommentEntry, CreateTaskInput, OrderOption, PersonOption, TaskBoard, TaskDetail,
};
use reqwest::Method;
use serde_json::{json, Value};

/// Shared GraphQL selection set interpolated into each bucket of the `myTasks` board query.
const TASK_FIELDS: &str = "id title description status priority dueDate createdAt updatedAt completedAt orderId orderNumber clientName companyName totalAmount createdById createdByName assignedToId assignedToName";

impl ApiClient {
    /// Fetches the current user's `active`, `upcoming`, and `overdue` task buckets via GraphQL.
    pub async fn my_tasks_board(&self) -> Result<TaskBoard> {
        let query = format!(
            "query {{ myTasks {{ active {{ {TASK_FIELDS} }} upcoming {{ {TASK_FIELDS} }} overdue {{ {TASK_FIELDS} }} }} }}"
        );
        let data = self.graphql(&query, json!({})).await?;
        Ok(parse_board(&data))
    }

    /// Lists users available as task assignees via GraphQL.
    pub async fn task_people(&self) -> Result<Vec<PersonOption>> {
        let data = self
            .graphql(
                "query { users { id username firstName lastName hasAvatar } }",
                json!({}),
            )
            .await?;
        Ok(parse_people(&data))
    }

    /// Lists orders that can be linked when creating or inspecting a task via GraphQL.
    pub async fn task_orders(&self) -> Result<Vec<OrderOption>> {
        let data = self
            .graphql("query { orders { id orderNumber clientName } }", json!({}))
            .await?;
        Ok(parse_orders(&data))
    }

    /// Fetches full task metadata (`GET /api/tasks/{id}`) and computes permission flags for `my_id` / `is_admin`.
    pub async fn get_task_detail(
        &self,
        id: &str,
        my_id: &str,
        is_admin: bool,
    ) -> Result<TaskDetail> {
        let task = self.get_json(&format!("/api/tasks/{id}")).await?;
        Ok(build_detail(&task, my_id, is_admin))
    }

    /// Updates a task's workflow status (`PATCH /api/tasks/{id}/status?status={status}`).
    pub async fn change_task_status(&self, id: &str, status: &str) -> Result<()> {
        self.send_authenticated(
            Method::PATCH,
            &format!("/api/tasks/{id}/status?status={status}"),
            None,
        )
        .await?;
        Ok(())
    }

    /// Updates a task's priority (`PATCH /api/tasks/{id}/priority?priority={priority}`) and
    /// returns the refreshed `TaskDetail`.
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

    /// Reassigns a task to `user_id` (`PATCH /api/tasks/{id}/assignee?userId={user_id}`) and
    /// returns the refreshed `TaskDetail`.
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

    /// Permanently deletes the task identified by `id` (`DELETE /api/tasks/{id}`).
    pub async fn delete_task(&self, id: &str) -> Result<()> {
        self.send_authenticated(Method::DELETE, &format!("/api/tasks/{id}"), None)
            .await?;
        Ok(())
    }

    /// Validates `input` via `build_create_payload` and creates a new task (`POST /api/tasks`).
    pub async fn create_task(&self, input: &CreateTaskInput) -> Result<()> {
        let payload = build_create_payload(input).map_err(|msg| anyhow!("{msg}"))?;
        self.send_authenticated(Method::POST, "/api/tasks", Some(payload))
            .await?;
        Ok(())
    }

    /// Loads all comments on `task_id` via GraphQL.
    ///
    /// Returns a localized `"tasks.graphql_returned_no_comments"` error if `taskComments` is
    /// missing or not a JSON array.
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

    /// Posts a new comment (`POST /api/tasks/{task_id}/comments`) and reloads the full comment list.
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
