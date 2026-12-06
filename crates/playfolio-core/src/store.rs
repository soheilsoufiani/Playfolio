//! SQLite store operations, batched first-paint query, and schema helpers.

use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior};

use crate::error::{CoreError, Result};
use crate::migrations::{MIGRATIONS, configure_connection, run_migrations, unix_now_s};
use crate::models::{
    AppSettings, CoverSource, Game, GameSummary, GameUpdate, ImportSource, NewGame, Profile,
    RemovedGameAssets, Session, new_guid,
};

/// Opens a read-write SQLite connection after running any pending numbered migrations.
///
/// Only the single-writer Tracker thread should hold a read-write connection (`C-03`, `D-04`).
pub fn open_writer_connection(db_path: &Path) -> Result<Connection> {
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    run_migrations(db_path, MIGRATIONS)?;
    let conn = Connection::open(db_path)?;
    configure_connection(&conn)?;
    Ok(conn)
}

/// Opens a read-only SQLite connection for UI queries (`C-03`, `D-04`).
pub fn open_reader_connection(db_path: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    Ok(conn)
}

/// Executes a single batched SQLite query for first-paint Library rendering (SRS §8.3).
///
/// Uses `LEFT JOIN sessions` + `GROUP BY games.id` with zero N+1 queries.
pub fn list_games_batched(conn: &Connection) -> Result<Vec<GameSummary>> {
    let mut stmt = conn.prepare(
        "SELECT
             g.id,
             g.slug,
             g.display_name,
             g.cover_path,
             g.achievements_unlocked,
             g.achievements_total,
             g.paused,
             g.hidden,
             COALESCE(SUM(s.duration_s), 0) AS playtime_s,
             COALESCE(MAX(s.degraded), 0) AS has_degraded
         FROM games g
         LEFT JOIN sessions s ON s.game_id = g.id
         GROUP BY g.id
         ORDER BY g.display_name COLLATE NOCASE ASC",
    )?;

    let rows = stmt.query_map([], |row| {
        let unlocked: i64 = row.get(4)?;
        let total: i64 = row.get(5)?;
        let paused: i64 = row.get(6)?;
        let hidden: i64 = row.get(7)?;
        let has_degraded: i64 = row.get(9)?;
        Ok(GameSummary {
            id: row.get(0)?,
            slug: row.get(1)?,
            display_name: row.get(2)?,
            cover_path: row.get(3)?,
            achievements_unlocked: unlocked.max(0) as u32,
            achievements_total: total.max(0) as u32,
            paused: paused != 0,
            hidden: hidden != 0,
            playtime_s: row.get(8)?,
            has_degraded: has_degraded != 0,
        })
    })?;

    let mut out = Vec::new();
    for item in rows {
        out.push(item?);
    }
    Ok(out)
}

/// Lists all full [`Game`] records (used by the tracker to build its executable index).
pub fn list_all_games(conn: &Connection) -> Result<Vec<Game>> {
    let mut stmt = conn.prepare(
        "SELECT
             id, slug, display_name, exe_paths, steam_app_id, cover_path, cover_source,
             comment, achievements_unlocked, achievements_total, paused, hidden,
             created_at, updated_at
         FROM games",
    )?;

    let rows = stmt.query_map([], |row| {
        let exe_json: String = row.get(3)?;
        let cover_src: Option<String> = row.get(6)?;
        let unlocked: i64 = row.get(8)?;
        let total: i64 = row.get(9)?;
        let paused: i64 = row.get(10)?;
        let hidden: i64 = row.get(11)?;
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            exe_json,
            row.get::<_, Option<i64>>(4)?,
            row.get::<_, Option<String>>(5)?,
            cover_src,
            row.get::<_, String>(7)?,
            unlocked,
            total,
            paused != 0,
            hidden != 0,
            row.get::<_, i64>(12)?,
            row.get::<_, i64>(13)?,
        ))
    })?;

    let mut out = Vec::new();
    for item in rows {
        let (
            id,
            slug,
            display_name,
            exe_json,
            steam_app_id,
            cover_path,
            cover_src,
            comment,
            unlocked,
            total,
            paused,
            hidden,
            created_at,
            updated_at,
        ) = item?;
        let exe_paths: Vec<String> = serde_json::from_str(&exe_json)?;
        let cover_source = cover_src.as_deref().map(CoverSource::parse).transpose()?;
        out.push(Game {
            id,
            slug,
            display_name,
            exe_paths,
            steam_app_id,
            cover_path,
            cover_source,
            comment,
            achievements_unlocked: unlocked.max(0) as u32,
            achievements_total: total.max(0) as u32,
            paused,
            hidden,
            created_at,
            updated_at,
        });
    }
    Ok(out)
}

