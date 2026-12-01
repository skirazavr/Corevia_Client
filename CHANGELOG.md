# Changelog

All notable changes to **Corevia Client** are automatically documented in this file on every release.

## [v1.0.1] — 2026-12-01

### ✨ New Features
- **Notifications,users:** Wire server-side pagination in notifications popover and users view ([`c02c579`](https://github.com/skirazavr/Corevia_Client/commit/c02c57961c8ca1c5c8ce60e3290735f79f874eab))
- **Ai,mail,portal,payments:** Add multi-provider AI, SMTP mail modal, portal actions, and payments pagination ([`f3076cc`](https://github.com/skirazavr/Corevia_Client/commit/f3076ccff9cd8f510547447cacb9815fb5e319aa))
- **Scheduler:** Add database backup creation and restore UI ([`80b7f8c`](https://github.com/skirazavr/Corevia_Client/commit/80b7f8c09725c25e9a65b16436ae9ef3309038df))
- **Stress:** Add load profiles, Chaos Monkey fault injection, 15 E2E/security checks, and full operation mix ([`816e9ec`](https://github.com/skirazavr/Corevia_Client/commit/816e9ec505784c4cbbc90b4216a1e5e770b813d2))
- **Pagination:** Wire server-side pagination across GUI views, API client, and stress suite ([`d106567`](https://github.com/skirazavr/Corevia_Client/commit/d106567b00a79b7a96c7290df96000589a9b2252))
- **Stress:** Add graphical Corevia Stress Lab crate (Iced 0.14) ([`4642c6e`](https://github.com/skirazavr/Corevia_Client/commit/4642c6ed9bbd1458deb8123c6d45c26cd8e23146))

### 🐛 Bug Fixes
- **Localization:** Localize RabbitMQ queue names, counters, and webhook delivery statuses ([`c455b34`](https://github.com/skirazavr/Corevia_Client/commit/c455b34266a25a25860e68690bbe490a2f1ce25e))

### ⚡ Performance & Refactoring
- **Graphql:** Consolidate annual report, client details, and order refs into composite queries ([`62e696f`](https://github.com/skirazavr/Corevia_Client/commit/62e696f84cfa4daf49d617f9e0ef37e171e35d60))

### 📦 Maintenance & Docs
- **Readme:** Remove non-existent pre-built releases section ([`9902d18`](https://github.com/skirazavr/Corevia_Client/commit/9902d187c89bb172db60ef211c22b5ff0ce5543d))
- **Theme,icons,docs:** Switch app, icons, and SVGs to terracotta and rewrite README ([`04493ac`](https://github.com/skirazavr/Corevia_Client/commit/04493ac892a7269b4cc2134d3e175fb0e8f2e0d5))
- **Dependencies:** Upgrade reqwest from 0.12 to 0.13 ([`b450147`](https://github.com/skirazavr/Corevia_Client/commit/b45014777d46f8544575a41d5d674ec5a5cb0abb))

**Full Changelog:** [`v1.0.0...v1.0.1`](https://github.com/skirazavr/Corevia_Client/compare/v1.0.0...v1.0.1)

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

