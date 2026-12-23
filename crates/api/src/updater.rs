//! Non-blocking client update check and SHA-256-verified release downloader against GitHub Releases.
//!
//! Queries the public GitHub Releases API for the latest `Corevia_Client` tag using an isolated
//! short-timeout `reqwest::Client`, resolves the matching OS/architecture release asset and
//! `SHA256SUMS.txt`, and supports downloading the archive with cryptographic SHA-256 integrity
//! verification before saving it to the user's download/data directory.

use crate::client::ApiClient;
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

/// Public GitHub web URL that redirects (`302`) to `/releases/tag/<tag>` without API rate limits.
const GITHUB_LATEST_RELEASE_WEB_URL: &str =
    "https://github.com/skirazavr/Corevia_Client/releases/latest";
/// Base GitHub URL for release pages, expanded assets HTML, and direct asset downloads.
const GITHUB_REPO_WEB_BASE: &str = "https://github.com/skirazavr/Corevia_Client";
/// GitHub REST API base URL for fetching rich release metadata by tag when available.
const GITHUB_RELEASE_BY_TAG_API_BASE: &str =
    "https://api.github.com/repos/skirazavr/Corevia_Client/releases/tags";

/// Metadata describing an available newer release of Corevia Client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    /// Release tag name returned by GitHub (for example, `"v1.1.0"`).
    pub version: String,
    /// Release notes markdown/plain body from GitHub Releases.
    pub notes: String,
    /// Browser URL to the release notes and downloadable assets on GitHub.
    pub html_url: String,
    /// Filename of the matched OS/architecture release package, if published.
    pub asset_name: Option<String>,
    /// Direct browser download URL for the matched release package, if published.
    pub asset_url: Option<String>,
    /// Direct download URL for `SHA256SUMS.txt`, if published alongside the release.
    pub checksums_url: Option<String>,
}

/// Parses a version string such as `"v1.2.3"` or `"1.2.3-beta"` into `(major, minor, patch)`.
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
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Returns the expected OS and architecture substrings used in Corevia release asset names.
fn current_platform_tokens() -> (&'static str, &'static str) {
    let os = "windows";
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    (os, arch)
}

/// Pure-Rust SHA-256 hex digest helper used to verify downloaded release archives against `SHA256SUMS.txt`.
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(&mut out, "{word:08x}");
    }
    out
}

/// Extracts the expected lowercase SHA-256 hex digest for `filename` from a `SHA256SUMS.txt` body.
pub fn parse_checksum_for(checksums_body: &str, filename: &str) -> Option<String> {
    for line in checksums_body.lines() {
        let mut parts = line.split_whitespace();
        let digest = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if name.eq_ignore_ascii_case(filename) && digest.len() == 64 {
            return Some(digest.to_ascii_lowercase());
        }
    }
    None
}

/// Extracts a release tag from a GitHub `/releases/latest` `Location` header.
fn extract_tag_from_redirect_location(location: &str) -> Option<String> {
    let trimmed = location.trim().split('?').next()?.trim_end_matches('/');
    let (_, tag) = trimmed.rsplit_once("/releases/tag/")?;
    let tag = tag.trim();
    if tag.is_empty() {
        None
    } else {
        Some(tag.to_string())
    }
}

