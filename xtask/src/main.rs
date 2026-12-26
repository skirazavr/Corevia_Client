//! Workspace build, verification, and release automation runner (`cargo xtask`).
//!
//! Provides local CI orchestration (`check`), semantic version bumping (`bump`), clean release
//! bundle assembly (`dist` / `cargo dist`), dependency auditing (`deps`), toolchain diagnostics
//! (`doctor`), conventional-commit changelog generation (`changelog`), git hook installation
//! (`install-hooks`), log cleanup (`clean-logs`), and HTML coverage reporting (`coverage`).
//!
//! All subcommands operate relative to the workspace root derived from `CARGO_MANIFEST_DIR`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// Dispatches CLI subcommands passed to `cargo xtask` and maps errors to process exit codes.
fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("help");

    let res = match cmd {
        "check" => cmd_check(),
        "bump" => cmd_bump(&args[1..]),
        "dist" => cmd_dist(&args[1..]),
        "sign" => cmd_sign(&args[1..]),
        "deps" => cmd_deps(),
        "doctor" => cmd_doctor(),
        "changelog" => cmd_changelog(args.get(1).map(String::as_str)),
        "install-hooks" => cmd_install_hooks(),
        "clean-logs" => cmd_clean_logs(),
        "coverage" => cmd_coverage(&args[1..]),
        "-h" | "--help" | "help" => {
            print_help();
            Ok(())
        }
        other => Err(format!(
            "Unknown command: `{other}`.\nRun `cargo xtask help` to see available commands."
        )),
    };

    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("\n[xtask] Error: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Prints the `cargo xtask` CLI usage summary and available subcommands to stdout.
fn print_help() {
    println!(
        "Corevia Client xtask — build, check, and release automation\n\n\
         Usage: cargo xtask <command> [options]\n\n\
         Commands:\n\
           check                     Full local CI run (fmt + clippy + test + deny)\n\
           bump <X.Y.Z> [--tag]      Bump version in Cargo.toml, print changelog, and optionally tag\n\
           dist [--dist-profile]     Build release binary into dist/ + settings.json + SHA256SUMS.txt (auto-signs if configured)\n\
           sign [--file <path>]      Sign Windows binary with Authenticode via signtool.exe (PFX or cert store thumbprint)\n\
           deps                      Dependency audit (cargo tree duplicates + cargo deny)\n\
           doctor                    Developer environment diagnostics\n\
           changelog [from_ref]      Generate Markdown changelog from git log\n\
           install-hooks             Install .git/hooks/pre-push (auto-runs cargo xtask check)\n\
           clean-logs                Clean logs, crash reports, and dist/ with freed space summary\n\
           coverage [--open]         Generate HTML test coverage report (cargo llvm-cov)\n\
           help                      Show this help message"
    );
}

/// Resolves the workspace root directory as the parent of the `xtask` crate manifest directory.
fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "Failed to determine workspace root".to_string())
}

/// Returns the `cargo` executable path from `CARGO` or falls back to `"cargo"`.
fn cargo_bin() -> String {
    env::var("CARGO").unwrap_or_else(|_| "cargo".to_string())
}

/// Executes an external command in `cwd` with inherited stdio, failing on spawn error or non-zero exit.
fn run_step(title: &str, program: &str, args: &[&str], cwd: &Path) -> Result<(), String> {
    println!("\n==> {title}");
    println!("    $ {program} {}", args.join(" "));
    let status = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .status()
        .map_err(|e| format!("Failed to run `{program}`: {e}"))?;
    if !status.success() {
        return Err(format!(
            "Command `{program} {}` exited with code {:?}",
            args.join(" "),
            status.code()
        ));
    }
    Ok(())
}

/// Runs `program` in `cwd` and returns its trimmed stdout if the process exits successfully.
fn capture_stdout(program: &str, args: &[&str], cwd: &Path) -> Option<String> {
    let out = Command::new(program).args(args).current_dir(cwd).output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        None
    }
}

/// Checks whether a Cargo subcommand (e.g. `deny`, `llvm-cov`, `outdated`) is installed.
fn has_cargo_subcommand(sub: &str, cwd: &Path) -> bool {
    capture_stdout(&cargo_bin(), &[sub, "--version"], cwd).is_some()
}

