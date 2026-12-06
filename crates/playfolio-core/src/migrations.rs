//! Numbered append-only SQLite migration runner with pre-migration safety copy (SRS D-03).

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use crate::error::Result;

/// Single embedded migration descriptor.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
}

/// Append-only list of numbered migrations. Never edit a released entry.
pub const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    name: "0001_initial",
    sql: include_str!("../../../migrations/0001_initial.sql"),
}];

/// Configures required SQLite PRAGMAs on every opened connection.
///
/// Enforces WAL mode, `synchronous = NORMAL`, and `foreign_keys = ON`.
pub fn configure_connection(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;\n\
         PRAGMA synchronous = NORMAL;\n\
         PRAGMA foreign_keys = ON;",
    )?;
    Ok(())
}

/// Applies all pending numbered migrations in order.
///
/// If `db_path` already exists on disk and has pending migrations, a safety copy
/// (`<db_path>.pre_migrate.bak`) is created first and restored automatically if a
/// migration fails (SRS D-03, NF-R01).
pub fn run_migrations(db_path: &Path, migrations: &[Migration]) -> Result<()> {
    let existed = db_path.exists();
    let conn = Connection::open(db_path)?;
    configure_connection(&conn)?;

    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (\n\
             version    INTEGER PRIMARY KEY,\n\
             name       TEXT NOT NULL,\n\
             applied_at INTEGER NOT NULL\n\
         );",
    )?;

    let current_version: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?;

    let pending: Vec<&Migration> = migrations
        .iter()
        .filter(|m| m.version > current_version)
        .collect();

    if pending.is_empty() {
        return Ok(());
    }

    let backup_path: Option<PathBuf> = if existed {
        // Checkpoint WAL into the main DB file before copying so the safety copy is complete.
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        drop(conn);
        let bak = safety_backup_path(db_path);
        std::fs::copy(db_path, &bak)?;
        Some(bak)
    } else {
        drop(conn);
        None
    };

    let apply_result = apply_pending(db_path, &pending);
    match apply_result {
        Ok(()) => {
            if let Some(bak) = backup_path {
                let _ = std::fs::remove_file(bak);
            }
            Ok(())
        }
        Err(err) => {
            if let Some(bak) = backup_path {
                // Remove stale WAL/SHM sidecars before restoring the pre-migration snapshot.
                remove_wal_sidecars(db_path);
                let _ = std::fs::copy(&bak, db_path);
                let _ = std::fs::remove_file(bak);
            }
            Err(err)
        }
    }
}

fn apply_pending(db_path: &Path, pending: &[&Migration]) -> Result<()> {
    let mut conn = Connection::open(db_path)?;
    configure_connection(&conn)?;
    let now = unix_now_s();

    for migration in pending {
        let tx = conn.transaction()?;
        tx.execute_batch(migration.sql)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
            rusqlite::params![migration.version, migration.name, now],
        )?;
        tx.commit()?;
    }

    Ok(())
}

fn safety_backup_path(db_path: &Path) -> PathBuf {
    let mut os = db_path.as_os_str().to_os_string();
    os.push(".pre_migrate.bak");
    PathBuf::from(os)
}

fn remove_wal_sidecars(db_path: &Path) {
    for suffix in ["-wal", "-shm"] {
        let mut os = db_path.as_os_str().to_os_string();
        os.push(suffix);
        let _ = std::fs::remove_file(PathBuf::from(os));
    }
}

pub(crate) fn unix_now_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
