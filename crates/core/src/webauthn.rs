//! Native Windows WebAuthn / FIDO2 (`webauthn.dll`) integration for Windows Hello Passkeys
//! and hardware security keys (YubiKey, etc.).
//!
//! Dynamically loads `webauthn.dll` at runtime on Windows 10/11 with zero additional crate
//! dependencies. On non-Windows platforms, reports `is_available() == false` gracefully.

/// Result returned by a native WebAuthn credential creation ceremony.
#[derive(Debug, Clone)]
pub struct CreatedPasskey {
    pub credential_id_b64url: String,
    pub client_data_json_b64url: String,
    pub attestation_object_b64url: String,
}

/// Result returned by a native WebAuthn assertion (sign-in) ceremony.
#[derive(Debug, Clone)]
pub struct PasskeyAssertion {
    pub credential_id_b64url: String,
    pub client_data_json_b64url: String,
    pub authenticator_data_b64url: String,
    pub signature_b64url: String,
    pub user_handle_b64url: String,
}

/// Encodes raw bytes using URL-safe Base64 without padding (RFC 4648 §5).
pub fn base64url_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0;
    while i + 3 <= input.len() {
        let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8) | (input[i + 2] as u32);
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        out.push(TABLE[(n & 0x3f) as usize] as char);
        i += 3;
    }
    match input.len() - i {
        1 => {
            let n = (input[i] as u32) << 16;
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        }
        2 => {
            let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8);
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        }
        _ => {}
    }
    out
}

/// Decodes URL-safe (or standard) Base64 with or without padding.
pub fn base64url_decode(input: &str) -> Result<Vec<u8>, String> {
    let val = |b: u8| -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'-' | b'+' => Some(62),
            b'_' | b'/' => Some(63),
            _ => None,
        }
    };
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
        .collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    let mut i = 0;
    while i < clean.len() {
        let rem = clean.len() - i;
        if rem == 1 {
            return Err("Invalid base64url length".to_string());
        }
        let a = val(clean[i]).ok_or_else(|| "Invalid base64url byte".to_string())?;
        let b = val(clean[i + 1]).ok_or_else(|| "Invalid base64url byte".to_string())?;
        if rem == 2 {
            out.push(((a << 2) | (b >> 4)) as u8);
            break;
        }
        let c = val(clean[i + 2]).ok_or_else(|| "Invalid base64url byte".to_string())?;
        if rem == 3 {
            out.push(((a << 2) | (b >> 4)) as u8);
            out.push((((b & 0x0f) << 4) | (c >> 2)) as u8);
            break;
        }
        let d = val(clean[i + 3]).ok_or_else(|| "Invalid base64url byte".to_string())?;
        out.push(((a << 2) | (b >> 4)) as u8);
        out.push((((b & 0x0f) << 4) | (c >> 2)) as u8);
        out.push((((c & 0x03) << 6) | d) as u8);
        i += 4;
    }
    Ok(out)
}

/// Builds the canonical WebAuthn `clientDataJSON` payload for `create` or `get`.
pub fn build_client_data_json(ceremony_type: &str, challenge_b64url: &str, origin: &str) -> String {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        r#"{{"type":"{}","challenge":"{}","origin":"{}","crossOrigin":false}}"#,
        esc(ceremony_type),
        esc(challenge_b64url),
        esc(origin.trim_end_matches('/'))
    )
}

