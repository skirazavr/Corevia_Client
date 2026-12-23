//! Build script for the `corevia-gui` desktop binary.
//!
//! Responsibilities at compile time:
//! - On non-debug profiles (`release` / `dist`), compiles `crates/i18n/src/lib.rs`
//!   directly via `rustc` as an external `cdylib` (`i18n.dll`, `i18n.dylib`, or
//!   `i18n.so`) next to the target binary, strips MSVC sidecar files, computes its
//!   SHA-256 digest, and exposes `COREVIA_I18N_SHA256` so the runtime loader can
//!   reject tampered or missing localization libraries. Note: invoking `cargo`
//!   recursively from `build.rs` would deadlock on the workspace lock, so `rustc`
//!   is always invoked directly.
//! - Generates platform metadata artifacts in `OUT_DIR`: Windows application
//!   manifest & embedded version/icon resources (plus `/DEBUG:NONE` on release),
//!   macOS `Info.plist` linked into `__TEXT,__info_plist`, and Linux `.desktop` /
//!   AppStream `.metainfo.xml` descriptors.
//! - Exports `COREVIA_BUILD_TARGET` and `COREVIA_BUILD_OS` compile-time env vars.

use flate2::write::DeflateEncoder;
use flate2::Compression;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Human-readable application display name used across Windows manifests and metadata.
const APP_NAME: &str = "Corevia";
/// Short application description embedded in Windows resources.
const APP_DESCRIPTION: &str = "Corevia";
/// Author / publisher name embedded in OS version and copyright metadata.
const APP_AUTHOR: &str = "Skirazavr";

/// Normalizes a SemVer string (stripping any `-prerelease` suffix) into a
/// four-component Windows `MAJOR.MINOR.PATCH.BUILD` version string.
fn four_part_version(semver: &str) -> String {
    let base = semver.split('-').next().unwrap_or("0.1.0");
    let mut parts: Vec<&str> = base.split('.').take(4).collect();
    while parts.len() < 4 {
        parts.push("0");
    }
    parts.join(".")
}

/// Builds the Windows side-by-side application manifest XML enabling
/// `PerMonitorV2` DPI awareness, long paths, UTF-8 active code page, and Common Controls v6.
fn build_windows_manifest(version_4: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="Corevia.Client" version="{version_4}" />
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false" />
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}" />
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
      <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
    </windowsSettings>
  </application>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
        processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*" />
    </dependentAssembly>
  </dependency>
</assembly>
"#
    )
}

/// Writes a generated metadata file into `out_dir`, emitting a `cargo:warning` on I/O failure.
fn write_artifact(out_dir: &Path, file_name: &str, contents: &str) -> Option<PathBuf> {
    let path = out_dir.join(file_name);
    match fs::write(&path, contents) {
        Ok(()) => Some(path),
        Err(error) => {
            println!("cargo:warning=Failed to write {file_name}: {error}");
            None
        }
    }
}

/// Resolves the Cargo output profile directory where the final `corevia` executable lands,
/// accounting for `CARGO_TARGET_DIR` and explicit `--target <triple>` subdirectories.
fn resolve_artifact_profile_dir(
    out_dir: &Path,
    manifest_dir: &Path,
    target_triple: &str,
    profile: &str,
) -> PathBuf {
    let target_dir = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest_dir.join("../..").join("target"));

    let has_target_subdir = !target_triple.is_empty()
        && out_dir
            .components()
            .any(|c| c.as_os_str() == target_triple);
    if has_target_subdir {
        target_dir.join(target_triple).join(profile)
    } else {
        target_dir.join(profile)
    }
}

