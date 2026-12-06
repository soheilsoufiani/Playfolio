//! Phase 1 integration tests for `playfolio-core`: migrations, store, single-writer, and secrets.

use playfolio_core::migrations::{MIGRATIONS, Migration, run_migrations};
use playfolio_core::store;
use playfolio_core::{
    AppSettings, CoreError, CoverSource, GameUpdate, MemorySecretStore, NewGame, Profile,
    RuntimePaths, SecretKey, SecretStore, SecretValue, ThemeMode, new_guid, spawn_writer_thread,
};
use tempfile::TempDir;

#[test]
fn runtime_paths_layout_matches_c09() {
    let temp = TempDir::new().expect("tempdir");
    let paths = RuntimePaths::from_root(temp.path().join("Playfolio"));
    paths.ensure_dirs().expect("ensure_dirs");

    assert_eq!(paths.db_path(), paths.root().join("playfolio.db"));
    assert!(paths.covers_dir().is_dir());
    assert!(paths.cache_dir().is_dir());
    assert!(paths.export_dir().is_dir());
    assert!(paths.logs_dir().is_dir());
}

#[test]
fn guid_and_game_slug_are_canonical_lowercase_and_immutable() {
    let temp = TempDir::new().expect("tempdir");
    let paths = RuntimePaths::from_root(temp.path());
    paths.ensure_dirs().expect("ensure_dirs");

    let (writer, join) =
        spawn_writer_thread(paths.db_path().to_path_buf()).expect("spawn writer");

    let created = writer
        .add_game(NewGame {
            display_name: "Hollow Knight".to_owned(),
            exe_paths: vec![r"C:\Games\Hollow Knight\hollow_knight.exe".to_owned()],
            steam_app_id: Some(367520),
            cover_path: None,
            cover_source: Some(CoverSource::SteamCdn),
            comment: "Great metroidvania".to_owned(),
        })
        .expect("add_game");

    assert_eq!(created.id, created.id.to_ascii_lowercase());
    assert_eq!(created.slug, created.id);
    assert_eq!(created.id.len(), 36);

    let updated = writer
        .update_game(GameUpdate {
            id: created.id.clone(),
            display_name: "Hollow Knight (Modded)".to_owned(),
            exe_paths: created.exe_paths.clone(),
            steam_app_id: created.steam_app_id,
            cover_path: None,
            cover_source: created.cover_source,
            comment: "Updated comment".to_owned(),
            paused: true,
            hidden: false,
        })
        .expect("update_game");

    assert_eq!(updated.slug, created.slug);
    assert_eq!(updated.display_name, "Hollow Knight (Modded)");
    assert!(updated.paused);

    writer.shutdown().expect("shutdown");
    join.join().expect("join writer");
}

#[test]
fn batched_first_paint_query_sums_sessions_and_flags_degraded() {
    let temp = TempDir::new().expect("tempdir");
    let paths = RuntimePaths::from_root(temp.path());
    paths.ensure_dirs().expect("ensure_dirs");

    let mut conn = store::open_writer_connection(paths.db_path()).expect("open writer");
    let g1 = store::add_game(
        &mut conn,
        NewGame {
            display_name: "Alpha Game".to_owned(),
            exe_paths: vec![r"C:\Games\Alpha\alpha.exe".to_owned()],
            steam_app_id: None,
            cover_path: Some("covers/alpha.png".to_owned()),
            cover_source: Some(CoverSource::Manual),
            comment: String::new(),
        },
    )
    .expect("add g1");

    let g2 = store::add_game(
        &mut conn,
        NewGame {
            display_name: "Beta Game".to_owned(),
            exe_paths: vec![r"C:\Games\Beta\beta.exe".to_owned()],
            steam_app_id: None,
            cover_path: None,
            cover_source: None,
            comment: String::new(),
        },
    )
    .expect("add g2");

    // Insert sessions directly to verify SUM(duration_s) and MAX(degraded) aggregation.
    conn.execute(
        "INSERT INTO sessions (id, game_id, started_mono, ended_mono, duration_s, degraded, imported, import_source, created_at)
         VALUES (?1, ?2, 1000, 61000, 60, 0, 0, NULL, 100),
                (?3, ?2, 70000, 190000, 120, 1, 0, NULL, 200)",
        rusqlite::params![new_guid(), g1.id, new_guid()],
    )
    .expect("insert sessions");

    store::update_achievements(&mut conn, &g1.id, 5, 10).expect("update achievements");

    let reader = store::open_reader_connection(paths.db_path()).expect("open reader");
    let summaries = store::list_games_batched(&reader).expect("list_games_batched");

    assert_eq!(summaries.len(), 2);
    assert_eq!(summaries[0].id, g1.id);
    assert_eq!(summaries[0].playtime_s, 180);
    assert!(summaries[0].has_degraded);
    assert_eq!(summaries[0].achievements_unlocked, 5);
    assert_eq!(summaries[0].achievements_total, 10);

    assert_eq!(summaries[1].id, g2.id);
    assert_eq!(summaries[1].playtime_s, 0);
    assert!(!summaries[1].has_degraded);
}

