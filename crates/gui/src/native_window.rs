//! Native OS window integration, system theme detection/watching, and smooth reveal helpers.
//!
//! Bridges Iced's `window::Window` handle (`raw_window_handle`) to platform APIs:
//! - **System theme**: queries Windows `AppsUseLightTheme` registry value, macOS `defaults`, or
//!   Linux desktop portal / `gsettings` / `kdeglobals`, plus a blocking watcher for live OS changes.
//! - **Window styling & anti-flash cloak**: on Windows, applies `DWMWA_USE_IMMERSIVE_DARK_MODE`,
//!   sets the Win32 class background brush, cloaks the window (`DWMWA_CLOAK`) during startup
//!   until Iced finishes rendering initial frames, and enables rounded corners on the splash window.
//! - **Per-window opacity**: drives splash fade-out via `SetLayeredWindowAttributes` (Windows),
//!   `NSWindow setAlphaValue:` (macOS), or `_NET_WM_WINDOW_OPACITY` (Linux/X11).

use iced::window;

/// Win32 `COLORREF` (`0x00BBGGRR`) matching the dark theme background to avoid white flash.
#[cfg(windows)]
const DARK_BACKGROUND: u32 = 0x0015_1311;
/// Win32 `COLORREF` (`0x00BBGGRR`) matching the light theme background.
#[cfg(windows)]
const LIGHT_BACKGROUND: u32 = 0x00F4_F0EE;

/// Queries the operating system's current interface preference, returning `true` for light mode.
///
/// Falls back to `false` (dark mode) if the OS setting cannot be read.
pub fn detect_system_light_theme() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{
            RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
        };

        let subkey: Vec<u16> =
            "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
                .encode_utf16()
                .collect();
        let value_name: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();

        let mut data: u32 = 0;
        let mut size: u32 = size_of::<u32>() as u32;

        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                value_name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut data as *mut u32).cast(),
                &mut size,
            )
        };

        status == ERROR_SUCCESS && data != 0
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("defaults")
            .args(["read", "-g", "AppleInterfaceStyle"])
            .output()
            .map(|out| {
                if !out.status.success() {
                    true
                } else {
                    !String::from_utf8_lossy(&out.stdout)
                        .trim()
                        .eq_ignore_ascii_case("dark")
                }
            })
            .unwrap_or(false)
    }

    #[cfg(target_os = "linux")]
    {
        detect_linux_light_theme()
    }

    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

/// Probes Linux desktop environments for light/dark preference in priority order:
/// XDG Desktop Portal (`dbus-send`), GNOME `color-scheme`, GNOME `gtk-theme`, and KDE `kdeglobals`.
#[cfg(target_os = "linux")]
fn detect_linux_light_theme() -> bool {
    if let Ok(out) = std::process::Command::new("dbus-send")
        .args([
            "--session",
            "--print-reply=literal",
            "--dest=org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings.Read",
            "string:org.freedesktop.appearance",
            "string:color-scheme",
        ])
        .output()
        && out.status.success()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        if text.contains("uint32 1") {
            return false;
        }
        if text.contains("uint32 2") {
            return true;
        }
    }

    if let Ok(out) = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
        && out.status.success()
    {
        let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
        if text.contains("prefer-dark") {
            return false;
        }
        if text.contains("prefer-light") {
            return true;
        }
    }

    if let Ok(out) = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "gtk-theme"])
        .output()
        && out.status.success()
    {
        let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
        if !text.trim().is_empty() {
            return !text.contains("dark");
        }
    }

    if let Some(home) = std::env::var_os("HOME") {
        let kde = std::path::PathBuf::from(home)
            .join(".config")
            .join("kdeglobals");
        if let Ok(content) = std::fs::read_to_string(kde) {
            for line in content.lines() {
                if let Some(val) = line.strip_prefix("ColorScheme=") {
                    return !val.to_lowercase().contains("dark");
                }
            }
        }
    }

    false
}