/// Runs the local CI suite: `rustfmt --check`, `clippy -D warnings`, workspace tests, and optional `cargo deny`.
fn cmd_check() -> Result<(), String> {
    let root = workspace_root()?;
    let cargo = cargo_bin();

    run_step(
        "Formatting check (rustfmt)",
        &cargo,
        &["fmt", "--all", "--", "--check"],
        &root,
    )?;
    run_step(
        "Static analysis (clippy -D warnings)",
        &cargo,
        &["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
        &root,
    )?;
    run_step("Unit tests (cargo test)", &cargo, &["test", "--workspace"], &root)?;

    if has_cargo_subcommand("deny", &root) {
        run_step("License and vulnerability audit (cargo deny)", &cargo, &["deny", "check"], &root)?;
    } else {
        println!("\n[info] `cargo-deny` is not installed — step skipped (install: cargo install cargo-deny)");
    }

    println!("\n[xtask] All checks passed!");
    Ok(())
}

/// Validates that `v` is a strict three-part numeric SemVer string (`MAJOR.MINOR.PATCH`).
fn is_valid_semver(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    if parts.len() != 3 {
        return false;
    }
    parts
        .iter()
        .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// Updates `[workspace.package].version` in `Cargo.toml`, refreshes `Cargo.lock`, prints release
/// notes, and optionally creates an annotated `v<X.Y.Z>` git tag when `--tag` is passed.
fn cmd_bump(args: &[String]) -> Result<(), String> {
    let root = workspace_root()?;
    let new_ver = args
        .first()
        .map(String::as_str)
        .ok_or_else(|| "Specify the new version: cargo xtask bump <X.Y.Z> [--tag]".to_string())?;
    let create_tag = args.iter().any(|a| a == "--tag");

    if !is_valid_semver(new_ver) {
        return Err(format!("Invalid SemVer `{new_ver}` (expected X.Y.Z)"));
    }

    let cargo_toml_path = root.join("Cargo.toml");
    let content = fs::read_to_string(&cargo_toml_path)
        .map_err(|e| format!("Failed to read Cargo.toml: {e}"))?;

    let mut replaced = false;
    let mut in_workspace_pkg = false;
    let mut updated_lines = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_workspace_pkg = trimmed == "[workspace.package]";
        }
        if in_workspace_pkg && !replaced && trimmed.starts_with("version") && trimmed.contains('=') {
            updated_lines.push(format!("version = \"{new_ver}\""));
            replaced = true;
        } else {
            updated_lines.push(line.to_string());
        }
    }

    if !replaced {
        return Err("Field `version = ...` not found in [workspace.package]".to_string());
    }

    let mut new_content = updated_lines.join("\n");
    if content.ends_with('\n') {
        new_content.push('\n');
    }
    fs::write(&cargo_toml_path, new_content)
        .map_err(|e| format!("Failed to write Cargo.toml: {e}"))?;
    println!("[xtask] Updated version in Cargo.toml to {new_ver}");

    let cargo = cargo_bin();
    run_step("Updating Cargo.lock", &cargo, &["check", "--workspace"], &root)?;

    println!("\n==> Changes for release v{new_ver}:");
    let _ = cmd_changelog(None);

    if create_tag {
        let tag_name = format!("v{new_ver}");
        run_step("Creating git tag", "git", &["tag", "-a", &tag_name, "-m", &format!("Release {tag_name}")], &root)?;
        println!("[xtask] Created tag {tag_name}. To publish: git push origin main --tags");
    } else {
        println!("\n[hint] Commit Cargo.toml/Cargo.lock and optionally create tag v{new_ver} to mark this milestone in CHANGELOG.md");
    }

    Ok(())
}

