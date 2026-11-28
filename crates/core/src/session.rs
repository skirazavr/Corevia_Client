//! Authenticated user and active session permission models.
//!
//! This module defines `User` (for user directory listings) and `Session`
//! (for the currently signed-in account and role-based UI capability flags) in
//! Corevia Client.
//!
//! # Invariants
//! - `can_view_finance` is granted only to `"ADMIN"` and `"MANAGER"` roles.
//! - `can_administer` is granted only to `"ADMIN"`.
//! - `can_manage_ai` requires both `"ADMIN"` role and `protected_user == true`
//!   so only the protected root administrator can alter AI settings.

use serde::Deserialize;
use serde_json::Value;

/// A CRM user account record returned by user management queries.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    /// Unique user identifier.
    pub id: String,
    /// Login username.
    pub username: String,
    /// Optional given name.
    pub first_name: Option<String>,
    /// Optional family name.
    pub last_name: Option<String>,
    /// Assigned authorization role (`"ADMIN"`, `"MANAGER"`, or `"USER"`).
    pub role: String,
    /// Whether this account is the protected system administrator.
    pub protected_user: bool,
    /// Assigned product/client categories for scoping or routing.
    #[serde(default)]
    pub categories: Vec<String>,
    /// Whether the user has a custom profile avatar stored on the backend.
    pub has_avatar: bool,
}

impl User {
    /// Returns the trimmed `"firstName lastName"` string, falling back to `username` when blank.
    pub fn display_name(&self) -> String {
        let full = format!(
            "{} {}",
            self.first_name.as_deref().unwrap_or(""),
            self.last_name.as_deref().unwrap_or("")
        )
        .trim()
        .to_string();

        if full.is_empty() {
            self.username.clone()
        } else {
            full
        }
    }
}

/// Client-side identity and derived permission flags for the active authenticated session.
#[derive(Debug, Clone)]
pub struct Session {
    /// Authenticated user's identifier.
    pub id: String,
    /// Resolved display name (full name, username, or localized fallback).
    pub display_name: String,
    /// Authenticated user's login username.
    pub username: String,
    /// Whether the user has an uploaded profile avatar.
    pub has_avatar: bool,
    /// Whether the user may access financial pages (payments, reports, quotes).
    pub can_view_finance: bool,
    /// Whether the user holds administrative privileges.
    pub can_administer: bool,
    /// Whether the user is the protected primary administrator.
    pub protected_user: bool,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            id: String::new(),
            display_name: crate::i18n::t("settings.user").to_string(),
            username: String::new(),
            has_avatar: false,
            can_view_finance: false,
            can_administer: false,
            protected_user: false,
        }
    }
}

impl Session {
    /// Returns `true` only if the user is both an administrator and a protected account.
    pub fn can_manage_ai(&self) -> bool {
        self.can_administer && self.protected_user
    }

    /// Constructs a `Session` from the backend's user JSON object, deriving role capabilities.
    ///
    /// Accepts either string or numeric `"id"` values and falls back to safe
    /// unprivileged defaults (`false` / empty) for missing fields.
    pub fn from_user_json(user: &Value) -> Self {
        let role = user.get("role").and_then(Value::as_str).unwrap_or("");
        let id = match user.get("id") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        let username = user
            .get("username")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let has_avatar = user
            .get("hasAvatar")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let protected_user = user
            .get("protectedUser")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        Self {
            id,
            display_name: display_name_from_json(user),
            username,
            has_avatar,
            can_view_finance: matches!(role, "ADMIN" | "MANAGER"),
            can_administer: role == "ADMIN",
            protected_user,
        }
    }
}

/// Resolves a user's display name from JSON (`firstName lastName` -> `username` -> localized `"User"`).
pub fn display_name_from_json(user: &Value) -> String {
    let part = |key: &str| {
        user.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    };

    let full = format!("{} {}", part("firstName"), part("lastName"))
        .trim()
        .to_string();

    if !full.is_empty() {
        return full;
    }

    let username = part("username");
    if username.is_empty() {
        crate::i18n::t("settings.user").to_string()
    } else {
        username
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn protected_admin_can_manage_ai_regular_admin_cannot() {
        let protected = Session::from_user_json(&json!({
            "id": 1,
            "username": "root",
            "firstName": "Ivan",
            "lastName": "Petrov",
            "role": "ADMIN",
            "protectedUser": true,
            "hasAvatar": true
        }));
        assert!(protected.can_administer);
        assert!(protected.can_view_finance);
        assert!(protected.can_manage_ai());
        assert_eq!(protected.display_name, "Ivan Petrov");

        let regular_admin = Session::from_user_json(&json!({
            "id": 2,
            "username": "admin2",
            "role": "ADMIN",
            "protectedUser": false
        }));
        assert!(regular_admin.can_administer);
        assert!(!regular_admin.can_manage_ai());
        assert_eq!(regular_admin.display_name, "admin2");

        let user = Session::from_user_json(&json!({
            "id": 3,
            "username": "sales",
            "role": "USER"
        }));
        assert!(!user.can_administer);
        assert!(!user.can_view_finance);
        assert!(!user.can_manage_ai());
    }
}