/// Blocks the calling thread and invokes `on_change(is_light)` whenever the OS theme changes.
///
/// Uses `RegNotifyChangeKeyValue` on Windows (zero polling) and a 2-second poll on macOS/Linux.
pub fn watch_system_theme_blocking(on_change: impl Fn(bool)) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER,
            KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET,
        };

        let subkey: Vec<u16> =
            "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
                .encode_utf16()
                .collect();

        let mut hkey: HKEY = std::ptr::null_mut();
        let opened = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_NOTIFY,
                &mut hkey,
            )
        };

        if opened != ERROR_SUCCESS || hkey.is_null() {
            return;
        }

        let mut last = detect_system_light_theme();
        loop {
            let status = unsafe {
                RegNotifyChangeKeyValue(
                    hkey,
                    0,
                    REG_NOTIFY_CHANGE_LAST_SET,
                    std::ptr::null_mut(),
                    0,
                )
            };
            if status != ERROR_SUCCESS {
                break;
            }
            let now_light = detect_system_light_theme();
            if now_light != last {
                last = now_light;
                on_change(now_light);
            }
        }

        unsafe {
            RegCloseKey(hkey);
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let mut last = detect_system_light_theme();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let now_light = detect_system_light_theme();
            if now_light != last {
                last = now_light;
                on_change(now_light);
            }
        }
    }

    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = on_change;
    }
}

/// Extracts the Win32 `HWND` from an Iced window handle, if available.
#[cfg(windows)]
fn hwnd(handle: &dyn window::Window) -> Option<windows_sys::Win32::Foundation::HWND> {
    use window::raw_window_handle::RawWindowHandle;

    match handle.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get() as _),
        _ => None,
    }
}

/// Toggles DWM cloaking (`DWMWA_CLOAK`) so a newly created window can render frames invisibly.
#[cfg(windows)]
fn set_cloak(hwnd: windows_sys::Win32::Foundation::HWND, cloak: bool) {
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};

    let value: i32 = cloak.into();

    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK as _,
            (&value as *const i32).cast(),
            size_of::<i32>() as u32,
        );
    }
}

/// Updates Win32 non-client dark-mode titlebar attribute and window class background brush.
#[cfg(windows)]
fn apply_hwnd_theme(hwnd: windows_sys::Win32::Foundation::HWND, light: bool) {
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE,
    };
    use windows_sys::Win32::Graphics::Gdi::CreateSolidBrush;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetClassLongPtrW, GCLP_HBRBACKGROUND};

    let dark: i32 = i32::from(!light);
    let bg = if light {
        LIGHT_BACKGROUND
    } else {
        DARK_BACKGROUND
    };

    unsafe {
        let brush = CreateSolidBrush(bg);
        SetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND, brush as isize);

        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as _,
            (&dark as *const i32).cast(),
            size_of::<i32>() as u32,
        );
    }
}

/// Applies the active light/dark native chrome attributes to `handle` (Windows only; no-op elsewhere).
pub fn apply_window_theme(handle: &dyn window::Window, light: bool) {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd(handle) {
        apply_hwnd_theme(hwnd, light);
    }

    #[cfg(not(windows))]
    {
        let _ = (handle, light);
    }
}