/// Builds the release GUI binary with external `i18n` (`--no-default-features`) and packages
/// `corevia` / `corevia.exe`, `i18n.{dll,so,dylib}`, default `settings.json`, and `SHA256SUMS.txt`
/// into `dist/`.
fn cmd_dist(args: &[String]) -> Result<(), String> {
    let root = workspace_root()?;
    let cargo = cargo_bin();
    let use_dist_profile = args.iter().any(|a| a == "--dist-profile");
    let profile_dir = if use_dist_profile { "dist" } else { "release" };

    if use_dist_profile {
        run_step(
            "Building release binary (profile=dist, external i18n)",
            &cargo,
            &["build", "--profile", "dist", "-p", "corevia-gui", "--bin", "corevia", "--no-default-features"],
            &root,
        )?;
    } else {
        run_step(
            "Building release binary (release, external i18n)",
            &cargo,
            &["build", "--release", "-p", "corevia-gui", "--bin", "corevia", "--no-default-features"],
            &root,
        )?;
    }

    let bin_name = "corevia.exe";
    let lib_ext = "cdf";
    let lib_names = [
        format!("i18n.{lib_ext}"),
        format!("assets.{lib_ext}"),
        format!("theme.{lib_ext}"),
    ];

    let built_bin = root.join("target").join(profile_dir).join(bin_name);
    if !built_bin.exists() {
        return Err(format!("Built binary not found: {}", built_bin.display()));
    }
    for lib_name in &lib_names {
        let built_lib = root.join("target").join(profile_dir).join(lib_name);
        if !built_lib.exists() {
            return Err(format!("Built external library not found: {}", built_lib.display()));
        }
    }

    let dist_dir = root.join("dist");
    fs::create_dir_all(&dist_dir).map_err(|e| format!("Failed to create dist/: {e}"))?;

    let dst_bin = dist_dir.join(bin_name);
    fs::copy(&built_bin, &dst_bin)
        .map_err(|e| format!("Failed to copy binary into dist/: {e}"))?;

    if has_signing_config() {
        sign_windows_binary(&dst_bin, &root)?;
    } else {
        println!(
            "\n[info] Code signing skipped (set COREVIA_SIGN_PFX or COREVIA_SIGN_THUMBPRINT to enable Authenticode signing)"
        );
    }

    let mut copied_libs = Vec::new();
    for lib_name in &lib_names {
        let built_lib = root.join("target").join(profile_dir).join(lib_name);
        let dst_lib = dist_dir.join(lib_name);
        fs::copy(&built_lib, &dst_lib)
            .map_err(|e| format!("Failed to copy {lib_name} into dist/: {e}"))?;
        let bytes = fs::read(&dst_lib)
            .map_err(|e| format!("Failed to read {}: {e}", dst_lib.display()))?;
        let hash = sha256_hex(&bytes);
        let size_kb = bytes.len() as f64 / 1024.0;
        copied_libs.push((lib_name.clone(), hash, size_kb));
    }

    let settings_path = dist_dir.join("settings.json");
    if !settings_path.exists() {
        let default_settings = "{\n  \"theme\": \"system\",\n  \"serverUrl\": \"http://localhost:8080\",\n  \"soundEnabled\": true,\n  \"language\": \"en\"\n}\n";
        fs::write(&settings_path, default_settings)
            .map_err(|e| format!("Failed to write dist/settings.json: {e}"))?;
    }

    let bin_bytes = fs::read(&dst_bin).map_err(|e| format!("Failed to read {}: {e}", dst_bin.display()))?;
    let bin_hash = sha256_hex(&bin_bytes);
    let bin_size_mb = bin_bytes.len() as f64 / (1024.0 * 1024.0);

    let mut sums = format!("{bin_hash}  {bin_name}\n");
    for (lib_name, lib_hash, _) in &copied_libs {
        sums.push_str(&format!("{lib_hash}  {lib_name}\n"));
    }
    fs::write(dist_dir.join("SHA256SUMS.txt"), &sums)
        .map_err(|e| format!("Failed to write SHA256SUMS.txt: {e}"))?;

    println!("\n[xtask] Release bundle is ready in {}:", dist_dir.display());
    println!("  - {bin_name} ({bin_size_mb:.2} MB)");
    for (lib_name, _, size_kb) in &copied_libs {
        println!("  - {lib_name} ({size_kb:.1} KB)");
    }
    println!("  - settings.json");
    println!("  - SHA256SUMS.txt");
    Ok(())
}

/// Returns true when Windows Authenticode signing environment variables are configured.
fn has_signing_config() -> bool {
    env::var("COREVIA_SIGN_PFX")
        .ok()
        .is_some_and(|v| !v.trim().is_empty())
        || env::var("COREVIA_SIGN_THUMBPRINT")
            .ok()
            .is_some_and(|v| !v.trim().is_empty())
}

