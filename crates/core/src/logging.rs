use std::backtrace::Backtrace;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
const MAX_ROTATED_FILES: usize = 5;
const MAX_CRASH_REPORTS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Level {
    Off = 0,
    Error = 1,
    Warn = 2,
    Info = 3,
    Debug = 4,
    Trace = 5,
}

impl Level {
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "off" | "none" => Some(Self::Off),
            "error" | "err" => Some(Self::Error),
            "warn" | "warning" => Some(Self::Warn),
            "info" => Some(Self::Info),
            "debug" | "dbg" => Some(Self::Debug),
            "trace" => Some(Self::Trace),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "OFF  ",
            Self::Error => "ERROR",
            Self::Warn => "WARN ",
            Self::Info => "INFO ",
            Self::Debug => "DEBUG",
            Self::Trace => "TRACE",
        }
    }

    #[cfg(debug_assertions)]
    const fn ansi_color(self) -> &'static str {
        match self {
            Self::Off => "",
            Self::Error => "\x1b[31;1m",
            Self::Warn => "\x1b[33;1m",
            Self::Info => "\x1b[36m",
            Self::Debug => "\x1b[34m",
            Self::Trace => "\x1b[90m",
        }
    }

    const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Off,
            1 => Self::Error,
            2 => Self::Warn,
            3 => Self::Info,
            4 => Self::Debug,
            _ => Self::Trace,
        }
    }
}

#[cfg(debug_assertions)]
static MAX_LEVEL: AtomicU8 = AtomicU8::new(Level::Debug as u8);
#[cfg(not(debug_assertions))]
static MAX_LEVEL: AtomicU8 = AtomicU8::new(Level::Info as u8);

struct FileSink {
    path: PathBuf,
    writer: BufWriter<File>,
    written_bytes: u64,
}

impl FileSink {
    fn open(path: PathBuf) -> Option<Self> {
        let written_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .ok()?;
        Some(Self {
            path,
            writer: BufWriter::with_capacity(16 * 1024, file),
            written_bytes,
        })
    }

    fn rotate_if_needed(&mut self) {
        if self.written_bytes < MAX_LOG_BYTES {
            return;
        }
        let _ = self.writer.flush();

        rotate_log_files(&self.path, MAX_ROTATED_FILES);

        if let Ok(file) = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&self.path)
        {
            self.writer = BufWriter::with_capacity(16 * 1024, file);
            self.written_bytes = 0;
        }
    }

    fn write_entry(&mut self, line: &str, force_flush: bool) {
        self.rotate_if_needed();
        if writeln!(self.writer, "{line}").is_ok() {
            self.written_bytes = self.written_bytes.saturating_add(line.len() as u64 + 1);
            if force_flush {
                let _ = self.writer.flush();
            }
        }
    }

    fn flush(&mut self) {
        let _ = self.writer.flush();
    }
}

static SINK: OnceLock<Mutex<Option<FileSink>>> = OnceLock::new();

fn sink() -> &'static Mutex<Option<FileSink>> {
    SINK.get_or_init(|| Mutex::new(None))
}

fn rotate_log_files(base_path: &Path, max_backups: usize) {
    if max_backups == 0 {
        let _ = fs::remove_file(base_path);
        return;
    }

    let backup_path = |idx: usize| -> PathBuf {
        let mut os = base_path.as_os_str().to_os_string();
        os.push(format!(".{idx}"));
        PathBuf::from(os)
    };

    let _ = fs::remove_file(backup_path(max_backups));
    for idx in (1..max_backups).rev() {
        let src = backup_path(idx);
        if src.exists() {
            let _ = fs::rename(src, backup_path(idx + 1));
        }
    }
    if base_path.exists() {
        let _ = fs::rename(base_path, backup_path(1));
    }
}

fn prune_old_crash_reports(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut crashes: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("crash-") && n.ends_with(".log"))
        })
        .collect();

    if crashes.len() <= MAX_CRASH_REPORTS {
        return;
    }
    crashes.sort();
    let remove_count = crashes.len() - MAX_CRASH_REPORTS;
    for path in crashes.into_iter().take(remove_count) {
        let _ = fs::remove_file(path);
    }
}

