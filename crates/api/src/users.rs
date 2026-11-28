use crate::client::ApiClient;
use anyhow::{anyhow, Result};
use corevia_core::session::User;
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::Method;
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
struct CreateUserRequest<'a> {
    username: &'a str,
    password: &'a str,
    role: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateUserRequest<'a> {
    first_name: &'a str,
    last_name: &'a str,
}

#[derive(Serialize)]
struct UpdateCategoriesRequest<'a> {
    categories: &'a [String],
}

#[derive(Deserialize)]
struct GraphQlUsersResponse {
    data: Option<GraphQlUsersData>,
    #[serde(default)]
    errors: Vec<GraphQlError>,
}

#[derive(Deserialize)]
struct GraphQlUsersData {
    users: Vec<User>,
}

#[derive(Deserialize)]
struct GraphQlError {
    message: String,
}

impl ApiClient {
    pub async fn users(&self) -> Result<Vec<User>> {
        let (header_name, header_value) = self.csrf_header().await?;
        let client = self.client()?;

        let response = self
            .dispatch(
                client
                    .post(format!("{}/graphql", self.base_url))
                    .header(ACCEPT, "application/json")
                    .header(CONTENT_TYPE, "application/json")
                    .header(header_name, header_value)
                    .json(&serde_json::json!({
                        "query": "query { users { id username firstName lastName role protectedUser categories hasAvatar } }",
                        "variables": {}
                    })),
            )
            .await?;

        if !response.status().is_success() {
            let status = response.status();
            let message = response.text().await.unwrap_or_default();

            return Err(anyhow!(
                "{}", corevia_core::i18n::tf("users.failed_to_load_users_http", &[&status.to_string(), &message])
            ));
        }

        let result: GraphQlUsersResponse = response.json().await?;

        if !result.errors.is_empty() {
            let messages = result
                .errors
                .into_iter()
                .map(|error| error.message)
                .collect::<Vec<_>>()
                .join("; ");

            return Err(anyhow!("GraphQL: {}", messages));
        }

        result
            .data
            .map(|data| data.users)
            .ok_or_else(|| anyhow!("{}", corevia_core::i18n::t("users.graphql_returned_no_user_list")))
    }

    pub async fn create_user(&self, username: &str, password: &str, role: &str) -> Result<()> {
        let username = username.trim();

        if !(3..=100).contains(&username.chars().count()) {
            return Err(anyhow!("{}", corevia_core::i18n::t("common.username_must_be_between_3_and_100_characters")));
        }

        if !(8..=255).contains(&password.chars().count()) {
            return Err(anyhow!("{}", corevia_core::i18n::t("users.password_must_be_between_8_and_255_characters")));
        }

        if !matches!(role, "USER" | "MANAGER" | "ADMIN") {
            return Err(anyhow!("{}", corevia_core::i18n::t("users.invalid_user_role")));
        }

        self.send_authenticated(
            Method::POST,
            "/api/users",
            Some(serde_json::to_value(CreateUserRequest {
                username,
                password,
                role,
            })?),
        )
        .await?;

        Ok(())
    }

    pub async fn update_user(&self, id: &str, first_name: &str, last_name: &str) -> Result<()> {
        self.send_authenticated(
            Method::PUT,
            &format!("/api/users/{id}"),
            Some(serde_json::to_value(UpdateUserRequest {
                first_name,
                last_name,
            })?),
        )
        .await?;

        Ok(())
    }

    pub async fn update_user_categories(&self, id: &str, categories: &[String]) -> Result<()> {
        self.send_authenticated(
            Method::PUT,
            &format!("/api/users/{id}/categories"),
            Some(serde_json::to_value(UpdateCategoriesRequest { categories })?),
        )
        .await?;

        Ok(())
    }

    pub async fn delete_user(&self, id: &str) -> Result<()> {
        self.send_authenticated(Method::DELETE, &format!("/api/users/{id}"), None)
            .await?;
        Ok(())
    }
}
