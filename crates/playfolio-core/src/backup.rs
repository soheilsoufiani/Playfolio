//! Encrypted local backup & restore using uncompressed `.tar` + standard `age` (`scrypt`)
//! (`FR-B01..FR-B05`, `D-01`, `D-03`).

use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use age::secrecy::SecretString;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tempfile::TempDir;

use crate::covers::resolve_media_path;
use crate::error::{CoreError, Result};
use crate::migrations::{MIGRATIONS, run_migrations};
use crate::paths::RuntimePaths;
use crate::store;
use crate::writer::WriteHandle;

/// Options for creating an encrypted backup (`FR-B01`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CreateBackupOptions {
    /// User-selectable checkbox in the Create Backup dialog; **OFF (unchecked) by default**.
    pub include_media: bool,
}

/// Summary returned after restoring an encrypted backup (`FR-B03`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreSummary {
    pub included_media: bool,
    pub restored_media_files: usize,
}

#[derive(Debug, Serialize, Deserialize)]
struct BackupManifest {
    format_version: u32,
    includes_media: bool,
    media_entries: Vec<MediaManifestEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
struct MediaManifestEntry {
    archive_path: String,
    target_rel_path: String,
}

/// Creates a standard `age` passphrase-encrypted `.tar` backup (`FR-B01`, `FR-B02`).
///
/// Never includes API tokens/keys stored in Windows Credential Manager (`FR-S03`, `NF-S06`).
pub fn create_encrypted_backup(
    paths: &RuntimePaths,
    writer: Option<&WriteHandle>,
    dest_file: &Path,
    passphrase: &str,
    options: CreateBackupOptions,
) -> Result<()> {
    if passphrase.is_empty() {
        return Err(CoreError::Validation(
            "backup passphrase cannot be empty".to_owned(),
        ));
    }

    let staging = TempDir::new()?;
    let staged_db = staging.path().join("playfolio.db");

    if let Some(w) = writer {
        w.snapshot_database(staged_db.clone())?;
    } else {
        let src_conn = store::open_reader_connection(paths.db_path())?;
        let mut dst_conn = Connection::open(&staged_db)?;
        let backup = rusqlite::backup::Backup::new(&src_conn, &mut dst_conn)?;
        backup.run_to_completion(100, std::time::Duration::from_millis(5), None)?;
    }

    let mut media_to_pack: Vec<(PathBuf, String, String)> = Vec::new();
    if options.include_media {
        let reader = store::open_reader_connection(&staged_db)?;
        let mut seen_rel = HashSet::new();

        let profile = store::get_profile(&reader)?;
        if let Some(avatar_rel) = profile.avatar_path {
            collect_media_file(paths, &avatar_rel, &mut seen_rel, &mut media_to_pack);
        }

        for game in store::list_all_games(&reader)? {
            if let Some(cover_rel) = game.cover_path {
                collect_media_file(paths, &cover_rel, &mut seen_rel, &mut media_to_pack);
            }
        }
    }

    let manifest = BackupManifest {
        format_version: 1,
        includes_media: options.include_media,
        media_entries: media_to_pack
            .iter()
            .map(|(_, arch, target)| MediaManifestEntry {
                archive_path: arch.clone(),
                target_rel_path: target.clone(),
            })
            .collect(),
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;

    // Build uncompressed .tar in memory/buffer and encrypt directly through age writer.
    let mut tar_bytes = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_bytes);

        let mut db_file = std::fs::File::open(&staged_db)?;
        builder
            .append_file("playfolio.db", &mut db_file)
            .map_err(|e| CoreError::Backup(format!("failed to pack database: {e}")))?;

        let mut hdr = tar::Header::new_gnu();
        hdr.set_size(manifest_bytes.len() as u64);
        hdr.set_mode(0o644);
        hdr.set_cksum();
        builder
            .append_data(&mut hdr, "backup_manifest.json", manifest_bytes.as_slice())
            .map_err(|e| CoreError::Backup(format!("failed to pack manifest: {e}")))?;

        for (src_path, arch_path, _) in &media_to_pack {
            let mut f = std::fs::File::open(src_path)?;
            builder
                .append_file(arch_path, &mut f)
                .map_err(|e| CoreError::Backup(format!("failed to pack media: {e}")))?;
        }

        builder
            .finish()
            .map_err(|e| CoreError::Backup(format!("failed to finalize tar archive: {e}")))?;
    }

    let encryptor = age::Encryptor::with_user_passphrase(SecretString::from(passphrase.to_owned()));
    let mut encrypted = Vec::new();
    let mut writer_age = encryptor
        .wrap_output(&mut encrypted)
        .map_err(|e| CoreError::Backup(format!("failed to initialize age encryption: {e}")))?;
    writer_age.write_all(&tar_bytes)?;
    writer_age
        .finish()
        .map_err(|e| CoreError::Backup(format!("failed to finalize age encryption: {e}")))?;

    if let Some(parent) = dest_file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(dest_file, encrypted)?;
    Ok(())
}