pub fn logs_dir() -> Option<PathBuf> {
    let dir = crate::settings::app_data_dir()?.join("logs");
    fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

pub fn level() -> Level {
    Level::from_u8(MAX_LEVEL.load(Ordering::Relaxed))
}

pub fn set_level(new_level: Level) {
    MAX_LEVEL.store(new_level as u8, Ordering::Relaxed);
}

#[inline]
pub fn is_enabled(lvl: Level) -> bool {
    lvl != Level::Off && (lvl as u8) <= MAX_LEVEL.load(Ordering::Relaxed)
}

fn timestamp_local() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs() as i64;
    let millis = now.subsec_millis();
    match chrono::DateTime::from_timestamp(secs, 0).map(|u| u.with_timezone(&chrono::Local)) {
        Some(local) => format!("{}.{:03}", local.format("%Y-%m-%d %H:%M:%S"), millis),
        None => format!("unix:{secs}.{millis:03}"),
    }
}

#[cfg(all(windows, debug_assertions))]
fn enable_windows_ansi() {
    const STD_ERROR_HANDLE: u32 = 0xFFFF_FFF4;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(n_std_handle: u32) -> *mut std::ffi::c_void;
        fn GetConsoleMode(h_console_handle: *mut std::ffi::c_void, lp_mode: *mut u32) -> i32;
        fn SetConsoleMode(h_console_handle: *mut std::ffi::c_void, dw_mode: u32) -> i32;
    }

    unsafe {
        let handle = GetStdHandle(STD_ERROR_HANDLE);
        if handle.is_null() {
            return;
        }
        let mut mode: u32 = 0;
        if GetConsoleMode(handle, &mut mode) != 0 {
            let _ = SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
        }
    }
}

fn emit(lvl: Level, target: &str, message: &str) {
    if !is_enabled(lvl) {
        return;
    }

    let ts = timestamp_local();
    let thread = std::thread::current();
    let thread_name = thread.name().unwrap_or("worker");

    #[cfg(debug_assertions)]
    {
        let color = lvl.ansi_color();
        eprintln!(
            "\x1b[90m{ts}\x1b[0m {color}[{}]\x1b[0m \x1b[90m[{thread_name}]\x1b[0m \x1b[1m{target}\x1b[0m: {message}",
            lvl.as_str()
        );
    }

    let plain = format!("{ts} [{}] [{thread_name}] [{target}] {message}", lvl.as_str());
    let force_flush = lvl <= Level::Warn || cfg!(debug_assertions);
    if let Ok(mut guard) = sink().lock()
        && let Some(file_sink) = guard.as_mut()
    {
        file_sink.write_entry(&plain, force_flush);
    }
}

fn emit_raw(tag: &str, target: &str, message: &str) {
    let ts = timestamp_local();
    let thread = std::thread::current();
    let thread_name = thread.name().unwrap_or("worker");

    #[cfg(debug_assertions)]
    eprintln!("\x1b[90m{ts}\x1b[0m \x1b[31;1m[{tag}]\x1b[0m [{thread_name}] {target}: {message}");

    let plain = format!("{ts} [{tag}] [{thread_name}] [{target}] {message}");
    if let Ok(mut guard) = sink().lock()
        && let Some(file_sink) = guard.as_mut()
    {
        file_sink.write_entry(&plain, true);
    }
}

