//! Headless core library for Playfolio (SRS §3.2, §7.6).
//!
//! Contains zero UI dependencies so storage, tracking, export, backup, and publishing
//! can be tested headlessly.

pub mod auto_tray;
pub mod backup;
pub mod covers;
pub mod dev_server;
pub mod error;
pub mod exporter;
pub mod imports;
pub mod migration_json;
pub mod migrations;
pub mod models;
pub mod paths;
pub mod process;
pub mod publisher;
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
pub use backup::{
    CreateBackupOptions, RestoreSummary, create_encrypted_backup, restore_encrypted_backup,
};
pub use covers::{
    COVER_WORKER_COUNT, CancelToken, CoverWorkerPool, DEFAULT_THUMBNAIL_MAX_SIDE,
    cleanup_game_media_files, ensure_thumbnail_cached, fetch_cover_for_game, import_manual_cover,
    load_thumbnail_bytes_if_available, resolve_media_path,
};
pub use dev_server::DevServerHandle;
pub use error::{CoreError, Result};
pub use exporter::{
    ExportSummary, export_static_site, looks_like_phone_telegram_link, normalize_telegram_username,
};
pub use imports::{
    ImportRowError, ParsedImportBatch, manual_hours_minutes_to_seconds, parse_csv_import,
    parse_json_import, parse_steam_json_import, parse_steam_localconfig_vdf,
};
pub use migration_json::{
    MigrationBundle, MigrationImportStats, build_migration_bundle, export_migration_json,
    import_migration_json,
};
pub use models::{
    AppSettings, CoverSource, Game, GameSummary, GameUpdate, ImportSource, NewGame, Profile,
    RemovedGameAssets, Session, ThemeMode, new_guid,
};
pub use paths::RuntimePaths;
pub use process::{
    MonotonicClock, ProcessEnumerator, ProcessInfo, ProcessKey, extract_exe_name,
    normalize_exe_path,
};
pub use publisher::{
    CloudflareAccount, PublishResult, PublishStatus, SLUG_TAKEN_MESSAGE, list_cloudflare_accounts,
    publish_to_cloudflare_pages,
};
pub use secrets::{KeyringSecretStore, MemorySecretStore, SecretKey, SecretStore, SecretValue};
pub use store::NewImportedSession;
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
