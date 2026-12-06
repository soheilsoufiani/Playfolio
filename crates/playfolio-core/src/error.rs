//! Error types for `playfolio-core`.

use thiserror::Error;

/// Unified error type returned by `playfolio-core` operations.
#[derive(Debug, Error)]
pub enum CoreError {
    /// Failed to resolve or create a required runtime directory.
    #[error("runtime path error: {0}")]
    Path(String),

    /// SQLite database or migration failure.
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    /// JSON serialization or deserialization failure.
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),

    /// Filesystem I/O failure.
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),

    /// Validation failure on domain inputs (e.g. empty exe path or invalid achievement counts).
    #[error("validation error: {0}")]
    Validation(String),

    /// Requested entity was not found.
    #[error("not found: {0}")]
    NotFound(String),

    /// Single-writer command channel disconnected or timed out.
    #[error("write pipeline unavailable: {0}")]
    WritePipeline(String),

    /// Windows Credential Manager / keyring failure.
    #[error("credential store error: {0}")]
    SecretStore(String),

    /// Backup encryption, decryption, or archive error (`FR-B01`, `FR-B03`).
    #[error("backup error: {0}")]
    Backup(String),

    /// Cover decoding or image processing error (`FR-C02`).
    #[error("image error: {0}")]
    Image(String),

    /// Network / Cloudflare Pages / cover fetch error (`FR-W02`, `FR-W03`).
    #[error("network error: {0}")]
    Network(String),
}

/// Result alias for `playfolio-core`.
pub type Result<T> = std::result::Result<T, CoreError>;
