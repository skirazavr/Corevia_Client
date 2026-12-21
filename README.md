<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="crates/gui/assets/icons/app_dark.png">
  <source media="(prefers-color-scheme: light)" srcset="crates/gui/assets/icons/app_light.png">
  <img alt="Corevia Logo" src="crates/gui/assets/icons/app_dark.png" width="112" height="112">
</picture>

# Corevia Client

**Native cross-platform desktop client for Corevia CRM built with Rust and Iced**

[![Rust](https://img.shields.io/badge/Rust-Native%20Desktop-d97757?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Iced](https://img.shields.io/badge/UI-Iced%20(wgpu)-c25937?style=for-the-badge)](https://iced.rs/)
[![Platforms](https://img.shields.io/badge/OS-Windows%20%7C%20macOS%20%7C%20Linux-a84828?style=for-the-badge)](#building--first-launch)
[![Themes](https://img.shields.io/badge/Theme-Terracotta%20Dark%20%26%20Light-8f4f3b?style=for-the-badge)](#appearance--localization)
[![License](https://img.shields.io/badge/License-MIT-594b45?style=for-the-badge)](LICENSE)

<br/>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/banner.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/banner-light.svg">
  <img src="docs/banner.svg" alt="Corevia Client Banner" width="100%"/>
</picture>

</div>

---

## What Is Corevia Client?

**Corevia Client** is the fast, native desktop application for **[Corevia Server](https://github.com/Skirazavr/Corevia)**. Instead of running inside a heavy web browser, it renders directly on your GPU via Rust + Iced, integrates with your operating system's native notifications and credential vault, stays synchronized in real time over WebSocket, and works identically on **Windows**, **macOS**, and **Linux**.

---

## What Every Screen & Feature Does

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/features-overview.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/features-overview-light.svg">
  <img src="docs/features-overview.svg" alt="Corevia Features Overview" width="100%"/>
</picture>

### Daily CRM Workflow
- **Dashboard** — your home overview: active KPIs, upcoming tasks, open deals, recent notifications, and overdue balances.
- **Global Search & Quick Commands (`Ctrl+K` / `Cmd+K`)** — instant command palette that jumps directly to any client, company, lead, quote, deal, task, product, or page, plus `>` command mode (theme, language, backups, sync, lock screen). Supports sidebar **Favorites (Pins)** and **Recents**.
- **Keyboard Shortcuts (`Ctrl+/`) & Quick Switch (`Alt+1..6`)** — built-in shortcuts reference modal and 1-keystroke switching between Dashboard, Tasks, Leads, Clients, Deals, and Payments.
- **Screen Lock (`Ctrl+L`) & Idle Auto-Lock** — lock the workspace immediately or after configurable inactivity (5 / 15 / 30 min) without losing open tabs or drafts; unlock with password or **Windows Hello** biometrics. Sensitive copied portal links auto-clear from the clipboard after 45 seconds.
- **Template Studio & Native Preview** — inline split-view HTML email editor with live debounced preview, Desktop/Mobile (380 px) toggle, **Open in Browser**, variable validation chips, click-to-copy DOCX/XLSX placeholders, native Word A4 sheet & Excel grid preview, and 1-click **Test file** export.
- **Native Performance** — uses `mimalloc` global allocator, clean native Sans-Serif UI typography (`Merriweather` display headers), and optional page-1 reset when switching views (`settings.json`).
- **Leads & Pipeline** — capture inbound or manual leads, move them through pipeline stages (`NEW → QUALIFIED → PROPOSAL → NEGOTIATION → WON / LOST`), and convert qualified leads into Clients & Deals in one click.
- **Commercial Quotes** — build multi-line proposals with discounts, VAT, and validity dates. From each quote row you can:
  - Copy the **Public Client Portal Link** to send in any messenger.
  - Click **Send Email** to dispatch a styled HTML commercial offer directly to the client.
  - Read **Client Feedback** left by the customer on the web portal after they accept or decline.
  - Convert accepted quotes into active Deals with one click.
- **Deals (Orders)** — manage order line items, close/cancel deals, generate proforma invoices & VAT fakturas (`.xlsx`), attach documents, and copy the **Public Order Tracker Link** for your customer.
- **Clients, Companies & Products** — server-paginated directories with search, sorting, **Client 360° Timeline & Notes**, **Excel (`.xlsx`) export**, and **Bulk CSV / XLSX Import** right inside Clients and Products.
- **Payments & Debtors** — server-paginated receivables ledger with status filters (`Overdue`, `Partially Paid`, `Unpaid`), payment history, due-date calendar picker, cash/bank payment registration, client advance credit redemption, payment voiding, and 1-click **Send Payment Reminder** HTML emails.
- **Documents** — unified server-paginated registry of contracts (`.docx`), proforma invoices, and VAT fakturas with instant download.
- **Tasks & Reports** — switchable **Table / Kanban Board** with priorities, assignees, and comments, plus monthly and annual financial reports.

### AI Assistant & Security Oversight
- **Multi-Provider AI Setup** *(Protected Admin)* — open **Account Menu → Settings → AI Assistant** to choose your provider (**OpenAI-Compatible**, **Anthropic**, **Google Gemini**, **Ollama**, **Mistral**, or **DeepSeek**). Switching providers automatically fills the default Base URL and model placeholder; **Ollama** works locally with no API key required. Includes a live **Test Connection** button with latency measurement.
- **Streaming AI Chat** — real-time SSE responses with Markdown formatting, tables, collapsible lists, clickable links to CRM orders/invoices, and saved conversation history.
- **AI Oversight** *(Protected Admin)* — review employee AI conversations with automatic security risk flags (credential probes, bulk export attempts, unauthorized deletion/void requests).

### SMTP Mail & Client Portal Settings *(Admin)*
Open **Account Menu → Settings → Mail & Client Portal** to configure outbound email without editing server config files:
- Toggle **Enabled**, **STARTTLS**, and **SSL/TLS**.
- Enter **SMTP Host**, **Port**, **Username**, **Password** (stored encrypted on the server), **From Address**, **From Name**, and **Public Portal Base URL**.
- Enter any recipient email and click **Send Test** to verify delivery immediately.
- View the live list of **Recent Email Deliveries** (`SENT` / `FAILED`) right inside the modal.

### Encrypted Team Chats & Live Sync
- **Direct & Group Chats** — isolated **AES-256-GCM** encrypted rooms with encrypted file and image attachments, right-click menu (**Reply**, **Forward**, **Copy**, **Delete**), online/last-seen status, and `typing...` indicators.
- **Live WebSocket Sync** — open pages refresh automatically when teammates update records; sidebar shows online teammates; notification bell supports **server-side pagination** (`← 1 / N →`) and syncs read/dismiss state across all open sessions.

### Administration Views *(Admin)*
- **Users** — server-paginated user directory to create accounts, assign roles (`ADMIN`, `MANAGER`, `USER`), edit names/categories, and delete non-protected users.
- **Webhooks & API Keys** — create `crv_*` inbound webhook keys (shown once), configure outbound webhook subscriptions, test/retry deliveries, and inspect server-paginated delivery logs.
- **Scheduler & Backups** — manage dynamic cron jobs, trigger PostgreSQL backups, and restore from saved snapshots.
- **Audit Log** — server-paginated chronological log of every system change.
- **Profile & Active Sessions** — upload avatars, change password, and revoke active login sessions on other devices.

---

## Appearance & Localization

- **Themes** — **Warm Charcoal & Terracotta** (dark), **Warm Alabaster & Deep Terracotta** (light), or **System** (automatically follows Windows, macOS, or Linux OS theme).
- **Languages** — instant live switching between **English**, **Russian**, and **Belarusian** with zero restart required. All translations live in `crates/i18n` and are compiled into a standalone verified shared library (`i18n.dll` / `libi18n.so` / `libi18n.dylib`) in release builds.

---

## Security & Packaging

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/security-architecture.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/security-architecture-light.svg">
  <img src="docs/security-architecture.svg" alt="Corevia Client Security & Packaging Architecture" width="100%"/>
</picture>

- **OS-Native Encrypted "Remember Me"**:
  - **Windows**: Native Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`) with zero-overwrite on clear.
  - **macOS**: Native macOS Keychain (`/usr/bin/security`).
  - **Linux**: Native Secret Service (`secret-tool`) with an authenticated encrypted fallback bound to `/etc/machine-id`.
  - Passwords are **never** written in plaintext to `settings.json` or log files.
- **DLL Hijacking Protection (Release Builds)**:
  - During release compilation, `crates/gui/build.rs` computes the SHA-256 digest of the external `i18n` shared library and embeds it into the main binary.
  - At startup, `corevia` verifies the on-disk file's hash in constant time before loading it; if tampered or missing, launch halts safely.

---

## Building & First Launch

### Prerequisites
- **Rust** toolchain installed via [rustup](https://rustup.rs/).
- A running **Corevia Server** (defaults to `http://localhost:8080`).
- On **Linux (Ubuntu / Debian)**, install GUI & audio dev libraries:
  ```bash
  sudo apt-get update && sudo apt-get install -y \
    pkg-config libgtk-3-dev libxkbcommon-dev libwayland-dev \
    libx11-dev libxcursor-dev libxi-dev libxrandr-dev libfontconfig1-dev
  ```

### Build & Run Commands
```bash
# Run in development mode (embedded translations + colored console logs)
cargo run -p corevia-gui

# Check & lint entire workspace
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Run unit tests
cargo test --workspace

# Build a clean optimized bundle in dist/ (corevia + external SHA-256 verified i18n library)
cargo dist
```

### Connecting to Your Server
1. Start **Corevia Server** (or get its URL from your administrator, e.g., `http://localhost:8080` or `https://crm.yourdomain.com`).
2. Launch **Corevia Client**.
3. On the login screen (or in `settings.json`), enter your server URL.
   - If the server is brand new, the **Setup Wizard** will guide you through creating the first admin account.
   - Otherwise, sign in with your username and password.

---

## Configuration Reference (`settings.json` & Environment Variables)

On first launch, Corevia Client creates **`settings.json`** next to the executable (or in `%APPDATA%\Corevia\settings.json` on Windows, `~/Library/Application Support/Corevia/settings.json` on macOS, `~/.config/corevia/settings.json` on Linux if the install folder is read-only):

```json
{
  "theme": "system",
  "serverUrl": "http://localhost:8080",
  "soundEnabled": true,
  "language": "en"
}
```

| Setting / Env Var | Values / Default | What It Controls |
| --- | --- | --- |
| `theme` | `"system"`, `"dark"`, `"light"` | UI color scheme (Warm Charcoal & Terracotta dark, Warm Alabaster & Terracotta light, or follow OS) |
| `serverUrl` | `"http://localhost:8080"` | URL of your Corevia Server backend |
| `soundEnabled` | `true` / `false` | Enables or mutes notification & chat message sounds |
| `language` | `"en"`, `"ru"`, `"be"` | Interface language (English, Russian, Belarusian) |
| `COREVIA_API_URL` *(env)* | *(unset)* | Highest-priority environment variable overriding `serverUrl` from `settings.json` |
| `COREVIA_LOG` *(env)* | `debug` (dev) / `info` (release) | Log verbosity (`trace`, `debug`, `info`, `warn`, `error`, `off`); logs rotate automatically in `corevia.log` |

---

## Workspace Structure

```mermaid
flowchart LR
    GUI["crates/gui\n(Iced UI, Terracotta Themes, Views, OS Integration)"]
    API["crates/api\n(REST, GraphQL, SSE, STOMP WebSocket, Uploads)"]
    CORE["crates/core\n(Models, OS Credential Vault, Logging, i18n Loader)"]
    I18N["crates/i18n\n(EN / RU / BE Translations, SHA-256 Verified)"]
    STRESS["crates/stress\n(Graphical Load & Security Testing Suite)"]
    XTASK["xtask\n(Packaging & Maintenance CLI)"]
    SRV[("Corevia Server\nJava · Spring Boot · PostgreSQL · RabbitMQ")]

    GUI --> API
    GUI --> CORE
    API --> CORE
    STRESS --> API
    CORE -.->|"dev: rlib / release: SHA-256 cdylib"| I18N
    API <-->|"HTTPS / SSE / WSS"| SRV
```

| Crate | Purpose |
| --- | --- |
| [`crates/i18n`](crates/i18n) | Sole source of truth for all UI strings in **English**, **Russian**, and **Belarusian** |
| [`crates/core`](crates/core) | UI-agnostic domain models, parsers, OS-native encrypted credential storage, logging, and verified `i18n` loader |
| [`crates/api`](crates/api) | Authenticated HTTP/GraphQL/SSE/STOMP-WebSocket client (`reqwest` + `rustls`) |
| [`crates/gui`](crates/gui) | Native Iced desktop application, Terracotta dark/light themes, custom title bar, and OS integration |
| [`crates/stress`](crates/stress) | Graphical Corevia Stress Lab for load profiles, fault injection, and end-to-end security checks |
| [`xtask`](xtask) | Automation CLI (`cargo dist`, `check`, `bump`, `deps`, `doctor`, `changelog`, `clean-logs`) |

---

## Contributing & License

- Development guidelines and verification checklists: [`AGENTS.md`](AGENTS.md)
- Licensed under the [MIT License](LICENSE) © **Skirazavr**.
