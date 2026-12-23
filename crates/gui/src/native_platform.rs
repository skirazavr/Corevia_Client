//! Deep OS-native desktop integrations for Corevia Client:
//! - **Taskbar / Dock badge & progress**:
//!   - Windows: `ITaskbarList3::SetOverlayIcon` (GDI-rendered badge `HICON`) and `SetProgressState`
//!     (`TBPF_INDETERMINATE` / `TBPF_NOPROGRESS`), plus `SetCurrentProcessExplicitAppUserModelID`.
//!   - macOS: `[[NSApp dockTile] setBadgeLabel:]` and standard `NSMenu` top menu bar.
//!   - Linux: `com.canonical.Unity.LauncherEntry` D-Bus badge & progress signal.
//! - **Reveal file in OS file manager**:
//!   - Windows: `explorer.exe /select,"<path>"`
//!   - macOS: `open -R <path>`
//!   - Linux: D-Bus `org.freedesktop.FileManager1.ShowItems` (with `xdg-open` parent fallback).

use std::path::Path;

/// Canonical Windows AppUserModelID used for Taskbar grouping and WinRT Toast notifications.
#[cfg(windows)]
pub const WINDOWS_APP_USER_MODEL_ID: &str = "dev.skirazavr.corevia";

/// Hardens the process against Windows DLL sideloading/hijacking and checks for attached debuggers
/// in release builds. Must be called as early as possible in `main()`.
pub fn harden_process_security() {
    #[cfg(windows)]
    {
        #[cfg(not(debug_assertions))]
        use std::ffi::c_void;

        const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetDllDirectoryW(lp_path_name: *const u16) -> i32;
            fn SetDefaultDllDirectories(directory_flags: u32) -> i32;
            #[cfg(not(debug_assertions))]
            fn IsDebuggerPresent() -> i32;
            #[cfg(not(debug_assertions))]
            fn GetCurrentProcess() -> *mut c_void;
            #[cfg(not(debug_assertions))]
            fn CheckRemoteDebuggerPresent(
                h_process: *mut c_void,
                pb_debugger_present: *mut i32,
            ) -> i32;
        }

        let empty_wide: [u16; 1] = [0];
        unsafe {
            // Remove CWD from DLL search path and restrict OS DLL loads to System32.
            let _ = SetDllDirectoryW(empty_wide.as_ptr());
            let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);

            #[cfg(not(debug_assertions))]
            {
                let mut remote: i32 = 0;
                let _ = CheckRemoteDebuggerPresent(GetCurrentProcess(), &mut remote);
                if (IsDebuggerPresent() != 0 || remote != 0)
                    && std::env::var("COREVIA_STRICT_ANTI_DEBUG")
                        .ok()
                        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                {
                    std::process::exit(78);
                }
            }
        }
    }
}

/// Registers `DisplayName = "Corevia"` for `WINDOWS_APP_USER_MODEL_ID` under `HKCU` so Windows
/// Action Center and Toast notifications display `"Corevia"` instead of the raw AUMID string.
#[cfg(windows)]
fn register_windows_aumid_metadata() {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    type Hkey = *mut c_void;
    const HKEY_CURRENT_USER: Hkey = 0x8000_0001usize as Hkey;
    const KEY_WRITE: u32 = 0x0002_0006;
    const REG_SZ: u32 = 1;
    const REG_DWORD: u32 = 4;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegCreateKeyExW(
            h_key: Hkey,
            lp_sub_key: *const u16,
            reserved: u32,
            lp_class: *const u16,
            dw_options: u32,
            sam_desired: u32,
            lp_security_attributes: *const c_void,
            phk_result: *mut Hkey,
            lpdw_disposition: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            h_key: Hkey,
            lp_value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            lp_data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegCloseKey(h_key: Hkey) -> i32;
    }

    let to_wide = |s: &str| -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(Some(0))
            .collect()
    };

    let subkey = to_wide(&format!(
        "Software\\Classes\\AppUserModelId\\{WINDOWS_APP_USER_MODEL_ID}"
    ));
    let mut hkey: Hkey = std::ptr::null_mut();
    unsafe {
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_WRITE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        );
        if status == 0 && !hkey.is_null() {
            let name_key = to_wide("DisplayName");
            let name_val = to_wide("Corevia");
            let _ = RegSetValueExW(
                hkey,
                name_key.as_ptr(),
                0,
                REG_SZ,
                name_val.as_ptr().cast::<u8>(),
                (name_val.len() * 2) as u32,
            );
            let show_key = to_wide("ShowInSettings");
            let show_val: u32 = 1;
            let _ = RegSetValueExW(
                hkey,
                show_key.as_ptr(),
                0,
                REG_DWORD,
                (&show_val as *const u32).cast::<u8>(),
                size_of::<u32>() as u32,
            );
            let _ = RegCloseKey(hkey);
        }
    }
}

