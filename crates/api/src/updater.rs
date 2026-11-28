//! Non-blocking client update check against GitHub Releases.
//!
//! Queries the public GitHub Releases API for the latest `Corevia_Client` tag using an isolated
//! short-timeout `reqwest::Client` (6 seconds, without touching the Corevia server cookie jar),
//! compares semantic versions via `is_newer_version`, and returns `Option<UpdateInfo>` so failures
//! or offline environments degrade silently without interrupting the desktop application.

use crate::client::ApiClient;
use serde_json::Value;
use std::time::Duration;

/// GitHub REST API endpoint returning metadata for the latest published client release.
const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/skirazavr/Corevia_Client/releases/latest";

/// Metadata describing an available newer release of Corevia Client.
#[derive(Debug, Clone)]
pub struct UpdateInfo {
    /// Release tag name returned by GitHub (for example, `"v0.2.0"`).
    pub version: String,
    /// Browser URL to the release notes and downloadable assets on GitHub.
    pub html_url: String,
}

/// Parses a version string such as `"v1.2.3"` or `"1.2.3-beta"` into `(major, minor, patch)`.
///
/// Trims whitespace and a leading `'v'`/`'V'`, drops any `'-'` prerelease suffix, defaults missing
/// minor/patch components to `0`, and returns `None` if any present component fails to parse as `u64`.
fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let main = clean.split('-').next()?;
    let mut parts = main.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Returns `true` when `latest` parses to a strictly higher `(major, minor, patch)` tuple than `current`.
///
/// Returns `false` if either version string cannot be parsed or if `latest <= current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

impl ApiClient {
    /// Checks GitHub Releases for an update newer than `current_version`.
    ///
    /// Builds a standalone `reqwest::Client` with a 6-second timeout and `Corevia-Client/{current_version}`
    /// `User-Agent` (required by GitHub's API). Returns `None` silently on network errors,
    /// non-2xx responses, invalid JSON, or when the latest release is not newer than `current_version`.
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
