//! Single-instance process guard preventing duplicate Corevia desktop windows.
//!
//! - On Windows, creates a session-local named mutex (`Local\CoreviaDesktopSingleInstance`).
//!   If `ERROR_ALREADY_EXISTS` is returned, locates the existing `"Corevia"` top-level window,
//!   restores it if minimized, brings it to the foreground, and returns `None`.
//! - On Unix, acquires a non-blocking exclusive `flock` on `corevia-client.lock` in `temp_dir`.

/// RAII handle holding the OS single-instance lock for the lifetime of the application.
///
/// Dropping this guard closes the Windows mutex handle (or closes the Unix lock file),
/// allowing subsequent launches to acquire the lock.
pub struct InstanceGuard {
    #[cfg(windows)]
    handle: *mut std::ffi::c_void,
    #[cfg(unix)]
    _file: std::fs::File,
}

#[cfg(windows)]
unsafe impl Send for InstanceGuard {}

#[cfg(windows)]
impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                win_ffi::CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(windows)]
mod win_ffi {
    use std::ffi::c_void;

    pub const ERROR_ALREADY_EXISTS: u32 = 183;
    pub const SW_RESTORE: i32 = 9;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn CreateMutexW(
            lp_mutex_attributes: *const c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> *mut c_void;
        pub fn GetLastError() -> u32;
        pub fn CloseHandle(h_object: *mut c_void) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> *mut c_void;
        pub fn ShowWindow(h_wnd: *mut c_void, n_cmd_show: i32) -> i32;
        pub fn SetForegroundWindow(h_wnd: *mut c_void) -> i32;
    }
}

/// Attempts to acquire the global single-instance lock for Corevia Client.
///
/// Returns `Some(InstanceGuard)` if this process is the primary instance, or `None` if another
/// instance is already running (after attempting to focus the existing Windows window).
pub fn acquire() -> Option<InstanceGuard> {
    #[cfg(windows)]
    {
        let name: Vec<u16> = "Local\\CoreviaDesktopSingleInstance\0"
            .encode_utf16()
            .collect();
        let handle = unsafe { win_ffi::CreateMutexW(std::ptr::null(), 1, name.as_ptr()) };
        if handle.is_null() {
            return Some(InstanceGuard {
                handle: std::ptr::null_mut(),
            });
        }
        let err = unsafe { win_ffi::GetLastError() };
        if err == win_ffi::ERROR_ALREADY_EXISTS {
            unsafe {
                win_ffi::CloseHandle(handle);
                let title: Vec<u16> = "Corevia\0".encode_utf16().collect();
                let existing = win_ffi::FindWindowW(std::ptr::null(), title.as_ptr());
                if !existing.is_null() {
                    win_ffi::ShowWindow(existing, win_ffi::SW_RESTORE);
                    win_ffi::SetForegroundWindow(existing);
                }
            }
            return None;
        }
        Some(InstanceGuard { handle })
    }

    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;

        unsafe extern "C" {
            fn flock(fd: std::ffi::c_int, operation: std::ffi::c_int) -> std::ffi::c_int;
        }
        const LOCK_EX: std::ffi::c_int = 2;
        const LOCK_NB: std::ffi::c_int = 4;

        let lock_path = std::env::temp_dir().join("corevia-client.lock");
        let Ok(file) = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)
        else {
            return None;
        };

        let rc = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
        if rc != 0 {
            return None;
        }
        Some(InstanceGuard { _file: file })
    }

    #[cfg(not(any(windows, unix)))]
    {
        Some(InstanceGuard {})
    }
}

static GLOBAL_GUARD: std::sync::Mutex<Option<InstanceGuard>> = std::sync::Mutex::new(None);

/// Acquires the single-instance lock and stores it globally so it can be released before restart.
pub fn acquire_global() -> bool {
    let Some(guard) = acquire() else {
        return false;
    };
    if let Ok(mut slot) = GLOBAL_GUARD.lock() {
        *slot = Some(guard);
    }
    true
}

/// Releases the global single-instance lock if held.
pub fn release_global() {
    if let Ok(mut slot) = GLOBAL_GUARD.lock() {
        let _ = slot.take();
    }
}

/// Releases the single-instance lock and spawns a fresh instance of the current executable.
pub fn restart_current_exe() {
    release_global();
    if let Ok(exe) = std::env::current_exe() {
        let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
        let _ = std::process::Command::new(exe).args(args).spawn();
    }
}
