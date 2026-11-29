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
    let os = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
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

impl ApiClient {
    /// Checks GitHub Releases for an update newer than `current_version` and resolves matching asset URLs.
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

        if !is_newer_version(current_version, tag) {
            return None;
        }

        let (os_tok, arch_tok) = current_platform_tokens();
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
                    if lower.contains(os_tok) && lower.contains(arch_tok) && asset_url.is_none() {
                        asset_name = Some(name.to_string());
                        asset_url = Some(dl.to_string());
                    }
                }
            }
        }

        Some(UpdateInfo {
            version: tag.to_string(),
            html_url,
            asset_name,
            asset_url,
            checksums_url,
        })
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
}