/// Computes raw 32-byte SHA-256 digest of `data` using pure Rust
/// so `build.rs` needs no external crypto dependencies.
fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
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
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Computes a lowercase hexadecimal SHA-256 digest of `data`.
fn sha256_hex(data: &[u8]) -> String {
    let bytes = sha256_bytes(data);
    let mut out = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Packs `(key, raw_bytes)` entries into a compressed `CDF1` archive (`{profile_dir}/{name}.cdf`),
/// removes any stale `{name}.dll`/`.cvp`, computes its SHA-256 digest, and emits `cargo:rustc-env={env_var}`.
fn write_cdf_archive(
    name: &str,
    entries: &[(&str, &[u8])],
    env_var: &str,
    rerun_paths: &[&str],
    out_dir: &Path,
    target_triple: &str,
    profile: &str,
) -> String {
    for path in rerun_paths {
        println!("cargo:rerun-if-changed={path}");
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let profile_dir = resolve_artifact_profile_dir(out_dir, &manifest_dir, target_triple, profile);
    if let Err(e) = fs::create_dir_all(&profile_dir) {
        panic!("Failed to create {}: {e}", profile_dir.display());
    }

    // Remove legacy .cvp / .dll / linker sidecar files if present
    for suffix in ["cvp", "dll", "dll.lib", "dll.exp", "pdb", "lib", "exp"] {
        let _ = fs::remove_file(profile_dir.join(format!("{name}.{suffix}")));
    }

    let compression = if profile == "debug" {
        Compression::fast()
    } else {
        Compression::default()
    };

    let mut compressed_entries: Vec<(&str, Vec<u8>, u32)> = Vec::with_capacity(entries.len());
    let mut index_size = 18usize;
    for &(key, raw) in entries {
        let mut encoder = DeflateEncoder::new(Vec::new(), compression);
        encoder
            .write_all(raw)
            .unwrap_or_else(|e| panic!("Failed to compress {name}:{key}: {e}"));
        let compressed = encoder
            .finish()
            .unwrap_or_else(|e| panic!("Failed to finish compression for {name}:{key}: {e}"));
        index_size += 2 + key.len() + 16;
        compressed_entries.push((key, compressed, raw.len() as u32));
    }

    let format_tag = sha256_bytes(b"dev.skirazavr.corevia|CDF1|Corevia Source-Available License");
    let total_payload: usize = compressed_entries.iter().map(|(_, c, _)| c.len()).sum();
    let mut out = Vec::with_capacity(index_size + total_payload);
    out.extend_from_slice(b"CDF1");
    out.extend_from_slice(&1u16.to_le_bytes()); // FLAG_DEFLATE
    out.extend_from_slice(&(compressed_entries.len() as u32).to_le_bytes());
    out.extend_from_slice(&format_tag[..8]);

    let mut offset = index_size as u64;
    for (key, compressed, raw_len) in &compressed_entries {
        out.extend_from_slice(&(key.len() as u16).to_le_bytes());
        out.extend_from_slice(key.as_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
        out.extend_from_slice(&raw_len.to_le_bytes());
        offset += compressed.len() as u64;
    }
    for (_, compressed, _) in compressed_entries {
        out.extend_from_slice(&compressed);
    }

    let dst_path = profile_dir.join(format!("{name}.cdf"));
    fs::write(&dst_path, &out)
        .unwrap_or_else(|e| panic!("Failed to write {}: {e}", dst_path.display()));

    let digest = sha256_hex(&out);
    println!("cargo:rustc-env={env_var}={digest}");
    digest
}

fn serialize_i18n_table() -> Vec<u8> {
    let entries = i18n::ALL_ENTRIES;
    let mut buf = Vec::with_capacity(128 * 1024);
    buf.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for &(k, en, ru, be) in entries {
        for s in [k, en, ru, be] {
            buf.extend_from_slice(&(s.len() as u16).to_le_bytes());
            buf.extend_from_slice(s.as_bytes());
        }
    }
    buf
}

fn serialize_rgb_table(entries: &[(u32, u32)]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(entries.len() * 8);
    for &(k, v) in entries {
        buf.extend_from_slice(&k.to_le_bytes());
        buf.extend_from_slice(&v.to_le_bytes());
    }
    buf
}

/// Cargo build-script entry point: packs external `.cdf` archives,
/// exports build metadata environment variables, and emits Windows resources/manifests.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icons/app.ico");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_triple = env::var("TARGET").unwrap_or_default();
    let profile = env::var("PROFILE").unwrap_or_else(|_| "debug".to_string());
    let version = env!("CARGO_PKG_VERSION");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap_or_else(|_| ".".to_string()));

    let i18n_blob = serialize_i18n_table();
    let i18n_sha = write_cdf_archive(
        "i18n",
        &[("i18n_table", &i18n_blob)],
        "COREVIA_I18N_SHA256",
        &["../i18n/src/lib.rs"],
        &out_dir,
        &target_triple,
        &profile,
    );

    let asset_files: [(&str, &str); 22] = [
        ("icon_dark_png", "assets/icons/app_dark.png"),
        ("icon_light_png", "assets/icons/app_light.png"),
        ("notification_mp3", "assets/sounds/notification.mp3"),
        ("chat_message_mp3", "assets/sounds/chat_message.mp3"),
        ("font_light_ttf", "assets/fonts/Merriweather-Light.ttf"),
        ("font_light_italic_ttf", "assets/fonts/Merriweather-LightItalic.ttf"),
        ("font_regular_ttf", "assets/fonts/Merriweather-Regular.ttf"),
        ("font_italic_ttf", "assets/fonts/Merriweather-Italic.ttf"),
        ("font_medium_ttf", "assets/fonts/Merriweather-Medium.ttf"),
        ("font_medium_italic_ttf", "assets/fonts/Merriweather-MediumItalic.ttf"),
        ("font_semibold_ttf", "assets/fonts/Merriweather-SemiBold.ttf"),
        ("font_semibold_italic_ttf", "assets/fonts/Merriweather-SemiBoldItalic.ttf"),
        ("font_bold_ttf", "assets/fonts/Merriweather-Bold.ttf"),
        ("font_bold_italic_ttf", "assets/fonts/Merriweather-BoldItalic.ttf"),
        ("season_christmas_png", "assets/seasons/christmas.png"),
        ("season_new_year_png", "assets/seasons/new_year.png"),
        ("season_winter_png", "assets/seasons/winter.png"),
        ("season_valentine_png", "assets/seasons/valentine.png"),
        ("season_spring_png", "assets/seasons/spring.png"),
        ("season_summer_png", "assets/seasons/summer.png"),
        ("season_autumn_png", "assets/seasons/autumn.png"),
        ("season_halloween_png", "assets/seasons/halloween.png"),
    ];
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let loaded_assets: Vec<(&str, Vec<u8>)> = asset_files
        .iter()
        .map(|&(key, rel)| {
            let p = manifest_dir.join(rel);
            let bytes = fs::read(&p)
                .unwrap_or_else(|e| panic!("Failed to read asset {}: {e}", p.display()));
            (key, bytes)
        })
        .collect();
    let asset_refs: Vec<(&str, &[u8])> = loaded_assets
        .iter()
        .map(|(k, v)| (*k, v.as_slice()))
        .collect();
    let asset_reruns: Vec<&str> = asset_files.iter().map(|&(_, rel)| rel).collect();
    let assets_sha = write_cdf_archive(
        "assets",
        &asset_refs,
        "COREVIA_ASSETS_SHA256",
        &asset_reruns,
        &out_dir,
        &target_triple,
        &profile,
    );

    let dark_blob = serialize_rgb_table(theme::DARK_ENTRIES);
    let light_blob = serialize_rgb_table(theme::LIGHT_ENTRIES);
    let theme_sha = write_cdf_archive(
        "theme",
        &[("dark", &dark_blob), ("light", &light_blob)],
        "COREVIA_THEME_SHA256",
        &["../theme/src/lib.rs"],
        &out_dir,
        &target_triple,
        &profile,
    );

    let git_hash = std::process::Command::new("git")
        .args(["rev-parse", "--short=12", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string());
    let fingerprint = format!("corevia-client-{version}-{git_hash}");
    let provenance_input = format!(
        "dev.skirazavr.corevia|Corevia Source-Available License|{version}|{i18n_sha}|{assets_sha}|{theme_sha}"
    );
    let provenance_sha = sha256_hex(provenance_input.as_bytes());
    println!("cargo:rustc-env=COREVIA_BUILD_FINGERPRINT={fingerprint}");
    println!("cargo:rustc-env=COREVIA_PROVENANCE_SHA256={provenance_sha}");

    println!("cargo:rustc-env=COREVIA_BUILD_TARGET={target_triple}");
    println!("cargo:rustc-env=COREVIA_BUILD_OS={target_os}");

    if target_os == "windows" {
        println!("cargo:rustc-link-arg=/STACK:8388608");
        if profile != "debug" {
            println!("cargo:rustc-link-arg=/DEBUG:NONE");
        }
        let version_4 = four_part_version(version);
        let manifest = build_windows_manifest(&version_4);
        let _ = write_artifact(&out_dir, "corevia.exe.manifest", &manifest);

        #[cfg(windows)]
        {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icons/app.ico");
            res.set_manifest(&manifest);
            res.set_language(0x0409); // English (US)

            res.set("ProductName", APP_NAME);
            res.set("CompanyName", APP_AUTHOR);
            res.set("FileDescription", APP_DESCRIPTION);
            res.set("InternalName", APP_NAME);
            res.set("OriginalFilename", "corevia.exe");
            res.set("LegalCopyright", APP_AUTHOR);
            res.set("LegalTrademarks", APP_NAME);
            res.set("ProductVersion", version);
            res.set("FileVersion", &version_4);
            res.set("Comments", "Official Corevia desktop client");

            if let Err(error) = res.compile() {
                println!("cargo:warning=Failed to embed Windows resources: {error}");
            }
        }
    }
}