/// Locates `signtool.exe` in `PATH` or the standard Windows 10/11 SDK installation tree.
fn find_signtool() -> Result<PathBuf, String> {
    if let Ok(path_var) = env::var("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join("signtool.exe");
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }

    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if kits_bin.is_dir()
        && let Ok(entries) = fs::read_dir(kits_bin)
    {
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        for ver_dir in versions.into_iter().rev() {
            let candidate = ver_dir.join("x64").join("signtool.exe");
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }

    Err(
        "signtool.exe not found. Install the Windows 10/11 SDK or add signtool.exe to PATH."
            .to_string(),
    )
}

/// Signs a Windows PE executable (`corevia.exe`) using SHA-256 Authenticode and an RFC 3161
/// timestamp, then verifies the signature.
fn sign_windows_binary(target: &Path, root: &Path) -> Result<(), String> {
    if !target.is_file() {
        return Err(format!("Target binary not found: {}", target.display()));
    }

    let signtool = find_signtool()?;
    let signtool_str = signtool.to_string_lossy().to_string();
    let target_str = target.to_string_lossy().to_string();
    let timestamp_url = env::var("COREVIA_SIGN_TIMESTAMP_URL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "http://timestamp.digicert.com".to_string());

    let mut args: Vec<String> = vec![
        "sign".to_string(),
        "/fd".to_string(),
        "SHA256".to_string(),
        "/tr".to_string(),
        timestamp_url,
        "/td".to_string(),
        "SHA256".to_string(),
        "/d".to_string(),
        "Corevia Client".to_string(),
    ];

    if let Ok(pfx) = env::var("COREVIA_SIGN_PFX")
        && !pfx.trim().is_empty()
    {
        args.push("/f".to_string());
        args.push(pfx.trim().to_string());
        if let Ok(pass) = env::var("COREVIA_SIGN_PFX_PASS")
            && !pass.is_empty()
        {
            args.push("/p".to_string());
            args.push(pass);
        }
    } else if let Ok(thumb) = env::var("COREVIA_SIGN_THUMBPRINT")
        && !thumb.trim().is_empty()
    {
        args.push("/sha1".to_string());
        args.push(thumb.trim().to_string());
    } else {
        return Err(
            "No signing certificate configured. Set COREVIA_SIGN_PFX (+ optional COREVIA_SIGN_PFX_PASS) or COREVIA_SIGN_THUMBPRINT."
                .to_string(),
        );
    }

    args.push(target_str.clone());

    println!("\n==> Signing Windows binary with Authenticode");
    let status = Command::new(&signtool_str)
        .args(&args)
        .current_dir(root)
        .status()
        .map_err(|e| format!("Failed to invoke signtool.exe: {e}"))?;
    if !status.success() {
        return Err(format!(
            "signtool sign failed with exit code {:?}",
            status.code()
        ));
    }

    run_step(
        "Verifying Authenticode signature",
        &signtool_str,
        &["verify", "/pa", "/v", &target_str],
        root,
    )?;
    Ok(())
}

/// Signs `dist/corevia.exe` (or a custom `--file <path>`) via Windows `signtool.exe`.
fn cmd_sign(args: &[String]) -> Result<(), String> {
    let root = workspace_root()?;
    let target = if let Some(idx) = args.iter().position(|a| a == "--file") {
        let raw = args
            .get(idx + 1)
            .ok_or_else(|| "Missing path after --file".to_string())?;
        PathBuf::from(raw)
    } else {
        root.join("dist").join("corevia.exe")
    };
    sign_windows_binary(&target, &root)
}

/// Audits workspace dependencies for duplicates (`cargo tree -d`), license/advisory compliance
/// (`cargo deny`), and outdated root dependencies (`cargo outdated`) when available.
fn cmd_deps() -> Result<(), String> {
    let root = workspace_root()?;
    let cargo = cargo_bin();

    run_step("Checking duplicate dependencies (cargo tree -d)", &cargo, &["tree", "--duplicates"], &root)?;

    if has_cargo_subcommand("deny", &root) {
        run_step("Checking deny.toml (cargo deny check)", &cargo, &["deny", "check"], &root)?;
    } else {
        println!("\n[info] `cargo-deny` is not installed (cargo install cargo-deny)");
    }

    if has_cargo_subcommand("outdated", &root) {
        run_step("Checking outdated crates", &cargo, &["outdated", "--workspace", "--root-deps-only"], &root)?;
    }

    Ok(())
}

/// Prints diagnostic information about installed Rust/Git tools, repository config files, and the
/// active git branch.
fn cmd_doctor() -> Result<(), String> {
    let root = workspace_root()?;
    let cargo = cargo_bin();

    println!("==> Corevia Client environment diagnostics\n");
    let checks: [(&str, &str, &[&str]); 6] = [
        ("rustc", "rustc", &["--version"]),
        ("cargo", &cargo, &["--version"]),
        ("rustfmt", &cargo, &["fmt", "--version"]),
        ("clippy", &cargo, &["clippy", "--version"]),
        ("git", "git", &["--version"]),
        ("cargo-deny", &cargo, &["deny", "--version"]),
    ];

    for (label, bin, args) in checks {
        match capture_stdout(bin, args, &root) {
            Some(ver) => println!("  [OK]   {label:<12} -> {ver}"),
            None => println!("  [MISS] {label:<12} -> not found"),
        }
    }

    let toolchain = root.join("rust-toolchain.toml");
    println!(
        "  [{}]  rust-toolchain.toml",
        if toolchain.exists() { "OK" } else { "MISS" }
    );
    let deny = root.join("deny.toml");
    println!(
        "  [{}]  deny.toml",
        if deny.exists() { "OK" } else { "MISS" }
    );

    if let Some(branch) = capture_stdout("git", &["branch", "--show-current"], &root) {
        println!("  [INFO] git branch   -> {branch}");
    }

    Ok(())
}

/// Generates a categorized Markdown changelog from `git log` between `since_ref` (or the latest
/// reachable git tag / last 20 commits) and `HEAD`, filtering out `[skip ci]` and release commits.
fn cmd_changelog(since_ref: Option<&str>) -> Result<(), String> {
    let root = workspace_root()?;
    let base_ref = match since_ref {
        Some(r) => Some(r.to_string()),
        None => capture_stdout("git", &["describe", "--tags", "--abbrev=0"], &root),
    };

    let range = match &base_ref {
        Some(tag) => format!("{tag}..HEAD"),
        None => "HEAD~20..HEAD".to_string(),
    };

    let log_out = capture_stdout("git", &["log", &range, "--pretty=format:%s (%h)"], &root)
        .or_else(|| capture_stdout("git", &["log", "-n", "20", "--pretty=format:%s (%h)"], &root))
        .unwrap_or_default();

    let mut feats = Vec::new();
    let mut ui = Vec::new();
    let mut fixes = Vec::new();
    let mut perf = Vec::new();
    let mut other = Vec::new();

    for line in log_out.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.contains("[skip ci]") || line.starts_with("chore(release):") {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("feat") {
            feats.push(line);
        } else if lower.starts_with("ui") {
            ui.push(line);
        } else if lower.starts_with("fix") {
            fixes.push(line);
        } else if lower.starts_with("perf") || lower.starts_with("refactor") {
            perf.push(line);
        } else {
            other.push(line);
        }
    }

    println!("### Changes ({range})\n");
    for (title, items) in [
        ("#### ✨ Features", feats),
        ("#### 🎨 UI & UX", ui),
        ("#### 🐛 Bug Fixes", fixes),
        ("#### ⚡ Performance & Refactoring", perf),
        ("#### 📦 Chores & Other Changes", other),
    ] {
        if !items.is_empty() {
            println!("{title}");
            for l in items {
                println!("- {l}");
            }
            println!();
        }
    }
    Ok(())
}

/// Writes an executable `.git/hooks/pre-push` script that runs `cargo xtask check` before pushing.
fn cmd_install_hooks() -> Result<(), String> {
    let root = workspace_root()?;
    let hooks_dir = root.join(".git").join("hooks");
    if !hooks_dir.exists() {
        return Err(".git/hooks directory not found — make sure this is a git repository".to_string());
    }

    let hook_path = hooks_dir.join("pre-push");
    let script = "#!/usr/bin/env sh\nset -e\necho \"[corevia pre-push] Running cargo xtask check...\"\ncargo xtask check\n";
    fs::write(&hook_path, script)
        .map_err(|e| format!("Failed to write {}: {e}", hook_path.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&hook_path)
            .map_err(|e| format!("Failed to read permissions for {}: {e}", hook_path.display()))?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&hook_path, perms)
            .map_err(|e| format!("Failed to set +x on {}: {e}", hook_path.display()))?;
    }

    println!(
        "[xtask] Installed pre-push git hook: {}",
        hook_path.display()
    );
    Ok(())
}

/// Recursively deletes all files and subdirectories inside `dir`, returning `(removed_files, freed_bytes)`.
fn remove_dir_contents(dir: &Path) -> (usize, u64) {
    let mut files = 0usize;
    let mut bytes = 0u64;
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let (f, b) = remove_dir_contents(&path);
            files += f;
            bytes += b;
            let _ = fs::remove_dir(&path);
        } else if let Ok(meta) = entry.metadata() {
            let len = meta.len();
            if fs::remove_file(&path).is_ok() {
                files += 1;
                bytes += len;
            }
        }
    }
    (files, bytes)
}