/// Extracts matching platform archive and `SHA256SUMS.txt` download URLs from GitHub's
/// rate-limit-free `/releases/expanded_assets/<tag>` HTML fragment.
fn extract_assets_from_expanded_html(
    html: &str,
    os_tok: &str,
    arch_tok: &str,
) -> (Option<String>, Option<String>, Option<String>) {
    let mut asset_name = None;
    let mut asset_url = None;
    let mut checksums_url = None;

    let needle = "href=\"";
    let mut rest = html;
    while let Some(idx) = rest.find(needle) {
        rest = &rest[idx + needle.len()..];
        let Some(end) = rest.find('"') else {
            break;
        };
        let href = &rest[..end];
        rest = &rest[end + 1..];

        if !href.contains("/releases/download/") {
            continue;
        }
        let Some(name) = href.rsplit('/').next().filter(|s| !s.is_empty()) else {
            continue;
        };
        let full_url = if href.starts_with("http://") || href.starts_with("https://") {
            href.to_string()
        } else {
            format!("https://github.com{href}")
        };

        if name.eq_ignore_ascii_case("SHA256SUMS.txt") {
            checksums_url = Some(full_url);
        } else {
            let lower = name.to_ascii_lowercase();
            if lower.contains(os_tok) && lower.contains(arch_tok) && asset_url.is_none() {
                asset_name = Some(name.to_string());
                asset_url = Some(full_url);
            }
        }
    }

    (asset_name, asset_url, checksums_url)
}

impl ApiClient {
    /// Checks GitHub Releases for a version newer than `current_version` without hitting
    /// the 60 req/hr unauthenticated `api.github.com` rate limit.
    ///
    /// Resolves the latest release tag via the `github.com/.../releases/latest` `302`
    /// redirect first. Only when a strictly newer tag exists does it fetch release notes
    /// and asset links (falling back to GitHub's rate-limit-free `expanded_assets` HTML
    /// if the REST API is rate-limited).
    pub async fn check_for_update_result(
        &self,
        current_version: &str,
    ) -> Result<Option<UpdateInfo>, String> {
        let no_redirect_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(format!("Corevia-Client/{current_version}"))
            .build()
            .map_err(|e| format!("HTTP client error: {e}"))?;

        let head_resp = no_redirect_client
            .get(GITHUB_LATEST_RELEASE_WEB_URL)
            .send()
            .await
            .map_err(|e| format!("GitHub unreachable: {e}"))?;

        let status = head_resp.status().as_u16();
        if status == 404 {
            return Ok(None);
        }

        let tag = if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let location = head_resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default();
            match extract_tag_from_redirect_location(location) {
                Some(t) => t,
                // GitHub redirects `/releases/latest` -> `/releases` when no releases exist yet.
                None => return Ok(None),
            }
        } else if status == 200 {
            // No published releases yet (rendered `/releases` listing directly).
            return Ok(None);
        } else {
            return Err(format!("GitHub HTTP {status}"));
        };

        if !is_newer_version(current_version, &tag) {
            return Ok(None);
        }

        let html_url = format!("{GITHUB_REPO_WEB_BASE}/releases/tag/{tag}");
        let (os_tok, arch_tok) = current_platform_tokens();

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .user_agent(format!("Corevia-Client/{current_version}"))
            .build()
            .map_err(|e| format!("HTTP client error: {e}"))?;

        // Best-effort REST API metadata fetch (release notes + asset URLs).
        let api_url = format!("{GITHUB_RELEASE_BY_TAG_API_BASE}/{tag}");
        if let Ok(resp) = client
            .get(&api_url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            && resp.status().is_success()
            && let Ok(json) = resp.json::<Value>().await
        {
            let resolved_html = json
                .get("html_url")
                .and_then(Value::as_str)
                .unwrap_or(&html_url)
                .to_string();
            let notes = json
                .get("body")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();

            let mut asset_name = None;
            let mut asset_url = None;
            let mut checksums_url = None;
            if let Some(assets) = json.get("assets").and_then(Value::as_array) {
                for asset in assets {
                    let Some(name) = asset.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    let Some(dl) = asset.get("browser_download_url").and_then(Value::as_str) else {
                        continue;
                    };
                    if name.eq_ignore_ascii_case("SHA256SUMS.txt") {
                        checksums_url = Some(dl.to_string());
                    } else {
                        let lower = name.to_ascii_lowercase();
                        if lower.contains(os_tok) && lower.contains(arch_tok) && asset_url.is_none()
                        {
                            asset_name = Some(name.to_string());
                            asset_url = Some(dl.to_string());
                        }
                    }
                }
            }

            return Ok(Some(UpdateInfo {
                version: tag,
                notes,
                html_url: resolved_html,
                asset_name,
                asset_url,
                checksums_url,
            }));
        }

        // Fallback when `api.github.com` is rate-limited (403): parse `expanded_assets` HTML
        // directly from `github.com` so updates still download & verify with zero API limits.
        let expanded_url = format!("{GITHUB_REPO_WEB_BASE}/releases/expanded_assets/{tag}");
        let (asset_name, asset_url, checksums_url) = match client.get(&expanded_url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.text().await {
                Ok(html) => extract_assets_from_expanded_html(&html, os_tok, arch_tok),
                Err(_) => (None, None, None),
            },
            _ => (None, None, None),
        };

        Ok(Some(UpdateInfo {
            version: tag,
            notes: String::new(),
            html_url,
            asset_name,
            asset_url,
            checksums_url,
        }))
    }

