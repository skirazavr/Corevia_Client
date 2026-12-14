//! Cross-platform desktop toast notifications and sound playback.
//!
//! - **Audio alerts**: embeds MP3 notification and chat chimes at compile time, caches
//!   them lazily in `std::env::temp_dir()`, and plays them asynchronously on a dedicated
//!   background worker thread (`corevia-audio`) that coalesces burst triggers.
//!   - Windows uses WinMM MCI (`mciSendStringW`).
//!   - macOS uses `afplay`.
//!   - Linux probes common CLI players (`paplay`, `pw-play`, `aplay`, `ffplay`, `mpg123`, `cvlc`).
//! - **Desktop notifications**:
//!   - Windows displays a balloon toast via `Shell_NotifyIconW` bound to the main `HWND`
//!     and removes the tray entry on shutdown via `cleanup_desktop_notification`.
//!   - macOS spawns `osascript` (`display notification`).
//!   - Linux spawns `notify-send`.

#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
use std::sync::{mpsc, OnceLock};

/// Selects which external sound asset to play on the audio worker thread.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
#[derive(Clone, Copy)]
enum SoundKind {
    Notification,
    ChatMessage,
}

/// Ensures the requested sound asset exists on disk in the OS temp directory with matching byte size.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn ensure_sound_file(kind: SoundKind) -> std::path::PathBuf {
    let (filename, bytes) = match kind {
        SoundKind::Notification => (
            "corevia_notification.mp3",
            corevia_core::assets::get("notification_mp3"),
        ),
        SoundKind::ChatMessage => (
            "corevia_chat_message.mp3",
            corevia_core::assets::get("chat_message_mp3"),
        ),
    };
    let sound_path = std::env::temp_dir().join(filename);
    if bytes.is_empty() {
        return sound_path;
    }
    let needs_write = std::fs::metadata(&sound_path)
        .map(|m| m.len() != bytes.len() as u64)
        .unwrap_or(true);
    if needs_write {
        let _ = std::fs::write(&sound_path, bytes);
    }
    sound_path
}

#[cfg(windows)]
#[allow(clippy::upper_case_acronyms)]
mod win_ffi {
    use std::ffi::c_void;

    pub type HWND = *mut c_void;
    pub type HICON = *mut c_void;
    pub type HINSTANCE = *mut c_void;

    pub const NIM_ADD: u32 = 0x0000_0000;
    pub const NIM_MODIFY: u32 = 0x0000_0001;
    pub const NIM_DELETE: u32 = 0x0000_0002;

    pub const NIF_ICON: u32 = 0x0000_0002;
    pub const NIF_TIP: u32 = 0x0000_0004;
    pub const NIF_INFO: u32 = 0x0000_0010;

    pub const NIIF_INFO: u32 = 0x0000_0001;
    pub const NIIF_USER: u32 = 0x0000_0004;
    pub const NIIF_NOSOUND: u32 = 0x0000_0010;
    pub const NIIF_LARGE_ICON: u32 = 0x0000_0020;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct GUID {
        pub data1: u32,
        pub data2: u16,
        pub data3: u16,
        pub data4: [u8; 8],
    }

