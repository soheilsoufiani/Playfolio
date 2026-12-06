//! Domain models, GUID helpers, and frozen v1 settings schema.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{CoreError, Result};

/// Generates a canonical lowercase hyphenated UUID v4 string (`games.id`, `sessions.id`).
#[must_use]
pub fn new_guid() -> String {
    Uuid::new_v4().hyphenated().to_string().to_ascii_lowercase()
}

/// Origin of a game's cover artwork (SRS §4.5, §5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CoverSource {
    SteamCdn,
    Steamgriddb,
    Manual,
}

impl CoverSource {
    /// Returns the canonical SQLite string representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SteamCdn => "steam-cdn",
            Self::Steamgriddb => "steamgriddb",
            Self::Manual => "manual",
        }
    }

    /// Parses a stored SQLite `cover_source` value.
    pub fn parse(raw: &str) -> Result<Self> {
        match raw {
            "steam-cdn" => Ok(Self::SteamCdn),
            "steamgriddb" => Ok(Self::Steamgriddb),
            "manual" => Ok(Self::Manual),
            other => Err(CoreError::Validation(format!("unknown cover_source: {other}"))),
        }
    }
}

/// Origin of an imported playtime session (SRS §4.6, §5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportSource {
    Manual,
    Steam,
    Csv,
    Json,
    Playnite,
}

impl ImportSource {
    /// Returns the canonical SQLite string representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Steam => "steam",
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Playnite => "playnite",
        }
    }

    /// Parses a stored SQLite `import_source` value.
    pub fn parse(raw: &str) -> Result<Self> {
        match raw {
            "manual" => Ok(Self::Manual),
            "steam" => Ok(Self::Steam),
            "csv" => Ok(Self::Csv),
            "json" => Ok(Self::Json),
            "playnite" => Ok(Self::Playnite),
            other => Err(CoreError::Validation(format!("unknown import_source: {other}"))),
        }
    }
}

/// Full game record stored in the `games` table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Game {
    pub id: String,
    /// Permanent GUID-based URL slug locked to canonical lowercase `games.id` (SRS FR-G01, §9.1).
    pub slug: String,
    pub display_name: String,
    pub exe_paths: Vec<String>,
    pub steam_app_id: Option<i64>,
    pub cover_path: Option<String>,
    pub cover_source: Option<CoverSource>,
    pub comment: String,
    pub achievements_unlocked: u32,
    pub achievements_total: u32,
    pub paused: bool,
    pub hidden: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Lightweight game row returned by the batched first-paint library query (SRS §8.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameSummary {
    pub id: String,
    pub slug: String,
    pub display_name: String,
    pub cover_path: Option<String>,
    pub achievements_unlocked: u32,
    pub achievements_total: u32,
    pub paused: bool,
    pub hidden: bool,
    /// Combined Steam-like Time in integer seconds (`SUM(sessions.duration_s)`).
    pub playtime_s: i64,
    /// True if any session for this game was recorded in degraded admin mode (`FR-T09`).
    pub has_degraded: bool,
}

/// Input payload for registering a new game (SRS FR-G01).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewGame {
    pub display_name: String,
    pub exe_paths: Vec<String>,
    pub steam_app_id: Option<i64>,
    pub cover_path: Option<String>,
    pub cover_source: Option<CoverSource>,
    pub comment: String,
}

/// Mutable fields for updating an existing game (SRS FR-G04, FR-G05).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameUpdate {
    pub id: String,
    pub display_name: String,
    pub exe_paths: Vec<String>,
    pub steam_app_id: Option<i64>,
    pub cover_path: Option<String>,
    pub cover_source: Option<CoverSource>,
    pub comment: String,
    pub paused: bool,
    pub hidden: bool,
}

/// Asset paths returned after hard-deleting a game so unreferenced files can be cleaned up (`FR-G04`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovedGameAssets {
    pub cover_path: Option<String>,
    pub cover_still_referenced: bool,
}

/// Playtime session row stored in `sessions`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub game_id: String,
    pub started_mono: i64,
    pub ended_mono: Option<i64>,
    pub duration_s: i64,
    pub degraded: bool,
    pub imported: bool,
    pub import_source: Option<ImportSource>,
    pub created_at: i64,
}

/// Singleton user profile (`id = 'me'`) stored in `profile`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Profile {
    pub display_name: Option<String>,
    pub slug: Option<String>,
    pub avatar_path: Option<String>,
    pub bio: Option<String>,
    pub telegram_username: Option<String>,
}

/// Built-in gamer UI theme selection (SRS §8.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

/// Frozen v1 settings: exactly 6 coarse toggles + Dark/Light theme selector (SRS FR-S01, FR-S02, D-02).
///
/// Secrets (Cloudflare API token, SteamGridDB API key) are NEVER stored here; they live in
/// Windows Credential Manager via [`crate::secrets::SecretStore`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    /// Toggle #1: Auto-tray when a game opens (default ON, D-05).
    pub auto_tray_on_game: bool,
    /// Toggle #2: Restore window when the game exits (default OFF, D-04).
    pub restore_on_game_exit: bool,
    /// Toggle #3: Auto-publish after a session (default OFF).
    pub auto_publish_after_session: bool,
    /// Toggle #4: Cover auto-fetch (default ON; OFF = manual covers only).
    pub cover_auto_fetch: bool,
    /// Toggle #5: Start with Windows (minimized to tray) (default OFF).
    pub start_with_windows: bool,
    /// Toggle #6: Disable achievements (default OFF).
    pub disable_achievements: bool,
    /// Dark / Light gamer theme selector.
    pub theme: ThemeMode,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            auto_tray_on_game: true,
            restore_on_game_exit: false,
            auto_publish_after_session: false,
            cover_auto_fetch: true,
            start_with_windows: false,
            disable_achievements: false,
            theme: ThemeMode::Dark,
        }
    }
}