pub fn init(app_version: &str) {
    #[cfg(all(windows, debug_assertions))]
    enable_windows_ansi();

    if let Ok(env_val) = std::env::var("COREVIA_LOG")
        && let Some(parsed) = Level::from_str(&env_val)
    {
        set_level(parsed);
    }

    if let Some(dir) = logs_dir() {
        prune_old_crash_reports(&dir);
        let log_file = dir.join("corevia.log");
        if let Some(file_sink) = FileSink::open(log_file)
            && let Ok(mut guard) = sink().lock()
        {
            *guard = Some(file_sink);
        }
    }

    let version_owned = app_version.to_string();
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let thread_name = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_string();
        let location = panic_info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let payload = if let Some(s) = panic_info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = panic_info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        let bt = Backtrace::force_capture();
        let mode = if cfg!(debug_assertions) { "dev" } else { "release" };

        let report = format!(
            "=== COREVIA CRASH REPORT ===\n\
             Time: {}\n\
             Version: v{} ({})\n\
             OS: {} ({})\n\
             Thread: {}\n\
             Location: {}\n\
             Message: {}\n\n\
             Backtrace:\n{}\n",
            timestamp_local(),
            version_owned,
            mode,
            std::env::consts::OS,
            std::env::consts::ARCH,
            thread_name,
            location,
            payload,
            bt
        );

        emit_raw("PANIC", "panic", &format!("{location}: {payload}"));

        if let Some(d) = logs_dir() {
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
            let crash_path = d.join(format!("crash-{stamp}.log"));
            let _ = fs::write(crash_path, report);
        }

        prev_hook(panic_info);
    }));

    let mode = if cfg!(debug_assertions) { "dev" } else { "release" };
    info(
        "app",
        &format!(
            "Corevia v{app_version} ({mode}) started on {} ({}) [log_level={}]",
            std::env::consts::OS,
            std::env::consts::ARCH,
            level().as_str().trim(),
        ),
    );
}

pub fn flush() {
    if let Ok(mut guard) = sink().lock()
        && let Some(file_sink) = guard.as_mut()
    {
        file_sink.flush();
    }
}

pub fn trace(target: &str, message: &str) {
    emit(Level::Trace, target, message);
}

pub fn debug(target: &str, message: &str) {
    emit(Level::Debug, target, message);
}

pub fn info(target: &str, message: &str) {
    emit(Level::Info, target, message);
}

pub fn warn(target: &str, message: &str) {
    emit(Level::Warn, target, message);
}

pub fn error(target: &str, message: &str) {
    emit(Level::Error, target, message);
}

#[macro_export]
macro_rules! log_trace {
    ($target:expr, $($arg:tt)+) => {
        if $crate::logging::is_enabled($crate::logging::Level::Trace) {
            $crate::logging::trace($target, &format!($($arg)+));
        }
    };
}

#[macro_export]
macro_rules! log_debug {
    ($target:expr, $($arg:tt)+) => {
        if $crate::logging::is_enabled($crate::logging::Level::Debug) {
            $crate::logging::debug($target, &format!($($arg)+));
        }
    };
}

#[macro_export]
macro_rules! log_info {
    ($target:expr, $($arg:tt)+) => {
        if $crate::logging::is_enabled($crate::logging::Level::Info) {
            $crate::logging::info($target, &format!($($arg)+));
        }
    };
}

#[macro_export]
macro_rules! log_warn {
    ($target:expr, $($arg:tt)+) => {
        if $crate::logging::is_enabled($crate::logging::Level::Warn) {
            $crate::logging::warn($target, &format!($($arg)+));
        }
    };
}

#[macro_export]
macro_rules! log_error {
    ($target:expr, $($arg:tt)+) => {
        if $crate::logging::is_enabled($crate::logging::Level::Error) {
            $crate::logging::error($target, &format!($($arg)+));
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_log_levels() {
        assert_eq!(Level::from_str("off"), Some(Level::Off));
        assert_eq!(Level::from_str("ERROR"), Some(Level::Error));
        assert_eq!(Level::from_str("warn"), Some(Level::Warn));
        assert_eq!(Level::from_str("info"), Some(Level::Info));
        assert_eq!(Level::from_str("debug"), Some(Level::Debug));
        assert_eq!(Level::from_str("trace"), Some(Level::Trace));
        assert_eq!(Level::from_str("nope"), None);
    }

    #[test]
    fn rotates_log_files_in_order() {
        let dir = std::env::temp_dir().join(format!(
            "corevia-log-rot-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let base = dir.join("corevia.log");

        fs::write(&base, "first").unwrap();
        rotate_log_files(&base, 2);
        assert!(!base.exists());
        assert_eq!(fs::read_to_string(dir.join("corevia.log.1")).unwrap(), "first");

        fs::write(&base, "second").unwrap();
        rotate_log_files(&base, 2);
        assert_eq!(fs::read_to_string(dir.join("corevia.log.1")).unwrap(), "second");
        assert_eq!(fs::read_to_string(dir.join("corevia.log.2")).unwrap(), "first");

        let _ = fs::remove_dir_all(&dir);
    }
}
