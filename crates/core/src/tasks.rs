use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, SecondsFormat, TimeZone, Utc};
use serde_json::{json, Value};

pub const MONTH_NAMES: [&str; 12] = [
    "tasks.january",
    "tasks.february",
    "tasks.march",
    "tasks.april",
    "common.may",
    "tasks.june",
    "tasks.july",
    "tasks.august",
    "tasks.september",
    "tasks.october",
    "tasks.november",
    "tasks.december",
];

pub const PRIORITIES: [(&str, &str); 4] = [
    ("LOW", "tasks.low"),
    ("NORMAL", "tasks.normal"),
    ("HIGH", "tasks.high"),
    ("URGENT", "tasks.urgent"),
];

#[derive(Debug, Clone, Default)]
pub struct TaskEntry {
    pub id: String,
    pub title: String,
    pub description: String,
    pub status: String,
    pub priority: String,
    pub due_date: String,
    pub order_number: String,
    pub client_name: String,
    pub assignee: String,
    pub creator: String,
}

#[derive(Debug, Clone, Default)]
pub struct TaskBoard {
    pub active: Vec<TaskEntry>,
    pub upcoming: Vec<TaskEntry>,
    pub overdue: Vec<TaskEntry>,
}

#[derive(Debug, Clone)]
pub struct PersonOption {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub initials: String,
    pub has_avatar: bool,
}

#[derive(Debug, Clone)]
pub struct OrderOption {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Default)]
pub struct CommentEntry {
    pub author: String,
    pub text: String,
    pub date_text: String,
}

#[derive(Debug, Clone, Default)]
pub struct TaskDetail {
    pub id: String,
    pub title: String,
    pub description: String,
    pub status_text: String,
    pub status_key: String,
    pub priority_key: String,
    pub order_number: String,
    pub client_name: String,
    pub company_name: String,
    pub amount_text: String,
    pub assignee: String,
    pub assignee_id: String,
    pub creator: String,
    pub due_text: String,
    pub overdue: bool,
    pub can_complete: bool,
    pub can_delete: bool,
    pub can_reassign: bool,
}

#[derive(Debug, Clone)]
pub struct CreateTaskInput {
    pub title: String,
    pub description: String,
    pub order_id: String,
    pub assignee_id: String,
    pub priority: String,
    pub due_date: String,
}

pub fn current_year_month() -> (i32, u32) {
    let now = Local::now();
    (now.year(), now.month())
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 => {
            if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

pub fn first_weekday_offset(year: i32, month: u32) -> i32 {
    const SHIFT: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let dow = (y + y / 4 - y / 100 + y / 400 + SHIFT[(month - 1) as usize] + 1).rem_euclid(7);
    (dow + 6).rem_euclid(7)
}

pub use crate::json_util::json_text;

fn json_number(value: &Value, key: &str) -> Option<f64> {
    crate::json_util::json_opt_num(value, key)
}

fn format_amount(value: f64, currency: &str) -> String {
    let cents = (value.abs() * 100.0).round() as u64;
    let whole = (cents / 100).to_string();
    let mut grouped = String::new();

    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push('\u{a0}');
        }
        grouped.push(digit);
    }

    let sign = if value < 0.0 { "-" } else { "" };
    format!("{sign}{grouped},{:02} {currency}", cents % 100)
}

pub fn status_text(status: &str) -> &'static str {
    match status {
        "TODO" => crate::i18n::t("shell.pending"),
        "IN_PROGRESS" => crate::i18n::t("common.in_progress"),
        "CANCELLED" => crate::i18n::t("shell.cancelled"),
        "COMPLETED" | "DONE" => crate::i18n::t("tasks.completed"),
        _ => crate::i18n::t("common.unknown"),
    }
}

pub fn priority_text(priority: &str) -> &'static str {
    match priority {
        "LOW" => crate::i18n::t("tasks.low"),
        "HIGH" => crate::i18n::t("tasks.high"),
        "URGENT" => crate::i18n::t("tasks.urgent"),
        _ => crate::i18n::t("tasks.normal"),
    }
}

fn parse_time(value: &str) -> Option<DateTime<Local>> {
    if let Ok(date) = DateTime::parse_from_rfc3339(value) {
        return Some(date.with_timezone(&Local));
    }

    ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M"]
        .iter()
        .find_map(|format| NaiveDateTime::parse_from_str(value, format).ok())
        .and_then(|naive| Local.from_local_datetime(&naive).single())
}