    /// Checks GitHub Releases for an update newer than `current_version` and resolves matching asset URLs.
    pub async fn check_for_update(&self, current_version: &str) -> Option<UpdateInfo> {
        self.check_for_update_result(current_version)
            .await
            .ok()
            .flatten()
    }

    /// Downloads the release asset described by `info`, verifies its SHA-256 digest against
    /// `SHA256SUMS.txt` when available, and writes the verified file into the local updates folder.
    pub async fn download_and_verify_update(&self, info: &UpdateInfo) -> Result<PathBuf, String> {
        let asset_name = info
            .asset_name
            .as_deref()
            .ok_or_else(|| "No matching release asset found for this platform".to_string())?;
        let asset_url = info
            .asset_url
            .as_deref()
            .ok_or_else(|| "Release download URL is missing".to_string())?;

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(120))
            .user_agent("Corevia-Client-Updater")
            .build()
            .map_err(|e| format!("Failed to initialize updater HTTP client: {e}"))?;

        let bytes = client
            .get(asset_url)
            .send()
            .await
            .map_err(|e| format!("Download failed: {e}"))?
            .error_for_status()
            .map_err(|e| format!("Download returned HTTP error: {e}"))?
            .bytes()
            .await
            .map_err(|e| format!("Failed reading downloaded archive: {e}"))?;

        let actual_digest = sha256_hex(&bytes);

        if let Some(sums_url) = info.checksums_url.as_deref() {
            let sums_body = client
                .get(sums_url)
                .send()
                .await
                .map_err(|e| format!("Failed to download SHA256SUMS.txt: {e}"))?
                .error_for_status()
                .map_err(|e| format!("SHA256SUMS.txt HTTP error: {e}"))?
                .text()
                .await
                .map_err(|e| format!("Failed to read SHA256SUMS.txt: {e}"))?;

            if let Some(expected) = parse_checksum_for(&sums_body, asset_name)
                && expected != actual_digest
            {
                return Err(format!(
                    "SHA-256 integrity mismatch for {asset_name} (expected {expected}, got {actual_digest})"
                ));
            }
        }

        let target_dir = std::env::temp_dir().join("corevia-updates");
        std::fs::create_dir_all(&target_dir)
            .map_err(|e| format!("Failed to create updates directory: {e}"))?;
        let target_path = target_dir.join(asset_name);
        std::fs::write(&target_path, &bytes)
            .map_err(|e| format!("Failed to save update archive: {e}"))?;

        Ok(target_path)
    }
}

