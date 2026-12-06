//! Headless core library for Playfolio (SRS §3.2, §7.6).
//!
//! Contains zero UI dependencies so storage, tracking, export, backup, and publishing
//! can be tested headlessly.

pub mod auto_tray;
pub mod error;
pub mod migrations;
pub mod models;
pub mod paths;
pub mod process;
pub mod secrets;
pub mod store;
pub mod tracker;
pub mod tracking_engine;
#[cfg(target_os = "windows")]
pub mod win32;
pub mod writer;

pub use auto_tray::{
    AutoTrayAction, AutoTrayStateMachine, DEFAULT_FOREGROUND_GRACE_MS, ForegroundSample,
};
pub use error::{CoreError, Result};
pub use models::{
    AppSettings, CoverSource, Game, GameSummary, GameUpdate, ImportSource, NewGame, Profile,
    RemovedGameAssets, Session, ThemeMode, new_guid,
};
pub use paths::RuntimePaths;
pub use process::{
    MonotonicClock, ProcessEnumerator, ProcessInfo, ProcessKey, extract_exe_name,
    normalize_exe_path,
};
pub use secrets::{KeyringSecretStore, MemorySecretStore, SecretKey, SecretStore, SecretValue};
pub use tracker::{
    DEFAULT_POLL_CADENCE, TrackerEvent, TrackerHandle, TrackerNotification, TrackerStepHost,
    spawn_tracker_thread,
};
pub use tracking_engine::{
    ActiveSession, DEFAULT_HEARTBEAT_INTERVAL_MS, SessionEvent, TrackingEngine,
    finalize_unclosed_sessions, is_ignored_process,
};
pub use writer::{
    DEFAULT_WRITE_QUEUE_CAPACITY, WriteCommand, WriteHandle, WriteReceiver, spawn_writer_thread,
    write_channel,
};