/// Returns `true` when the OS provides a native WebAuthn / FIDO2 platform API (`webauthn.dll` on Windows).
pub fn is_available() -> bool {
    #[cfg(windows)]
    {
        win::is_available()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Runs the native Windows Security FIDO2 credential registration ceremony (Windows Hello or USB key).
#[allow(clippy::too_many_arguments)]
pub fn make_credential(
    rp_id: &str,
    rp_name: &str,
    origin: &str,
    challenge_b64url: &str,
    user_id_b64url: &str,
    username: &str,
    display_name: &str,
    exclude_credential_ids: &[String],
) -> Result<CreatedPasskey, String> {
    #[cfg(windows)]
    {
        win::make_credential(
            rp_id,
            rp_name,
            origin,
            challenge_b64url,
            user_id_b64url,
            username,
            display_name,
            exclude_credential_ids,
        )
    }
    #[cfg(not(windows))]
    {
        let _ = (
            rp_id,
            rp_name,
            origin,
            challenge_b64url,
            user_id_b64url,
            username,
            display_name,
            exclude_credential_ids,
        );
        Err("Native WebAuthn / FIDO2 is currently supported on Windows".to_string())
    }
}

/// Runs the native Windows Security FIDO2 assertion (sign-in) ceremony.
pub fn get_assertion(
    rp_id: &str,
    origin: &str,
    challenge_b64url: &str,
    allow_credential_ids: &[String],
) -> Result<PasskeyAssertion, String> {
    #[cfg(windows)]
    {
        win::get_assertion(rp_id, origin, challenge_b64url, allow_credential_ids)
    }
    #[cfg(not(windows))]
    {
        let _ = (rp_id, origin, challenge_b64url, allow_credential_ids);
        Err("Native WebAuthn / FIDO2 is currently supported on Windows".to_string())
    }
}

#[cfg(windows)]
mod win {
    use super::{
        base64url_decode, base64url_encode, build_client_data_json, CreatedPasskey,
        PasskeyAssertion,
    };
    use std::ffi::c_void;
    use std::ptr;

    type Hmodule = *mut c_void;
    type Hwnd = *mut c_void;
    type Hresult = i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> Hmodule;
        fn GetProcAddress(h_module: Hmodule, lp_proc_name: *const u8) -> *const c_void;
        fn FreeLibrary(h_lib_module: Hmodule) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> Hwnd;
    }

    #[repr(C)]
    struct RpEntityInfo {
        dw_version: u32,
        pwsz_id: *const u16,
        pwsz_name: *const u16,
        pwsz_icon: *const u16,
    }

    #[repr(C)]
    struct UserEntityInfo {
        dw_version: u32,
        cb_id: u32,
        pb_id: *const u8,
        pwsz_name: *const u16,
        pwsz_icon: *const u16,
        pwsz_display_name: *const u16,
    }

    #[repr(C)]
    struct CoseParam {
        dw_version: u32,
        pwsz_credential_type: *const u16,
        l_alg: i32,
    }

    #[repr(C)]
    struct CoseParams {
        c_credential_parameters: u32,
        p_credential_parameters: *const CoseParam,
    }

    #[repr(C)]
    struct ClientData {
        dw_version: u32,
        cb_client_data_json: u32,
        pb_client_data_json: *const u8,
        pwsz_hash_alg_id: *const u16,
    }

    #[repr(C)]
    struct Credential {
        dw_version: u32,
        cb_id: u32,
        pb_id: *const u8,
        pwsz_credential_type: *const u16,
    }

    #[repr(C)]
    struct Credentials {
        c_credentials: u32,
        p_credentials: *const Credential,
    }

    #[repr(C)]
    struct Extensions {
        c_extensions: u32,
        p_extensions: *const c_void,
    }

    #[repr(C)]
    struct MakeCredentialOptions {
        dw_version: u32,
        dw_timeout_ms: u32,
        credential_list: Credentials,
        extensions: Extensions,
        dw_authenticator_attachment: u32,
        b_require_resident_key: i32,
        dw_user_verification_requirement: u32,
        dw_attestation_conveyance_preference: u32,
        dw_flags: u32,
        p_cancellation_id: *const c_void,
        p_exclude_credential_list: *const c_void,
    }

    #[repr(C)]
    struct CredentialAttestation {
        dw_version: u32,
        pwsz_format_type: *const u16,
        cb_authenticator_data: u32,
        pb_authenticator_data: *const u8,
        cb_attestation: u32,
        pb_attestation: *const u8,
        dw_attestation_decode_type: u32,
        pv_attestation_decode: *const c_void,
        cb_attestation_object: u32,
        pb_attestation_object: *const u8,
        cb_credential_id: u32,
        pb_credential_id: *const u8,
    }

    #[repr(C)]
    struct GetAssertionOptions {
        dw_version: u32,
        dw_timeout_ms: u32,
        credential_list: Credentials,
        extensions: Extensions,
        dw_authenticator_attachment: u32,
        dw_user_verification_requirement: u32,
        dw_flags: u32,
        pwsz_u2f_app_id: *const u16,
        pb_u2f_app_id: *const i32,
        p_cancellation_id: *const c_void,
        p_allow_credential_list: *const c_void,
    }

    #[repr(C)]
    struct Assertion {
        dw_version: u32,
        cb_authenticator_data: u32,
        pb_authenticator_data: *const u8,
        cb_signature: u32,
        pb_signature: *const u8,
        credential: Credential,
        cb_user_id: u32,
        pb_user_id: *const u8,
    }

    type FnGetApiVersion = unsafe extern "system" fn() -> u32;
    type FnMakeCredential = unsafe extern "system" fn(
        Hwnd,
        *const RpEntityInfo,
        *const UserEntityInfo,
        *const CoseParams,
        *const ClientData,
        *const MakeCredentialOptions,
        *mut *mut CredentialAttestation,
    ) -> Hresult;
    type FnFreeAttestation = unsafe extern "system" fn(*mut CredentialAttestation);
    type FnGetAssertion = unsafe extern "system" fn(
        Hwnd,
        *const u16,
        *const ClientData,
        *const GetAssertionOptions,
        *mut *mut Assertion,
    ) -> Hresult;
    type FnFreeAssertion = unsafe extern "system" fn(*mut Assertion);

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct WebAuthnLib(Hmodule);
    impl Drop for WebAuthnLib {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    FreeLibrary(self.0);
                }
            }
        }
    }

    fn load_lib() -> Option<WebAuthnLib> {
        let name = wide("webauthn.dll");
        let h = unsafe { LoadLibraryW(name.as_ptr()) };
        if h.is_null() {
            None
        } else {
            Some(WebAuthnLib(h))
        }
    }

    pub fn is_available() -> bool {
        let Some(lib) = load_lib() else {
            return false;
        };
        let proc = unsafe { GetProcAddress(lib.0, c"WebAuthNGetApiVersionNumber".as_ptr().cast()) };
        if proc.is_null() {
            return false;
        }
        let get_ver: FnGetApiVersion = unsafe { std::mem::transmute(proc) };
        unsafe { get_ver() >= 1 }
    }

    fn describe_hresult(hr: Hresult) -> String {
        match hr as u32 {
            0x800704C7 => "Operation cancelled by user".to_string(),
            0x80090036 => "No matching passkey or security key found".to_string(),
            0x8009002D => "Security key already registered".to_string(),
            code => format!("Windows WebAuthn error (0x{code:08X})"),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn make_credential(
        rp_id: &str,
        rp_name: &str,
        origin: &str,
        challenge_b64url: &str,
        user_id_b64url: &str,
        username: &str,
        display_name: &str,
        exclude_credential_ids: &[String],
    ) -> Result<CreatedPasskey, String> {
        let lib = load_lib().ok_or_else(|| "Windows WebAuthn API is not available".to_string())?;
        let p_make = unsafe {
            GetProcAddress(lib.0, c"WebAuthNAuthenticatorMakeCredential".as_ptr().cast())
        };
        let p_free =
            unsafe { GetProcAddress(lib.0, c"WebAuthNFreeCredentialAttestation".as_ptr().cast()) };
        if p_make.is_null() || p_free.is_null() {
            return Err("Windows WebAuthn API entry points missing".to_string());
        }
        let make_fn: FnMakeCredential = unsafe { std::mem::transmute(p_make) };
        let free_fn: FnFreeAttestation = unsafe { std::mem::transmute(p_free) };

        let rp_id_w = wide(rp_id);
        let rp_name_w = wide(rp_name);
        let user_id_bytes = base64url_decode(user_id_b64url)?;
        let username_w = wide(username);
        let display_w = wide(if display_name.is_empty() {
            username
        } else {
            display_name
        });
        let pubkey_w = wide("public-key");
        let sha256_w = wide("SHA-256");

        let client_data_str = build_client_data_json("webauthn.create", challenge_b64url, origin);
        let client_data_bytes = client_data_str.as_bytes();

        let excluded_raw: Vec<Vec<u8>> = exclude_credential_ids
            .iter()
            .filter_map(|id| base64url_decode(id).ok())
            .collect();
        let excluded_structs: Vec<Credential> = excluded_raw
            .iter()
            .map(|raw| Credential {
                dw_version: 1,
                cb_id: raw.len() as u32,
                pb_id: raw.as_ptr(),
                pwsz_credential_type: pubkey_w.as_ptr(),
            })
            .collect();

        let rp = RpEntityInfo {
            dw_version: 1,
            pwsz_id: rp_id_w.as_ptr(),
            pwsz_name: rp_name_w.as_ptr(),
            pwsz_icon: ptr::null(),
        };
        let user = UserEntityInfo {
            dw_version: 1,
            cb_id: user_id_bytes.len() as u32,
            pb_id: user_id_bytes.as_ptr(),
            pwsz_name: username_w.as_ptr(),
            pwsz_icon: ptr::null(),
            pwsz_display_name: display_w.as_ptr(),
        };
        let alg_list = [
            CoseParam {
                dw_version: 1,
                pwsz_credential_type: pubkey_w.as_ptr(),
                l_alg: -7, // ES256 (ECDSA P-256)
            },
            CoseParam {
                dw_version: 1,
                pwsz_credential_type: pubkey_w.as_ptr(),
                l_alg: -257, // RS256
            },
        ];
        let cose_params = CoseParams {
            c_credential_parameters: alg_list.len() as u32,
            p_credential_parameters: alg_list.as_ptr(),
        };
        let client_data = ClientData {
            dw_version: 1,
            cb_client_data_json: client_data_bytes.len() as u32,
            pb_client_data_json: client_data_bytes.as_ptr(),
            pwsz_hash_alg_id: sha256_w.as_ptr(),
        };
        let options = MakeCredentialOptions {
            dw_version: 3,
            dw_timeout_ms: 60_000,
            credential_list: Credentials {
                c_credentials: excluded_structs.len() as u32,
                p_credentials: if excluded_structs.is_empty() {
                    ptr::null()
                } else {
                    excluded_structs.as_ptr()
                },
            },
            extensions: Extensions {
                c_extensions: 0,
                p_extensions: ptr::null(),
            },
            dw_authenticator_attachment: 0,       // ANY (Windows Hello OR USB key)
            b_require_resident_key: 1,            // Discoverable passkey
            dw_user_verification_requirement: 2,  // PREFERRED
            dw_attestation_conveyance_preference: 1, // NONE
            dw_flags: 0,
            p_cancellation_id: ptr::null(),
            p_exclude_credential_list: ptr::null(),
        };

        let mut att_ptr: *mut CredentialAttestation = ptr::null_mut();
        let hwnd = unsafe { GetForegroundWindow() };
        let hr = unsafe {
            make_fn(
                hwnd,
                &rp,
                &user,
                &cose_params,
                &client_data,
                &options,
                &mut att_ptr,
            )
        };

        if hr < 0 || att_ptr.is_null() {
            return Err(describe_hresult(hr));
        }

        let result = unsafe {
            let att = &*att_ptr;
            let cred_id = std::slice::from_raw_parts(att.pb_credential_id, att.cb_credential_id as usize);
            let att_obj =
                std::slice::from_raw_parts(att.pb_attestation_object, att.cb_attestation_object as usize);
            CreatedPasskey {
                credential_id_b64url: base64url_encode(cred_id),
                client_data_json_b64url: base64url_encode(client_data_bytes),
                attestation_object_b64url: base64url_encode(att_obj),
            }
        };
        unsafe {
            free_fn(att_ptr);
        }
        Ok(result)
    }

    pub fn get_assertion(
        rp_id: &str,
        origin: &str,
        challenge_b64url: &str,
        allow_credential_ids: &[String],
    ) -> Result<PasskeyAssertion, String> {
        let lib = load_lib().ok_or_else(|| "Windows WebAuthn API is not available".to_string())?;
        let p_get =
            unsafe { GetProcAddress(lib.0, c"WebAuthNAuthenticatorGetAssertion".as_ptr().cast()) };
        let p_free = unsafe { GetProcAddress(lib.0, c"WebAuthNFreeAssertion".as_ptr().cast()) };
        if p_get.is_null() || p_free.is_null() {
            return Err("Windows WebAuthn API entry points missing".to_string());
        }
        let get_fn: FnGetAssertion = unsafe { std::mem::transmute(p_get) };
        let free_fn: FnFreeAssertion = unsafe { std::mem::transmute(p_free) };

        let rp_id_w = wide(rp_id);
        let pubkey_w = wide("public-key");
        let sha256_w = wide("SHA-256");
        let client_data_str = build_client_data_json("webauthn.get", challenge_b64url, origin);
        let client_data_bytes = client_data_str.as_bytes();

        let allow_raw: Vec<Vec<u8>> = allow_credential_ids
            .iter()
            .filter_map(|id| base64url_decode(id).ok())
            .collect();
        let allow_structs: Vec<Credential> = allow_raw
            .iter()
            .map(|raw| Credential {
                dw_version: 1,
                cb_id: raw.len() as u32,
                pb_id: raw.as_ptr(),
                pwsz_credential_type: pubkey_w.as_ptr(),
            })
            .collect();

        let client_data = ClientData {
            dw_version: 1,
            cb_client_data_json: client_data_bytes.len() as u32,
            pb_client_data_json: client_data_bytes.as_ptr(),
            pwsz_hash_alg_id: sha256_w.as_ptr(),
        };
        let options = GetAssertionOptions {
            dw_version: 1,
            dw_timeout_ms: 60_000,
            credential_list: Credentials {
                c_credentials: allow_structs.len() as u32,
                p_credentials: if allow_structs.is_empty() {
                    ptr::null()
                } else {
                    allow_structs.as_ptr()
                },
            },
            extensions: Extensions {
                c_extensions: 0,
                p_extensions: ptr::null(),
            },
            dw_authenticator_attachment: 0,      // ANY (Windows Hello OR USB key)
            dw_user_verification_requirement: 2, // PREFERRED
            dw_flags: 0,
            pwsz_u2f_app_id: ptr::null(),
            pb_u2f_app_id: ptr::null(),
            p_cancellation_id: ptr::null(),
            p_allow_credential_list: ptr::null(),
        };

        let mut assertion_ptr: *mut Assertion = ptr::null_mut();
        let hwnd = unsafe { GetForegroundWindow() };
        let hr = unsafe {
            get_fn(
                hwnd,
                rp_id_w.as_ptr(),
                &client_data,
                &options,
                &mut assertion_ptr,
            )
        };

        if hr < 0 || assertion_ptr.is_null() {
            return Err(describe_hresult(hr));
        }

        let result = unsafe {
            let asrt = &*assertion_ptr;
            let cred_id = std::slice::from_raw_parts(
                asrt.credential.pb_id,
                asrt.credential.cb_id as usize,
            );
            let auth_data = std::slice::from_raw_parts(
                asrt.pb_authenticator_data,
                asrt.cb_authenticator_data as usize,
            );
            let sig = std::slice::from_raw_parts(asrt.pb_signature, asrt.cb_signature as usize);
            let user_handle = if asrt.pb_user_id.is_null() || asrt.cb_user_id == 0 {
                String::new()
            } else {
                let uh = std::slice::from_raw_parts(asrt.pb_user_id, asrt.cb_user_id as usize);
                base64url_encode(uh)
            };
            PasskeyAssertion {
                credential_id_b64url: base64url_encode(cred_id),
                client_data_json_b64url: base64url_encode(client_data_bytes),
                authenticator_data_b64url: base64url_encode(auth_data),
                signature_b64url: base64url_encode(sig),
                user_handle_b64url: user_handle,
            }
        };
        unsafe {
            free_fn(assertion_ptr);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64url_roundtrips_cleanly() {
        let samples: [&[u8]; 4] = [b"", b"f", b"fo", b"Corevia-FIDO2-WebAuthn!"];
        for sample in samples {
            let enc = base64url_encode(sample);
            assert!(!enc.contains('='));
            assert!(!enc.contains('+'));
            assert!(!enc.contains('/'));
            let dec = base64url_decode(&enc).expect("decode");
            assert_eq!(dec, sample);
        }
    }

    #[test]
    fn builds_canonical_client_data_json() {
        let json = build_client_data_json("webauthn.get", "abc123", "http://localhost:8080/");
        assert_eq!(
            json,
            r#"{"type":"webauthn.get","challenge":"abc123","origin":"http://localhost:8080","crossOrigin":false}"#
        );
    }
}
