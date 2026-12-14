//! Shared SHA-256 verified dynamic library loader (`LoadLibraryW` on Windows, `dlopen` on Unix).
//!
//! Used by `corevia-core` modules (`i18n`, `assets`, `theme`) to load external `.dll` / `.so` /
//! `.dylib` libraries adjacent to the executable while preventing DLL hijacking via constant-time
//! SHA-256 verification against build-time embedded digests.

use std::ffi::{c_void, CStr};
use std::path::{Path, PathBuf};

/// Validates a 64-character hexadecimal SHA-256 string and normalizes it to lowercase.
pub fn normalize_sha256_hex(digest: Option<&str>) -> Option<String> {
    let hex = digest?;
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hex.to_ascii_lowercase())
    } else {
        None
    }
}

/// Computes the lowercase 64-character hex SHA-256 digest of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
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

    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write as _;
        let _ = write!(out, "{word:08x}");
    }
    out
}

/// Constant-time byte-slice equality check used for comparing SHA-256 hex digests.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Collects candidate filesystem paths for an external shared library named `base_name`
/// relative to the running executable (`{base_name}.dll` on Windows, `{base_name}.dylib` /
/// `lib{base_name}.dylib` + `../Frameworks` on macOS, `{base_name}.so` / `lib{base_name}.so` +
/// `../lib/corevia` on Linux/Unix).
pub fn candidate_library_paths(base_name: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let Ok(exe) = std::env::current_exe() else {
        return paths;
    };
    let Some(dir) = exe.parent() else {
        return paths;
    };

    #[cfg(target_os = "windows")]
    let names = vec![format!("{base_name}.dll")];
    #[cfg(target_os = "macos")]
    let names = vec![format!("{base_name}.dylib"), format!("lib{base_name}.dylib")];
    #[cfg(all(unix, not(target_os = "macos")))]
    let names = vec![format!("{base_name}.so"), format!("lib{base_name}.so")];
    #[cfg(not(any(windows, unix)))]
    let names: Vec<String> = Vec::new();

    for name in &names {
        paths.push(dir.join(name));
    }
    #[cfg(target_os = "macos")]
    for name in &names {
        paths.push(dir.join("../Frameworks").join(name));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    for name in &names {
        paths.push(dir.join("../lib/corevia").join(name));
    }

    paths
}

#[cfg(windows)]
fn load_raw_symbol(path: &Path, symbol_name: &CStr) -> Option<*const c_void> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;
    }

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
    if handle.is_null() {
        return None;
    }
    let sym = unsafe { GetProcAddress(handle, symbol_name.as_ptr().cast()) };
    if sym.is_null() {
        None
    } else {
        Some(sym)
    }
}

#[cfg(unix)]
fn load_raw_symbol(path: &Path, symbol_name: &CStr) -> Option<*const c_void> {
    use std::ffi::{c_char, CString};
    use std::os::unix::ffi::OsStrExt;

    const RTLD_NOW: i32 = 2;

    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flags: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *const c_void;
    }

    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let handle = unsafe { dlopen(c_path.as_ptr(), RTLD_NOW) };
    if handle.is_null() {
        return None;
    }
    let sym = unsafe { dlsym(handle, symbol_name.as_ptr()) };
    if sym.is_null() {
        None
    } else {
        Some(sym)
    }
}

#[cfg(not(any(windows, unix)))]
fn load_raw_symbol(_path: &Path, _symbol_name: &CStr) -> Option<*const c_void> {
    None
}

/// Probes candidate paths for `base_name`, verifies SHA-256 integrity, and returns the raw symbol
/// pointer for `symbol_name`.
pub fn load_verified_symbol_ptr(
    base_name: &str,
    symbol_name: &CStr,
    expected_sha256: Option<&str>,
    allow_unsigned: bool,
) -> Option<*const c_void> {
    for path in candidate_library_paths(base_name) {
        if !path.is_file() {
            continue;
        }
        let verified = match expected_sha256 {
            Some(expected) => match std::fs::read(&path) {
                Ok(bytes) => {
                    let actual = sha256_hex(&bytes);
                    if ct_eq(actual.as_bytes(), expected.as_bytes()) {
                        crate::log_debug!(base_name, "Verified SHA-256 signature for {}", path.display());
                        true
                    } else {
                        crate::log_error!(
                            base_name,
                            "Integrity check failed for {}: SHA-256 mismatch (refusing to load)",
                            path.display()
                        );
                        false
                    }
                }
                Err(_) => {
                    crate::log_error!(
                        base_name,
                        "Failed to read library for integrity check: {}",
                        path.display()
                    );
                    false
                }
            },
            None if allow_unsigned => true,
            None => {
                crate::log_error!(
                    base_name,
                    "Missing embedded SHA-256 signature for external library"
                );
                false
            }
        };
        if !verified {
            continue;
        }
        if let Some(sym) = load_raw_symbol(&path, symbol_name) {
            return Some(sym);
        }
    }
    None
}
