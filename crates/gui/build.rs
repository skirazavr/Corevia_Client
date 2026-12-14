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

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Human-readable application display name used across OS manifests and metadata.
const APP_NAME: &str = "Corevia";
/// Reverse-DNS application identifier used for macOS bundle ID and Linux AppStream ID.
const APP_ID: &str = "dev.skirazavr.corevia";
/// Short application description embedded in Windows resources and Linux `.desktop` files.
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

/// Builds the macOS `Info.plist` XML embedded into the Mach-O binary's `__TEXT,__info_plist` section.
fn build_macos_info_plist(version: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>{APP_NAME}</string>
  <key>CFBundleDisplayName</key>
  <string>{APP_NAME}</string>
  <key>CFBundleIdentifier</key>
  <string>{APP_ID}</string>
  <key>CFBundleVersion</key>
  <string>{version}</string>
  <key>CFBundleShortVersionString</key>
  <string>{version}</string>
  <key>CFBundleExecutable</key>
  <string>corevia</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.business</string>
  <key>LSMinimumSystemVersion</key>
  <string>12.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key>
  <true/>
  <key>NSHumanReadableCopyright</key>
  <string>Copyright (c) {APP_AUTHOR}</string>
</dict>
</plist>
"#
    )
}

/// Generates the XDG `corevia.desktop` entry for Linux packaging.
fn build_linux_desktop_entry() -> String {
    format!(
        r#"[Desktop Entry]
Type=Application
Name={APP_NAME}
Comment={APP_DESCRIPTION}
Exec=corevia
Icon=corevia
Terminal=false
Categories=Office;Finance;
StartupWMClass=corevia
StartupNotify=true
"#
    )
}

/// Generates the AppStream `.metainfo.xml` descriptor with the current package version.
fn build_linux_metainfo(version: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>{APP_ID}</id>
  <name>{APP_NAME}</name>
  <summary>Native cross-platform desktop client for Corevia CRM</summary>
  <metadata_license>MIT</metadata_license>
  <project_license>MIT</project_license>
  <developer_name>{APP_AUTHOR}</developer_name>
  <launchable type="desktop-id">corevia.desktop</launchable>
  <releases>
    <release version="{version}" />
  </releases>
</component>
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

/// Computes a lowercase hexadecimal SHA-256 digest of `data` using pure Rust
/// so `build.rs` needs no external crypto dependencies.
fn sha256_hex(data: &[u8]) -> String {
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

    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write as _;
        let _ = write!(out, "{word:08x}");
    }
    out
}

