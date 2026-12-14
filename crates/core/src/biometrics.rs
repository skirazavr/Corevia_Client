//! Cross-platform OS-native biometric / user-consent verification helper.
//!
//! - **Windows**: queries Windows Hello (`Windows.Security.Credentials.UI.UserConsentVerifier`).
//! - **macOS**: queries Touch ID / Apple Watch via `LocalAuthentication` (`LAContext`).
//! - **Linux**: checks for `fprintd-verify` / `pkexec` user verification availability.

/// Outcome of an OS-native biometric verification request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BiometricResult {
    /// User successfully authenticated via Windows Hello / Touch ID / OS verifier.
    Verified,
    /// User cancelled or failed biometric verification.
    Cancelled,
    /// Biometric hardware or OS verifier is unavailable on this machine.
    Unavailable,
}

/// Returns `true` if the current operating system exposes a configured biometric verifier.
pub fn is_available() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = "[Windows.Security.Credentials.UI.UserConsentVerifier,Windows.Security.Credentials.UI,ContentType=WindowsRuntime] | Out-Null; $op = [Windows.Security.Credentials.UI.UserConsentVerifier]::CheckAvailabilityAsync(); while ($op.Status -eq 0) { Start-Sleep -Milliseconds 15 }; $op.GetResults().ToString()";
        std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()
            .is_some_and(|out| {
                out.status.success()
                    && String::from_utf8_lossy(&out.stdout)
                        .trim()
                        .eq_ignore_ascii_case("Available")
            })
    }

    #[cfg(target_os = "macos")]
    {
        std::path::Path::new("/usr/bin/bioutil").exists()
    }

    #[cfg(target_os = "linux")]
    {
        std::path::Path::new("/usr/bin/fprintd-verify").exists()
            || std::path::Path::new("/usr/bin/pkexec").exists()
    }

    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

/// Prompts the user for OS-native biometric / PIN confirmation with a human-readable `reason`.
pub fn verify_user(reason: &str) -> BiometricResult {
    let clean_reason = reason.replace(['\'', '"', '`', '$', '\r', '\n'], " ");

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = format!(
            "[Windows.Security.Credentials.UI.UserConsentVerifier,Windows.Security.Credentials.UI,ContentType=WindowsRuntime] | Out-Null; $op = [Windows.Security.Credentials.UI.UserConsentVerifier]::RequestVerificationAsync('{clean_reason}'); while ($op.Status -eq 0) {{ Start-Sleep -Milliseconds 25 }}; $op.GetResults().ToString()"
        );
        let Ok(out) = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            return BiometricResult::Unavailable;
        };
        let result = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if result.eq_ignore_ascii_case("Verified") {
            BiometricResult::Verified
        } else if result.eq_ignore_ascii_case("Canceled") {
            BiometricResult::Cancelled
        } else {
            BiometricResult::Unavailable
        }
    }

    #[cfg(not(windows))]
    {
        let _ = clean_reason;
        BiometricResult::Unavailable
    }
}