/// Fetches a single full [`Game`] record by GUID.
pub fn get_game(conn: &Connection, game_id: &str) -> Result<Option<Game>> {
    let mut stmt = conn.prepare(
        "SELECT
             id, slug, display_name, exe_paths, steam_app_id, cover_path, cover_source,
             comment, achievements_unlocked, achievements_total, paused, hidden,
             created_at, updated_at
         FROM games
         WHERE id = ?1",
    )?;

    stmt.query_row([game_id], |row| {
        let exe_json: String = row.get(3)?;
        let cover_src: Option<String> = row.get(6)?;
        let unlocked: i64 = row.get(8)?;
        let total: i64 = row.get(9)?;
        let paused: i64 = row.get(10)?;
        let hidden: i64 = row.get(11)?;
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            exe_json,
            row.get::<_, Option<i64>>(4)?,
            row.get::<_, Option<String>>(5)?,
            cover_src,
            row.get::<_, String>(7)?,
            unlocked,
            total,
            paused != 0,
            hidden != 0,
            row.get::<_, i64>(12)?,
            row.get::<_, i64>(13)?,
        ))
    })
    .optional()?
    .map(
        |(
            id,
            slug,
            display_name,
            exe_json,
            steam_app_id,
            cover_path,
            cover_src,
            comment,
            unlocked,
            total,
            paused,
            hidden,
            created_at,
            updated_at,
        )| {
            let exe_paths: Vec<String> = serde_json::from_str(&exe_json)?;
            let cover_source = cover_src.as_deref().map(CoverSource::parse).transpose()?;
            Ok(Game {
                id,
                slug,
                display_name,
                exe_paths,
                steam_app_id,
                cover_path,
                cover_source,
                comment,
                achievements_unlocked: unlocked.max(0) as u32,
                achievements_total: total.max(0) as u32,
                paused,
                hidden,
                created_at,
                updated_at,
            })
        },
    )
    .transpose()
}

/// Lists all sessions for a given game, newest first.
pub fn list_sessions_for_game(conn: &Connection, game_id: &str) -> Result<Vec<Session>> {
    let mut stmt = conn.prepare(
        "SELECT
             id, game_id, started_mono, ended_mono, duration_s,
             degraded, imported, import_source, created_at
         FROM sessions
         WHERE game_id = ?1
         ORDER BY created_at DESC, id ASC",
    )?;

    let rows = stmt.query_map([game_id], |row| {
        let degraded: i64 = row.get(5)?;
        let imported: i64 = row.get(6)?;
        let import_src: Option<String> = row.get(7)?;
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, Option<i64>>(3)?,
            row.get::<_, i64>(4)?,
            degraded != 0,
            imported != 0,
            import_src,
            row.get::<_, i64>(8)?,
        ))
    })?;

    let mut out = Vec::new();
    for item in rows {
        let (
            id,
            game_id,
            started_mono,
            ended_mono,
            duration_s,
            degraded,
            imported,
            import_src,
            created_at,
        ) = item?;
        let import_source = import_src
            .as_deref()
            .map(ImportSource::parse)
            .transpose()?;
        out.push(Session {
            id,
            game_id,
            started_mono,
            ended_mono,
            duration_s,
            degraded,
            imported,
            import_source,
            created_at,
        });
    }
    Ok(out)
}

