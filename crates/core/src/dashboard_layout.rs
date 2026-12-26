//! Native OS-backed persistence for the draggable Dashboard widget layout.
//!
//! Stores the compact widget order without JSON:
//! - **Windows**: Win32 Registry `REG_BINARY` value `DashboardLayout` under
//!   `HKCU\Software\Corevia` via `advapi32.dll`.
//! - **macOS**: Native `UserDefaults` (`dev.skirazavr.corevia`, key `DashboardLayout`).
//! - **Linux / other**: Compact binary file (`~/.local/share/corevia/dashboard.bin`).

/// Stable identifier for a reorderable Dashboard widget card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum DashboardWidget {
    /// Sales pipeline stage distribution card.
    Pipeline = 1,
    /// Workspace task health & online team card.
    Health = 2,
    /// Active / overdue tasks brief card.
    Tasks = 3,
    /// Open deals brief card.
    Deals = 4,
    /// Unpaid / overdue invoices payment control card.
    Payments = 5,
    /// Recent notifications brief card.
    Notifications = 6,
}

impl DashboardWidget {
    /// Default visual order of all dashboard widgets.
    pub const DEFAULT_ORDER: [Self; 6] = [
        Self::Pipeline,
        Self::Health,
        Self::Tasks,
        Self::Deals,
        Self::Payments,
        Self::Notifications,
    ];

    /// Converts a compact binary tag back into a `DashboardWidget`.
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            1 => Some(Self::Pipeline),
            2 => Some(Self::Health),
            3 => Some(Self::Tasks),
            4 => Some(Self::Deals),
            5 => Some(Self::Payments),
            6 => Some(Self::Notifications),
            _ => None,
        }
    }

    /// Returns a zero-based array index (`0..6`) for fixed-size animation buffers.
    pub const fn index(self) -> usize {
        (self as u8 - 1) as usize
    }
}

/// Binary header magic (`CRVL` = Corevia Layout v1).
const MAGIC: [u8; 4] = *b"CRVL";
const FORMAT_VERSION: u8 = 1;

/// Encodes a widget order into a compact binary payload (`MAGIC + version + widget bytes`).
pub fn encode_layout(order: &[DashboardWidget]) -> Vec<u8> {
    let normalized = normalize_order(order);
    let mut out = Vec::with_capacity(5 + normalized.len());
    out.extend_from_slice(&MAGIC);
    out.push(FORMAT_VERSION);
    for w in normalized {
        out.push(w as u8);
    }
    out
}

/// Decodes a binary payload into a normalized, complete widget order.
///
/// Falls back to `DashboardWidget::DEFAULT_ORDER` if the header is invalid or corrupted.
pub fn decode_layout(bytes: &[u8]) -> Vec<DashboardWidget> {
    if bytes.len() < 6 || bytes[0..4] != MAGIC || bytes[4] != FORMAT_VERSION {
        return DashboardWidget::DEFAULT_ORDER.to_vec();
    }
    let parsed: Vec<DashboardWidget> = bytes[5..]
        .iter()
        .copied()
        .filter_map(DashboardWidget::from_byte)
        .collect();
    normalize_order(&parsed)
}

/// Deduplicates `order` and appends any missing widgets in default order so all 6 are present.
pub fn normalize_order(order: &[DashboardWidget]) -> Vec<DashboardWidget> {
    let mut result = Vec::with_capacity(DashboardWidget::DEFAULT_ORDER.len());
    for &w in order {
        if !result.contains(&w) {
            result.push(w);
        }
    }
    for w in DashboardWidget::DEFAULT_ORDER {
        if !result.contains(&w) {
            result.push(w);
        }
    }
    result
}

/// Moves `dragged` to the position currently occupied by `target`.
///
/// Returns `true` if the order actually changed.
pub fn reorder_widgets(
    order: &mut Vec<DashboardWidget>,
    dragged: DashboardWidget,
    target: DashboardWidget,
) -> bool {
    if dragged == target {
        return false;
    }
    let Some(from) = order.iter().position(|w| *w == dragged) else {
        return false;
    };
    let Some(to) = order.iter().position(|w| *w == target) else {
        return false;
    };
    if from == to {
        return false;
    }
    let item = order.remove(from);
    order.insert(to, item);
    true
}

/// Loads the user's dashboard widget order from native OS storage.
pub fn load_dashboard_layout() -> Vec<DashboardWidget> {
    match load_raw_bytes() {
        Some(bytes) => decode_layout(&bytes),
        None => DashboardWidget::DEFAULT_ORDER.to_vec(),
    }
}