/// Enables native Windows 11 Acrylic frosted-glass backdrop (`DWMWA_SYSTEMBACKDROP_TYPE`)
/// and extends the DWM frame across the full client area. Safe no-op on Windows 10.
#[cfg(windows)]
fn apply_hwnd_acrylic(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::Graphics::Dwm::{
        DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW,
        DWMWCP_ROUND, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE,
    };
    use windows_sys::Win32::UI::Controls::MARGINS;

    let margins = MARGINS {
        cxLeftWidth: -1,
        cxRightWidth: -1,
        cyTopHeight: -1,
        cyBottomHeight: -1,
    };
    let backdrop: DWM_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW;
    let corners: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;

    unsafe {
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as _,
            (&backdrop as *const DWM_SYSTEMBACKDROP_TYPE).cast(),
            size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as _,
            (&corners as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
    }
}

/// Prepares a newly opened window by applying the active theme, native frosted-glass backdrop,
/// and cloaking it on Windows until the first rendered frames are ready.
pub fn prepare(handle: &dyn window::Window) {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd(handle) {
        apply_hwnd_theme(hwnd, crate::theme::is_light());
        apply_hwnd_acrylic(hwnd);
        set_cloak(hwnd, true);
    }

    #[cfg(target_os = "macos")]
    {
        use std::ffi::{c_char, c_void};
        use window::raw_window_handle::RawWindowHandle;

        #[link(name = "objc")]
        unsafe extern "C" {
            fn sel_registerName(name: *const c_char) -> *mut c_void;
            fn objc_getClass(name: *const c_char) -> *mut c_void;
            fn objc_msgSend();
        }

        if let Ok(raw) = handle.window_handle()
            && let RawWindowHandle::AppKit(appkit) = raw.as_raw()
        {
            unsafe {
                let msg_id: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                    std::mem::transmute(objc_msgSend as *const ());
                let msg_set_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, bool) =
                    std::mem::transmute(objc_msgSend as *const ());
                let msg_set_id: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                    std::mem::transmute(objc_msgSend as *const ());

                let sel_window = sel_registerName(c"window".as_ptr());
                let ns_window = msg_id(appkit.ns_view.as_ptr(), sel_window);
                if !ns_window.is_null() {
                    let sel_set_opaque = sel_registerName(c"setOpaque:".as_ptr());
                    msg_set_bool(ns_window, sel_set_opaque, false);

                    let ns_color_cls = objc_getClass(c"NSColor".as_ptr());
                    if !ns_color_cls.is_null() {
                        let sel_clear = sel_registerName(c"clearColor".as_ptr());
                        let clear_color = msg_id(ns_color_cls, sel_clear);
                        let sel_set_bg = sel_registerName(c"setBackgroundColor:".as_ptr());
                        msg_set_id(ns_window, sel_set_bg, clear_color);
                    }

                    // Configure native macOS Vibrancy (NSVisualEffectView) behind the wgpu surface
                    let vef_cls = objc_getClass(c"NSVisualEffectView".as_ptr());
                    if !vef_cls.is_null() {
                        let sel_content_view = sel_registerName(c"contentView".as_ptr());
                        let content_view = msg_id(ns_window, sel_content_view);
                        if !content_view.is_null() {
                            let sel_alloc = sel_registerName(c"alloc".as_ptr());
                            let sel_init = sel_registerName(c"init".as_ptr());
                            let vef = msg_id(msg_id(vef_cls, sel_alloc), sel_init);
                            if !vef.is_null() {
                                let msg_set_isize: unsafe extern "C" fn(*mut c_void, *mut c_void, isize) =
                                    std::mem::transmute(objc_msgSend as *const ());
                                let msg_set_usize: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) =
                                    std::mem::transmute(objc_msgSend as *const ());
                                // NSVisualEffectMaterialUnderWindowBackground = 21
                                msg_set_isize(vef, sel_registerName(c"setMaterial:".as_ptr()), 21);
                                // NSVisualEffectBlendingModeBehindWindow = 0
                                msg_set_isize(vef, sel_registerName(c"setBlendingMode:".as_ptr()), 0);
                                // NSVisualEffectStateFollowsWindowActiveState = 0
                                msg_set_isize(vef, sel_registerName(c"setState:".as_ptr()), 0);
                                // NSViewWidthSizable (2) | NSViewHeightSizable (16)
                                msg_set_usize(vef, sel_registerName(c"setAutoresizingMask:".as_ptr()), 18);
                                let msg_add_subview: unsafe extern "C" fn(
                                    *mut c_void,
                                    *mut c_void,
                                    *mut c_void,
                                    isize,
                                    *mut c_void,
                                ) = std::mem::transmute(objc_msgSend as *const ());
                                // NSWindowBelow = -1
                                msg_add_subview(
                                    content_view,
                                    sel_registerName(c"addSubview:positioned:relativeTo:".as_ptr()),
                                    vef,
                                    -1,
                                    std::ptr::null_mut(),
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = handle;
}

/// Sets overall window opacity (`0.0..=1.0`) via OS-native layered/alpha APIs.
pub fn set_window_opacity(handle: &dyn window::Window, opacity: f32) {
    let clamped = opacity.clamp(0.0, 1.0);

    #[cfg(windows)]
    if let Some(hwnd) = hwnd(handle) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetLayeredWindowAttributes, SetWindowLongPtrW, GWL_EXSTYLE,
            LWA_ALPHA, WS_EX_LAYERED,
        };

        let alpha = (clamped * 255.0).round() as u8;
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if (ex & WS_EX_LAYERED as isize) == 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
            }
            SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
        }
    }

    #[cfg(target_os = "macos")]
    {
        use std::ffi::{c_char, c_void};
        use window::raw_window_handle::RawWindowHandle;

        #[link(name = "objc")]
        unsafe extern "C" {
            fn sel_registerName(name: *const c_char) -> *mut c_void;
            fn objc_msgSend();
        }

        if let Ok(raw) = handle.window_handle()
            && let RawWindowHandle::AppKit(appkit) = raw.as_raw()
        {
            unsafe {
                let msg_get_window: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                    std::mem::transmute(objc_msgSend as *const ());
                let msg_set_alpha: unsafe extern "C" fn(*mut c_void, *mut c_void, f64) =
                    std::mem::transmute(objc_msgSend as *const ());

                let sel_window = sel_registerName(c"window".as_ptr());
                let sel_set_alpha = sel_registerName(c"setAlphaValue:".as_ptr());

                let ns_window = msg_get_window(appkit.ns_view.as_ptr(), sel_window);
                if !ns_window.is_null() {
                    msg_set_alpha(ns_window, sel_set_alpha, f64::from(clamped));
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        use std::ffi::{c_char, c_int, c_uchar, c_ulong, c_void};
        use window::raw_window_handle::{RawDisplayHandle, RawWindowHandle};

        #[link(name = "X11")]
        unsafe extern "C" {
            fn XInternAtom(
                display: *mut c_void,
                atom_name: *const c_char,
                only_if_exists: c_int,
            ) -> c_ulong;
            fn XChangeProperty(
                display: *mut c_void,
                window: c_ulong,
                property: c_ulong,
                prop_type: c_ulong,
                format: c_int,
                mode: c_int,
                data: *const c_uchar,
                nelements: c_int,
            ) -> c_int;
            fn XFlush(display: *mut c_void) -> c_int;
        }

        if let (Ok(raw_win), Ok(raw_disp)) = (handle.window_handle(), handle.display_handle())
            && let (RawWindowHandle::Xlib(xwin), RawDisplayHandle::Xlib(xdisp)) =
                (raw_win.as_raw(), raw_disp.as_raw())
            && let Some(disp) = xdisp.display
        {
            const XA_CARDINAL: c_ulong = 6;
            const PROP_MODE_REPLACE: c_int = 0;
            let cardinal = (f64::from(clamped) * f64::from(u32::MAX)).round() as u32;
            let value = cardinal as c_ulong;
            unsafe {
                let atom = XInternAtom(
                    disp.as_ptr(),
                    c"_NET_WM_WINDOW_OPACITY".as_ptr(),
                    0,
                );
                if atom != 0 {
                    XChangeProperty(
                        disp.as_ptr(),
                        xwin.window,
                        atom,
                        XA_CARDINAL,
                        32,
                        PROP_MODE_REPLACE,
                        (&value as *const c_ulong).cast(),
                        1,
                    );
                    XFlush(disp.as_ptr());
                }
            }
        }
    }

    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = (handle, clamped);
    }
}

/// Prepares the frameless splash window, stripping native Win32 caption/system buttons so DWM
/// never renders minimize/maximize/close glyphs over the splash, while requesting rounded corners.
pub fn prepare_splash(handle: &dyn window::Window) {
    prepare(handle);

    #[cfg(windows)]
    if let Some(hwnd) = hwnd(handle) {
        use windows_sys::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMWCP_ROUND, DWMWA_WINDOW_CORNER_PREFERENCE,
            DWM_WINDOW_CORNER_PREFERENCE,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_STYLE, SWP_FRAMECHANGED,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_CAPTION, WS_MAXIMIZEBOX,
            WS_MINIMIZEBOX, WS_SYSMENU, WS_THICKFRAME,
        };

        let preference: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;

        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let stripped = style
                & !((WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_THICKFRAME)
                    as isize);
            if stripped != style {
                SetWindowLongPtrW(hwnd, GWL_STYLE, stripped);
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }

            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as _,
                (&preference as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
                size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
            );
        }
    }
}

/// Returns the raw platform `HWND` integer for Windows notification/focus checks, or `None` elsewhere.
pub fn raw_hwnd(handle: &dyn window::Window) -> Option<isize> {
    #[cfg(windows)]
    {
        hwnd(handle).map(|h| h as isize)
    }

    #[cfg(not(windows))]
    {
        let _ = handle;
        None
    }
}

/// Returns `true` if the target window (`hwnd_raw`) is currently foreground and not minimized.
///
/// Defaults to `true` on non-Windows targets or when no `HWND` has been recorded yet.
pub fn is_window_active(hwnd_raw: Option<isize>) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsIconic};

        let Some(raw) = hwnd_raw else {
            return true;
        };
        let target = raw as HWND;
        unsafe { GetForegroundWindow() == target && IsIconic(target) == 0 }
    }

    #[cfg(not(windows))]
    {
        let _ = hwnd_raw;
        true
    }
}

/// Uncloaks and shows a prepared Windows window via `SW_HIDE -> uncloak -> SW_SHOW`
/// so DWM presents the already-rendered frame cleanly without flicker.
#[cfg(windows)]
pub fn reveal(handle: &dyn window::Window) {
    if let Some(hwnd) = hwnd(handle) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOW};

        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }

        set_cloak(hwnd, false);

        unsafe {
            ShowWindow(hwnd, SW_SHOW);
        }
    }
}