/// Inserts a new game inside an immediate transaction, locking `slug` to canonical lowercase `games.id`.
pub fn add_game(conn: &mut Connection, input: NewGame) -> Result<Game> {
    validate_game_fields(&input.display_name, &input.exe_paths)?;

    let id = new_guid();
    let slug = id.clone();
    let now = unix_now_s();
    let exe_json = serde_json::to_string(&input.exe_paths)?;
    let cover_source_str = input.cover_source.map(CoverSource::as_str);

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO games (
             id, slug, display_name, exe_paths, steam_app_id, cover_path, cover_source,
             comment, achievements_unlocked, achievements_total, paused, hidden,
             created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, 0, 0, 0, ?9, ?9)",
        rusqlite::params![
            id,
            slug,
            input.display_name.trim(),
            exe_json,
            input.steam_app_id,
            input.cover_path,
            cover_source_str,
            input.comment,
            now,
        ],
    )?;
    tx.commit()?;

    Ok(Game {
        id,
        slug,
        display_name: input.display_name.trim().to_owned(),
        exe_paths: input.exe_paths,
        steam_app_id: input.steam_app_id,
        cover_path: input.cover_path,
        cover_source: input.cover_source,
        comment: input.comment,
        achievements_unlocked: 0,
        achievements_total: 0,
        paused: false,
        hidden: false,
        created_at: now,
        updated_at: now,
    })
}

/// Updates an existing game inside an immediate transaction without altering its permanent GUID `slug`.
pub fn update_game(conn: &mut Connection, update: GameUpdate) -> Result<Game> {
    validate_game_fields(&update.display_name, &update.exe_paths)?;

    let now = unix_now_s();
    let exe_json = serde_json::to_string(&update.exe_paths)?;
    let cover_source_str = update.cover_source.map(CoverSource::as_str);

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let affected = tx.execute(
        "UPDATE games
         SET display_name = ?2,
             exe_paths = ?3,
             steam_app_id = ?4,
             cover_path = ?5,
             cover_source = ?6,
             comment = ?7,
             paused = ?8,
             hidden = ?9,
             updated_at = ?10
         WHERE id = ?1",
        rusqlite::params![
            update.id,
            update.display_name.trim(),
            exe_json,
            update.steam_app_id,
            update.cover_path,
            cover_source_str,
            update.comment,
            i64::from(update.paused),
            i64::from(update.hidden),
            now,
        ],
    )?;
    if affected == 0 {
        return Err(CoreError::NotFound(format!("game {}", update.id)));
    }
    tx.commit()?;

    get_game(conn, &update.id)?
        .ok_or_else(|| CoreError::NotFound(format!("game {}", update.id)))
}

/// Updates manual achievement counts for a game (`0 <= unlocked <= total`, SRS FR-A01).
pub fn update_achievements(
    conn: &mut Connection,
    game_id: &str,
    unlocked: u32,
    total: u32,
) -> Result<()> {
    if unlocked > total {
        return Err(CoreError::Validation(
            "unlocked achievements cannot exceed total achievements".to_owned(),
        ));
    }

    let now = unix_now_s();
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let affected = tx.execute(
        "UPDATE games
         SET achievements_unlocked = ?2,
             achievements_total = ?3,
             updated_at = ?4
         WHERE id = ?1",
        rusqlite::params![game_id, i64::from(unlocked), i64::from(total), now],
    )?;
    if affected == 0 {
        return Err(CoreError::NotFound(format!("game {game_id}")));
    }
    tx.commit()?;
    Ok(())
}

