use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: String,
    pub username: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub role: String,
    pub protected_user: bool,
    #[serde(default)]
    pub categories: Vec<String>,
    pub has_avatar: bool,
}

impl User {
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

#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub display_name: String,
    pub username: String,
    pub has_avatar: bool,
    pub can_view_finance: bool,
    pub can_administer: bool,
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
    pub fn can_manage_ai(&self) -> bool {
        self.can_administer && self.protected_user
    }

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