    #[repr(C)]
    pub struct NOTIFYICONDATAW {
        pub cb_size: u32,
        pub h_wnd: HWND,
        pub u_id: u32,
        pub u_flags: u32,
        pub u_callback_message: u32,
        pub h_icon: HICON,
        pub sz_tip: [u16; 128],
        pub dw_state: u32,
        pub dw_state_mask: u32,
        pub sz_info: [u16; 256],
        pub u_timeout_or_version: u32,
        pub sz_info_title: [u16; 64],
        pub dw_info_flags: u32,
        pub guid_item: GUID,
        pub h_balloon_icon: HICON,
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        pub fn mciSendStringW(
            lpsz_command: *const u16,
            lpsz_return_string: *mut u16,
            cch_return: u32,
            hwnd_callback: HWND,
        ) -> u32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        pub fn Shell_NotifyIconW(dw_message: u32, lp_data: *const NOTIFYICONDATAW) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetModuleHandleW(lp_module_name: *const u16) -> HINSTANCE;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn LoadIconW(h_instance: HINSTANCE, lp_icon_name: *const u16) -> HICON;
    }
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn copy_wide_fixed<const N: usize>(dst: &mut [u16; N], text: &str) {
    dst.fill(0);
    for (i, unit) in text.encode_utf16().take(N.saturating_sub(1)).enumerate() {
        dst[i] = unit;
    }
}

#[cfg(windows)]
fn mci_exec(cmd: &str) -> u32 {
    let wide = to_wide_null(cmd);
    unsafe { win_ffi::mciSendStringW(wide.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) }
}

/// Lazily spawns the background `corevia-audio` thread using WinMM MCI to play cached MP3s.
#[cfg(windows)]
fn audio_sender() -> &'static mpsc::Sender<SoundKind> {
    static SENDER: OnceLock<mpsc::Sender<SoundKind>> = OnceLock::new();
    SENDER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<SoundKind>();
        let _ = std::thread::Builder::new()
            .name("corevia-audio".to_string())
            .spawn(move || {
                let mut opened_notif = false;
                let mut opened_chat = false;

                while let Ok(mut kind) = rx.recv() {
                    while let Ok(next) = rx.try_recv() {
                        kind = next;
                    }

                    let sound_path = ensure_sound_file(kind);
                    let path_str = sound_path.to_string_lossy();
                    let (alias, media_type, volume, opened) = match kind {
                        SoundKind::Notification => {
                            ("corevia_notif", "mpegvideo", 350, &mut opened_notif)
                        }
                        SoundKind::ChatMessage => {
                            ("corevia_chat", "mpegvideo", 500, &mut opened_chat)
                        }
                    };

                    if !*opened {
                        let open_cmd = format!("open \"{path_str}\" type {media_type} alias {alias}");
                        if mci_exec(&open_cmd) == 0 {
                            let _ = mci_exec(&format!("setaudio {alias} volume to {volume}"));
                            *opened = true;
                        }
                    }

                    if *opened && mci_exec(&format!("play {alias} from 0")) != 0 {
                        let _ = mci_exec(&format!("close {alias}"));
                        *opened = false;
                        let open_cmd = format!("open \"{path_str}\" type {media_type} alias {alias}");
                        if mci_exec(&open_cmd) == 0 {
                            let _ = mci_exec(&format!("setaudio {alias} volume to {volume}"));
                            let _ = mci_exec(&format!("play {alias} from 0"));
                            *opened = true;
                        }
                    }
                }

                if opened_notif {
                    let _ = mci_exec("close corevia_notif");
                }
                if opened_chat {
                    let _ = mci_exec("close corevia_chat");
                }
            });
        tx
    })
}

/// Lazily spawns the background `corevia-audio` thread delegating to `play_unix_audio`.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn audio_sender() -> &'static mpsc::Sender<SoundKind> {
    static SENDER: OnceLock<mpsc::Sender<SoundKind>> = OnceLock::new();
    SENDER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<SoundKind>();
        let _ = std::thread::Builder::new()
            .name("corevia-audio".to_string())
            .spawn(move || {
                while let Ok(mut kind) = rx.recv() {
                    while let Ok(next) = rx.try_recv() {
                        kind = next;
                    }
                    let sound_path = ensure_sound_file(kind);
                    play_unix_audio(&sound_path);
                }
            });
        tx
    })
}

#[cfg(target_os = "macos")]
fn play_unix_audio(path: &std::path::Path) {
    let _ = std::process::Command::new("afplay")
        .args(["-v", "0.45"])
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(target_os = "linux")]
fn play_unix_audio(path: &std::path::Path) {
    let candidates: &[(&str, &[&str])] = &[
        ("paplay", &[]),
        ("pw-play", &[]),
        ("aplay", &["-q"]),
        ("ffplay", &["-nodisp", "-autoexit", "-loglevel", "quiet"]),
        ("mpg123", &["-q"]),
        ("cvlc", &["--play-and-exit", "--quiet"]),
    ];

    for (cmd, args) in candidates {
        if let Ok(status) = std::process::Command::new(cmd)
            .args(*args)
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            && status.success()
        {
            return;
        }
    }
}

/// Enqueues non-blocking playback of the general notification chime.
pub fn play_notification_sound() {
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    {
        let _ = audio_sender().send(SoundKind::Notification);
    }
}

/// Enqueues non-blocking playback of the incoming chat message chime.
pub fn play_chat_sound() {
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    {
        let _ = audio_sender().send(SoundKind::ChatMessage);
    }
}

#[cfg(windows)]
static TRAY_ICON_ADDED: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
fn load_app_icon() -> win_ffi::HICON {
    unsafe {
        let module = win_ffi::GetModuleHandleW(std::ptr::null());
        let icon = win_ffi::LoadIconW(module, std::ptr::without_provenance(1));
        if !icon.is_null() {
            return icon;
        }
        win_ffi::LoadIconW(std::ptr::null_mut(), std::ptr::without_provenance(32512))
    }
}

#[cfg(target_os = "macos")]
fn escape_applescript(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\r', '\n'], " ")
}