/// Hard-deletes a game and all its sessions via `ON DELETE CASCADE` (SRS FR-G04).
///
/// Returns the deleted game's `cover_path` and whether any other row still references it.
pub fn remove_game(conn: &mut Connection, game_id: &str) -> Result<RemovedGameAssets> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let cover_path: Option<String> = tx
        .query_row(
            "SELECT cover_path FROM games WHERE id = ?1",
            [game_id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(|| CoreError::NotFound(format!("game {game_id}")))?;

    tx.execute("DELETE FROM games WHERE id = ?1", [game_id])?;

    let cover_still_referenced = match &cover_path {
        Some(path) => {
            let count: i64 = tx.query_row(
                "SELECT COUNT(*) FROM games WHERE cover_path = ?1",
                [path],
                |row| row.get(0),
            )?;
            count > 0
        }
        None => false,
    };

    tx.commit()?;

    Ok(RemovedGameAssets {
        cover_path,
        cover_still_referenced,
    })
}

/// Reads the singleton user profile (`id = 'me'`).
pub fn get_profile(conn: &Connection) -> Result<Profile> {
    let row = conn
        .query_row(
            "SELECT display_name, slug, avatar_path, bio, telegram_username
             FROM profile
             WHERE id = 'me'",
            [],
            |row| {
                Ok(Profile {
                    display_name: row.get(0)?,
                    slug: row.get(1)?,
                    avatar_path: row.get(2)?,
                    bio: row.get(3)?,
                    telegram_username: row.get(4)?,
                })
            },
        )
        .optional()?;
    Ok(row.unwrap_or_default())
}

/// Inserts or updates the singleton user profile (`id = 'me'`).
pub fn upsert_profile(conn: &mut Connection, profile: &Profile) -> Result<()> {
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
            profile.display_name,
            profile.slug,
            profile.avatar_path,
            profile.bio,
            profile.telegram_username,
        ],
    )?;
    tx.commit()?;
    Ok(())
}

/// Reads the non-secret [`AppSettings`] from the `settings` table (falling back to v1 defaults).
pub fn get_settings(conn: &Connection) -> Result<AppSettings> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'app_settings'",
            [],
            |row| row.get(0),
        )
        .optional()?;

    match raw {
        Some(json) => Ok(serde_json::from_str(&json)?),
        None => Ok(AppSettings::default()),
    }
}

/// Input payload for an imported playtime session (`FR-I01..FR-I04`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewImportedSession {
    pub game_id: String,
    pub duration_s: i64,
    pub import_source: ImportSource,
}

/// Inserts imported playtime sessions inside an immediate transaction (`FR-I01..FR-I04`).
pub fn add_imported_sessions(
    conn: &mut Connection,
    sessions: &[NewImportedSession],
) -> Result<usize> {
    if sessions.is_empty() {
        return Ok(0);
    }
    let now = unix_now_s();
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for item in sessions {
        if item.duration_s < 0 {
            return Err(CoreError::Validation(
                "imported duration cannot be negative".to_owned(),
            ));
        }
        let sid = new_guid();
        tx.execute(
            "INSERT INTO sessions (
                 id, game_id, started_mono, ended_mono, duration_s,
                 degraded, imported, import_source, created_at
             ) VALUES (?1, ?2, 0, 0, ?3, 0, 1, ?4, ?5)",
            rusqlite::params![
                sid,
                item.game_id,
                item.duration_s,
                item.import_source.as_str(),
                now,
            ],
        )?;
    }
    tx.commit()?;
    Ok(sessions.len())
}

/// Persists non-secret [`AppSettings`] in the `settings` table inside an immediate transaction.
pub fn save_settings(conn: &mut Connection, settings: &AppSettings) -> Result<()> {
    let json = serde_json::to_string(settings)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO settings (key, value) VALUES ('app_settings', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [json],
    )?;
    tx.commit()?;
    Ok(())
}

fn validate_game_fields(display_name: &str, exe_paths: &[String]) -> Result<()> {
    if display_name.trim().is_empty() {
        return Err(CoreError::Validation(
            "game display name cannot be empty".to_owned(),
        ));
    }
    if exe_paths.is_empty() || exe_paths.iter().any(|p| p.trim().is_empty()) {
        return Err(CoreError::Validation(
            "at least one non-empty game executable path is required".to_owned(),
        ));
    }
    Ok(())
}
