//! Platform-independent process and monotonic clock abstractions for playtime tracking.

use std::path::Path;

/// Snapshot of a single OS process returned by the 1 s process-table poll (`FR-T01`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    /// OS process ID.
    pub pid: u32,
    /// Parent process ID.
    pub parent_pid: u32,
    /// Process creation timestamp (100-ns intervals since 1601-01-01 on Windows), used with
    /// `pid` to form a unique `(pid, creation_time)` key immune to PID recycling (`FR-T03`).
    pub creation_time: u64,
    /// Normalized full executable path when accessible to a standard user (`FR-T01`).
    /// `None` when elevated / access denied (`FR-T09` degraded admin mode).
    pub exe_path: Option<String>,
    /// Executable filename (`szExeFile`, e.g. `"game.exe"`), always available from snapshot.
    pub exe_name: String,
}

/// Unique process key immune to Windows PID recycling (`FR-T03`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProcessKey {
    pub pid: u32,
    pub creation_time: u64,
}

impl ProcessInfo {
    /// Returns the `(pid, creation_time)` identity key for this process.
    #[must_use]
    pub const fn key(&self) -> ProcessKey {
        ProcessKey {
            pid: self.pid,
            creation_time: self.creation_time,
        }
    }
}

/// Abstraction over OS process enumeration so tracking logic is 100% testable headlessly.
pub trait ProcessEnumerator: Send {
    /// Returns a snapshot of currently running processes.
    fn snapshot(&mut self) -> crate::error::Result<Vec<ProcessInfo>>;
}

/// Abstraction over the monotonic millisecond clock (`GetTickCount64` on Windows).
pub trait MonotonicClock: Send {
    /// Returns monotonic milliseconds since boot.
    fn now_ms(&self) -> u64;
}

/// Normalizes a Windows or POSIX executable path for case-insensitive full-path matching (`FR-T03`).
#[must_use]
pub fn normalize_exe_path(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    let without_verbatim = trimmed
        .strip_prefix(r"\\?\")
        .or_else(|| trimmed.strip_prefix("//?/"))
        .unwrap_or(trimmed);
    without_verbatim.replace('/', "\\").to_ascii_lowercase()
}

/// Extracts the lowercased executable filename from a path (`FR-T09` degraded matching).
#[must_use]
pub fn extract_exe_name(path_or_name: &str) -> String {
    let normalized = normalize_exe_path(path_or_name);
    normalized
        .rsplit('\\')
        .next()
        .or_else(|| Path::new(&normalized).file_name().and_then(|s| s.to_str()))
        .unwrap_or(&normalized)
        .to_owned()
}
