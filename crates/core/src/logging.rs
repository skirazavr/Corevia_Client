//! Structured application logger, rotating file sink, and panic crash-report hook.
//!
//! Provides leveled logging (`Level::Off` .. `Level::Trace`) with:
//! - ANSI-colored stderr output in debug (`dev`) builds (enabling Windows VT processing when
//!   available),
//! - A thread-safe `16 KiB` buffered file writer (`corevia.log`) with automatic `5 MiB` log
//!   rotation keeping up to `MAX_ROTATED_FILES` backups (`corevia.log.1` .. `.5`),
//! - Runtime log-level override via the `COREVIA_LOG` environment variable (`Debug` default in dev,
//!   `Info` default in release), and
//! - A panic hook that writes detailed `crash-YYYYMMDD-HHMMSS.log` backtrace files while pruning
//!   older reports beyond `MAX_CRASH_REPORTS`.
//!
//! Callers should use the `log_trace!`, `log_debug!`, `log_info!`, `log_warn!`, and `log_error!`
//! macros and never pass passwords, cookies, CSRF tokens, or API secrets into log messages.

use std::backtrace::Backtrace;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Maximum size in bytes (`5 MiB`) of `corevia.log` before rotation occurs.
const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
/// Maximum number of rotated log backup files (`corevia.log.1` .. `.5`) retained on disk.
const MAX_ROTATED_FILES: usize = 5;
/// Maximum number of `crash-*.log` files retained in the logs directory.
const MAX_CRASH_REPORTS: usize = 10;

/// Logging verbosity threshold ordered from least (`Off`) to most (`Trace`) verbose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Level {
    /// Disables all log output.
    Off = 0,
    /// Critical failures requiring attention.
    Error = 1,
    /// Recoverable issues or unexpected states.
    Warn = 2,
    /// High-level lifecycle events.
    Info = 3,
    /// Developer diagnostic details (default in debug builds).
    Debug = 4,
    /// High-volume trace diagnostics.
    Trace = 5,
}

impl Level {
    /// Parses a log level string (`off`, `error`, `warn`, `info`, `debug`, `trace`) case-insensitively.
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

    /// Returns the fixed-width 5-character uppercase tag used in formatted log lines.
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

    /// Returns the ANSI SGR color escape sequence for stderr output in debug builds.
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

    /// Converts a raw atomic byte back into a `Level`, clamping unknown values to `Level::Trace`.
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

/// Active global log verbosity threshold (defaults to `Debug` in dev, `Info` in release).
#[cfg(debug_assertions)]
static MAX_LEVEL: AtomicU8 = AtomicU8::new(Level::Debug as u8);
/// Active global log verbosity threshold (defaults to `Debug` in dev, `Info` in release).
#[cfg(not(debug_assertions))]
static MAX_LEVEL: AtomicU8 = AtomicU8::new(Level::Info as u8);

/// Buffered append-only log file writer with size-based rotation tracking.
struct FileSink {
    path: PathBuf,
    writer: BufWriter<File>,
    written_bytes: u64,
}

impl FileSink {
    /// Opens or creates `path` in append mode and initializes `written_bytes` from existing file size.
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

    /// Flushes, shifts backup files, and reopens a fresh truncated log file once `MAX_LOG_BYTES` is reached.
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

    /// Writes a single formatted log line, rotating beforehand if needed and optionally flushing immediately.
    fn write_entry(&mut self, line: &str, force_flush: bool) {
        self.rotate_if_needed();
        if writeln!(self.writer, "{line}").is_ok() {
            self.written_bytes = self.written_bytes.saturating_add(line.len() as u64 + 1);
            if force_flush {
                let _ = self.writer.flush();
            }
        }
    }

    /// Flushes any buffered log bytes to the underlying file descriptor.
    fn flush(&mut self) {
        let _ = self.writer.flush();
    }
}

/// Global mutex-guarded file sink initialized by `init`.
static SINK: OnceLock<Mutex<Option<FileSink>>> = OnceLock::new();

/// Returns the lazily initialized global log file sink mutex.
fn sink() -> &'static Mutex<Option<FileSink>> {
    SINK.get_or_init(|| Mutex::new(None))
}

/// Rotates `base_path` through `.1`..`.max_backups`, deleting the oldest backup if present.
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

/// Removes the oldest `crash-*.log` files in `dir` whenever more than `MAX_CRASH_REPORTS` exist.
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