/// Clears `dist/` and local/OS-specific Corevia log directories, printing the reclaimed byte count.
fn cmd_clean_logs() -> Result<(), String> {
    let root = workspace_root()?;
    let mut targets = vec![
        root.join("dist"),
        root.join("target").join("debug").join("logs"),
        root.join("target").join("release").join("logs"),
        root.join("target").join("dist").join("logs"),
    ];

    if let Ok(local_app_data) = env::var("LOCALAPPDATA") {
        targets.push(PathBuf::from(local_app_data).join("Corevia").join("logs"));
    }
    if let Ok(home) = env::var("HOME") {
        targets.push(
            PathBuf::from(&home)
                .join(".local")
                .join("state")
                .join("corevia")
                .join("logs"),
        );
        targets.push(
            PathBuf::from(home)
                .join("Library")
                .join("Logs")
                .join("Corevia"),
        );
    }

    let mut total_files = 0usize;
    let mut total_bytes = 0u64;
    for dir in targets {
        if dir.exists() {
            let (f, b) = remove_dir_contents(&dir);
            if f > 0 {
                println!(
                    "  [cleaned] {} ({f} files, {:.2} MB)",
                    dir.display(),
                    b as f64 / (1024.0 * 1024.0)
                );
            }
            total_files += f;
            total_bytes += b;
        }
    }

    println!(
        "\n[xtask] Total removed: {total_files} files ({:.2} MB)",
        total_bytes as f64 / (1024.0 * 1024.0)
    );
    Ok(())
}