/// Displays an OS desktop notification with `title` and `message` when the main window is inactive.
///
/// On Windows, requires `hwnd_raw` to attach a `Shell_NotifyIconW` balloon; on macOS and Linux,
/// delegates to `osascript` or `notify-send` respectively.
pub fn show_desktop_notification(hwnd_raw: Option<isize>, title: &str, message: &str) {
    #[cfg(windows)]
    {
        let Some(raw) = hwnd_raw else {
            return;
        };
        let hwnd = raw as win_ffi::HWND;
        let icon = load_app_icon();

        let mut data = win_ffi::NOTIFYICONDATAW {
            cb_size: size_of::<win_ffi::NOTIFYICONDATAW>() as u32,
            h_wnd: hwnd,
            u_id: 1,
            u_flags: win_ffi::NIF_ICON | win_ffi::NIF_TIP | win_ffi::NIF_INFO,
            u_callback_message: 0,
            h_icon: icon,
            sz_tip: [0; 128],
            dw_state: 0,
            dw_state_mask: 0,
            sz_info: [0; 256],
            u_timeout_or_version: 10_000,
            sz_info_title: [0; 64],
            dw_info_flags: if icon.is_null() {
                win_ffi::NIIF_INFO | win_ffi::NIIF_NOSOUND
            } else {
                win_ffi::NIIF_USER | win_ffi::NIIF_LARGE_ICON | win_ffi::NIIF_NOSOUND
            },
            guid_item: win_ffi::GUID {
                data1: 0,
                data2: 0,
                data3: 0,
                data4: [0; 8],
            },
            h_balloon_icon: icon,
        };

        copy_wide_fixed(&mut data.sz_tip, "Corevia");
        copy_wide_fixed(&mut data.sz_info_title, title);
        copy_wide_fixed(&mut data.sz_info, message);

        unsafe {
            if !TRAY_ICON_ADDED.swap(true, Ordering::SeqCst) {
                if win_ffi::Shell_NotifyIconW(win_ffi::NIM_ADD, &data) == 0 {
                    win_ffi::Shell_NotifyIconW(win_ffi::NIM_MODIFY, &data);
                }
            } else if win_ffi::Shell_NotifyIconW(win_ffi::NIM_MODIFY, &data) == 0 {
                win_ffi::Shell_NotifyIconW(win_ffi::NIM_ADD, &data);
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let _ = hwnd_raw;
        let script = format!(
            "display notification \"{}\" with title \"{}\"",
            escape_applescript(message),
            escape_applescript(title),
        );
        let _ = std::process::Command::new("osascript")
            .args(["-e", &script])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }

    #[cfg(target_os = "linux")]
    {
        let _ = hwnd_raw;
        let dbus_ok = std::process::Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest=org.freedesktop.Notifications",
                "--object-path=/org/freedesktop/Notifications",
                "--method=org.freedesktop.Notifications.Notify",
                "Corevia",
                "0",
                "dialog-information",
                title,
                message,
                "[]",
                "{}",
                "10000",
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok();
        if !dbus_ok {
            let _ = std::process::Command::new("notify-send")
                .args([
                    "--app-name=Corevia",
                    "--expire-time=10000",
                    "--icon=dialog-information",
                    "--",
                    title,
                    message,
                ])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
        }
    }

    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = (hwnd_raw, title, message);
    }
}

/// Removes the Windows notification-area tray icon added by `show_desktop_notification`, if any.
///
/// No-op on non-Windows platforms or when no tray icon was registered during the session.
pub fn cleanup_desktop_notification(hwnd_raw: Option<isize>) {
    #[cfg(windows)]
    {
        if !TRAY_ICON_ADDED.swap(false, Ordering::SeqCst) {
            return;
        }
        let Some(raw) = hwnd_raw else {
            return;
        };
        let data = win_ffi::NOTIFYICONDATAW {
            cb_size: size_of::<win_ffi::NOTIFYICONDATAW>() as u32,
            h_wnd: raw as win_ffi::HWND,
            u_id: 1,
            u_flags: 0,
            u_callback_message: 0,
            h_icon: std::ptr::null_mut(),
            sz_tip: [0; 128],
            dw_state: 0,
            dw_state_mask: 0,
            sz_info: [0; 256],
            u_timeout_or_version: 0,
            sz_info_title: [0; 64],
            dw_info_flags: 0,
            guid_item: win_ffi::GUID {
                data1: 0,
                data2: 0,
                data3: 0,
                data4: [0; 8],
            },
            h_balloon_icon: std::ptr::null_mut(),
        };
        unsafe {
            win_ffi::Shell_NotifyIconW(win_ffi::NIM_DELETE, &data);
        }
    }

    #[cfg(not(windows))]
    {
        let _ = hwnd_raw;
    }
}
