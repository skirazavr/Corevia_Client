# Changelog

All notable changes to **Corevia Client** are automatically documented in this file on every release.

## [v1.0.4] — 2026-12-14

### ✨ New Features
- **UI:** Extract assets and theme into SHA-256 verified external libraries and switch font to Source Serif 4 ([`4817443`](https://github.com/skirazavr/Corevia_Client/commit/481744341becd1d4f02500cf78814615a22e0c13))
- **Core,api:** Add offline mutation queue and proprietary platform API endpoints ([`c43d2b4`](https://github.com/skirazavr/Corevia_Client/commit/c43d2b452198919d63a6674c6c4bb7e54d7a6bdd))

### 🎨 UI & Localization
- **Gui,i18n:** Refine native window backdrop, splash, and localization ([`5aab6f0`](https://github.com/skirazavr/Corevia_Client/commit/5aab6f0c48906e6e4f9110e6eab3724c810e712b))

### 🐛 Bug Fixes
- **UI:** Strip Win32 caption buttons from borderless splash window ([`f3279af`](https://github.com/skirazavr/Corevia_Client/commit/f3279afb4bf8ceedb2016b2fc233398e3cf837d1))
- **API:** Switch rustls provider to aws-lc-rs to eliminate deprecation warning ([`1fb1c08`](https://github.com/skirazavr/Corevia_Client/commit/1fb1c08effaa1f7ed9542ba18f712e58bdb3284a))
- **UI:** Localize filter pills and AI reply desktop notification title ([`50d7eca`](https://github.com/skirazavr/Corevia_Client/commit/50d7ecaff2dc84dfff4dc797a8a0bb2e13a3dc1a))

### ⚡ Performance & Refactoring
- **Stress:** Deduplicate record_ok and record_err in metrics ([`b32cde4`](https://github.com/skirazavr/Corevia_Client/commit/b32cde4c99fb3a17fa6b4ee49cb9835046db19f3))
- **Stress:** Deduplicate scroll rail, box, and selectable button styles ([`9d8c014`](https://github.com/skirazavr/Corevia_Client/commit/9d8c01499f65fe79c4d66f693aaa052ae8cfdd2d))
- **UI:** Deduplicate glass opacity and danger hover color ([`5f0a745`](https://github.com/skirazavr/Corevia_Client/commit/5f0a74526d3f001c4e1a86b7504be629aae4c049))

**Full Changelog:** [`v1.0.3...v1.0.4`](https://github.com/skirazavr/Corevia_Client/compare/v1.0.3...v1.0.4)

## [v1.0.3] — 2026-12-02

### ✨ New Features
- **Currency:** Make MANUAL rate mode adaptive with highlighted editor, auto base sync, and rate deletion ([`af1c6bf`](https://github.com/skirazavr/Corevia_Client/commit/af1c6bf2e7fbaafb48f2e6474b41815b3963dadc))
- **Users,gui,i18n:** Add custom RBAC role picker on user creation and help tooltips across all new sections ([`ed5a64c`](https://github.com/skirazavr/Corevia_Client/commit/ed5a64c670d11b3e53796bd9401af9b1eaeb8efc))
- **Gui,i18n:** Add order revisions/attachments, RAG/OIDC/templates, inventory/currency/calendar tabs, Kanban, bulk actions, and live sync ([`89d042c`](https://github.com/skirazavr/Corevia_Client/commit/89d042cb80f2589eb2cc1aa8f1719b8ac5e5c035))
- **Core,api:** Add inventory, multi-currency, calendar, portal, RAG, template, and cache APIs ([`c25f65f`](https://github.com/skirazavr/Corevia_Client/commit/c25f65fbfa0b4d2327dacbee1a22f81cff5e84a0))
- **UI:** Add per-user toggleable help tooltips across all views and animated Appearance subview ([`517a65a`](https://github.com/skirazavr/Corevia_Client/commit/517a65ad7c254129ef4079cd82b3a72dbd1a9603))

### 🐛 Bug Fixes
- **Release,macos:** Import Theme unconditionally on macOS and use standard release profile in release workflow ([`2815e3b`](https://github.com/skirazavr/Corevia_Client/commit/2815e3b9ca6fc0d31b9f718d7feb749e7bf3d761))
- **Currency:** Persist selected base currency and rate source before syncing rates ([`eb8cad6`](https://github.com/skirazavr/Corevia_Client/commit/eb8cad6f24075f01790b5dff829aa2afc55fe7b5))

### ⚡ Performance & Refactoring
- **UI:** Extract shared attachments, revisions, pill_toggle, segmented_toggle_button, and bordered_button_style helpers ([`a2e8a97`](https://github.com/skirazavr/Corevia_Client/commit/a2e8a97e85edb43b0b64ece86ed44cc2caea12b4))

### 📦 Maintenance & Docs
- **Release:** Build Windows/Linux/macOS bundles and publish GitHub Releases with CHANGELOG notes ([`2de5d67`](https://github.com/skirazavr/Corevia_Client/commit/2de5d679ae21e2cb3a3f6cfdb1df143d5aaa6235))
- **API:** Add loopback HTTP contract tests for inventory, currency, calendar, portal, and revisions ([`2d3140b`](https://github.com/skirazavr/Corevia_Client/commit/2d3140b0296c204b81ee1fb6ee3f5a32ee163ea1))

**Full Changelog:** [`v1.0.2...v1.0.3`](https://github.com/skirazavr/Corevia_Client/compare/v1.0.2...v1.0.3)

## [v1.0.2] — 2026-12-02

### ✨ New Features
- **Platform:** Add 2FA TOTP UI on profile/login, OIDC/SSO & RAG status tab, and client attachments ([`1536c83`](https://github.com/skirazavr/Corevia_Client/commit/1536c83d07fff5f603c6d8a3ae4bd873e51c8bdc))
- **Clients:** Add Envers revision history with 1-click restore and RAG client API ([`62f8462`](https://github.com/skirazavr/Corevia_Client/commit/62f8462c15f485f89aae42c88b1330dcbfba4e42))
- **Platform:** Sync attachments, 2FA/OIDC, automation rules, and full EN/RU/BE localization ([`ca00e0e`](https://github.com/skirazavr/Corevia_Client/commit/ca00e0ed3412087c13c22a514b85a4cccceda757))
- **Platform:** Sync custom RBAC roles and template manager UI ([`1fb9fcb`](https://github.com/skirazavr/Corevia_Client/commit/1fb9fcb42c7bb2372f40c6030761e73e893fe27d))
- **Platform:** Sync webhook event catalog and runtime module feature flags ([`bc67102`](https://github.com/skirazavr/Corevia_Client/commit/bc67102e3ddddc4dadd01ff00230ef62677e51e3))

### 🐛 Bug Fixes
- **UI:** Clear custom role and automation draft fields after creation ([`98bda27`](https://github.com/skirazavr/Corevia_Client/commit/98bda271d66e14aa9d094014b16f655e1d15b86d))
- **Scroll:** Reset search scroll to top only when all results fit on screen ([`93c81ee`](https://github.com/skirazavr/Corevia_Client/commit/93c81ee43dbbd0634a9f039943a5158674c3886b))
- **Scroll:** Hide back-to-top button globally when search, filters, or pagination shrink content ([`eae13e2`](https://github.com/skirazavr/Corevia_Client/commit/eae13e25feac2f61bedd8f6754384e0ef7b7decb))
- **Notifications,theme,settings:** Fix unread badge & dismiss pagination, warm terracotta backdrop, and unified minimalist settings icons ([`9f95845`](https://github.com/skirazavr/Corevia_Client/commit/9f9584504b555dbe479b18cc9d960acdd96f5ced))

### ⚡ Performance & Refactoring
- **UI:** Extract shared UI helpers and deduplicate view styles ([`fded571`](https://github.com/skirazavr/Corevia_Client/commit/fded5713448a3b2cb449fecef6d88f0fadfd1a29))
- **UI:** Apply clippy lifetime and style cleanups across views ([`621ea01`](https://github.com/skirazavr/Corevia_Client/commit/621ea01311ba0fc2b3757fe6ca1f5fbd80ab4581))

### 📦 Maintenance & Docs
- **Splash:** Remove vertical divider line between mascot and brand column ([`28b6b4e`](https://github.com/skirazavr/Corevia_Client/commit/28b6b4e66d73322eec5c16368ee3008ac03121db))
- **Scheduler:** Redesign Scheduler view with top action bar, 2x2 bento grid, and unified terracotta cards ([`283a2b8`](https://github.com/skirazavr/Corevia_Client/commit/283a2b8ec66aa6ccd01800aac5f2119f34cea83e))
- **Login:** Redesign colorful warm aurora mascot backdrop matching terracotta palette ([`78fbb24`](https://github.com/skirazavr/Corevia_Client/commit/78fbb24ea7d4a8c0399331fa4dbb1d755875681f))
- **Ui,stress:** Soften danger button crimson to match warm terracotta palette ([`f98b2b8`](https://github.com/skirazavr/Corevia_Client/commit/f98b2b87766d5cd84ff3e95d8462f0d1ee3d6c11))
- **Ui,stress:** Make danger buttons solid crimson with theme-matched text ([`3d17f8d`](https://github.com/skirazavr/Corevia_Client/commit/3d17f8de145e59bcb465d123f6034925dd99732f))
- **Stress:** Switch Corevia Stress Lab UI palette to warm charcoal & terracotta ([`d604320`](https://github.com/skirazavr/Corevia_Client/commit/d604320ec214ff102c258961c7791f496400b035))

**Full Changelog:** [`v1.0.1...v1.0.2`](https://github.com/skirazavr/Corevia_Client/compare/v1.0.1...v1.0.2)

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

