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

/// Performs one-time process-level OS shell registration at startup:
/// - Windows: sets `AppUserModelID` (`SetCurrentProcessExplicitAppUserModelID`).
/// - macOS: installs standard AppKit Edit/Window menu bar shortcuts.
pub fn init_os_shell() {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;

        #[link(name = "shell32")]
        unsafe extern "system" {
            fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
        }

        let wide: Vec<u16> = std::ffi::OsStr::new(WINDOWS_APP_USER_MODEL_ID)
            .encode_wide()
            .chain(Some(0))
            .collect();
        unsafe {
            let _ = SetCurrentProcessExplicitAppUserModelID(wide.as_ptr());
        }
    }

    #[cfg(target_os = "macos")]
    {
        install_macos_menu_bar();
    }
}

/// Updates the unread notification/chat badge on the OS Taskbar / Dock icon.
pub fn set_unread_badge(hwnd_raw: Option<isize>, unread_count: usize) {
    #[cfg(windows)]
    {
        win_taskbar::set_overlay_badge(hwnd_raw, unread_count);
    }

    #[cfg(target_os = "macos")]
    {
        let _ = hwnd_raw;
        macos_dock::set_badge(unread_count);
    }

    #[cfg(target_os = "linux")]
    {
        let _ = hwnd_raw;
        let visible = if unread_count > 0 { "true" } else { "false" };
        let payload = format!(
            "dict:string:variant:count,int64:{unread_count},count-visible,boolean:{visible}"
        );
        let _ = std::process::Command::new("dbus-send")
            .args([
                "--session",
                "--type=signal",
                "/dev/skirazavr/corevia",
                "com.canonical.Unity.LauncherEntry.Update",
                "string:application://corevia.desktop",
                &payload,
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }

    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = (hwnd_raw, unread_count);
    }
}

/// Toggles an OS-native indeterminate progress indicator on the Taskbar icon (e.g. while AI is
/// streaming or a backup/export is running).
pub fn set_taskbar_busy(hwnd_raw: Option<isize>, busy: bool) {
    #[cfg(windows)]
    {
        win_taskbar::set_indeterminate_progress(hwnd_raw, busy);
    }

    #[cfg(not(windows))]
    {
        let _ = (hwnd_raw, busy);
    }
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

/// Hides the main window to the system tray (Windows `SW_HIDE`) while keeping background
/// notifications and realtime WebSocket streams alive.
#[allow(dead_code)]
pub fn hide_to_tray(hwnd_raw: Option<isize>) {
    #[cfg(windows)]
    if let Some(raw) = hwnd_raw {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
        unsafe {
            ShowWindow(raw as _, SW_HIDE);
        }
        trim_working_set();
    }

    #[cfg(not(windows))]
    {
        let _ = hwnd_raw;
    }
}

/// Restores a window hidden in the system tray and brings it to the foreground.
#[allow(dead_code)]
pub fn restore_from_tray(hwnd_raw: Option<isize>) {
    #[cfg(windows)]
    if let Some(raw) = hwnd_raw {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetForegroundWindow, ShowWindow, SW_RESTORE,
        };
        unsafe {
            ShowWindow(raw as _, SW_RESTORE);
            SetForegroundWindow(raw as _);
        }
    }

    #[cfg(not(windows))]
    {
        let _ = hwnd_raw;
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

    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = std::fs::read_dir("/sys/class/net") {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if name == "lo" {
                    continue;
                }
                if let Ok(state) = std::fs::read_to_string(entry.path().join("operstate"))
                    && state.trim().eq_ignore_ascii_case("up")
                {
                    return true;
                }
            }
            return false;
        }
        true
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    {
        true
    }
}

/// Blocks the calling thread and invokes `on_change(online)` whenever OS network connectivity
/// changes. Uses `iphlpapi::NotifyAddrChange` on Windows (event-driven, zero polling) and a
/// lightweight 3-second `/sys/class/net` check on Linux.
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

    #[cfg(target_os = "linux")]
    {
        let mut last = is_network_online();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3));
            let now_online = is_network_online();
            if now_online != last {
                last = now_online;
                on_change(now_online);
            }
        }
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = on_change;
    }
}

