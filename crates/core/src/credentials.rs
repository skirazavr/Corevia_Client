//! Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`) encrypted credential storage
//! for the login "Remember Me" feature.
//!
//! Persists `SavedCredentials` without ever storing plaintext passwords in `settings.json`.
//! On `clear()`, disk storage is zero-overwritten before deletion.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Binary header magic bytes identifying version-2 encrypted `credentials.dat` payloads.
const FILE_MAGIC: &[u8; 4] = b"CRV2";

/// Username and password pair persisted when "Remember Me" is enabled.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedCredentials {
    /// Remembered login username.
    pub username: String,
    /// Remembered login password (never logged or written unencrypted).
    pub password: String,
}

/// Resolves the fallback `credentials.dat` path inside the application data directory.
fn credentials_path() -> Option<PathBuf> {
    let dir = crate::settings::app_data_dir()?;
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join("credentials.dat"))
}

// в”Ђв”Ђ Windows: Native DPAPI (bound to current Windows user SID + machine master key) в”Ђв”Ђ

/// Builds application-specific DPAPI entropy scoped to the current Windows host and user name.
#[cfg(windows)]
fn dpapi_entropy() -> Vec<u8> {
    let user = std::env::var("USERNAME").unwrap_or_default();
    let host = std::env::var("COMPUTERNAME").unwrap_or_default();
    format!("corevia-dpapi-v2:{host}:{user}").into_bytes()
}

/// Encrypts `plain` bytes via Windows `CryptProtectData` (`CRYPTPROTECT_UI_FORBIDDEN`) and frees
/// the system-allocated output buffer before returning.
#[cfg(windows)]
pub(crate) fn protect_bytes(plain: &[u8]) -> Option<Vec<u8>> {
    use std::ffi::c_void;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;
    let entropy_bytes = dpapi_entropy();

    let data_in = DataBlob {
        cb_data: u32::try_from(plain.len()).ok()?,
        pb_data: plain.as_ptr().cast_mut(),
    };
    let entropy = DataBlob {
        cb_data: u32::try_from(entropy_bytes.len()).ok()?,
        pb_data: entropy_bytes.as_ptr().cast_mut(),
    };
    let mut data_out = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptProtectData(
            &data_in,
            std::ptr::null(),
            &entropy,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut data_out,
        )
    };
    if ok == 0 || data_out.pb_data.is_null() {
        return None;
    }

    let out = unsafe {
        let slice = std::slice::from_raw_parts(data_out.pb_data, data_out.cb_data as usize);
        let vec = slice.to_vec();
        LocalFree(data_out.pb_data.cast());
        vec
    };
    Some(out)
}

/// Decrypts DPAPI-protected `cipher` bytes via `CryptUnprotectData` using `dpapi_entropy`.
#[cfg(windows)]
pub(crate) fn unprotect_bytes(cipher: &[u8]) -> Option<Vec<u8>> {
    use std::ffi::c_void;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;
    let entropy_bytes = dpapi_entropy();

    let data_in = DataBlob {
        cb_data: u32::try_from(cipher.len()).ok()?,
        pb_data: cipher.as_ptr().cast_mut(),
    };
    let entropy = DataBlob {
        cb_data: u32::try_from(entropy_bytes.len()).ok()?,
        pb_data: entropy_bytes.as_ptr().cast_mut(),
    };
    let mut data_out = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptUnprotectData(
            &data_in,
            std::ptr::null_mut(),
            &entropy,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut data_out,
        )
    };
    if ok == 0 || data_out.pb_data.is_null() {
        return None;
    }

    let out = unsafe {
        let slice = std::slice::from_raw_parts(data_out.pb_data, data_out.cb_data as usize);
        let vec = slice.to_vec();
        LocalFree(data_out.pb_data.cast());
        vec
    };
    Some(out)
}


/// Saves credentials securely using Windows DPAPI (`CryptProtectData`).
pub fn save(username: &str, password: &str) {
    let creds = SavedCredentials {
        username: username.to_string(),
        password: password.to_string(),
    };
    let Ok(json_bytes) = serde_json::to_vec(&creds) else {
        return;
    };

    let Some(path) = credentials_path() else {
        return;
    };
    let Some(cipher) = protect_bytes(&json_bytes) else {
        crate::log_warn!("credentials", "Failed to protect credentials");
        return;
    };

    let mut payload = Vec::with_capacity(FILE_MAGIC.len() + cipher.len());
    payload.extend_from_slice(FILE_MAGIC);
    payload.extend_from_slice(&cipher);

    if fs::write(&path, &payload).is_ok() {
        crate::log_debug!("credentials", "Saved DPAPI-encrypted credentials");
    }
}

/// Loads and decrypts previously saved credentials from `credentials.dat`.
pub fn load() -> Option<SavedCredentials> {

    let path = credentials_path()?;
    let data = fs::read(&path).ok()?;
    let cipher = data.strip_prefix(FILE_MAGIC)?;
    let plain = unprotect_bytes(cipher)?;
    let creds: SavedCredentials = serde_json::from_slice(&plain).ok()?;
    if creds.username.trim().is_empty() {
        return None;
    }
    Some(creds)
}

/// Zero-overwrites (up to `64 KiB`) and deletes the fallback `credentials.dat` file if present.
fn remove_fallback_file() {
    if let Some(path) = credentials_path()
        && path.exists()
    {
        if let Ok(meta) = fs::metadata(&path) {
            let zeros = vec![0u8; meta.len().min(64 * 1024) as usize];
            let _ = fs::write(&path, zeros);
        }
        let _ = fs::remove_file(path);
    }
}

/// Securely removes saved credentials from encrypted disk storage.
pub fn clear() {
    remove_fallback_file();
    crate::log_debug!("credentials", "Cleared saved credentials");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_and_unprotects_roundtrip() {
        let sample = br#"{"username":"alice","password":"s3cr3t-value"}"#;
        let cipher = protect_bytes(sample).expect("protect failed");
        assert_ne!(cipher.as_slice(), sample);
        let plain = unprotect_bytes(&cipher).expect("unprotect failed");
        assert_eq!(plain.as_slice(), sample);
    }

    #[test]
    fn rejects_tampered_ciphertext() {
        let sample = br#"{"username":"alice","password":"s3cr3t-value"}"#;
        let mut cipher = protect_bytes(sample).expect("protect failed");
        let last = cipher.len() - 1;
        cipher[last] ^= 0xFF;
        assert!(unprotect_bytes(&cipher).is_none());
    }
}