/// Compiles a zero-dependency external crate (`i18n`, `assets`, `theme`) into a `cdylib` for
/// non-debug builds, cleans up MSVC linker sidecar files, and emits its `{env_var}` SHA-256
/// digest for runtime verification.
///
/// On `debug` profiles, sets `{env_var}` to an empty string because the `embedded-*` features
/// compile those modules directly into the binary.
fn build_external_cdylib_for_release(
    crate_name: &str,
    rel_dir: &str,
    env_var: &str,
    extra_rerun: &[&str],
    out_dir: &Path,
    target_os: &str,
    target_triple: &str,
    profile: &str,
) {
    if profile == "debug" {
        println!("cargo:rustc-env={env_var}=");
        return;
    }

    println!("cargo:rerun-if-changed={rel_dir}/src/lib.rs");
    println!("cargo:rerun-if-changed={rel_dir}/Cargo.toml");
    for path in extra_rerun {
        println!("cargo:rerun-if-changed={path}");
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let src_path = manifest_dir.join(format!("{rel_dir}/src/lib.rs"));
    let rustc_bin = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let host_triple = env::var("HOST").unwrap_or_default();
    let profile_dir = resolve_artifact_profile_dir(out_dir, &manifest_dir, target_triple, profile);

    let ext = match target_os {
        "windows" => "dll",
        "macos" => "dylib",
        _ => "so",
    };
    let dst_name = format!("{crate_name}.{ext}");

    if let Err(e) = fs::create_dir_all(&profile_dir) {
        panic!("Failed to create {}: {e}", profile_dir.display());
    }
    let dst_path = profile_dir.join(&dst_name);

    let mut cmd = Command::new(&rustc_bin);
    cmd.arg("--crate-name")
        .arg(crate_name)
        .arg("--crate-type")
        .arg("cdylib")
        .arg("--edition")
        .arg("2024")
        .arg("-C")
        .arg("opt-level=3")
        .arg("-C")
        .arg("debuginfo=0")
        .arg("-C")
        .arg("panic=abort")
        .arg("-C")
        .arg("strip=symbols")
        .arg("-o")
        .arg(&dst_path)
        .arg(&src_path);

    if !target_triple.is_empty() && target_triple != host_triple {
        cmd.arg("--target").arg(target_triple);
    }

    let status = match cmd.status() {
        Ok(s) => s,
        Err(e) => panic!("Failed to invoke rustc for external {crate_name} library: {e}"),
    };
    if !status.success() {
        panic!("Failed to build external {crate_name} library with rustc (exit status: {status})");
    }

    // Remove linker sidecar artifacts (MSVC .lib/.exp/.pdb) so output stays clean
    for suffix in ["dll.lib", "dll.exp", "pdb", "lib", "exp"] {
        let _ = fs::remove_file(profile_dir.join(format!("{crate_name}.{suffix}")));
    }

    // Embed SHA-256 digest of the built library so the executable verifies integrity before loading
    let lib_bytes = fs::read(&dst_path)
        .unwrap_or_else(|e| panic!("Failed to read {} for SHA-256 signing: {e}", dst_path.display()));
    let digest = sha256_hex(&lib_bytes);
    println!("cargo:rustc-env={env_var}={digest}");
}

/// Cargo build-script entry point: builds the external `i18n` library on release profiles,
/// exports build metadata environment variables, and emits OS-specific resources/manifests.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icons/app.ico");
    println!("cargo:rerun-if-changed=assets/icons/app_dark.png");
    println!("cargo:rerun-if-changed=assets/icons/app_light.png");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_triple = env::var("TARGET").unwrap_or_default();
    let profile = env::var("PROFILE").unwrap_or_else(|_| "debug".to_string());
    let version = env!("CARGO_PKG_VERSION");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap_or_else(|_| ".".to_string()));

    build_external_cdylib_for_release(
        "i18n",
        "../i18n",
        "COREVIA_I18N_SHA256",
        &[],
        &out_dir,
        &target_os,
        &target_triple,
        &profile,
    );
    build_external_cdylib_for_release(
        "assets",
        "../assets",
        "COREVIA_ASSETS_SHA256",
        &[
            "assets/icons/app_dark.png",
            "assets/icons/app_light.png",
            "assets/sounds/notification.mp3",
            "assets/sounds/chat_message.mp3",
            "assets/fonts/SourceSerif4-Light.ttf",
            "assets/fonts/SourceSerif4-Regular.ttf",
            "assets/fonts/SourceSerif4-Semibold.ttf",
            "assets/fonts/SourceSerif4-Bold.ttf",
        ],
        &out_dir,
        &target_os,
        &target_triple,
        &profile,
    );
    build_external_cdylib_for_release(
        "theme",
        "../theme",
        "COREVIA_THEME_SHA256",
        &[],
        &out_dir,
        &target_os,
        &target_triple,
        &profile,
    );

    println!("cargo:rustc-env=COREVIA_BUILD_TARGET={target_triple}");
    println!("cargo:rustc-env=COREVIA_BUILD_OS={target_os}");

    match target_os.as_str() {
        "windows" => {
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
        "macos" => {
            let plist = build_macos_info_plist(version);
            if let Some(plist_path) = write_artifact(&out_dir, "Info.plist", &plist) {
                println!(
                    "cargo:rustc-link-arg=-Wl,-sectcreate,__TEXT,__info_plist,{}",
                    plist_path.display()
                );
            }
        }
        "linux" => {
            let desktop = build_linux_desktop_entry();
            let _ = write_artifact(&out_dir, "corevia.desktop", &desktop);
            let metainfo = build_linux_metainfo(version);
            let _ = write_artifact(&out_dir, &format!("{APP_ID}.metainfo.xml"), &metainfo);
        }
        _ => {}
    }
}