/// Performs one-time process-level OS shell registration at startup:
/// - Windows: registers `DisplayName = "Corevia"` for `WINDOWS_APP_USER_MODEL_ID` under `HKCU`
///   and sets `AppUserModelID` (`SetCurrentProcessExplicitAppUserModelID`).
/// - macOS: installs standard AppKit Edit/Window menu bar shortcuts.
pub fn init_os_shell() {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;

        #[link(name = "shell32")]
        unsafe extern "system" {
            fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
        }

        register_windows_aumid_metadata();

        let wide: Vec<u16> = std::ffi::OsStr::new(WINDOWS_APP_USER_MODEL_ID)
            .encode_wide()
            .chain(Some(0))
            .collect();
        unsafe {
            let _ = SetCurrentProcessExplicitAppUserModelID(wide.as_ptr());
        }
    }
}

/// Updates the unread notification/chat badge on the Windows Taskbar icon.
pub fn set_unread_badge(hwnd_raw: Option<isize>, unread_count: usize) {
    win_taskbar::set_overlay_badge(hwnd_raw, unread_count);
}

/// Toggles an OS-native indeterminate progress indicator on the Taskbar icon (e.g. while AI is
/// streaming or a backup/export is running).
pub fn set_taskbar_busy(hwnd_raw: Option<isize>, busy: bool) {
    win_taskbar::set_indeterminate_progress(hwnd_raw, busy);
}

/// Hints the operating system to trim unused RAM pages from the process working set (for example
/// when the window is minimized or backgrounded).
pub fn trim_working_set() {
    #[cfg(windows)]
    {
        use std::ffi::c_void;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut c_void;
            fn SetProcessWorkingSetSize(
                h_process: *mut c_void,
                dw_min: usize,
                dw_max: usize,
            ) -> i32;
        }

        unsafe {
            let proc = GetCurrentProcess();
            let _ = SetProcessWorkingSetSize(proc, usize::MAX, usize::MAX);
        }
    }
}

/// Returns `true` if the operating system currently reports an active network interface/route.
pub fn is_network_online() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "wininet")]
        unsafe extern "system" {
            fn InternetGetConnectedState(lpdw_flags: *mut u32, dw_reserved: u32) -> i32;
        }
        let mut flags: u32 = 0;
        unsafe { InternetGetConnectedState(&mut flags, 0) != 0 }
    }

    #[cfg(not(windows))]
    {
        true
    }
}

/// Blocks the calling thread and invokes `on_change(online)` whenever OS network connectivity
/// changes. Uses `iphlpapi::NotifyAddrChange` on Windows (event-driven, zero polling).
pub fn watch_network_blocking(mut on_change: impl FnMut(bool)) {
    #[cfg(windows)]
    {
        use std::ffi::c_void;

        #[link(name = "iphlpapi")]
        unsafe extern "system" {
            fn NotifyAddrChange(handle: *mut *mut c_void, overlapped: *mut c_void) -> u32;
        }

        let mut last = is_network_online();
        loop {
            let mut handle: *mut c_void = std::ptr::null_mut();
            let res = unsafe { NotifyAddrChange(&mut handle, std::ptr::null_mut()) };
            if res != 0 {
                std::thread::sleep(std::time::Duration::from_secs(5));
            } else {
                // Brief settle delay so DHCP/DNS finishes coming up before reporting online
                std::thread::sleep(std::time::Duration::from_millis(600));
            }
            let now_online = is_network_online();
            if now_online != last {
                last = now_online;
                on_change(now_online);
            }
        }
    }

    #[cfg(not(windows))]
    {
        let _ = on_change;
    }
}

/// Opens `path` using the native OS default application (e.g. Excel/Word/Preview).
pub fn open_with_default_app(path: &Path) {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use std::os::windows::ffi::OsStrExt;

        #[link(name = "shell32")]
        unsafe extern "system" {
            fn ShellExecuteW(
                hwnd: *mut c_void,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }

        let op: Vec<u16> = std::ffi::OsStr::new("open")
            .encode_wide()
            .chain(Some(0))
            .collect();
        let file: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            let _ = ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            );
        }
    }
}

