//! OS-native encrypted credential storage for the login "Remember Me" feature.
//!
//! Persists `SavedCredentials` without ever storing plaintext passwords in `settings.json`:
//! - **Windows**: encrypts JSON bytes using Windows DPAPI (`CryptProtectData` /
//!   `CryptUnprotectData`) bound to the current user SID, host, and username entropy, stored in
//!   `credentials.dat` prefixed with `FILE_MAGIC` (`b"CRV2"`).
//! - **macOS**: stores credentials in the System Keychain via `/usr/bin/security`, falling back
//!   to authenticated local encryption if the keychain call fails.
//! - **Linux / other Unix**: uses Secret Service via `secret-tool`, falling back to a `0600`
//!   file encrypted with a 16-byte nonce, SHA-256 CTR keystream, and HMAC-SHA256 tag derived
//!   from `/etc/machine-id`, `USER`, and `HOME`.
//!
//! On `clear()`, fallback disk storage is overwritten with zeros before deletion.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Binary header magic bytes identifying version-2 encrypted `credentials.dat` payloads.
const FILE_MAGIC: &[u8; 4] = b"CRV2";
/// Service identifier used when storing credentials in macOS Keychain or Linux Secret Service.
#[cfg(not(windows))]
const KEYCHAIN_SERVICE: &str = "dev.skirazavr.corevia";
/// Account name paired with `KEYCHAIN_SERVICE` in OS keyrings.
#[cfg(not(windows))]
const KEYCHAIN_ACCOUNT: &str = "credentials";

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

