# Contributing to Corevia Client

Thank you for your interest in **Corevia Client** (Rust 2024 / Iced 0.14).

## 1. License & Contribution Terms

Corevia Client is distributed under the **Corevia Source-Available License** ([LICENSE](LICENSE)) and protected by the [Trademark & Brand Policy](TRADEMARK.md).

By submitting a pull request, patch, or issue contribution, you agree that:

1. Your contribution is your original work (or you have full rights to submit it);
2. Your contribution may be included, maintained, and relicensed as part of Corevia under [LICENSE](LICENSE).

## 2. Development Setup

- **Rust**: 2024 edition (`rustup update stable`)
- **Build & run (dev)**: `cargo run`
- **Clean local release bundle**: `cargo dist`

## 3. Mandatory Verification

Before opening a pull request, all three checks must pass with **0 warnings**:

```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p corevia-gui --bin corevia --no-default-features -- -D warnings
cargo test --workspace
```

## 4. Coding & Localization Rules

- Write all code, comments, identifiers, docs, and commit messages in **English**.
- Place all UI strings exclusively in `crates/i18n/src/lib.rs` with genuine **EN / RU / BE** translations.
- Never log passwords, cookies, CSRF tokens, or API keys.
- Follow **Conventional Commits** (`feat(...)`, `ui(...)`, `fix(...)`, `security(...)`, `refactor(...)`, `chore(...)`).

## 5. Community Standards

All contributors must follow our [Code of Conduct](CODE_OF_CONDUCT.md) and report security vulnerabilities privately per [SECURITY.md](SECURITY.md).