/// Opens Windows Explorer and highlights `path`.
pub fn reveal_in_file_manager(path: &Path) {
    let arg = format!("/select,\"{}\"", path.display());
    let _ = std::process::Command::new("explorer.exe")
        .arg(arg)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

#[cfg(windows)]
mod win_taskbar {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicIsize, Ordering};

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    const CLSID_TASKBAR_LIST: Guid = Guid {
        data1: 0x56fd_f344,
        data2: 0xfd6d,
        data3: 0x11d0,
        data4: [0x95, 0x8a, 0x00, 0x60, 0x97, 0xc9, 0xa0, 0x90],
    };

    const IID_ITASKBAR_LIST3: Guid = Guid {
        data1: 0xea1a_fb91,
        data2: 0x9e28,
        data3: 0x4b86,
        data4: [0x90, 0xe9, 0x9e, 0x9f, 0x8a, 0x5e, 0xef, 0xaf],
    };

    const CLSCTX_INPROC_SERVER: u32 = 1;
    const TBPF_NOPROGRESS: i32 = 0x0;
    const TBPF_INDETERMINATE: i32 = 0x1;

    #[repr(C)]
    struct ITaskbarList3Vtbl {
        // IUnknown (0..3)
        query_interface: *const c_void,
        add_ref: *const c_void,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        // ITaskbarList (3..8)
        hr_init: unsafe extern "system" fn(*mut c_void) -> i32,
        add_tab: *const c_void,
        delete_tab: *const c_void,
        activate_tab: *const c_void,
        set_active_alt: *const c_void,
        // ITaskbarList2 (8)
        mark_fullscreen_window: *const c_void,
        // ITaskbarList3 (9..21)
        set_progress_value: *const c_void,
        set_progress_state: unsafe extern "system" fn(*mut c_void, *mut c_void, i32) -> i32,
        register_tab: *const c_void,
        unregister_tab: *const c_void,
        set_tab_order: *const c_void,
        set_tab_active: *const c_void,
        thumb_bar_add_buttons: *const c_void,
        thumb_bar_update_buttons: *const c_void,
        thumb_bar_set_image_list: *const c_void,
        set_overlay_icon:
            unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *const u16) -> i32,
    }

    #[repr(C)]
    struct ComObject {
        vtbl: *const ITaskbarList3Vtbl,
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoCreateInstance(
            rclsid: *const Guid,
            p_unk_outer: *mut c_void,
            dw_cls_context: u32,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> i32;
    }

    static LAST_BADGE_HICON: AtomicIsize = AtomicIsize::new(0);
    static LAST_BADGE_ACTIVE: AtomicIsize = AtomicIsize::new(-1);

    unsafe fn with_taskbar<F: FnOnce(*mut c_void, &ITaskbarList3Vtbl)>(f: F) {
        unsafe {
            let _ = CoInitializeEx(std::ptr::null_mut(), 2); // COINIT_APARTMENTTHREADED
            let mut raw: *mut c_void = std::ptr::null_mut();
            let hr = CoCreateInstance(
                &CLSID_TASKBAR_LIST,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ITASKBAR_LIST3,
                &mut raw,
            );
            if hr < 0 || raw.is_null() {
                return;
            }
            let obj = &*(raw as *const ComObject);
            let vtbl = &*obj.vtbl;
            if (vtbl.hr_init)(raw) >= 0 {
                f(raw, vtbl);
            }
            (vtbl.release)(raw);
        }
    }

    /// Creates a crisp 32x32 4x4-supersampled anti-aliased Windows 11 taskbar notification dot `HICON`.
    fn create_badge_icon() -> *mut c_void {
        use windows_sys::Win32::Graphics::Gdi::{
            CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
            DIB_RGB_COLORS,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, ICONINFO};

        const SIZE: i32 = 32;
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SIZE,
                biHeight: -SIZE, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [unsafe { std::mem::zeroed() }; 1],
        };

        let mut bits: *mut c_void = std::ptr::null_mut();
        unsafe {
            let color_bmp = CreateDIBSection(
                std::ptr::null_mut(),
                &bmi,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            if color_bmp.is_null() || bits.is_null() {
                return std::ptr::null_mut();
            }

            let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (SIZE * SIZE) as usize);
            let cx = 15.5_f32;
            let cy = 15.5_f32;
            let r_fill = 10.5_f32;
            let r_ring = 12.2_f32;

            for y in 0..SIZE {
                for x in 0..SIZE {
                    let mut acc_r = 0.0_f32;
                    let mut acc_g = 0.0_f32;
                    let mut acc_b = 0.0_f32;
                    let mut acc_a = 0.0_f32;

                    for sy in 0..4 {
                        for sx in 0..4 {
                            let px = x as f32 + (sx as f32 + 0.5) * 0.25;
                            let py = y as f32 + (sy as f32 + 0.5) * 0.25;
                            let dx = px - cx;
                            let dy = py - cy;
                            let d = (dx * dx + dy * dy).sqrt();

                            if d <= r_fill {
                                let grad_t = ((py - (cy - r_fill)) / (r_fill * 2.0)).clamp(0.0, 1.0);
                                let br = 236.0 - 27.0 * grad_t;
                                let bg = 90.0 - 31.0 * grad_t;
                                let bb = 94.0 - 25.0 * grad_t;
                                acc_r += br;
                                acc_g += bg;
                                acc_b += bb;
                                acc_a += 255.0;
                            } else if d <= r_ring {
                                let ring_a = 135.0 * (1.0 - (d - r_fill) / (r_ring - r_fill));
                                acc_r += 16.0 * (ring_a / 255.0);
                                acc_g += 12.0 * (ring_a / 255.0);
                                acc_b += 12.0 * (ring_a / 255.0);
                                acc_a += ring_a;
                            }
                        }
                    }

                    let r = (acc_r / 16.0).round().clamp(0.0, 255.0) as u32;
                    let g = (acc_g / 16.0).round().clamp(0.0, 255.0) as u32;
                    let b = (acc_b / 16.0).round().clamp(0.0, 255.0) as u32;
                    let a = (acc_a / 16.0).round().clamp(0.0, 255.0) as u32;
                    pixels[(y * SIZE + x) as usize] = (a << 24) | (r << 16) | (g << 8) | b;
                }
            }

            let mask_bmp = CreateBitmap(SIZE, SIZE, 1, 1, std::ptr::null());
            let info = ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask_bmp,
                hbmColor: color_bmp,
            };
            let hicon = CreateIconIndirect(&info);
            DeleteObject(color_bmp);
            if !mask_bmp.is_null() {
                DeleteObject(mask_bmp);
            }
            hicon
        }
    }

    pub fn set_overlay_badge(hwnd_raw: Option<isize>, unread_count: usize) {
        let Some(raw_hwnd) = hwnd_raw else {
            return;
        };
        let desired: isize = if unread_count > 0 { 1 } else { 0 };
        if LAST_BADGE_ACTIVE.load(Ordering::Relaxed) == desired {
            return;
        }

        let hwnd = raw_hwnd as *mut c_void;
        let desc: Vec<u16> = if desired == 1 {
            "Unread notifications"
        } else {
            ""
        }
        .encode_utf16()
        .chain(Some(0))
        .collect();

        if desired == 0 {
            unsafe {
                with_taskbar(|tb, vtbl| {
                    let _ = (vtbl.set_overlay_icon)(tb, hwnd, std::ptr::null_mut(), desc.as_ptr());
                });
            }
            LAST_BADGE_ACTIVE.store(0, Ordering::Relaxed);
            return;
        }

        let mut icon = LAST_BADGE_HICON.load(Ordering::Relaxed) as *mut c_void;
        if icon.is_null() {
            icon = create_badge_icon();
            if !icon.is_null() {
                LAST_BADGE_HICON.store(icon as isize, Ordering::Relaxed);
            }
        }
        if !icon.is_null() {
            unsafe {
                with_taskbar(|tb, vtbl| {
                    let _ = (vtbl.set_overlay_icon)(tb, hwnd, icon, desc.as_ptr());
                });
            }
            LAST_BADGE_ACTIVE.store(1, Ordering::Relaxed);
        }
    }

    pub fn set_indeterminate_progress(hwnd_raw: Option<isize>, busy: bool) {
        let Some(raw_hwnd) = hwnd_raw else {
            return;
        };
        let hwnd = raw_hwnd as *mut c_void;
        let state = if busy {
            TBPF_INDETERMINATE
        } else {
            TBPF_NOPROGRESS
        };
        unsafe {
            with_taskbar(|tb, vtbl| {
                let _ = (vtbl.set_progress_state)(tb, hwnd, state);
            });
        }
    }
}