/// Generates an HTML workspace coverage report using `cargo llvm-cov`, optionally opening it when
/// `--open` is passed.
fn cmd_coverage(args: &[String]) -> Result<(), String> {
    let root = workspace_root()?;
    let cargo = cargo_bin();
    if !has_cargo_subcommand("llvm-cov", &root) {
        return Err(
            "Tool `cargo-llvm-cov` is not installed.\n\
             Install it with:\n\
               rustup component add llvm-tools-preview\n\
               cargo install cargo-llvm-cov"
                .to_string(),
        );
    }

    let mut cov_args = vec!["llvm-cov", "--workspace", "--html"];
    if args.iter().any(|a| a == "--open") {
        cov_args.push("--open");
    }
    run_step("Generating HTML test coverage report", &cargo, &cov_args, &root)?;

    let report = root
        .join("target")
        .join("llvm-cov")
        .join("html")
        .join("index.html");
    println!("\n[xtask] Coverage report ready: {}", report.display());
    Ok(())
}

/// Computes the lowercase 64-character hex SHA-256 digest of `data` without external dependencies.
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
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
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

        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }

    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_semver() {
        assert!(is_valid_semver("0.1.0"));
        assert!(is_valid_semver("1.12.34"));
        assert!(!is_valid_semver("v0.1.0"));
        assert!(!is_valid_semver("0.1"));
        assert!(!is_valid_semver("0.1.0-beta"));
    }

    #[test]
    fn computes_standard_sha256() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
