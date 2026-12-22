# AGENTS.md — Corevia Client (Rust 2024 / Iced 0.14)

This document defines the architecture, localization rules, build/security invariants, and verification workflow for AI agents working on **Corevia Client** (`d:\Corevia_Client`).

---

## 1. Workspace Architecture

- **Rust Edition**: 2024
- **GUI Framework**: Iced `0.14.x` (`wgpu`, `crisp`, `tokio`, `canvas`, `advanced`)
- **Workspace Crates**:
  - `crates/i18n` (`cdylib` + `rlib`, library name `i18n`) — **sole source of truth** for all UI strings in **EN / RU / BE**. Zero external dependencies.
  - `crates/core` — domain models, validation, structured logging (`logging.rs`), OS-native encrypted credential storage (`credentials.rs`), and `i18n` dynamic loader (`i18n.rs`).
  - `crates/api` — HTTP/GraphQL/WebSocket client (`reqwest` + `rustls`), multipart uploads, CSRF handling.
  - `crates/gui` (`bin = "corevia"`) — Iced desktop UI, views, themes, splash screen, `build.rs`.
  - `xtask` — build/release automation (`cargo dist`, `cargo xtask check`, `bump`, `doctor`).
- `default-members = ["crates/gui"]` in root `Cargo.toml` so `cargo build --release` only outputs `corevia.exe` + `i18n.dll` (no `.rlib`/`.d` junk from library crates).
- `.cargo/config.toml` sets `build-dir = "target/intermediates"` and defines `cargo dist` (`run --package xtask -- dist`).

---

## 2. Language & Localization (Strict Rules)

1. **All technical content MUST be in English**: code, comments, identifiers, `build.rs`, `xtask`, CI workflows, `README.md`, `CHANGELOG.md`, `Cargo.toml` descriptions, and commit messages.
2. **All UI localization lives EXCLUSIVELY in `crates/i18n/src/lib.rs`**:
   - Default language is **English (`"en"`, `Language::En`)**, persisted in `settings.json`.
   - Every key uses dot-notation (`domain.slug`, e.g. `"common.cancel"`, `"leads.create_lead"`, `"quotes.status.draft"`) and maps to `(en, ru, be)`.
   - **Zero Cyrillic UI string literals** anywhere outside `crates/i18n/src/lib.rs` (the only permitted exception is the keyboard layout match `"л" | "Л"` for `Ctrl+K` in `crates/gui/src/main.rs` and `Language::native_name` in `crates/core/src/i18n.rs`).
   - All views import `use crate::i18n::text;` instead of `iced::widget::text`.
   - Direct Iced widgets that do NOT auto-translate (such as `text_input(placeholder, ...)`) MUST wrap keys with `crate::i18n::t("...")`.
   - `theme::spaced(...)` resolves `i18n::t_str` before inserting hair-spaces.
   - Dynamic templates use `{0}`, `{1}`, ... with `i18n::tf("key", &[&arg0, &arg1])`.
   - Whenever adding a new key, **audit** that every referenced `"domain.key"` exists in `crates/i18n/src/lib.rs` with genuine English, Russian, and Belarusian translations.

---

## 3. Dev vs. Release Build & External `i18n` Security

- **`dev` (`cargo build` / `cargo run` / `cargo test`, `cfg(debug_assertions)`)**:
  - Single self-contained executable with embedded `i18n` (`feature = "embedded-i18n"`).
  - Opens console with ANSI-colored live logs (`DEBUG` level by default).
- **`release` / `dist` (`not(debug_assertions)`)**:
  - Embedded `i18n` is compiled out; no console window on Windows (`windows_subsystem = "windows"`).
  - `crates/gui/build.rs` compiles `crates/i18n/src/lib.rs` directly via `rustc` (`--crate-type cdylib -C opt-level=3 -C debuginfo=0 -C panic=abort -C strip=symbols`) directly next to the executable (`target/<profile>/i18n.{dll,so,dylib}`) and deletes MSVC sidecar artifacts (`.lib`, `.exp`, `.pdb`).
  - **Never invoke `cargo` recursively from `build.rs`** — it deadlocks on the workspace lock. Always invoke `rustc` directly.
  - On Windows release builds, `build.rs` passes `/DEBUG:NONE` so `corevia.pdb` is not generated.
  - **SHA-256 Integrity Check (DLL Hijacking Protection)**:
    - `build.rs` computes SHA-256 of the built `i18n.{dll,so,dylib}` and embeds it via `COREVIA_I18N_SHA256`.
    - `crates/core/src/i18n.rs` verifies the file's SHA-256 in constant time (`ct_eq`) **before** calling `LoadLibraryW` / `dlopen`.
    - If missing or tampered, the library is refused, an error is logged, and the splash screen halts with `"Missing required libraries"` + `Exit` button (never revealing internal library filenames in UI).

