//! Headless core library for Playfolio (SRS §3.2, §7.6).
//!
//! Contains zero UI dependencies so storage, tracking, export, backup, and publishing
//! can be tested headlessly.

pub mod error;
pub mod migrations;
pub mod models;
pub mod paths;
pub mod secrets;
pub mod store;
pub mod writer;

pub use error::{CoreError, Result};
pub use models::{
    AppSettings, CoverSource, Game, GameSummary, GameUpdate, ImportSource, NewGame, Profile,
    RemovedGameAssets, Session, ThemeMode, new_guid,
};
pub use paths::RuntimePaths;
pub use secrets::{KeyringSecretStore, MemorySecretStore, SecretKey, SecretStore, SecretValue};
pub use writer::{
    DEFAULT_WRITE_QUEUE_CAPACITY, WriteCommand, WriteHandle, WriteReceiver, spawn_writer_thread,
    write_channel,
};
