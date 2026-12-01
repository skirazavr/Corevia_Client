# Changelog

All notable changes to **Corevia Client** are automatically documented in this file on every release.

## [v1.0.0] — 2026-12-01

### ✨ New Features
- **Webhooks:** Add webhook delivery log, test/retry controls, and RabbitMQ/DLQ monitor ([`fdf16a2`](https://github.com/skirazavr/Corevia_Client/commit/fdf16a28a8e648a247c22b1e04e1f82ae07dc1ce))
- **Desktop:** Add native Drag & Drop, Customization/Trash view, Client AI 360 brief, tags/custom fields, and SHA-256 updater ([`78e0440`](https://github.com/skirazavr/Corevia_Client/commit/78e0440c6ab3c3a3a2fe6cc20093da6f574096a9))
- Initial Corevia CRM/ERP native desktop client release (Rust 2024 / Iced 0.14) ([`1ecfe4a`](https://github.com/skirazavr/Corevia_Client/commit/1ecfe4a0287785fdb245cb89c6bc34c10c324e25))

### 🎨 UI & Localization
- **Localization:** Replace 360° labels with clear names and translate modal error keys ([`bba6f7d`](https://github.com/skirazavr/Corevia_Client/commit/bba6f7d810c76fcdf64954858307dbe6cafd3cc8))
- **Localization:** Localize customization entity/field types and convert ALL-CAPS field captions to Sentence case ([`3e6f028`](https://github.com/skirazavr/Corevia_Client/commit/3e6f028962bd4a00ae2214049710a3169596fb12))

### 🐛 Bug Fixes
- **Profile:** Localize password input placeholders ([`94141d9`](https://github.com/skirazavr/Corevia_Client/commit/94141d9473fc4d1daaca1a04f986fbfb992b916f))
- **Localization:** Fix raw i18n keys in clients/users/payments/markdown/file-dialogs and restore MANAGER/CLIENT/OVERDUE codes ([`43dea6a`](https://github.com/skirazavr/Corevia_Client/commit/43dea6a5af165c47fcd95aec43b58135b9a4b558))
- **Localization:** Replace 32 legacy format placeholders ({}, {var}) with positional {0}..{3} in Russian translations ([`6e63b43`](https://github.com/skirazavr/Corevia_Client/commit/6e63b43509f9c5471a0d7950942941ae5a012e81))

### 📦 Maintenance & Docs
- **CI:** Replace multi-platform release builds with versioned changelog workflow ([`cf44dac`](https://github.com/skirazavr/Corevia_Client/commit/cf44dac3fa6f9165cba4717ab8aef1df8041f57a))
- **Rustdoc:** Add comprehensive Rustdoc across all 95 Rust source files ([`cd467ae`](https://github.com/skirazavr/Corevia_Client/commit/cd467ae9e1816d3d9d008add829eb14ed0b5ab26))
- **Dependencies:** Bump actions/checkout from 4 to 7 ([`9ec41cd`](https://github.com/skirazavr/Corevia_Client/commit/9ec41cdb3af87d54f44eff76e299babeeef4fde1))

## [v0.1.0] — 2026-11-28

### ✨ Features
- feat: initial Corevia CRM/ERP native desktop client release (Rust 2024 / Iced 0.14) (`1ecfe4a`)

