<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="crates/gui/assets/icons/app_dark.png">
  <source media="(prefers-color-scheme: light)" srcset="crates/gui/assets/icons/app_light.png">
  <img alt="Corevia Logo" src="crates/gui/assets/icons/app_dark.png" width="112" height="112">
</picture>

# Corevia Client

**Native cross-platform desktop client for Corevia CRM built with Rust 2024 and Iced 0.14**

[![Rust](https://img.shields.io/badge/Rust-2024%20Edition-22b8a6?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Iced](https://img.shields.io/badge/UI-Iced%200.14%20(wgpu)-38bdf8?style=for-the-badge)](https://iced.rs/)
[![Platforms](https://img.shields.io/badge/OS-Windows%20%7C%20macOS%20%7C%20Linux-34d399?style=for-the-badge)](#installation)
[![Arch](https://img.shields.io/badge/Arch-x64%20%7C%20arm64-fbbf24?style=for-the-badge)](#installation)
[![License](https://img.shields.io/badge/License-MIT-475569?style=for-the-badge)](LICENSE)

<br/>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/banner.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/banner-light.svg">
  <img src="docs/banner.svg" alt="Corevia Client Banner" width="100%"/>
</picture>

</div>

---

## Features

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/features-overview.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/features-overview-light.svg">
  <img src="docs/features-overview.svg" alt="Corevia Features Overview" width="100%"/>
</picture>

### Core CRM & Growth Modules
- **Dashboard** — live KPIs, upcoming tasks, active deals, recent notifications, and overdue balances.
- **Global Search (`Ctrl+K` / `Cmd+K`)** — instant command palette across clients, companies, leads, quotes, deals, tasks, products, and pages, plus sidebar **Favorites / Pins** and **Recents**.
- **Leads & Pipeline** — capture inbound and manual leads (`NEW → CONTACTED → QUALIFIED → CONVERTED / LOST`), track sources, estimated values, and convert qualified leads into clients & deals in one click.
- **Commercial Quotes** — create multi-line proposals with quantities, prices, and validity dates, track statuses (`DRAFT`, `SENT`, `ACCEPTED`, `REJECTED`, `EXPIRED`), copy **Public Portal Links** in one click, send HTML quote emails (`mail/quote-offer`), view recorded **Client Feedback** from the web portal, and convert accepted quotes directly into orders.
- **Deals, Clients, Companies & Products** — full-featured server-paginated tables with search, filters, detail views, 1-click **Order Portal Link** copy, **Client 360° Timeline & Notes**, **Excel (`.xlsx`) export**, and **CSV / XLSX Bulk Import** directly from Clients & Products views.
- **Payments & Documents** — server-paginated receivables & debtors ledger (`GET /api/payments/debtors/page` with status/field/search filtering), overdue alerts, 1-click **Send Payment Reminder** HTML emails, payment registration, advance redemption, voids, agreements, and invoices.
- **Tasks & Reports** — switchable **Table / Kanban Board**, statuses, priorities, comments, and monthly/annual analytics.
- **SMTP Mail & Client Portal** *(Admin)* — dedicated Settings modal to configure SMTP host/port/auth, `STARTTLS`/`SSL` toggles, encrypted password storage, public portal base URL, send live **Test SMTP** emails, and inspect recent **Email Delivery Logs**.
- **Webhooks & API Keys** *(Admin)* — generate `crv_*` inbound webhook keys with one-time secret reveal, copy ready-to-use `POST /api/webhooks/leads` endpoints for external websites, manage outbound event subscriptions, and inspect delivery logs.
- **Profile & Administration** — **Active Sessions** management across devices, password changes, avatars, user management, dynamic task scheduler, database backups & restore, and full audit logs.

### AI Assistant & Oversight
- **Multi-Provider AI Setup** *(Admin)* — switch seamlessly between **OpenAI-Compatible**, **Anthropic (Claude)**, **Google Gemini**, **Ollama (local, no API key required)**, **Mistral**, and **DeepSeek** with automatic default Base URL and model placeholders plus live connectivity diagnostics.
- **Real-time SSE streaming** with Markdown rendering, structured tables, and expandable product lists (`<details>`).
- **Clickable deep links** to orders (`#ORD-...`) and invoices directly inside assistant replies.
- **UUID chat history** with session switching and deletion.
- **AI Oversight** *(restricted to `ADMIN + protectedUser`)* — audit employee AI conversations, automatic risk detection (deletions, voids, bulk export attempts, secret leaks), and real-time security alerts.

### Telegram-Style Encrypted Private & Group Chats
- **Isolated AES-256-GCM encryption** with per-chat keys for both direct and **group chats**, including **encrypted file & image attachments**.
- **Live presence indicators** — `online` status, `last seen` timestamps, and real-time `typing...` indicators.
- **Right-click context menu** on any message: **Reply** (quote), **Forward**, **Copy**, and **Delete** (*Delete for everyone* / *Delete for me*).
- **Telegram-style notifications** — unread badges, custom notification sound (`chat_message.mp3`), in-app toasts, and native OS notifications when minimized.

### Live WebSocket, Localization & Native OS Integration
- **Live CRM synchronization** (`/topic/crm/events`) — open views refresh automatically without manual reloads.
- **Team online presence** (`/topic/presence`) — live sidebar indicator showing active teammates and their current page.
- **Multi-device notification sync** (`/user/queue/notifications-sync`) with automatic resync after reconnection.
- **3-Language Dynamic Localization (`crates/i18n`)** — instant live switcher between **English (`en`, default)**, **Russian (`ru`)**, and **Belarusian (`be`)** with 1,300+ verified keys stored in a single external shared library (`i18n.dll` / `libi18n.so` / `libi18n.dylib`).
- **Themes** — **Nordic Obsidian & Emerald Teal** (dark), **Alabaster Mint & Deep Pine Teal** (light), and automatic OS theme sync.
- **Native OS Integration**:
  - **Windows** (`x64`, `arm64`) — `DX12`, DWM dark/light title bar, `Shell_NotifyIconW`, `winmm`, registry system theme watcher, embedded Win32 PerMonitorV2 manifest.
  - **macOS** (`x64`, `arm64`) — `Metal`, native traffic lights, `osascript` notifications, `afplay`, `AppleInterfaceStyle` sync, embedded `Info.plist`, `.pkg` installer.
  - **Linux** (`x64`, `arm64`) — `Vulkan`/`GL` (`X11` + `Wayland`), `notify-send`, `paplay`/`pw-play`/`ffplay`, XDG Portal/GNOME/KDE theme sync, `.deb` and `.tar.gz` packages.

---

## Security, Localization & Packaging

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/security-architecture.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/security-architecture-light.svg">
  <img src="docs/security-architecture.svg" alt="Corevia Client Security & Packaging Architecture" width="100%"/>
</picture>

- **Dev vs. Release Builds**:
  - **`dev` (`cargo run` / `cargo test`)** builds a single self-contained binary with embedded `i18n` and an ANSI-colored live debug console.
  - **`release` / `dist` (`cargo dist`)** compiles `corevia` without a console window (`windows_subsystem = "windows"`) alongside a stripped external `i18n.{dll,so,dylib}` built directly by `rustc` in `build.rs` (zero `.pdb`/`.lib`/`.exp` sidecars).
- **DLL Hijacking Protection (SHA-256 Gate)**:
  - At compile time, `crates/gui/build.rs` hashes the built `i18n` library and embeds `COREVIA_I18N_SHA256`.
  - At startup, `crates/core/src/i18n.rs` verifies the on-disk file's SHA-256 in **constant time** before calling `LoadLibraryW` / `dlopen`. If missing or modified, the library is refused and the splash screen halts safely.
- **OS-Native Encrypted "Remember Me"**:
  - **Windows**: Native DPAPI (`CryptProtectData` / `CryptUnprotectData` with host+user entropy) + zero-overwrite on clear.
  - **macOS**: Native System Keychain (`/usr/bin/security`).
  - **Linux**: Native Secret Service (`secret-tool`), with an authenticated fallback (`16-byte nonce + SHA-256-CTR + HMAC-SHA256`, `0600`) bound to `/etc/machine-id`.
  - Plaintext passwords are **never** written to `settings.json` or logs.
- **Structured Leveled Logging**:
  - Controlled via `COREVIA_LOG=trace|debug|info|warn|error|off`.
  - Buffered file logging (`corevia.log`) with 5 MB rotation (5 backups) and automatic crash report pruning (keeps last 10).

---

## Workspace Architecture

```mermaid
flowchart LR
    GUI["crates/gui\n(Iced 0.14, wgpu, Views, OS Integration)"]
    API["crates/api\n(REST, GraphQL, SSE, STOMP/WS, Multipart)"]
    CORE["crates/core\n(Models, DPAPI/Keychain Vault, Logging, i18n Loader)"]
    I18N["crates/i18n\n(EN / RU / BE cdylib + rlib, SHA-256 Verified)"]
    XTASK["xtask\n(cargo dist, check, bump, doctor)"]
    SRV[("Corevia Server\nJava 27 · Spring Boot 4.2 · PostgreSQL · RabbitMQ")]

    GUI --> API
    GUI --> CORE
    API --> CORE
    CORE -.->|"dev: rlib / release: SHA-256 cdylib"| I18N
    API <-->|"HTTPS / SSE / WSS (STOMP)"| SRV
```

| Crate | Purpose |
| --- | --- |
| [`crates/i18n`](crates/i18n) | Sole source of truth for all UI strings in **EN / RU / BE** (`cdylib` + `rlib`, zero dependencies) |
| [`crates/core`](crates/core) | Domain models, JSON/GraphQL parsers, OS-native encrypted credential storage, structured logging, dynamic `i18n` loader with SHA-256 verification |
| [`crates/api`](crates/api) | HTTP/GraphQL client (`reqwest` + `rustls`), multipart CSV/XLSX & attachment uploads, CSRF handling, AI SSE streaming, STOMP-over-WebSocket client |
| [`crates/gui`](crates/gui) | `Iced 0.14` desktop UI, Nordic/Alabaster themes, custom title bar, Markdown renderer, native notifications & audio |
| [`xtask`](xtask) | Automation CLI (`cargo dist`, `cargo xtask check`, `bump`, `deps`, `doctor`, `changelog`, `install-hooks`, `clean-logs`) |

---

## Installation

Pre-built release packages for all platforms are published under **[Releases](../../releases)**:

| OS | Architecture | Format | Contents & Installation |
| --- | --- | --- | --- |
| **Windows** | `x64`, `arm64` | `corevia-windows-*.zip` | Extract `corevia.exe` + `i18n.dll` into a folder and run `corevia.exe` |
| **macOS** | `x64`, `arm64` | `corevia-macos-*.pkg` / `.tar.gz` | Open `.pkg` to install `Corevia.app` (bundles `libi18n.dylib`) into `/Applications` |
| **Linux (Debian/Ubuntu)** | `x64`, `arm64` | `corevia-linux-*.deb` | `sudo apt install ./corevia-linux-*.deb` |
| **Linux (Portable)** | `x64`, `arm64` | `corevia-linux-*.tar.gz` | Extract `corevia` + `libi18n.so` and run `./corevia` |

---

## Building from Source

### Prerequisites
- **Rust** (2024 edition, stable toolchain via [rustup](https://rustup.rs/))
- A running **Corevia** backend server (defaults to `http://localhost:8080`)

#### Extra Dependencies on Linux (Ubuntu / Debian)
```bash
sudo apt-get update
sudo apt-get install -y \
  pkg-config libgtk-3-dev libxkbcommon-dev libwayland-dev \
  libx11-dev libxcursor-dev libxi-dev libxrandr-dev libfontconfig1-dev
```

### Build & Verification Commands
```bash
# Full lint & check (0 warnings, both dev and external-i18n release feature sets)
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p corevia-gui --bin corevia --no-default-features -- -D warnings

# Run all workspace tests
cargo test --workspace

# Clean release bundle in dist/ (corevia + i18n.{dll,so,dylib}, fat LTO)
cargo dist
```

---

## Configuration

On first launch, the client automatically creates a human-readable **`settings.json`** next to the executable:

```json
{
  "theme": "system",
  "serverUrl": "http://localhost:8080",
  "soundEnabled": true,
  "language": "en"
}
```

| Option | Description |
| --- | --- |
| `settings.json` | Created next to `corevia.exe` (Windows), `corevia` (Linux), or `Corevia.app` (macOS). Falls back to `%APPDATA%\Corevia\settings.json` (Windows), `~/Library/Application Support/Corevia/settings.json` (macOS), or `~/.config/corevia/settings.json` (Linux) when the binary directory is read-only. |
| `COREVIA_API_URL` | Highest-priority environment variable overriding `serverUrl` from `settings.json`. |
| `COREVIA_LOG` | Sets log verbosity (`trace`, `debug`, `info`, `warn`, `error`, `off`). Defaults to `debug` in dev and `info` in release. |
| `.cargo/config.toml` | Redirects build intermediates into `target/intermediates` to keep release outputs clean. |

---

## Contributing & AI Agents

Architecture invariants, localization rules, security checklists, and mandatory verification commands are documented in [`AGENTS.md`](AGENTS.md) (referenced by [`CLAUDE.md`](CLAUDE.md)).

---

## License

Licensed under the [MIT License](LICENSE) © **Skirazavr**.