---

## 4. UI & Theme Rules

- **Themes**:
  - Dark: **Nordic Obsidian & Emerald Teal** (`map_dark_rgb` in `crates/gui/src/theme.rs`).
  - Light: **Alabaster Mint & Deep Pine Teal** (`map_light_rgb` in `crates/gui/src/theme.rs`).
  - Danger actions use **Crimson/Rose** (`ButtonKind::Danger`, `0xe18b79`).
- Always use `theme::rgb(...)` / `theme::rgba(...)` with hex values present in BOTH `map_dark_rgb` and `map_light_rgb`. If introducing a new hex color, add it to both maps so Dark and Light themes stay consistent.
- **No modal backdrop blur** — keep plain dark scrim overlays (no screenshot-based blur hacks).
- **Back-to-top button** is hidden on `Page::Assistant`.
- **Login mascot (`crates/gui/src/components/mascot.rs`)**:
  - Keep mascot rendering in its dedicated module.
  - Blush and eye-covering react strictly to actual password input focus (`operation::is_focused(PASSWORD_ID)`).
  - Mouse tracking moves eyes only; keep the head steady.
  - Use continuous Bezier morphing with damped state (`MascotState`); never snap-swap limb geometry or leave shoulder/wrist seams.
  - Use 20+ smooth quadratic layers for soft glows and keep glow bounds strictly inside the canvas (no banding or edge clipping).
- **Passkey UI**: Keep the login button label generic ("Sign in with Passkey"); do not mention "Windows Hello" in the UI text.
- **README SVG Banners (`docs/banner.svg`, `docs/banner-light.svg`)**: Use clean vector artwork with CSS animations; never add background grid lines.
- When adding a new `Page` to `shell.rs`:
  1. Update `PAGE_COUNT` in `crates/gui/src/views/shell.rs`.
  2. Update `PAGE_SCROLL_Y` array length in `crates/gui/src/components/controls.rs`.
  3. Add `presence_key`, `label`, `scroll_id`, `is_visible`, `localize_presence_page` in `crates/core/src/notifications.rs`, and `handle_escape` / `end_session` in `crates/gui/src/main.rs`.

---

## 5. Logging & Credential Security

- **Logging (`crates/core/src/logging.rs`)**:
  - Use `log_trace!`, `log_debug!`, `log_info!`, `log_warn!`, `log_error!` with explicit target modules (`"app"`, `"api"`, `"i18n"`, `"splash"`, `"credentials"`).
  - Controlled via `COREVIA_LOG=trace|debug|info|warn|error|off`.
  - Buffered file writer (`corevia.log`) with 5 MB rotation (5 backups) and automatic crash report pruning (keeps last 10).
  - **Never log passwords, cookies, CSRF tokens, or API secrets.**
- **Remember Me Credentials (`crates/core/src/credentials.rs`)**:
  - Windows: native DPAPI (`CryptProtectData`/`CryptUnprotectData` with host+user entropy) + zero-overwrite on `clear()`.
  - macOS: native System Keychain (`/usr/bin/security`).
  - Linux: native Secret Service (`secret-tool`), with authenticated encryption (`16-byte nonce + SHA-256-CTR + HMAC-SHA256`, `0600`) bound to `/etc/machine-id`.
  - **Never store plaintext passwords in `settings.json`.**

---

## 6. Local Packaging & Automated Changelog

- Automatic multi-platform GitHub Actions release builds and GitHub Releases are disabled.
- [`.github/workflows/changelog.yml`](.github/workflows/changelog.yml) accumulates commits silently on `main` and automatically prepends a human-readable version section to [`CHANGELOG.md`](CHANGELOG.md) (plus a git tag) only when `version` in `Cargo.toml` is bumped — no builds and no GitHub Releases.
- For local clean release output without Cargo's `examples/`/`.d`/lock files, use **`cargo dist`** (`dist/`).

---

## 7. Mandatory Verification Before Commit

Every change MUST pass all 3 checks with **0 warnings**:

```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p corevia-gui --bin corevia --no-default-features -- -D warnings
cargo test --workspace
```

- Tests must be deterministic under parallel execution (never mutate global atomics like `CURRENT_LANG` in unit tests; use pure helpers such as `lookup_in(key, lang)`).
- Use Conventional Commits (`feat(...)`, `ui(...)`, `fix(...)`, `security(...)`, `refactor(...)`, `chore(...)`) so the Release Bot categorizes changelog entries accurately.
