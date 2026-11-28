use crate::session::User;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserSearchField {
    All,
    Username,
    Name,
    Role,
}

impl UserSearchField {
    pub const ALL: [Self; 4] = [Self::All, Self::Username, Self::Name, Self::Role];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.search_by_all_fields"),
            Self::Username => crate::i18n::t("login.username"),
            Self::Name => crate::i18n::t("users.full_name"),
            Self::Role => crate::i18n::t("common.role"),
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.all_fields"),
            Self::Username => crate::i18n::t("login.username"),
            Self::Name => crate::i18n::t("users.full_name"),
            Self::Role => crate::i18n::t("common.role"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct UserRow {
    pub id: String,
    pub username: String,
    pub first_name: String,
    pub last_name: String,
    pub role: String,
    pub protected_user: bool,
    pub categories: String,
}

pub fn role_title(role: &str) -> &'static str {
    match role {
        "ADMIN" => crate::i18n::t("common.administrator"),
        "MANAGER" => crate::i18n::t("common.manager_2"),
        _ => crate::i18n::t("settings.user"),
    }
}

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
                .any(|v| v.to_lowercase().contains(&query)),
                UserSearchField::Username => user.username.to_lowercase().contains(&query),
                UserSearchField::Name => full_name.to_lowercase().contains(&query),
                UserSearchField::Role => {
                    user.role.to_lowercase().contains(&query)
                        || role_ru.to_lowercase().contains(&query)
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

pub fn parse_categories(input: &str) -> Vec<String> {
    input
        .split(',')
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_string)
        .collect()
}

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