/// Resolves and ensures the existence of the `logs/` directory under the application data dir.
pub fn logs_dir() -> Option<PathBuf> {
    let dir = crate::settings::app_data_dir()?.join("logs");
    fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// Returns the currently active maximum log `Level`.
pub fn level() -> Level {
    Level::from_u8(MAX_LEVEL.load(Ordering::Relaxed))
}

/// Updates the global maximum log `Level` atomically.
pub fn set_level(new_level: Level) {
    MAX_LEVEL.store(new_level as u8, Ordering::Relaxed);
}

/// Returns `true` if `lvl` is not `Level::Off` and is at or below the current active threshold.
#[inline]
pub fn is_enabled(lvl: Level) -> bool {
    lvl != Level::Off && (lvl as u8) <= MAX_LEVEL.load(Ordering::Relaxed)
}

/// Formats the current local wall-clock time as `YYYY-MM-DD HH:MM:SS.mmm`.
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

/// Enables `ENABLE_VIRTUAL_TERMINAL_PROCESSING` on Windows stderr so ANSI color codes render cleanly.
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

/// Formats and writes a log record to stderr (in debug builds) and the rotating file sink.
///
/// Forces an immediate file flush for warnings/errors and in all debug builds.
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

/// Unconditionally emits and flushes a tagged record (used by the panic hook even if `Off`).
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

/// Initializes logging, applies `COREVIA_LOG`, opens `corevia.log`, prunes stale crash reports,
/// and installs the global panic crash-report hook.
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

/// Flushes buffered log entries in `corevia.log` to disk.
pub fn flush() {
    if let Ok(mut guard) = sink().lock()
        && let Some(file_sink) = guard.as_mut()
    {
        file_sink.flush();
    }
}

/// Logs a pre-formatted `Level::Trace` message for `target`.
pub fn trace(target: &str, message: &str) {
    emit(Level::Trace, target, message);
}

/// Logs a pre-formatted `Level::Debug` message for `target`.
pub fn debug(target: &str, message: &str) {
    emit(Level::Debug, target, message);
}

/// Logs a pre-formatted `Level::Info` message for `target`.
pub fn info(target: &str, message: &str) {
    emit(Level::Info, target, message);
}

/// Logs a pre-formatted `Level::Warn` message for `target`.
pub fn warn(target: &str, message: &str) {
    emit(Level::Warn, target, message);
}

/// Logs a pre-formatted `Level::Error` message for `target`.
pub fn error(target: &str, message: &str) {
    emit(Level::Error, target, message);
}

/// Lazily formats and emits a `TRACE` log entry when `Level::Trace` is enabled.
#[macro_export]
macro_rules! log_trace {
    ($target:expr, $($arg:tt)+) => {
        if $crate::logging::is_enabled($crate::logging::Level::Trace) {
            $crate::logging::trace($target, &format!($($arg)+));
        }
    };
}

/// Lazily formats and emits a `DEBUG` log entry when `Level::Debug` is enabled.
#[macro_export]
macro_rules! log_debug {
    ($target:expr, $($arg:tt)+) => {
        if $crate::logging::is_enabled($crate::logging::Level::Debug) {
            $crate::logging::debug($target, &format!($($arg)+));
        }
    };
}

/// Lazily formats and emits an `INFO` log entry when `Level::Info` is enabled.
#[macro_export]
macro_rules! log_info {
    ($target:expr, $($arg:tt)+) => {
        if $crate::logging::is_enabled($crate::logging::Level::Info) {
            $crate::logging::info($target, &format!($($arg)+));
        }
    };
}

/// Lazily formats and emits a `WARN` log entry when `Level::Warn` is enabled.
#[macro_export]
macro_rules! log_warn {
    ($target:expr, $($arg:tt)+) => {
        if $crate::logging::is_enabled($crate::logging::Level::Warn) {
            $crate::logging::warn($target, &format!($($arg)+));
        }
    };
}

/// Lazily formats and emits an `ERROR` log entry when `Level::Error` is enabled.
#[macro_export]
macro_rules! log_error {
    ($target:expr, $($arg:tt)+) => {
        if $crate::logging::is_enabled($crate::logging::Level::Error) {
            $crate::logging::error($target, &format!($($arg)+));
        }
    };
}

/// Redacts sensitive tokens, cookies, passwords, and API keys from diagnostic text.
pub fn redact_secrets(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for line in input.lines() {
        let lower = line.to_ascii_lowercase();
        let sensitive = lower.contains("authorization:")
            || lower.contains("bearer ")
            || lower.contains("cookie:")
            || lower.contains("x-csrf-token")
            || lower.contains("api_key")
            || lower.contains("apikey")
            || lower.contains("password=")
            || lower.contains("\"password\"")
            || lower.contains("sk-");
        if sensitive {
            // Preserve timestamp/level prefix up to first ": " if present
            if let Some(idx) = line.find(": ") {
                out.push_str(&line[..idx + 2]);
            }
            out.push_str("[REDACTED]\n");
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Exports a safe, secret-redacted diagnostic bundle (`diagnostic-YYYYMMDD-HHMMSS.txt`)
/// into the active logs directory containing runtime metadata and the last 400 log lines.
pub fn export_diagnostic_report(app_version: &str) -> std::io::Result<PathBuf> {
    flush();

    let dir = logs_dir().unwrap_or_else(std::env::temp_dir);
    fs::create_dir_all(&dir)?;

    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let report_path = dir.join(format!("diagnostic-{ts}.txt"));
    let log_tail = fs::read_to_string(dir.join("corevia.log"))
        .map(|raw| {
            let lines: Vec<&str> = raw.lines().collect();
            let start = lines.len().saturating_sub(400);
            redact_secrets(&lines[start..].join("\n"))
        })
        .unwrap_or_else(|_| "(no corevia.log available)\n".to_string());

    let content = format!(
        "=== Corevia Client Diagnostic Report ===\n\
         Version: {app_version}\n\
         OS: {} ({})\n\
         Season: {}\n\
         Generated (UTC): {ts}\n\
         \n--- Recent Logs (Redacted) ---\n\
         {log_tail}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        crate::season::active_season().as_str(),
    );

    fs::write(&report_path, content)?;
    Ok(report_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_tokens_and_passwords_in_diagnostics() {
        let sample = "2026-12-23 [INFO] [app] started\n\
                      2026-12-23 [DEBUG] [api] Authorization: Bearer eyJhbGciOi...\n\
                      2026-12-23 [DEBUG] [api] Cookie: JSESSIONID=abc123\n\
                      2026-12-23 [INFO] [app] healthy\n";
        let scrubbed = redact_secrets(sample);
        assert!(scrubbed.contains("started"));
        assert!(scrubbed.contains("healthy"));
        assert!(!scrubbed.contains("eyJhbGciOi"));
        assert!(!scrubbed.contains("JSESSIONID"));
        assert!(scrubbed.contains("[REDACTED]"));
    }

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
