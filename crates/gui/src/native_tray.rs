//! OS-native System Tray icon, native Win32 popup context menu, and clickable
//! desktop balloon notifications with deep-link routing (`Windows` + `macOS`).

use iced::futures::channel::mpsc;
use iced::futures::Stream;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

/// Destination view when the user clicks an OS desktop notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum NotifyTarget {
    Notifications = 0,
    Chats = 1,
    Deals = 2,
    Tasks = 3,
    AiAssistant = 4,
}

impl NotifyTarget {
    fn from_usize(v: usize) -> Self {
        match v {
            1 => Self::Chats,
            2 => Self::Deals,
            3 => Self::Tasks,
            4 => Self::AiAssistant,
            _ => Self::Notifications,
        }
    }
}

/// Events emitted by the OS-native system tray and notification balloons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    ShowWindow,
    NewDeal,
    OpenAi,
    NotificationClicked(NotifyTarget),
    Quit,
}

static EVENT_TX: OnceLock<Mutex<Option<mpsc::UnboundedSender<TrayEvent>>>> = OnceLock::new();
static LAST_NOTIFY_TARGET: AtomicUsize = AtomicUsize::new(NotifyTarget::Notifications as usize);
#[cfg(windows)]
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);

fn emit_event(ev: TrayEvent) {
    if let Some(lock) = EVENT_TX.get()
        && let Ok(guard) = lock.lock()
        && let Some(tx) = guard.as_ref()
    {
        let _ = tx.unbounded_send(ev);
    }
}

/// Returns an Iced subscription streaming events from the OS-native system tray.
pub fn subscription() -> iced::Subscription<TrayEvent> {
    iced::Subscription::run(tray_event_stream)
}

fn tray_event_stream() -> impl Stream<Item = TrayEvent> {
    let (tx, rx) = mpsc::unbounded();
    let lock = EVENT_TX.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        *guard = Some(tx);
    }
    init();
    rx
}

/// Initializes the OS-native system tray icon (idempotent).
pub fn init() {
    #[cfg(windows)]
    {
        win_tray::init();
    }
    #[cfg(target_os = "macos")]
    {
        macos_tray::init();
    }
}

/// Shows a clickable OS balloon notification bound to the persistent tray icon.
/// Returns `true` if the persistent tray icon handled the balloon.
pub fn show_balloon(title: &str, body: &str, target: NotifyTarget) -> bool {
    LAST_NOTIFY_TARGET.store(target as usize, Ordering::Relaxed);
    #[cfg(windows)]
    {
        win_tray::show_balloon(title, body)
    }
    #[cfg(not(windows))]
    {
        let _ = (title, body);
        false
    }
}

/// Removes the OS-native system tray icon and stops its message loop.
pub fn cleanup() {
    #[cfg(windows)]
    {
        win_tray::cleanup();
    }
    #[cfg(target_os = "macos")]
    {
        macos_tray::cleanup();
    }
}

#[cfg(windows)]
mod win_tray {
    use super::{emit_event, NotifyTarget, TrayEvent, LAST_NOTIFY_TARGET, TRAY_HWND};
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    use std::sync::Once;

    type HWND = *mut c_void;
    type HICON = *mut c_void;
    type HINSTANCE = *mut c_void;
    type HMENU = *mut c_void;
    type HBRUSH = *mut c_void;

    const TRAY_UID: u32 = 100;
    const WM_TRAY_CALLBACK: u32 = 0x8001; // WM_APP + 1
    const WM_QUIT: u32 = 0x0012;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_LBUTTONDBLCLK: u32 = 0x0203;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_CONTEXTMENU: u32 = 0x007B;
    const NIN_BALLOONUSERCLICK: u32 = 0x0405;

    const NIM_ADD: u32 = 0x0000_0000;
    const NIM_MODIFY: u32 = 0x0000_0001;
    const NIM_DELETE: u32 = 0x0000_0002;

    const NIF_MESSAGE: u32 = 0x0000_0001;
    const NIF_ICON: u32 = 0x0000_0002;
    const NIF_TIP: u32 = 0x0000_0004;
    const NIF_INFO: u32 = 0x0000_0010;

    const NIIF_INFO: u32 = 0x0000_0001;
    const NIIF_USER: u32 = 0x0000_0004;
    const NIIF_NOSOUND: u32 = 0x0000_0010;
    const NIIF_LARGE_ICON: u32 = 0x0000_0020;