#[test]
fn remove_game_hard_deletes_cascaded_sessions_and_reports_cover_ref() {
    let temp = TempDir::new().expect("tempdir");
    let paths = RuntimePaths::from_root(temp.path());
    paths.ensure_dirs().expect("ensure_dirs");

    let mut conn = store::open_writer_connection(paths.db_path()).expect("open writer");
    let game = store::add_game(
        &mut conn,
        NewGame {
            display_name: "To Remove".to_owned(),
            exe_paths: vec![r"C:\Games\Remove\game.exe".to_owned()],
            steam_app_id: None,
            cover_path: Some("covers/shared.png".to_owned()),
            cover_source: Some(CoverSource::Manual),
            comment: String::new(),
        },
    )
    .expect("add game");

    conn.execute(
        "INSERT INTO sessions (id, game_id, started_mono, ended_mono, duration_s, degraded, imported, import_source, created_at)
         VALUES (?1, ?2, 100, 2100, 2, 0, 0, NULL, 100)",
        rusqlite::params![new_guid(), game.id],
    )
    .expect("insert session");

    let removed = store::remove_game(&mut conn, &game.id).expect("remove_game");
    assert_eq!(removed.cover_path.as_deref(), Some("covers/shared.png"));
    assert!(!removed.cover_still_referenced);

    assert!(store::get_game(&conn, &game.id).expect("get_game").is_none());
    let remaining_sessions: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sessions WHERE game_id = ?1",
            [&game.id],
            |r| r.get(0),
        )
        .expect("count sessions");
    assert_eq!(remaining_sessions, 0);
}

#[test]
fn failed_migration_restores_pre_migration_database() {
    let temp = TempDir::new().expect("tempdir");
    let paths = RuntimePaths::from_root(temp.path());
    paths.ensure_dirs().expect("ensure_dirs");

    let mut conn = store::open_writer_connection(paths.db_path()).expect("open writer");
    store::save_settings(
        &mut conn,
        &AppSettings {
            theme: ThemeMode::Light,
            ..AppSettings::default()
        },
    )
    .expect("save settings");
    drop(conn);

    let broken_migrations = [
        MIGRATIONS[0],
        Migration {
            version: 2,
            name: "0002_broken",
            sql: "ALTER TABLE games ADD COLUMN extra TEXT; INVALID SQL SYNTAX HERE;",
        },
    ];

    let err = run_migrations(paths.db_path(), &broken_migrations)
        .expect_err("broken migration should fail");
    assert!(matches!(err, CoreError::Database(_)));

    let reader = store::open_reader_connection(paths.db_path()).expect("open reader after rollback");
    let settings = store::get_settings(&reader).expect("get_settings");
    assert_eq!(settings.theme, ThemeMode::Light);
}

#[test]
fn writer_pipeline_propagates_validation_errors_and_persists_profile_and_settings() {
    let temp = TempDir::new().expect("tempdir");
    let paths = RuntimePaths::from_root(temp.path());
    paths.ensure_dirs().expect("ensure_dirs");

    let (writer, join) =
        spawn_writer_thread(paths.db_path().to_path_buf()).expect("spawn writer");

    let err = writer
        .add_game(NewGame {
            display_name: "   ".to_owned(),
            exe_paths: vec![r"C:\Games\x.exe".to_owned()],
            steam_app_id: None,
            cover_path: None,
            cover_source: None,
            comment: String::new(),
        })
        .expect_err("empty name should fail");
    assert!(matches!(err, CoreError::Validation(_)));

    writer
        .upsert_profile(Profile {
            display_name: Some("Soheil".to_owned()),
            slug: Some("soheil".to_owned()),
            avatar_path: None,
            bio: Some("Local-first gamer".to_owned()),
            telegram_username: Some("soheil_channel".to_owned()),
        })
        .expect("upsert_profile");

    writer
        .save_settings(AppSettings {
            restore_on_game_exit: true,
            ..AppSettings::default()
        })
        .expect("save_settings");

    writer.checkpoint_wal().expect("checkpoint_wal");
    writer.shutdown().expect("shutdown");
    join.join().expect("join writer");

    let reader = store::open_reader_connection(paths.db_path()).expect("open reader");
    let profile = store::get_profile(&reader).expect("get_profile");
    assert_eq!(profile.slug.as_deref(), Some("soheil"));

    let settings = store::get_settings(&reader).expect("get_settings");
    assert!(settings.auto_tray_on_game);
    assert!(settings.restore_on_game_exit);
}

#[test]
fn secret_store_isolates_and_redacts_secrets() {
    let secrets = MemorySecretStore::default();
    let token = SecretValue::new("cf_test_secret_token").expect("secret");
    assert_eq!(format!("{token:?}"), "SecretValue([REDACTED])");

    secrets
        .set(SecretKey::CloudflareApiToken, &token)
        .expect("set secret");
    let loaded = secrets
        .get(SecretKey::CloudflareApiToken)
        .expect("get secret")
        .expect("present");
    assert_eq!(loaded.expose(), "cf_test_secret_token");

    secrets
        .delete(SecretKey::CloudflareApiToken)
        .expect("delete secret");
    assert!(
        secrets
            .get(SecretKey::CloudflareApiToken)
            .expect("get after delete")
            .is_none()
    );
}
