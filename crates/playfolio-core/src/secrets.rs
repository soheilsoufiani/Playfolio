//! Windows Credential Manager secret storage via `keyring` (SRS FR-S03, NF-S06).
//!
//! API tokens and keys are NEVER stored in SQLite, NEVER logged, and NEVER included in
//! JSON exports or encrypted backups.

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use keyring::Entry;

use crate::error::{CoreError, Result};

const KEYRING_SERVICE: &str = "Playfolio";

/// Secret identifiers managed exclusively in Windows Credential Manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SecretKey {
    /// Cloudflare Pages direct-upload API token (`Account -> Cloudflare Pages -> Edit`).
    CloudflareApiToken,
    /// User-supplied SteamGridDB API key for cover fetching.
    SteamGridDbApiKey,
}

impl SecretKey {
    /// Canonical username/entry key under the `Playfolio` keyring service.
    #[must_use]
    pub const fn entry_name(self) -> &'static str {
        match self {
            Self::CloudflareApiToken => "cloudflare_api_token",
            Self::SteamGridDbApiKey => "steamgriddb_api_key",
        }
    }
}

/// Redacted wrapper for an API secret so accidental `Debug` formatting never leaks raw tokens.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretValue(String);

impl SecretValue {
    /// Wraps a non-empty secret string.
    pub fn new(value: impl Into<String>) -> Result<Self> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(CoreError::Validation("secret value cannot be empty".to_owned()));
        }
        Ok(Self(value))
    }

    /// Exposes the raw secret string only at the point of use (e.g. HTTP Authorization header).
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretValue([REDACTED])")
    }
}

/// Abstraction over OS credential storage (`KeyringSecretStore`) and headless test doubles.
pub trait SecretStore: Send + Sync {
    /// Stores or replaces a secret in the credential store.
    fn set(&self, key: SecretKey, value: &SecretValue) -> Result<()>;

    /// Retrieves a secret if present, or `Ok(None)` if not stored.
    fn get(&self, key: SecretKey) -> Result<Option<SecretValue>>;

    /// Deletes a secret if present (no-op if already absent).
    fn delete(&self, key: SecretKey) -> Result<()>;
}

/// Production credential store backed by OS keyring (Windows Credential Manager on Windows).
#[derive(Debug, Default, Clone, Copy)]
pub struct KeyringSecretStore;

impl SecretStore for KeyringSecretStore {
    fn set(&self, key: SecretKey, value: &SecretValue) -> Result<()> {
        let entry = Entry::new(KEYRING_SERVICE, key.entry_name())
            .map_err(|e| CoreError::SecretStore(e.to_string()))?;
        entry
            .set_password(value.expose())
            .map_err(|e| CoreError::SecretStore(e.to_string()))
    }

    fn get(&self, key: SecretKey) -> Result<Option<SecretValue>> {
        let entry = Entry::new(KEYRING_SERVICE, key.entry_name())
            .map_err(|e| CoreError::SecretStore(e.to_string()))?;
        match entry.get_password() {
            Ok(pw) => Ok(Some(SecretValue::new(pw)?)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(CoreError::SecretStore(err.to_string())),
        }
    }

    fn delete(&self, key: SecretKey) -> Result<()> {
        let entry = Entry::new(KEYRING_SERVICE, key.entry_name())
            .map_err(|e| CoreError::SecretStore(e.to_string()))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(CoreError::SecretStore(err.to_string())),
        }
    }
}

/// In-memory credential store for headless tests (never touches OS keyring).
#[derive(Debug, Default)]
pub struct MemorySecretStore {
    inner: Mutex<HashMap<SecretKey, SecretValue>>,
}

impl SecretStore for MemorySecretStore {
    fn set(&self, key: SecretKey, value: &SecretValue) -> Result<()> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| CoreError::SecretStore("secret store lock poisoned".to_owned()))?;
        guard.insert(key, value.clone());
        Ok(())
    }

    fn get(&self, key: SecretKey) -> Result<Option<SecretValue>> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| CoreError::SecretStore("secret store lock poisoned".to_owned()))?;
        Ok(guard.get(&key).cloned())
    }

    fn delete(&self, key: SecretKey) -> Result<()> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| CoreError::SecretStore("secret store lock poisoned".to_owned()))?;
        guard.remove(&key);
        Ok(())
    }
}
