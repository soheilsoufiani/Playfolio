//! Unencrypted JSON export / import for device migration without encrypted backup (`FR-X01`, `FR-X02`).

use std::path::Path;

use rusqlite::{Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::models::{AppSettings, CoverSource, Game, ImportSource, Profile, Session};
use crate::store;

/// Unencrypted JSON migration bundle (`FR-X01`).
///
/// Omits all API secrets (`CloudflareApiToken`, `SteamGridDbApiKey`) and preserves stable GUIDs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationBundle {
    pub schema_version: u32,
    pub warning: String,
    pub profile: Profile,
    pub settings: AppSettings,
    pub games: Vec<Game>,
    pub sessions: Vec<Session>,
}

/// Counts returned after importing a [`MigrationBundle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MigrationImportStats {
    pub games_upserted: usize,
    pub sessions_upserted: usize,
}

/// Builds an unencrypted [`MigrationBundle`] from SQLite, omitting all API tokens/keys (`FR-X01`).
pub fn build_migration_bundle(conn: &Connection) -> Result<MigrationBundle> {
    let profile = store::get_profile(conn)?;
    let settings = store::get_settings(conn)?;
    let games = store::list_all_games(conn)?;

    let mut sessions = Vec::new();
    for game in &games {
        sessions.extend(store::list_sessions_for_game(conn, &game.id)?);
    }

    Ok(MigrationBundle {
        schema_version: 1,
        warning: "Unencrypted Playfolio data export. API tokens and keys are omitted.".to_owned(),
        profile,
        settings,
        games,
        sessions,
    })
}

/// Writes the unencrypted [`MigrationBundle`] to `dest_file` (`FR-X01`).
pub fn export_migration_json(conn: &Connection, dest_file: &Path) -> Result<()> {
    let bundle = build_migration_bundle(conn)?;
    if let Some(parent) = dest_file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(&bundle)?;
    std::fs::write(dest_file, json)?;
    Ok(())
}

/// Imports a [`MigrationBundle`] from `src_file`, preserving stable GUIDs (`FR-X01`, `FR-X02`).
pub fn import_migration_json(conn: &mut Connection, src_file: &Path) -> Result<MigrationImportStats> {
    let raw = std::fs::read(src_file)?;
    let bundle: MigrationBundle = serde_json::from_slice(&raw)?;

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;

    tx.execute(
        "INSERT INTO profile (id, display_name, slug, avatar_path, bio, telegram_username)
         VALUES ('me', ?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(id) DO UPDATE SET
             display_name = excluded.display_name,
             slug = excluded.slug,
             avatar_path = excluded.avatar_path,
             bio = excluded.bio,
             telegram_username = excluded.telegram_username",
        rusqlite::params![
            bundle.profile.display_name,
            bundle.profile.slug,
            bundle.profile.avatar_path,
            bundle.profile.bio,
            bundle.profile.telegram_username,
        ],
    )?;

    let settings_json = serde_json::to_string(&bundle.settings)?;
    tx.execute(
        "INSERT INTO settings (key, value) VALUES ('app_settings', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [settings_json],
    )?;

    let mut games_upserted = 0usize;
    for g in &bundle.games {
        let exe_json = serde_json::to_string(&g.exe_paths)?;
        let cover_src = g.cover_source.map(CoverSource::as_str);
        tx.execute(
            "INSERT INTO games (
                 id, slug, display_name, exe_paths, steam_app_id, cover_path, cover_source,
                 comment, achievements_unlocked, achievements_total, paused, hidden,
                 created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(id) DO UPDATE SET
                 slug = excluded.slug,
                 display_name = excluded.display_name,
                 exe_paths = excluded.exe_paths,
                 steam_app_id = excluded.steam_app_id,
                 cover_path = excluded.cover_path,
                 cover_source = excluded.cover_source,
                 comment = excluded.comment,
                 achievements_unlocked = excluded.achievements_unlocked,
                 achievements_total = excluded.achievements_total,
                 paused = excluded.paused,
                 hidden = excluded.hidden,
                 created_at = excluded.created_at,
                 updated_at = excluded.updated_at",
            rusqlite::params![
                g.id,
                g.slug,
                g.display_name,
                exe_json,
                g.steam_app_id,
                g.cover_path,
                cover_src,
                g.comment,
                i64::from(g.achievements_unlocked),
                i64::from(g.achievements_total),
                i64::from(g.paused),
                i64::from(g.hidden),
                g.created_at,
                g.updated_at,
            ],
        )?;
        games_upserted += 1;
    }

    let mut sessions_upserted = 0usize;
    for s in &bundle.sessions {
        let import_src = s.import_source.map(ImportSource::as_str);
        tx.execute(
            "INSERT INTO sessions (
                 id, game_id, started_mono, ended_mono, duration_s,
                 degraded, imported, import_source, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                 game_id = excluded.game_id,
                 started_mono = excluded.started_mono,
                 ended_mono = excluded.ended_mono,
                 duration_s = excluded.duration_s,
                 degraded = excluded.degraded,
                 imported = excluded.imported,
                 import_source = excluded.import_source,
                 created_at = excluded.created_at",
            rusqlite::params![
                s.id,
                s.game_id,
                s.started_mono,
                s.ended_mono,
                s.duration_s,
                i64::from(s.degraded),
                i64::from(s.imported),
                import_src,
                s.created_at,
            ],
        )?;
        sessions_upserted += 1;
    }

    tx.commit()?;
    Ok(MigrationImportStats {
        games_upserted,
        sessions_upserted,
    })
}