fn parse_user_due(value: &str) -> Option<DateTime<Local>> {
    let value = value.trim();

    [
        "%d.%m.%Y %H:%M",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%dT%H:%M",
        "%d.%m.%Y",
        "%Y-%m-%d",
    ]
    .iter()
    .find_map(|format| {
        NaiveDateTime::parse_from_str(value, format).ok().or_else(|| {
            NaiveDate::parse_from_str(value, format)
                .ok()
                .and_then(|d| d.and_hms_opt(23, 59, 0))
        })
    })
    .and_then(|naive| Local.from_local_datetime(&naive).single())
}

pub fn format_due(value: &str) -> String {
    if value.is_empty() {
        return crate::i18n::t("tasks.no_due_date").to_string();
    }

    parse_time(value)
        .map(|date| date.format("%d.%m.%Y %H:%M").to_string())
        .unwrap_or_else(|| crate::i18n::t("tasks.no_due_date").to_string())
}

pub fn build_create_payload(input: &CreateTaskInput) -> Result<Value, String> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(crate::i18n::t("tasks.enter_task_title").to_string());
    }

    let Ok(order_id) = input.order_id.trim().parse::<i64>() else {
        return Err(crate::i18n::t("tasks.select_a_deal").to_string());
    };

    let due_iso = if input.due_date.trim().is_empty() {
        Value::Null
    } else {
        match parse_user_due(&input.due_date) {
            Some(date) if date < Local::now() => {
                return Err(crate::i18n::t("tasks.due_date_cannot_be_in_the_past").to_string());
            }
            Some(date) => {
                json!(date.with_timezone(&Utc).to_rfc3339_opts(SecondsFormat::Millis, true))
            }
            None => {
                return Err(crate::i18n::t("tasks.invalid_due_date_example_31_12_2026_18_00").to_string());
            }
        }
    };

    let description = input.description.trim();

    Ok(json!({
        "title": title,
        "description": if description.is_empty() { Value::Null } else { json!(description) },
        "orderId": order_id,
        "assignedToId": input.assignee_id.trim().parse::<i64>().ok(),
        "priority": input.priority.as_str(),
        "dueDate": due_iso,
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskSearchField {
    All,
    Title,
    Order,
    Client,
    Assignee,
    Description,
}

impl TaskSearchField {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Title,
        Self::Order,
        Self::Client,
        Self::Assignee,
        Self::Description,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.search_by_all_fields"),
            Self::Title => crate::i18n::t("common.name_3"),
            Self::Order => crate::i18n::t("common.deal"),
            Self::Client => crate::i18n::t("common.client_2"),
            Self::Assignee => crate::i18n::t("tasks.assignee_2"),
            Self::Description => crate::i18n::t("common.description_2"),
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::t("common.all_fields"),
            Self::Title => crate::i18n::t("common.name_3"),
            Self::Order => crate::i18n::t("common.deal"),
            Self::Client => crate::i18n::t("common.client_2"),
            Self::Assignee => crate::i18n::t("tasks.assignee_2"),
            Self::Description => crate::i18n::t("common.description_2"),
        }
    }
}

pub fn task_matches(task: &TaskEntry, query: &str, field: TaskSearchField) -> bool {
    if query.is_empty() {
        return true;
    }

    match field {
        TaskSearchField::All => [
            task.title.as_str(),
            task.description.as_str(),
            task.order_number.as_str(),
            task.client_name.as_str(),
            task.assignee.as_str(),
            task.creator.as_str(),
            status_text(&task.status),
            priority_text(&task.priority),
        ]
        .iter()
        .any(|f| f.to_lowercase().contains(query)),
        TaskSearchField::Title => task.title.to_lowercase().contains(query),
        TaskSearchField::Order => task.order_number.to_lowercase().contains(query),
        TaskSearchField::Client => task.client_name.to_lowercase().contains(query),
        TaskSearchField::Assignee => task.assignee.to_lowercase().contains(query),
        TaskSearchField::Description => task.description.to_lowercase().contains(query),
    }
}

fn parse_task(value: &Value) -> Option<TaskEntry> {
    let task = TaskEntry {
        id: json_text(value, "id"),
        title: json_text(value, "title"),
        description: json_text(value, "description"),
        status: json_text(value, "status"),
        priority: json_text(value, "priority"),
        due_date: json_text(value, "dueDate"),
        order_number: json_text(value, "orderNumber"),
        client_name: json_text(value, "clientName"),
        assignee: json_text(value, "assignedToName"),
        creator: json_text(value, "createdByName"),
    };

    if task.id.is_empty() || matches!(task.status.as_str(), "COMPLETED" | "DONE") {
        return None;
    }

    Some(task)
}

fn parse_list(data: &Value, key: &str) -> Vec<TaskEntry> {
    data.get(key)
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_task).collect())
        .unwrap_or_default()
}

pub fn parse_board(data: &Value) -> TaskBoard {
    let dashboard = data.get("myTasks").cloned().unwrap_or(Value::Null);
    TaskBoard {
        active: parse_list(&dashboard, "active"),
        upcoming: parse_list(&dashboard, "upcoming"),
        overdue: parse_list(&dashboard, "overdue"),
    }
}