    const MF_STRING: u32 = 0x0000_0000;
    const MF_SEPARATOR: u32 = 0x0000_0800;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const TPM_RETURNCMD: u32 = 0x0100;
    const TPM_NONOTIFY: u32 = 0x0080;

    const CMD_OPEN: usize = 1001;
    const CMD_NEW_DEAL: usize = 1002;
    const CMD_OPEN_AI: usize = 1003;
    const CMD_QUIT: usize = 1004;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct GUID {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct MSG {
        hwnd: HWND,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: POINT,
    }

    #[repr(C)]
    struct WNDCLASSW {
        style: u32,
        lpfn_wnd_proc: unsafe extern "system" fn(HWND, u32, usize, isize) -> isize,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: HINSTANCE,
        h_icon: HICON,
        h_cursor: *mut c_void,
        hbr_background: HBRUSH,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    struct NOTIFYICONDATAW {
        cb_size: u32,
        h_wnd: HWND,
        u_id: u32,
        u_flags: u32,
        u_callback_message: u32,
        h_icon: HICON,
        sz_tip: [u16; 128],
        dw_state: u32,
        dw_state_mask: u32,
        sz_info: [u16; 256],
        u_timeout_or_version: u32,
        sz_info_title: [u16; 64],
        dw_info_flags: u32,
        guid_item: GUID,
        h_balloon_icon: HICON,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> HINSTANCE;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn Shell_NotifyIconW(dw_message: u32, lp_data: *const NOTIFYICONDATAW) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassW(lp_wnd_class: *const WNDCLASSW) -> u16;
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            h_wnd_parent: HWND,
            h_menu: HMENU,
            h_instance: HINSTANCE,
            lp_param: *mut c_void,
        ) -> HWND;
        fn DefWindowProcW(h_wnd: HWND, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn GetMessageW(
            lp_msg: *mut MSG,
            h_wnd: HWND,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
        ) -> i32;
        fn TranslateMessage(lp_msg: *const MSG) -> i32;
        fn DispatchMessageW(lp_msg: *const MSG) -> isize;
        fn PostMessageW(h_wnd: HWND, msg: u32, w_param: usize, l_param: isize) -> i32;
        fn LoadIconW(h_instance: HINSTANCE, lp_icon_name: *const u16) -> HICON;
        fn CreatePopupMenu() -> HMENU;
        fn AppendMenuW(
            h_menu: HMENU,
            u_flags: u32,
            u_id_new_item: usize,
            lp_new_item: *const u16,
        ) -> i32;
        fn TrackPopupMenu(
            h_menu: HMENU,
            u_flags: u32,
            x: i32,
            y: i32,
            n_reserved: i32,
            h_wnd: HWND,
            prc_rect: *const c_void,
        ) -> i32;
        fn DestroyMenu(h_menu: HMENU) -> i32;
        fn GetCursorPos(lp_point: *mut POINT) -> i32;
        fn SetForegroundWindow(h_wnd: HWND) -> i32;
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn copy_wide_fixed<const N: usize>(dst: &mut [u16; N], text: &str) {
        dst.fill(0);
        for (i, unit) in text.encode_utf16().take(N.saturating_sub(1)).enumerate() {
            dst[i] = unit;
        }
    }

    fn load_app_icon() -> HICON {
        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let icon = LoadIconW(module, std::ptr::without_provenance(1));
            if !icon.is_null() {
                return icon;
            }
            LoadIconW(std::ptr::null_mut(), std::ptr::without_provenance(32512))
        }
    }

    fn base_notify_data(hwnd: HWND) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cb_size: size_of::<NOTIFYICONDATAW>() as u32,
            h_wnd: hwnd,
            u_id: TRAY_UID,
            u_flags: 0,
            u_callback_message: WM_TRAY_CALLBACK,
            h_icon: load_app_icon(),
            sz_tip: [0; 128],
            dw_state: 0,
            dw_state_mask: 0,
            sz_info: [0; 256],
            u_timeout_or_version: 10_000,
            sz_info_title: [0; 64],
            dw_info_flags: 0,
            guid_item: GUID {
                data1: 0,
                data2: 0,
                data3: 0,
                data4: [0; 8],
            },
            h_balloon_icon: std::ptr::null_mut(),
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        if msg == WM_TRAY_CALLBACK {
            let event_code = (l_param as u32) & 0xFFFF;
            match event_code {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    emit_event(TrayEvent::ShowWindow);
                }
                NIN_BALLOONUSERCLICK => {
                    let target = NotifyTarget::from_usize(LAST_NOTIFY_TARGET.load(Ordering::Relaxed));
                    emit_event(TrayEvent::NotificationClicked(target));
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => unsafe {
                    show_context_menu(hwnd);
                },
                _ => {}
            }
            return 0;
        }
        unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) }
    }

    unsafe fn show_context_menu(hwnd: HWND) {
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return;
        }
        let open_lbl = to_wide_null(crate::i18n::t("tray.open_app"));
        let deal_lbl = to_wide_null(crate::i18n::t("tray.new_deal"));
        let ai_lbl = to_wide_null(crate::i18n::t("tray.ai_assistant"));
        let quit_lbl = to_wide_null(crate::i18n::t("tray.quit"));

        unsafe {
            let _ = AppendMenuW(menu, MF_STRING, CMD_OPEN, open_lbl.as_ptr());
            let _ = AppendMenuW(menu, MF_STRING, CMD_NEW_DEAL, deal_lbl.as_ptr());
            let _ = AppendMenuW(menu, MF_STRING, CMD_OPEN_AI, ai_lbl.as_ptr());
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            let _ = AppendMenuW(menu, MF_STRING, CMD_QUIT, quit_lbl.as_ptr());

            let mut pt = POINT { x: 0, y: 0 };
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                hwnd,
                std::ptr::null(),
            );
            let _ = DestroyMenu(menu);

            match cmd as usize {
                CMD_OPEN => emit_event(TrayEvent::ShowWindow),
                CMD_NEW_DEAL => emit_event(TrayEvent::NewDeal),
                CMD_OPEN_AI => emit_event(TrayEvent::OpenAi),
                CMD_QUIT => emit_event(TrayEvent::Quit),
                _ => {}
            }
        }
    }

    pub fn init() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            let _ = std::thread::Builder::new()
                .name("corevia-tray".to_string())
                .spawn(|| unsafe {
                    let h_instance = GetModuleHandleW(std::ptr::null());
                    let class_name = to_wide_null("CoreviaTrayWindowClass");
                    let wc = WNDCLASSW {
                        style: 0,
                        lpfn_wnd_proc: wnd_proc,
                        cb_cls_extra: 0,
                        cb_wnd_extra: 0,
                        h_instance,
                        h_icon: load_app_icon(),
                        h_cursor: std::ptr::null_mut(),
                        hbr_background: std::ptr::null_mut(),
                        lpsz_menu_name: std::ptr::null(),
                        lpsz_class_name: class_name.as_ptr(),
                    };
                    let _ = RegisterClassW(&wc);
                    let hwnd = CreateWindowExW(
                        0,
                        class_name.as_ptr(),
                        class_name.as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        h_instance,
                        std::ptr::null_mut(),
                    );
                    if hwnd.is_null() {
                        return;
                    }
                    TRAY_HWND.store(hwnd as isize, Ordering::SeqCst);

                    let mut data = base_notify_data(hwnd);
                    data.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
                    copy_wide_fixed(&mut data.sz_tip, "Corevia CRM");
                    let _ = Shell_NotifyIconW(NIM_ADD, &data);

                    let mut msg = MSG {
                        hwnd: std::ptr::null_mut(),
                        message: 0,
                        w_param: 0,
                        l_param: 0,
                        time: 0,
                        pt: POINT { x: 0, y: 0 },
                    };
                    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                        let _ = TranslateMessage(&msg);
                        let _ = DispatchMessageW(&msg);
                    }
                });
        });
    }

    pub fn show_balloon(title: &str, body: &str) -> bool {
        let raw = TRAY_HWND.load(Ordering::SeqCst);
        if raw == 0 {
            return false;
        }
        let hwnd = raw as HWND;
        let mut data = base_notify_data(hwnd);
        let icon = data.h_icon;
        data.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_INFO;
        data.dw_info_flags = if icon.is_null() {
            NIIF_INFO | NIIF_NOSOUND
        } else {
            NIIF_USER | NIIF_LARGE_ICON | NIIF_NOSOUND
        };
        data.h_balloon_icon = icon;
        copy_wide_fixed(&mut data.sz_tip, "Corevia CRM");
        copy_wide_fixed(&mut data.sz_info_title, title);
        copy_wide_fixed(&mut data.sz_info, body);

        unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) != 0 }
    }

    pub fn cleanup() {
        let raw = TRAY_HWND.swap(0, Ordering::SeqCst);
        if raw == 0 {
            return;
        }
        let hwnd = raw as HWND;
        let data = base_notify_data(hwnd);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            let _ = PostMessageW(hwnd, WM_QUIT, 0, 0);
        }
    }
}