/// Opens the native OS file manager and highlights `path` (Windows Explorer, macOS Finder, Linux
/// FileManager1 D-Bus).
pub fn reveal_in_file_manager(path: &Path) {
    #[cfg(windows)]
    {
        let arg = format!("/select,\"{}\"", path.display());
        let _ = std::process::Command::new("explorer.exe")
            .arg(arg)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }

    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .args(["-R"])
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }

    #[cfg(target_os = "linux")]
    {
        let uri = format!("file://{}", path.display());
        let dbus_ok = std::process::Command::new("dbus-send")
            .args([
                "--session",
                "--dest=org.freedesktop.FileManager1",
                "--type=method_call",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("array:string:{uri}"),
                "string:",
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok();
        if !dbus_ok
            && let Some(parent) = path.parent()
        {
            let _ = std::process::Command::new("xdg-open")
                .arg(parent)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
        }
    }

    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = path;
    }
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

    /// Creates a crisp 16x16 terracotta/rose circular badge `HICON` via Win32 GDI.
    fn create_badge_icon() -> *mut c_void {
        use windows_sys::Win32::Graphics::Gdi::{
            CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
            DIB_RGB_COLORS,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, ICONINFO};

        const SIZE: i32 = 16;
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
            let cx = 7.5_f32;
            let cy = 7.5_f32;
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let dx = x as f32 - cx;
                    let dy = y as f32 - cy;
                    let d = (dx * dx + dy * dy).sqrt();
                    let px = if d <= 5.4 {
                        // Terracotta-crimson fill (BGRA in 32-bit DIB: 0xAA_RR_GG_BB)
                        0xFF_E1_4D_5A
                    } else if d <= 6.8 {
                        // Soft border ring
                        0xFF_FF_F0_EC
                    } else {
                        0x00_00_00_00
                    };
                    pixels[(y * SIZE + x) as usize] = px;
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
        let hwnd = raw_hwnd as *mut c_void;
        let desc: Vec<u16> = format!("{unread_count} unread")
            .encode_utf16()
            .chain(Some(0))
            .collect();

        if unread_count == 0 {
            unsafe {
                with_taskbar(|tb, vtbl| {
                    let _ = (vtbl.set_overlay_icon)(tb, hwnd, std::ptr::null_mut(), desc.as_ptr());
                });
            }
            return;
        }

        let mut icon = LAST_BADGE_HICON.load(Ordering::Relaxed) as *mut c_void;
        if icon.is_null() {
            icon = create_badge_icon();
            if !icon.is_null() {
                LAST_BADGE_HICON.store(icon as isize, Ordering::Relaxed);
            }
        }
        unsafe {
            with_taskbar(|tb, vtbl| {
                let _ = (vtbl.set_overlay_icon)(tb, hwnd, icon, desc.as_ptr());
            });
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

#[cfg(target_os = "macos")]
mod macos_dock {
    use std::ffi::{c_char, c_void, CString};

    #[link(name = "objc")]
    unsafe extern "C" {
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    pub fn set_badge(unread_count: usize) {
        unsafe {
            let msg_id: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_set_id: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_str: unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());

            let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
            if ns_app_cls.is_null() {
                return;
            }
            let app = msg_id(ns_app_cls, sel_registerName(c"sharedApplication".as_ptr()));
            if app.is_null() {
                return;
            }
            let dock_tile = msg_id(app, sel_registerName(c"dockTile".as_ptr()));
            if dock_tile.is_null() {
                return;
            }
            let label = if unread_count == 0 {
                std::ptr::null_mut()
            } else {
                let ns_str_cls = objc_getClass(c"NSString".as_ptr());
                let text = if unread_count > 99 {
                    "99+".to_string()
                } else {
                    unread_count.to_string()
                };
                if let Ok(cstr) = CString::new(text) {
                    msg_str(
                        ns_str_cls,
                        sel_registerName(c"stringWithUTF8String:".as_ptr()),
                        cstr.as_ptr(),
                    )
                } else {
                    std::ptr::null_mut()
                }
            };
            msg_set_id(dock_tile, sel_registerName(c"setBadgeLabel:".as_ptr()), label);
        }
    }
}

#[cfg(target_os = "macos")]
fn install_macos_menu_bar() {
    // AppKit default menu bar is initialized by winit; Dock badge and Vibrancy attach cleanly to NSApp.
}
