//! Runtime data directory resolution under `%LOCALAPPDATA%\Playfolio\` (SRS C-09).

use std::path::{Path, PathBuf};

use crate::error::{CoreError, Result};

/// Mutable application paths under `%LOCALAPPDATA%\Playfolio\`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimePaths {
    root: PathBuf,
    db_path: PathBuf,
    covers_dir: PathBuf,
    cache_dir: PathBuf,
    export_dir: PathBuf,
    logs_dir: PathBuf,
}

impl RuntimePaths {
    /// Resolves the default Windows runtime directory (`%LOCALAPPDATA%\Playfolio\`).
    ///
    /// # Errors
    /// Returns [`CoreError::Path`] if `LOCALAPPDATA` is unset or empty.
    pub fn resolve_default() -> Result<Self> {
        let base = std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .ok_or_else(|| {
                CoreError::Path("LOCALAPPDATA environment variable is not set".to_owned())
            })?;
        Ok(Self::from_root(PathBuf::from(base).join("Playfolio")))
    }

    /// Builds [`RuntimePaths`] rooted at an explicit directory (used in tests and custom setups).
    #[must_use]
    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            db_path: root.join("playfolio.db"),
            covers_dir: root.join("covers"),
            cache_dir: root.join("cache"),
            export_dir: root.join("export"),
            logs_dir: root.join("logs"),
            root,
        }
    }

    /// Creates the root directory and all required subdirectories if they do not exist.
    ///
    /// # Errors
    /// Returns [`CoreError::Io`] if directory creation fails.
    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [
            &self.root,
            &self.covers_dir,
            &self.cache_dir,
            &self.export_dir,
            &self.logs_dir,
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    /// Root application data directory (`%LOCALAPPDATA%\Playfolio\`).
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Path to the single SQLite database (`playfolio.db`).
    #[must_use]
    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    /// Directory for user-provided and fetched cover/avatar originals (`covers/`).
    #[must_use]
    pub fn covers_dir(&self) -> &Path {
        &self.covers_dir
    }

    /// Directory for display-size thumbnail disk cache (`cache/`).
    #[must_use]
    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    /// Deterministic static-site export output directory (`export/`).
    #[must_use]
    pub fn export_dir(&self) -> &Path {
        &self.export_dir
    }

    /// Diagnostic log directory (`logs/`).
    #[must_use]
    pub fn logs_dir(&self) -> &Path {
        &self.logs_dir
    }
}