#[cfg(target_os = "macos")]
mod macos_tray {
    use super::{emit_event, TrayEvent};
    use std::ffi::{c_char, c_void, CString};
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::Once;

    static STATUS_ITEM: AtomicIsize = AtomicIsize::new(0);
    static TRAY_TARGET: AtomicIsize = AtomicIsize::new(0);

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_allocateClassPair(
            superclass: *mut c_void,
            name: *const c_char,
            extra_bytes: usize,
        ) -> *mut c_void;
        fn class_addMethod(
            cls: *mut c_void,
            name: *mut c_void,
            imp: *const c_void,
            types: *const c_char,
        ) -> bool;
        fn objc_registerClassPair(cls: *mut c_void);
        fn objc_msgSend();
    }

    unsafe extern "C" {
        static _dispatch_main_q: c_void;
        fn dispatch_async_f(
            queue: *const c_void,
            context: *mut c_void,
            work: unsafe extern "C" fn(*mut c_void),
        );
    }

    unsafe fn ns_string(s: &str) -> *mut c_void {
        unsafe {
            let msg_str: unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let ns_str_cls = objc_getClass(c"NSString".as_ptr());
            let cstr = CString::new(s).unwrap_or_default();
            msg_str(
                ns_str_cls,
                sel_registerName(c"stringWithUTF8String:".as_ptr()),
                cstr.as_ptr(),
            )
        }
    }

    unsafe fn activate_app() {
        unsafe {
            let msg_id: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, bool) =
                std::mem::transmute(objc_msgSend as *const ());
            let cls = objc_getClass(c"NSApplication".as_ptr());
            if cls.is_null() {
                return;
            }
            let app = msg_id(cls, sel_registerName(c"sharedApplication".as_ptr()));
            if !app.is_null() {
                msg_bool(
                    app,
                    sel_registerName(c"activateIgnoringOtherApps:".as_ptr()),
                    true,
                );
            }
        }
    }

    unsafe extern "C" fn on_open(_this: *mut c_void, _cmd: *mut c_void, _sender: *mut c_void) {
        unsafe { activate_app() };
        emit_event(TrayEvent::ShowWindow);
    }

    unsafe extern "C" fn on_new_deal(_this: *mut c_void, _cmd: *mut c_void, _sender: *mut c_void) {
        unsafe { activate_app() };
        emit_event(TrayEvent::NewDeal);
    }

    unsafe extern "C" fn on_open_ai(_this: *mut c_void, _cmd: *mut c_void, _sender: *mut c_void) {
        unsafe { activate_app() };
        emit_event(TrayEvent::OpenAi);
    }

    unsafe extern "C" fn on_quit(_this: *mut c_void, _cmd: *mut c_void, _sender: *mut c_void) {
        emit_event(TrayEvent::Quit);
    }

    unsafe fn add_menu_item(
        menu: *mut c_void,
        title: &str,
        sel_name: *const c_char,
        target: *mut c_void,
    ) {
        unsafe {
            let msg_id: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_init_item: unsafe extern "C" fn(
                *mut c_void,
                *mut c_void,
                *mut c_void,
                *mut c_void,
                *mut c_void,
            ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
            let msg_set_id: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());

            let item_cls = objc_getClass(c"NSMenuItem".as_ptr());
            let alloc_item = msg_id(item_cls, sel_registerName(c"alloc".as_ptr()));
            let title_ns = ns_string(title);
            let empty_key = ns_string("");
            let action_sel = sel_registerName(sel_name);
            let item = msg_init_item(
                alloc_item,
                sel_registerName(c"initWithTitle:action:keyEquivalent:".as_ptr()),
                title_ns,
                action_sel,
                empty_key,
            );
            msg_set_id(item, sel_registerName(c"setTarget:".as_ptr()), target);
            msg_set_id(menu, sel_registerName(c"addItem:".as_ptr()), item);
        }
    }

    unsafe extern "C" fn setup_on_main(_ctx: *mut c_void) {
        unsafe {
            let msg_id: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_set_id: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_status_item: unsafe extern "C" fn(*mut c_void, *mut c_void, f64) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());

            let mut target_cls = objc_getClass(c"CoreviaTrayTarget".as_ptr());
            if target_cls.is_null() {
                let ns_obj = objc_getClass(c"NSObject".as_ptr());
                target_cls = objc_allocateClassPair(ns_obj, c"CoreviaTrayTarget".as_ptr(), 0);
                if !target_cls.is_null() {
                    let sig = c"v@:@".as_ptr();
                    let _ = class_addMethod(
                        target_cls,
                        sel_registerName(c"onOpen:".as_ptr()),
                        on_open as *const c_void,
                        sig,
                    );
                    let _ = class_addMethod(
                        target_cls,
                        sel_registerName(c"onNewDeal:".as_ptr()),
                        on_new_deal as *const c_void,
                        sig,
                    );
                    let _ = class_addMethod(
                        target_cls,
                        sel_registerName(c"onOpenAi:".as_ptr()),
                        on_open_ai as *const c_void,
                        sig,
                    );
                    let _ = class_addMethod(
                        target_cls,
                        sel_registerName(c"onQuit:".as_ptr()),
                        on_quit as *const c_void,
                        sig,
                    );
                    objc_registerClassPair(target_cls);
                }
            }
            if target_cls.is_null() {
                return;
            }
            let target_alloc = msg_id(target_cls, sel_registerName(c"alloc".as_ptr()));
            let target = msg_id(target_alloc, sel_registerName(c"init".as_ptr()));
            TRAY_TARGET.store(target as isize, Ordering::SeqCst);

            let bar_cls = objc_getClass(c"NSStatusBar".as_ptr());
            let bar = msg_id(bar_cls, sel_registerName(c"systemStatusBar".as_ptr()));
            if bar.is_null() {
                return;
            }
            let item = msg_status_item(
                bar,
                sel_registerName(c"statusItemWithLength:".as_ptr()),
                -1.0_f64,
            );
            if item.is_null() {
                return;
            }
            let _ = msg_id(item, sel_registerName(c"retain".as_ptr()));
            STATUS_ITEM.store(item as isize, Ordering::SeqCst);

            let btn = msg_id(item, sel_registerName(c"button".as_ptr()));
            if !btn.is_null() {
                msg_set_id(btn, sel_registerName(c"setTitle:".as_ptr()), ns_string("C"));
                msg_set_id(
                    btn,
                    sel_registerName(c"setToolTip:".as_ptr()),
                    ns_string("Corevia CRM"),
                );
            }

            let menu_cls = objc_getClass(c"NSMenu".as_ptr());
            let menu_alloc = msg_id(menu_cls, sel_registerName(c"alloc".as_ptr()));
            let menu = msg_id(menu_alloc, sel_registerName(c"init".as_ptr()));

            add_menu_item(menu, crate::i18n::t("tray.open_app"), c"onOpen:".as_ptr(), target);
            add_menu_item(menu, crate::i18n::t("tray.new_deal"), c"onNewDeal:".as_ptr(), target);
            add_menu_item(menu, crate::i18n::t("tray.ai_assistant"), c"onOpenAi:".as_ptr(), target);
            let sep = msg_id(
                objc_getClass(c"NSMenuItem".as_ptr()),
                sel_registerName(c"separatorItem".as_ptr()),
            );
            msg_set_id(menu, sel_registerName(c"addItem:".as_ptr()), sep);
            add_menu_item(menu, crate::i18n::t("tray.quit"), c"onQuit:".as_ptr(), target);

            msg_set_id(item, sel_registerName(c"setMenu:".as_ptr()), menu);
        }
    }

    unsafe extern "C" fn cleanup_on_main(_ctx: *mut c_void) {
        let raw = STATUS_ITEM.swap(0, Ordering::SeqCst);
        if raw == 0 {
            return;
        }
        unsafe {
            let msg_id: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_set_id: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let bar_cls = objc_getClass(c"NSStatusBar".as_ptr());
            let bar = msg_id(bar_cls, sel_registerName(c"systemStatusBar".as_ptr()));
            if !bar.is_null() {
                msg_set_id(
                    bar,
                    sel_registerName(c"removeStatusItem:".as_ptr()),
                    raw as *mut c_void,
                );
            }
        }
    }

    pub fn init() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| unsafe {
            dispatch_async_f(
                std::ptr::addr_of!(_dispatch_main_q),
                std::ptr::null_mut(),
                setup_on_main,
            );
        });
    }

    pub fn cleanup() {
        unsafe {
            dispatch_async_f(
                std::ptr::addr_of!(_dispatch_main_q),
                std::ptr::null_mut(),
                cleanup_on_main,
            );
        }
    }
}