/// Persists the user's dashboard widget order to native OS storage.
pub fn save_dashboard_layout(order: &[DashboardWidget]) {
    let bytes = encode_layout(order);
    save_raw_bytes(&bytes);
}

#[cfg(target_os = "windows")]
fn load_raw_bytes() -> Option<Vec<u8>> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    const HKEY_CURRENT_USER: isize = -2147483647; // 0x80000001
    const RRF_RT_REG_BINARY: u32 = 0x0000_0008;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut u8,
            pcb_data: *mut u32,
        ) -> i32;
    }

    let subkey: Vec<u16> = OsStr::new("Software\\Corevia")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let value_name: Vec<u16> = OsStr::new("DashboardLayout")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut buf = [0u8; 64];
    let mut size: u32 = buf.len() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value_name.as_ptr(),
            RRF_RT_REG_BINARY,
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            &mut size,
        )
    };
    if status == 0 && (size as usize) <= buf.len() {
        Some(buf[..size as usize].to_vec())
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
fn save_raw_bytes(bytes: &[u8]) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    const HKEY_CURRENT_USER: isize = -2147483647; // 0x80000001
    const KEY_SET_VALUE: u32 = 0x0002;
    const REG_BINARY: u32 = 3;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegCreateKeyExW(
            hkey: isize,
            lp_sub_key: *const u16,
            reserved: u32,
            lp_class: *const u16,
            dw_options: u32,
            sam_desired: u32,
            lp_security_attributes: *const std::ffi::c_void,
            phk_result: *mut isize,
            lpdw_disposition: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            hkey: isize,
            lp_value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            lp_data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegCloseKey(hkey: isize) -> i32;
    }

    let subkey: Vec<u16> = OsStr::new("Software\\Corevia")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let value_name: Vec<u16> = OsStr::new("DashboardLayout")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut hkey: isize = 0;
    let created = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        )
    };
    if created == 0 && hkey != 0 {
        unsafe {
            let _ = RegSetValueExW(
                hkey,
                value_name.as_ptr(),
                0,
                REG_BINARY,
                bytes.as_ptr(),
                bytes.len() as u32,
            );
            let _ = RegCloseKey(hkey);
        }
    }
}

#[cfg(target_os = "macos")]
fn load_raw_bytes() -> Option<Vec<u8>> {
    let out = std::process::Command::new("/usr/bin/defaults")
        .args(["read", "dev.skirazavr.corevia", "DashboardLayout"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let hex_str: String = String::from_utf8_lossy(&out.stdout)
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    if hex_str.len() % 2 != 0 {
        return None;
    }
    (0..hex_str.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex_str[i..i + 2], 16).ok())
        .collect()
}

#[cfg(target_os = "macos")]
fn save_raw_bytes(bytes: &[u8]) {
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let _ = std::process::Command::new("/usr/bin/defaults")
        .args(["write", "dev.skirazavr.corevia", "DashboardLayout", "-data", &hex])
        .status();
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn linux_layout_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share"))
        })?;
    Some(base.join("corevia").join("dashboard.bin"))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn load_raw_bytes() -> Option<Vec<u8>> {
    let path = linux_layout_path()?;
    std::fs::read(path).ok()
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn save_raw_bytes(bytes: &[u8]) {
    if let Some(path) = linux_layout_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_layout_roundtrip() {
        let custom = vec![
            DashboardWidget::Deals,
            DashboardWidget::Tasks,
            DashboardWidget::Pipeline,
            DashboardWidget::Notifications,
            DashboardWidget::Health,
            DashboardWidget::Payments,
        ];
        let raw = encode_layout(&custom);
        assert_eq!(&raw[0..4], b"CRVL");
        assert_eq!(decode_layout(&raw), custom);
    }

    #[test]
    fn deduplicates_and_fills_missing_widgets() {
        let partial = vec![DashboardWidget::Tasks, DashboardWidget::Tasks];
        let norm = normalize_order(&partial);
        assert_eq!(norm.len(), 6);
        assert_eq!(norm[0], DashboardWidget::Tasks);
    }

    #[test]
    fn reorders_widgets_in_place() {
        let mut order = DashboardWidget::DEFAULT_ORDER.to_vec();
        assert!(reorder_widgets(
            &mut order,
            DashboardWidget::Notifications,
            DashboardWidget::Pipeline
        ));
        assert_eq!(order[0], DashboardWidget::Notifications);
        assert_eq!(order[1], DashboardWidget::Pipeline);
    }
}
