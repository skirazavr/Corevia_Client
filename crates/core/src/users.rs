//! User management view models, search filtering, role labels, and category parsing.
//!
//! This module supports the admin Users management view in Corevia Client. It
//! transforms `User` directory records into display-ready `UserRow` items,
//! localizes role titles, filters users by username, full name, or role
//! (matching both raw role codes and localized role labels), and parses
//! comma-separated user category tags.
//!
//! # Invariants
//! - `filter_users` performs case-insensitive substring matching against
//!   trimmed search queries and preserves the input slice ordering.

use crate::session::User;

/// Target field selector for filtering the user management table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserSearchField {
    /// Search across username, full name, raw role code, and localized role title.
    All,
    /// Search only by login username.
    Username,
    /// Search only by combined `"firstName lastName"`.
    Name,
    /// Search by raw role code or localized role title.
    Role,
}

impl UserSearchField {
    /// All user search field variants in UI display order.
    pub const ALL: [Self; 4] = [Self::All, Self::Username, Self::Name, Self::Role];

    /// Returns the full localized label for dropdown selectors.
    pub fn label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.search_by_all_fields"),
            Self::Username => crate::i18n::t("login.username"),
            Self::Name => crate::i18n::t("users.full_name"),
            Self::Role => crate::i18n::t("common.role"),
        }
    }

    /// Returns a compact localized label for filter chips.
    pub fn short_label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.all_fields"),
            Self::Username => crate::i18n::t("login.username"),
            Self::Name => crate::i18n::t("users.full_name"),
            Self::Role => crate::i18n::t("common.role"),
        }
    }
}

/// Flattened display row representing a `User` in the admin Users table.
#[derive(Debug, Clone)]
pub struct UserRow {
    /// Unique user identifier.
    pub id: String,
    /// Login username.
    pub username: String,
    /// Given name (empty string if unset).
    pub first_name: String,
    /// Family name (empty string if unset).
    pub last_name: String,
    /// Raw authorization role code (`"ADMIN"`, `"MANAGER"`, or `"USER"`).
    pub role: String,
    /// Whether this account is the protected system administrator.
    pub protected_user: bool,
    /// Comma-separated list of assigned categories.
    pub categories: String,
}

/// Maps a backend role code (`"ADMIN"`, `"MANAGER"`, or fallback `"USER"`) to a localized title.
pub fn role_title(role: &str) -> &'static str {
    match role {
        "ADMIN" => crate::i18n::t("common.administrator"),
        "MANAGER" => crate::i18n::t("common.manager_2"),
        _ => crate::i18n::t("settings.user"),
    }
}

/// Filters `raw` users by `search_text` within `field` and maps matches into `UserRow` values.
pub fn filter_users(raw: &[User], search_text: &str, field: UserSearchField) -> Vec<UserRow> {
    let query = search_text.trim().to_lowercase();

    raw.iter()
        .filter(|user| {
            if query.is_empty() {
                return true;
            }

            let first = user.first_name.as_deref().unwrap_or("");
            let last = user.last_name.as_deref().unwrap_or("");
            let full_name = format!("{first} {last}");
            let role_ru = role_title(&user.role);

            match field {
                UserSearchField::All => [
                    user.username.as_str(),
                    full_name.as_str(),
                    user.role.as_str(),
                    role_ru,
                ]
                .iter()
                .any(|v| crate::search::contains_fuzzy(v, &query)),
                UserSearchField::Username => crate::search::contains_fuzzy(&user.username, &query),
                UserSearchField::Name => crate::search::contains_fuzzy(&full_name, &query),
                UserSearchField::Role => {
                    crate::search::contains_fuzzy(&user.role, &query)
                        || crate::search::contains_fuzzy(role_ru, &query)
                }
            }
        })
        .map(|user| UserRow {
            id: user.id.clone(),
            username: user.username.clone(),
            first_name: user.first_name.clone().unwrap_or_default(),
            last_name: user.last_name.clone().unwrap_or_default(),
            role: user.role.clone(),
            protected_user: user.protected_user,
            categories: user.categories.join(", "),
        })
        .collect()
}

/// Splits a comma-separated `input` string into trimmed, non-empty category labels.
pub fn parse_categories(input: &str) -> Vec<String> {
    input
        .split(',')
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_string)
        .collect()
}

/// Finds the current user in `users` by `my_id` (or `my_username` if `my_id` is empty) and returns their display name.
pub fn find_user_display_name(
    users: &[User],
    my_id: &str,
    my_username: &str,
) -> Option<String> {
    users
        .iter()
        .find(|u| {
            (!my_id.is_empty() && u.id == my_id) || (my_id.is_empty() && u.username == my_username)
        })
        .map(User::display_name)
}