// ── Windows: Native DPAPI (bound to current Windows user SID + machine master key) ──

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
fn protect_bytes(plain: &[u8]) -> Option<Vec<u8>> {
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
fn unprotect_bytes(cipher: &[u8]) -> Option<Vec<u8>> {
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

// ── macOS: Native Keychain (/usr/bin/security) ──

/// Stores serialized credentials in the macOS Keychain via `/usr/bin/security add-generic-password`.
#[cfg(target_os = "macos")]
fn os_keyring_save(json_str: &str) -> bool {
    use std::process::Command;
    Command::new("/usr/bin/security")
        .args([
            "add-generic-password",
            "-U",
            "-s",
            KEYCHAIN_SERVICE,
            "-a",
            KEYCHAIN_ACCOUNT,
            "-w",
            json_str,
        ])
        .status()
        .is_ok_and(|s| s.success())
}

/// Retrieves serialized credentials from the macOS Keychain, if present.
#[cfg(target_os = "macos")]
fn os_keyring_load() -> Option<String> {
    use std::process::Command;
    let out = Command::new("/usr/bin/security")
        .args([
            "find-generic-password",
            "-s",
            KEYCHAIN_SERVICE,
            "-a",
            KEYCHAIN_ACCOUNT,
            "-w",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Deletes stored credentials from the macOS Keychain.
#[cfg(target_os = "macos")]
fn os_keyring_clear() {
    use std::process::Command;
    let _ = Command::new("/usr/bin/security")
        .args([
            "delete-generic-password",
            "-s",
            KEYCHAIN_SERVICE,
            "-a",
            KEYCHAIN_ACCOUNT,
        ])
        .status();
}

// ── Linux: Native Secret Service (secret-tool) + machine-id authenticated fallback ──

/// Stores serialized credentials in the Linux Secret Service keyring via `secret-tool`.
#[cfg(all(unix, not(target_os = "macos")))]
fn os_keyring_save(json_str: &str) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let Ok(mut child) = Command::new("secret-tool")
        .args([
            "store",
            "--label=Corevia Client Credentials",
            "service",
            KEYCHAIN_SERVICE,
            "account",
            KEYCHAIN_ACCOUNT,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(json_str.as_bytes());
    }
    child.wait().is_ok_and(|s| s.success())
}

/// Looks up serialized credentials from the Linux Secret Service keyring via `secret-tool`.
#[cfg(all(unix, not(target_os = "macos")))]
fn os_keyring_load() -> Option<String> {
    use std::process::Command;
    let out = Command::new("secret-tool")
        .args(["lookup", "service", KEYCHAIN_SERVICE, "account", KEYCHAIN_ACCOUNT])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Removes stored credentials from the Linux Secret Service keyring via `secret-tool`.
#[cfg(all(unix, not(target_os = "macos")))]
fn os_keyring_clear() {
    use std::process::Command;
    let _ = Command::new("secret-tool")
        .args(["clear", "service", KEYCHAIN_SERVICE, "account", KEYCHAIN_ACCOUNT])
        .status();
}

/// Computes a raw 32-byte SHA-256 digest of `data` without external crate dependencies.
#[cfg(not(windows))]
fn sha256_raw(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Computes `HMAC-SHA256(key, data)` using a 64-byte block size.
#[cfg(not(windows))]
fn hmac_sha256(key: &[u8; 32], data: &[u8]) -> [u8; 32] {
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5Cu8; 64];
    for i in 0..32 {
        ipad[i] ^= key[i];
        opad[i] ^= key[i];
    }
    let mut inner = Vec::with_capacity(64 + data.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(data);
    let inner_hash = sha256_raw(&inner);

    let mut outer = Vec::with_capacity(64 + 32);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    sha256_raw(&outer)
}

/// Derives a 256-bit key bound to `/etc/machine-id` (or `/var/lib/dbus/machine-id`), `USER`, and `HOME`.
#[cfg(not(windows))]
fn machine_bound_key() -> [u8; 32] {
    let machine_id = fs::read_to_string("/etc/machine-id")
        .or_else(|_| fs::read_to_string("/var/lib/dbus/machine-id"))
        .unwrap_or_default();
    let user = std::env::var("USER").unwrap_or_default();
    let home = std::env::var("HOME").unwrap_or_default();
    let seed = format!("corevia-cred-v2:{}:{}:{}", machine_id.trim(), user, home);
    sha256_raw(seed.as_bytes())
}

/// Encrypts or decrypts `data` with a SHA-256 counter-mode keystream derived from `key` and `nonce`.
#[cfg(not(windows))]
fn keystream_xor(key: &[u8; 32], nonce: &[u8; 16], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut counter = 0u32;
    for chunk in data.chunks(32) {
        let mut block_in = Vec::with_capacity(32 + 16 + 4);
        block_in.extend_from_slice(key);
        block_in.extend_from_slice(nonce);
        block_in.extend_from_slice(&counter.to_be_bytes());
        let mask = sha256_raw(&block_in);
        for (i, &b) in chunk.iter().enumerate() {
            out.push(b ^ mask[i]);
        }
        counter = counter.wrapping_add(1);
    }
    out
}

/// Encrypts and authenticates `plain` into `nonce (16B) || hmac_tag (32B) || ciphertext`.
#[cfg(not(windows))]
fn protect_bytes(plain: &[u8]) -> Option<Vec<u8>> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let key = machine_bound_key();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut nonce_seed = Vec::with_capacity(32);
    nonce_seed.extend_from_slice(&nanos.to_le_bytes());
    nonce_seed.extend_from_slice(&std::process::id().to_le_bytes());
    let nonce_hash = sha256_raw(&nonce_seed);
    let mut nonce = [0u8; 16];
    nonce.copy_from_slice(&nonce_hash[..16]);

    let cipher = keystream_xor(&key, &nonce, plain);
    let mut mac_input = Vec::with_capacity(16 + cipher.len());
    mac_input.extend_from_slice(&nonce);
    mac_input.extend_from_slice(&cipher);
    let tag = hmac_sha256(&key, &mac_input);

    let mut out = Vec::with_capacity(16 + 32 + cipher.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&tag);
    out.extend_from_slice(&cipher);
    Some(out)
}

/// Verifies the HMAC-SHA256 tag in constant time and decrypts `blob` into plaintext bytes.
///
/// Returns `None` if `blob` is shorter than `48` bytes or authentication fails.
#[cfg(not(windows))]
fn unprotect_bytes(blob: &[u8]) -> Option<Vec<u8>> {
    if blob.len() < 48 {
        return None;
    }
    let key = machine_bound_key();
    let mut nonce = [0u8; 16];
    nonce.copy_from_slice(&blob[..16]);
    let expected_tag = &blob[16..48];
    let cipher = &blob[48..];

    let mut mac_input = Vec::with_capacity(16 + cipher.len());
    mac_input.extend_from_slice(&nonce);
    mac_input.extend_from_slice(cipher);
    let actual_tag = hmac_sha256(&key, &mac_input);

    let mut diff = 0u8;
    for (&a, &b) in expected_tag.iter().zip(actual_tag.iter()) {
        diff |= a ^ b;
    }
    if diff != 0 {
        return None;
    }

    Some(keystream_xor(&key, &nonce, cipher))
}

/// Saves credentials securely using the OS native secret store:
/// - Windows: DPAPI (`CryptProtectData` bound to user SID + machine)
/// - macOS: System Keychain (`/usr/bin/security`)
/// - Linux: Secret Service (`secret-tool`), with machine-id authenticated `0600` fallback
pub fn save(username: &str, password: &str) {
    let creds = SavedCredentials {
        username: username.to_string(),
        password: password.to_string(),
    };
    let Ok(json_bytes) = serde_json::to_vec(&creds) else {
        return;
    };

    #[cfg(not(windows))]
    if let Ok(json_str) = std::str::from_utf8(&json_bytes)
        && os_keyring_save(json_str)
    {
        remove_fallback_file();
        crate::log_debug!("credentials", "Saved credentials in OS keyring");
        return;
    }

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
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        }
        crate::log_debug!("credentials", "Saved machine-bound encrypted credentials");
    }
}

/// Loads and decrypts previously saved credentials for the current OS user & machine.
///
/// Checks the OS keyring first on non-Windows targets, then falls back to `credentials.dat`.
/// Returns `None` if no valid entry exists or the stored username is blank.
pub fn load() -> Option<SavedCredentials> {
    #[cfg(not(windows))]
    if let Some(json_str) = os_keyring_load()
        && let Ok(creds) = serde_json::from_str::<SavedCredentials>(&json_str)
        && !creds.username.trim().is_empty()
    {
        return Some(creds);
    }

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

/// Securely removes saved credentials from OS keyring and/or encrypted disk storage.
pub fn clear() {
    #[cfg(not(windows))]
    os_keyring_clear();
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