/// Decrypts and restores an `age`-encrypted backup (`FR-B03`).
///
/// Keeps a safety copy of the current `playfolio.db` and automatically restores it on failure.
/// On a wrong passphrase, fails cleanly with `"Wrong passphrase — your current data was not touched"`
/// without modifying any local files.
pub fn restore_encrypted_backup(
    paths: &RuntimePaths,
    backup_file: &Path,
    passphrase: &str,
) -> Result<RestoreSummary> {
    if !backup_file.is_file() {
        return Err(CoreError::NotFound(format!(
            "backup file not found: {}",
            backup_file.display()
        )));
    }

    let encrypted = std::fs::read(backup_file)?;
    let decryptor = age::Decryptor::new(&encrypted[..])
        .map_err(|e| CoreError::Backup(format!("invalid backup archive: {e}")))?;
    let identity = age::scrypt::Identity::new(SecretString::from(passphrase.to_owned()));

    let mut decrypted_reader = decryptor
        .decrypt(std::iter::once(&identity as &dyn age::Identity))
        .map_err(|_| {
            CoreError::Backup("Wrong passphrase — your current data was not touched".to_owned())
        })?;

    let mut tar_bytes = Vec::new();
    decrypted_reader.read_to_end(&mut tar_bytes).map_err(|_| {
        CoreError::Backup("Wrong passphrase — your current data was not touched".to_owned())
    })?;

    let staging = TempDir::new()?;
    let mut archive = tar::Archive::new(tar_bytes.as_slice());
    for entry_res in archive
        .entries()
        .map_err(|e| CoreError::Backup(format!("corrupt tar archive: {e}")))?
    {
        let mut entry =
            entry_res.map_err(|e| CoreError::Backup(format!("corrupt tar entry: {e}")))?;
        let rel = entry
            .path()
            .map_err(|e| CoreError::Backup(format!("invalid archive path: {e}")))?
            .into_owned();
        if !is_safe_rel_path(&rel) {
            return Err(CoreError::Backup(format!(
                "unsafe path in backup archive: {}",
                rel.display()
            )));
        }
        let target = staging.path().join(&rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if entry.header().entry_type().is_file() {
            entry
                .unpack(&target)
                .map_err(|e| CoreError::Backup(format!("failed to unpack {}: {e}", rel.display())))?;
        }
    }

    let staged_db = staging.path().join("playfolio.db");
    if !staged_db.is_file() {
        return Err(CoreError::Backup(
            "backup archive does not contain playfolio.db".to_owned(),
        ));
    }

    // Validate restored SQLite integrity and bring it up to current schema version if older.
    {
        let check_conn = store::open_reader_connection(&staged_db)?;
        let integrity: String =
            check_conn.query_row("PRAGMA integrity_check;", [], |r| r.get(0))?;
        if !integrity.eq_ignore_ascii_case("ok") {
            return Err(CoreError::Backup(format!(
                "restored database failed integrity check: {integrity}"
            )));
        }
    }
    run_migrations(&staged_db, MIGRATIONS)?;

    let manifest_path = staging.path().join("backup_manifest.json");
    let manifest: BackupManifest = if manifest_path.is_file() {
        serde_json::from_slice(&std::fs::read(&manifest_path)?)?
    } else {
        BackupManifest {
            format_version: 1,
            includes_media: false,
            media_entries: Vec::new(),
        }
    };

    paths.ensure_dirs()?;

    // Safety copy of current DB before swapping (`FR-B03`).
    let had_existing_db = paths.db_path().is_file();
    let safety_db = paths.root().join("playfolio.db.pre_restore.bak");
    if had_existing_db {
        if let Ok(conn) = Connection::open(paths.db_path()) {
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        }
        std::fs::copy(paths.db_path(), &safety_db)?;
    }

    let swap_result = (|| -> Result<usize> {
        remove_wal_sidecars(paths.db_path());
        std::fs::copy(&staged_db, paths.db_path())?;

        let mut restored_media = 0usize;
        if manifest.includes_media {
            for item in &manifest.media_entries {
                let src = staging.path().join(&item.archive_path);
                let rel_target = Path::new(&item.target_rel_path);
                if src.is_file() && is_safe_rel_path(rel_target) {
                    let dst = paths.root().join(rel_target);
                    if let Some(parent) = dst.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::copy(&src, &dst)?;
                    restored_media += 1;
                }
            }
        }
        Ok(restored_media)
    })();

    match swap_result {
        Ok(restored_media_files) => {
            if had_existing_db {
                let _ = std::fs::remove_file(&safety_db);
            }
            Ok(RestoreSummary {
                included_media: manifest.includes_media,
                restored_media_files,
            })
        }
        Err(err) => {
            if had_existing_db {
                remove_wal_sidecars(paths.db_path());
                let _ = std::fs::copy(&safety_db, paths.db_path());
                let _ = std::fs::remove_file(&safety_db);
            }
            Err(err)
        }
    }
}

fn collect_media_file(
    paths: &RuntimePaths,
    stored_path: &str,
    seen: &mut HashSet<String>,
    out: &mut Vec<(PathBuf, String, String)>,
) {
    let full = resolve_media_path(paths, stored_path);
    if !full.is_file() {
        return;
    }
    let rel = if let Ok(stripped) = full.strip_prefix(paths.root()) {
        stripped.to_string_lossy().replace('\\', "/")
    } else if let Some(name) = full.file_name() {
        format!("covers/{}", name.to_string_lossy())
    } else {
        return;
    };

    if seen.insert(rel.clone()) {
        let arch = format!("media/{rel}");
        out.push((full, arch, rel));
    }
}

fn is_safe_rel_path(path: &Path) -> bool {
    !path.is_absolute()
        && path.components().all(|c| matches!(c, Component::Normal(_)))
}

fn remove_wal_sidecars(db_path: &Path) {
    for suffix in ["-wal", "-shm"] {
        let mut os = db_path.as_os_str().to_os_string();
        os.push(suffix);
        let _ = std::fs::remove_file(PathBuf::from(os));
    }
}
