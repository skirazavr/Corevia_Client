use crate::client::ApiClient;
use serde_json::Value;
use std::time::Duration;

const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/skirazavr/Corevia_Client/releases/latest";

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub html_url: String,
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let main = clean.split('-').next()?;
    let mut parts = main.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

impl ApiClient {
    pub async fn check_for_update(&self, current_version: &str) -> Option<UpdateInfo> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(6))
            .user_agent(format!("Corevia-Client/{current_version}"))
            .build()
            .ok()?;

        let resp = client.get(GITHUB_LATEST_RELEASE_URL).send().await.ok()?;
        if !resp.status().is_success() {
            return None;
        }

        let json: Value = resp.json().await.ok()?;
        let tag = json.get("tag_name").and_then(Value::as_str)?.trim();
        let html_url = json
            .get("html_url")
            .and_then(Value::as_str)
            .unwrap_or("https://github.com/skirazavr/Corevia_Client/releases")
            .to_string();

        if is_newer_version(current_version, tag) {
            Some(UpdateInfo {
                version: tag.to_string(),
                html_url,
            })
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions() {
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.9.9", "v1.0.0"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("1.0.0", "v0.9.9"));
        assert!(!is_newer_version("0.1.0", "invalid"));
    }
}