pub fn build_detail(task: &Value, my_id: &str, is_admin: bool) -> TaskDetail {
    let status = json_text(task, "status");
    let finished = matches!(status.as_str(), "CANCELLED" | "COMPLETED" | "DONE");
    let done = matches!(status.as_str(), "COMPLETED" | "DONE");

    let assignee_id = json_text(task, "assignedToId");
    let own = !assignee_id.is_empty() && assignee_id == my_id;

    let due = json_text(task, "dueDate");
    let overdue = !finished && parse_time(&due).map(|d| d < Local::now()).unwrap_or(false);

    let amount = ["orderTotalAmount", "totalAmount", "orderAmount"]
        .iter()
        .find_map(|key| json_number(task, key));

    let currency = {
        let v = json_text(task, "currency");
        if v.is_empty() { "EUR".to_string() } else { v }
    };

    let or_dash = |v: String| if v.is_empty() { "—".to_string() } else { v };

    TaskDetail {
        id: json_text(task, "id"),
        title: or_dash(json_text(task, "title")),
        description: json_text(task, "description"),
        status_text: status_text(&status).to_string(),
        status_key: status,
        priority_key: {
            let v = json_text(task, "priority");
            if v.is_empty() { "NORMAL".to_string() } else { v }
        },
        order_number: or_dash(json_text(task, "orderNumber")),
        client_name: or_dash(json_text(task, "clientName")),
        company_name: or_dash(json_text(task, "companyName")),
        amount_text: amount
            .map(|v| format_amount(v, &currency))
            .unwrap_or_else(|| "—".to_string()),
        assignee: {
            let v = json_text(task, "assignedToName");
            if v.is_empty() { crate::i18n::t("common.unassigned").to_string() } else { v }
        },
        assignee_id,
        creator: or_dash(json_text(task, "createdByName")),
        due_text: format_due(&due),
        overdue,
        can_complete: !finished && (is_admin || own),
        can_delete: is_admin,
        can_reassign: !done && (is_admin || own),
    }
}

pub fn parse_comments(list: &[Value]) -> Vec<CommentEntry> {
    list.iter()
        .map(|comment| {
            let first = |keys: &[&str]| {
                keys.iter()
                    .map(|k| json_text(comment, k))
                    .find(|v| !v.is_empty())
                    .unwrap_or_default()
            };

            let author = first(&["authorName", "createdByName"]);
            let date_text = parse_time(&json_text(comment, "createdAt"))
                .map(|d| d.format("%d.%m.%Y %H:%M").to_string())
                .unwrap_or_else(|| "—".to_string());

            CommentEntry {
                author: if author.is_empty() {
                    crate::i18n::t("settings.user").to_string()
                } else {
                    author
                },
                text: first(&["text", "content"]),
                date_text,
            }
        })
        .collect()
}

fn make_initials(first: &str, last: &str, username: &str) -> String {
    let letter = |s: &str| {
        s.trim()
            .chars()
            .next()
            .map(|c| c.to_uppercase().collect::<String>())
    };

    match (letter(first), letter(last)) {
        (Some(a), Some(b)) => format!("{a}{b}"),
        (Some(a), None) => a,
        _ => username.chars().take(2).collect::<String>().to_uppercase(),
    }
}

pub fn parse_people(data: &Value) -> Vec<PersonOption> {
    data.get("users")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|user| {
                    let id = json_text(user, "id");
                    if id.is_empty() {
                        return None;
                    }

                    let username = json_text(user, "username");
                    let first = json_text(user, "firstName");
                    let last = json_text(user, "lastName");
                    let name = format!("{first} {last}").trim().to_string();
                    let title = if name.is_empty() {
                        username.clone()
                    } else {
                        name
                    };

                    Some(PersonOption {
                        id,
                        title,
                        subtitle: format!("@{username}"),
                        initials: make_initials(&first, &last, &username),
                        has_avatar: user
                            .get("hasAvatar")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_orders(data: &Value) -> Vec<OrderOption> {
    data.get("orders")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|order| {
                    let id = json_text(order, "id");
                    if id.is_empty() {
                        return None;
                    }

                    let number = json_text(order, "orderNumber");
                    let client = json_text(order, "clientName");
                    let number = if number.is_empty() {
                        crate::i18n::tf("tasks.deal_2", &[&id.to_string()])
                    } else {
                        number
                    };
                    let client = if client.is_empty() {
                        crate::i18n::t("common.no_client_specified").to_string()
                    } else {
                        client
                    };

                    Some(OrderOption {
                        id,
                        title: format!("{number} — {client}"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}
