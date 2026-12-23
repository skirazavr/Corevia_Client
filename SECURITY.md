# Security Policy

## Supported Versions

| Version | Supported |
| --- | --- |
| `1.1.x` | Yes |
| `1.0.x` | Security fixes only |
| `< 1.0.0` | No |

## Built-in Client Protections

Corevia Client ships with multiple defense-in-depth protections:

- **Constant-time SHA-256 & `CDF1` verification** for all runtime data packages (`i18n.cdf`, `assets.cdf`, `theme.cdf`) before loading;
- **Windows DLL search hardening** (`SetDllDirectoryW("")` + `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)`) against DLL sideloading;
- **OS-native encrypted credential storage** (Windows DPAPI, macOS Keychain, Linux Secret Service);
- **SHA-256 verification** of downloaded updates against `SHA256SUMS.txt` before launching the updater.

## Reporting a Vulnerability

**Do not report security vulnerabilities in public GitHub issues.**

Instead, please report them privately using GitHub Security Advisories:

- `https://github.com/skirazavr/Corevia_Client/security/advisories/new`

Include:

1. Affected version and OS;
2. Clear reproduction steps or proof of concept;
3. Expected impact and any suggested mitigation.

We aim to acknowledge reports within **48 hours** and coordinate disclosure once a fix is ready.