/// Spawns a detached platform installer helper that waits for the current process to exit,
/// extracts the SHA-256-verified `archive_path` into the application's directory, and relaunches
/// Corevia Client.
pub fn launch_self_update_installer(archive_path: &std::path::Path) -> Result<(), String> {
    let exe_path =
        std::env::current_exe().map_err(|e| format!("Failed to locate current executable: {e}"))?;
    let install_dir = exe_path
        .parent()
        .ok_or_else(|| "Failed to resolve application install directory".to_string())?;
    let pid = std::process::id();

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let updates_dir = std::env::temp_dir().join("corevia-updates");
        std::fs::create_dir_all(&updates_dir)
            .map_err(|e| format!("Failed to prepare updates directory: {e}"))?;
        let script_path = updates_dir.join("apply_update.ps1");
        let staging_dir = updates_dir.join("staging");

        let esc = |p: &std::path::Path| p.to_string_lossy().replace('\'', "''");
        let script = format!(
            "$ErrorActionPreference = 'Stop'\r\n\
             $pidToWait = {pid}\r\n\
             $archive = '{archive}'\r\n\
             $staging = '{staging}'\r\n\
             $target = '{target}'\r\n\
             $exe = '{exe}'\r\n\
             for ($i = 0; $i -lt 60; $i++) {{\r\n\
                 if (-not (Get-Process -Id $pidToWait -ErrorAction SilentlyContinue)) {{ break }}\r\n\
                 Start-Sleep -Milliseconds 250\r\n\
             }}\r\n\
             if (Test-Path -LiteralPath $staging) {{ Remove-Item -LiteralPath $staging -Recurse -Force }}\r\n\
             Expand-Archive -LiteralPath $archive -DestinationPath $staging -Force\r\n\
             $foundExe = Get-ChildItem -LiteralPath $staging -Filter 'corevia.exe' -Recurse | Select-Object -First 1\r\n\
             $srcDir = if ($foundExe) {{ $foundExe.DirectoryName }} else {{ $staging }}\r\n\
             Copy-Item -Path (Join-Path $srcDir '*') -Destination $target -Recurse -Force\r\n\
             Start-Process -FilePath $exe\r\n\
             Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction SilentlyContinue\r\n\
             Remove-Item -LiteralPath $archive -Force -ErrorAction SilentlyContinue\r\n\
             Remove-Item -LiteralPath $MyInvocation.MyCommand.Path -Force -ErrorAction SilentlyContinue\r\n",
            archive = esc(archive_path),
            staging = esc(&staging_dir),
            target = esc(install_dir),
            exe = esc(&exe_path),
        );

        std::fs::write(&script_path, script)
            .map_err(|e| format!("Failed to write updater script: {e}"))?;

        std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-WindowStyle",
                "Hidden",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&script_path)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to launch updater script: {e}"))?;

        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = (archive_path, install_dir, pid);
        Err("Automatic in-place installation is currently supported on Windows".to_string())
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

    #[test]
    fn sha256_and_checksum_parsing_work() {
        let digest = sha256_hex(b"corevia");
        assert_eq!(digest.len(), 64);
        let sums = format!("{digest}  corevia-windows-x64.zip\n");
        assert_eq!(
            parse_checksum_for(&sums, "corevia-windows-x64.zip").as_deref(),
            Some(digest.as_str())
        );
    }

    #[test]
    fn parses_redirect_tag_and_expanded_assets_html() {
        assert_eq!(
            extract_tag_from_redirect_location(
                "https://github.com/skirazavr/Corevia_Client/releases/tag/v1.2.0"
            )
            .as_deref(),
            Some("v1.2.0")
        );
        assert_eq!(
            extract_tag_from_redirect_location(
                "https://github.com/skirazavr/Corevia_Client/releases"
            ),
            None
        );

        let html = r#"
            <a href="/skirazavr/Corevia_Client/releases/download/v1.2.0/corevia-windows-x64.zip">zip</a>
            <a href="/skirazavr/Corevia_Client/releases/download/v1.2.0/SHA256SUMS.txt">sums</a>
        "#;
        let (name, url, sums) = extract_assets_from_expanded_html(html, "windows", "x64");
        assert_eq!(name.as_deref(), Some("corevia-windows-x64.zip"));
        assert_eq!(
            url.as_deref(),
            Some("https://github.com/skirazavr/Corevia_Client/releases/download/v1.2.0/corevia-windows-x64.zip")
        );
        assert_eq!(
            sums.as_deref(),
            Some("https://github.com/skirazavr/Corevia_Client/releases/download/v1.2.0/SHA256SUMS.txt")
        );
    }
}
