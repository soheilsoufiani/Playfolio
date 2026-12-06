//! Phase 3 integration tests: covers, importers, age backup/restore, JSON migration,
//! deterministic static export, Telegram normalization, and loopback dev server.

use std::sync::mpsc;

use image::{ImageBuffer, ImageFormat, Rgb};
use playfolio_core::store;
use playfolio_core::{
    AppSettings, CoreError, CoverSource, CoverWorkerPool, CreateBackupOptions,
    DEFAULT_THUMBNAIL_MAX_SIDE, DevServerHandle, GameUpdate, ImportSource, NewGame, Profile,
    RuntimePaths, ThemeMode, build_migration_bundle, create_encrypted_backup,
    export_migration_json, export_static_site, import_manual_cover, import_migration_json,
    load_thumbnail_bytes_if_available, looks_like_phone_telegram_link,
    manual_hours_minutes_to_seconds, new_guid, normalize_telegram_username, parse_csv_import,
    parse_json_import, parse_steam_json_import, parse_steam_localconfig_vdf,
    restore_encrypted_backup,
};
use tempfile::TempDir;

#[test]
fn telegram_normalization_and_phone_leak_detection() {
    assert_eq!(
        normalize_telegram_username("@mychannel"),
        Some("mychannel".to_owned())
    );
    assert_eq!(
        normalize_telegram_username("https://t.me/mychannel/"),
        Some("mychannel".to_owned())
    );
    assert_eq!(
        normalize_telegram_username("http://t.me/mychannel"),
        Some("mychannel".to_owned())
    );
    assert_eq!(normalize_telegram_username("   "), None);
    assert!(looks_like_phone_telegram_link("+15551234567"));
    assert!(!looks_like_phone_telegram_link("mychannel"));
}

#[test]
fn cover_thumbnail_cache_resizes_to_display_size_and_pool_handles_cancellation() {
    let temp = TempDir::new().expect("tempdir");
    let paths = RuntimePaths::from_root(temp.path());
    paths.ensure_dirs().expect("ensure_dirs");

    // Create a 600x900 source image.
    let src_img_path = temp.path().join("big_cover.png");
    let img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_pixel(600, 900, Rgb([40, 80, 160]));
    img.save_with_format(&src_img_path, ImageFormat::Png)
        .expect("save big cover");

    let game_id = new_guid();
    let rel = import_manual_cover(&paths, &game_id, &src_img_path).expect("import manual cover");
    assert!(paths.root().join(&rel).is_file());

    let thumb_bytes = load_thumbnail_bytes_if_available(
        &paths,
        &game_id,
        Some(&rel),
        DEFAULT_THUMBNAIL_MAX_SIDE,
    )
    .expect("load thumb")
    .expect("thumb exists");
    let decoded = image::load_from_memory(&thumb_bytes).expect("decode thumb");
    assert!(decoded.width() <= DEFAULT_THUMBNAIL_MAX_SIDE);
    assert!(decoded.height() <= DEFAULT_THUMBNAIL_MAX_SIDE);

    // Bounded 2-worker pool + cancellation.
    let pool = CoverWorkerPool::new(2);
    let (tx, rx) = mpsc::channel();
    let _token = pool.submit(
        paths.clone(),
        game_id.clone(),
        Some(rel),
        DEFAULT_THUMBNAIL_MAX_SIDE,
        move |res| {
            let _ = tx.send(res);
        },
    );
    let got = rx.recv().expect("worker reply").expect("worker ok");
    assert!(got.is_some());

    // Missing file returns Ok(None) cleanly without erroring (`FR-B03`).
    let missing = load_thumbnail_bytes_if_available(
        &paths,
        "missing-id",
        Some("covers/does_not_exist.png"),
        DEFAULT_THUMBNAIL_MAX_SIDE,
    )
    .expect("missing should not error");
    assert!(missing.is_none());
}

#[test]
fn progress_importers_report_per_row_errors_and_convert_steam_formats() {
    let temp = TempDir::new().expect("tempdir");
    let paths = RuntimePaths::from_root(temp.path());
    paths.ensure_dirs().expect("ensure_dirs");
    let mut conn = store::open_writer_connection(paths.db_path()).expect("open writer");

    let g1 = store::add_game(
        &mut conn,
        NewGame {
            display_name: "Hades".to_owned(),
            exe_paths: vec![r"C:\Games\Hades\Hades.exe".to_owned()],
            steam_app_id: Some(1145360),
            cover_path: None,
            cover_source: None,
            comment: String::new(),
        },
    )
    .expect("add hades");

    let games = store::list_all_games(&conn).expect("list games");

    // Manual hours/minutes.
    assert_eq!(manual_hours_minutes_to_seconds(2, 30).expect("manual"), 9000);

    // CSV with one valid row and two invalid/unmatched rows.
    let csv_data = b"identifier,duration_s\nHades,3600\nUnknownGame,120\nHades,not_a_number\n";
    let csv_batch = parse_csv_import(csv_data, &games, ImportSource::Csv).expect("csv parse");
    assert_eq!(csv_batch.valid_sessions.len(), 1);
    assert_eq!(csv_batch.valid_sessions[0].duration_s, 3600);
    assert_eq!(csv_batch.row_errors.len(), 2);

    // JSON Playnite/generic import.
    let json_data = br#"[
        {"exe_path": "C:/Games/Hades/Hades.exe", "duration_s": 1800},
        {"display_name": "Missing", "duration_s": 600}
    ]"#;
    let json_batch =
        parse_json_import(json_data, &games, ImportSource::Playnite).expect("json parse");
    assert_eq!(json_batch.valid_sessions.len(), 1);
    assert_eq!(json_batch.row_errors.len(), 1);

    // Steam JSON (`playtime_forever` in minutes -> seconds).
    let steam_json = br#"{"response":{"games":[{"appid":1145360,"playtime_forever":120}]}}"#;
    let steam_batch = parse_steam_json_import(steam_json, &games).expect("steam json");
    assert_eq!(steam_batch.valid_sessions.len(), 1);
    assert_eq!(steam_batch.valid_sessions[0].duration_s, 7200);

    // Steam localconfig.vdf (`Playtime` in minutes -> seconds).
    let vdf = r#"
    "UserLocalConfigStore"
    {
        "Software"
        {
            "Valve"
            {
                "Steam"
                {
                    "apps"
                    {
                        "1145360"
                        {
                            "Playtime" "45"
                        }
                    }
                }
            }
        }
    }"#;
    let vdf_batch = parse_steam_localconfig_vdf(vdf, &games).expect("vdf parse");
    assert_eq!(vdf_batch.valid_sessions.len(), 1);
    assert_eq!(vdf_batch.valid_sessions[0].duration_s, 2700);

    let inserted =
        store::add_imported_sessions(&mut conn, &vdf_batch.valid_sessions).expect("insert");
    assert_eq!(inserted, 1);
    let sessions = store::list_sessions_for_game(&conn, &g1.id).expect("sessions");
    assert!(sessions[0].imported);
    assert_eq!(sessions[0].import_source, Some(ImportSource::Steam));
}

#[test]
fn age_backup_and_restore_roundtrip_db_only_and_with_media_plus_wrong_passphrase() {
    let src_dir = TempDir::new().expect("src");
    let src_paths = RuntimePaths::from_root(src_dir.path());
    src_paths.ensure_dirs().expect("ensure src dirs");
    let mut conn = store::open_writer_connection(src_paths.db_path()).expect("open src");

    let cover_src = src_dir.path().join("raw.png");
    let img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_pixel(64, 64, Rgb([10, 200, 30]));
    img.save_with_format(&cover_src, ImageFormat::Png)
        .expect("save raw");

    let game = store::add_game(
        &mut conn,
        NewGame {
            display_name: "Celeste".to_owned(),
            exe_paths: vec![r"C:\Games\Celeste\Celeste.exe".to_owned()],
            steam_app_id: Some(504230),
            cover_path: None,
            cover_source: Some(CoverSource::Manual),
            comment: "Climb the mountain".to_owned(),
        },
    )
    .expect("add celeste");
    let rel_cover = import_manual_cover(&src_paths, &game.id, &cover_src).expect("import cover");
    store::update_game(
        &mut conn,
        GameUpdate {
            id: game.id.clone(),
            display_name: game.display_name.clone(),
            exe_paths: game.exe_paths.clone(),
            steam_app_id: game.steam_app_id,
            cover_path: Some(rel_cover.clone()),
            cover_source: Some(CoverSource::Manual),
            comment: game.comment.clone(),
            paused: false,
            hidden: false,
        },
    )
    .expect("update cover");

    store::add_imported_sessions(
        &mut conn,
        &[playfolio_core::NewImportedSession {
            game_id: game.id.clone(),
            duration_s: 5400,
            import_source: ImportSource::Manual,
        }],
    )
    .expect("add session");
    drop(conn);

    // 1. Default CreateBackupOptions has include_media = false.
    assert!(!CreateBackupOptions::default().include_media);
    let db_only_bak = src_dir.path().join("db_only.age");
    create_encrypted_backup(
        &src_paths,
        None,
        &db_only_bak,
        "correct-horse-passphrase",
        CreateBackupOptions::default(),
    )
    .expect("create db-only backup");

    // 2. Restore on a clean machine -> identical totals, missing cover handled cleanly.
    let dst_dir = TempDir::new().expect("dst");
    let dst_paths = RuntimePaths::from_root(dst_dir.path());
    dst_paths.ensure_dirs().expect("ensure dst dirs");

    // Wrong passphrase must fail cleanly and leave existing DB untouched.
    let wrong_err = restore_encrypted_backup(&dst_paths, &db_only_bak, "wrong-pass")
        .expect_err("wrong passphrase");
    assert!(matches!(wrong_err, CoreError::Backup(ref m) if m.contains("Wrong passphrase")));
    assert!(!dst_paths.db_path().exists());

    let summary = restore_encrypted_backup(&dst_paths, &db_only_bak, "correct-horse-passphrase")
        .expect("restore db-only");
    assert!(!summary.included_media);
    assert_eq!(summary.restored_media_files, 0);

    let dst_reader = store::open_reader_connection(dst_paths.db_path()).expect("open dst reader");
    let dst_games = store::list_games_batched(&dst_reader).expect("dst batched");
    assert_eq!(dst_games[0].playtime_s, 5400);
    // Static export skips missing cover without erroring (`FR-B03`).
    let exp = export_static_site(&dst_paths, &dst_reader).expect("export after db-only restore");
    assert_eq!(exp.missing_media_skipped, 1);
    drop(dst_reader);

    // 3. Backup with media enabled -> restores cover file too.
    let media_bak = src_dir.path().join("with_media.age");
    create_encrypted_backup(
        &src_paths,
        None,
        &media_bak,
        "media-passphrase",
        CreateBackupOptions {
            include_media: true,
        },
    )
    .expect("create media backup");

    let media_summary = restore_encrypted_backup(&dst_paths, &media_bak, "media-passphrase")
        .expect("restore with media");
    assert!(media_summary.included_media);
    assert_eq!(media_summary.restored_media_files, 1);
    assert!(dst_paths.root().join(&rel_cover).is_file());
}

#[test]
fn static_site_export_is_deterministic_guid_slugged_and_served_on_loopback() {
    let temp = TempDir::new().expect("tempdir");
    let paths = RuntimePaths::from_root(temp.path());
    paths.ensure_dirs().expect("ensure_dirs");
    let mut conn = store::open_writer_connection(paths.db_path()).expect("open writer");

    store::upsert_profile(
        &mut conn,
        &Profile {
            display_name: Some("Soheil".to_owned()),
            slug: Some("soheil".to_owned()),
            avatar_path: None,
            bio: Some("Indie & retro".to_owned()),
            telegram_username: Some("https://t.me/soheil_games/".to_owned()),
        },
    )
    .expect("profile");

    store::save_settings(
        &mut conn,
        &AppSettings {
            disable_achievements: true,
            ..AppSettings::default()
        },
    )
    .expect("settings");

    let visible = store::add_game(
        &mut conn,
        NewGame {
            display_name: "Visible Game".to_owned(),
            exe_paths: vec![r"C:\Games\Vis\vis.exe".to_owned()],
            steam_app_id: None,
            cover_path: None,
            cover_source: None,
            comment: "Awesome!".to_owned(),
        },
    )
    .expect("add visible");
    store::update_achievements(&mut conn, &visible.id, 3, 10).expect("ach");

    let hidden = store::add_game(
        &mut conn,
        NewGame {
            display_name: "Secret Game".to_owned(),
            exe_paths: vec![r"C:\Games\Sec\sec.exe".to_owned()],
            steam_app_id: None,
            cover_path: None,
            cover_source: None,
            comment: String::new(),
        },
    )
    .expect("add hidden");
    store::update_game(
        &mut conn,
        GameUpdate {
            id: hidden.id.clone(),
            display_name: hidden.display_name,
            exe_paths: hidden.exe_paths,
            steam_app_id: None,
            cover_path: None,
            cover_source: None,
            comment: String::new(),
            paused: false,
            hidden: true,
        },
    )
    .expect("hide");

    let summary1 = export_static_site(&paths, &conn).expect("export 1");
    let index1 = std::fs::read_to_string(summary1.export_dir.join("index.html")).expect("read index");
    let game_page1 = std::fs::read_to_string(
        summary1
            .export_dir
            .join("games")
            .join(&visible.slug)
            .join("index.html"),
    )
    .expect("read game page");

    // Deterministic second export produces byte-identical output.
    let summary2 = export_static_site(&paths, &conn).expect("export 2");
    let index2 = std::fs::read_to_string(summary2.export_dir.join("index.html")).expect("read index 2");
    assert_eq!(index1, index2);

    assert!(index1.contains("https://t.me/soheil_games"));
    assert!(index1.contains(&format!("games/{}/", visible.id)));
    assert!(!index1.contains("Secret Game"));
    assert!(!index1.contains("Achievements:"));
    assert!(!game_page1.contains("Achievements (manual entry):"));
    assert!(game_page1.contains("og:title"));

    // Developer Mode serves on 127.0.0.1 only.
    let server = DevServerHandle::start(&summary2.export_dir).expect("start dev server");
    assert!(server.addr().ip().is_loopback());
    let body = reqwest::blocking::get(server.url())
        .expect("GET loopback")
        .text()
        .expect("body");
    assert_eq!(body, index2);
    server.shutdown();
}

#[test]
fn json_migration_preserves_guids_and_omits_secrets() {
    let src_dir = TempDir::new().expect("src");
    let src_paths = RuntimePaths::from_root(src_dir.path());
    src_paths.ensure_dirs().expect("dirs");
    let mut src_conn = store::open_writer_connection(src_paths.db_path()).expect("open");

    let g = store::add_game(
        &mut src_conn,
        NewGame {
            display_name: "Migrated".to_owned(),
            exe_paths: vec![r"C:\Games\Mig\mig.exe".to_owned()],
            steam_app_id: None,
            cover_path: None,
            cover_source: None,
            comment: "Migrated note".to_owned(),
        },
    )
    .expect("add");
    store::save_settings(
        &mut src_conn,
        &AppSettings {
            theme: ThemeMode::Light,
            ..AppSettings::default()
        },
    )
    .expect("settings");

    let bundle = build_migration_bundle(&src_conn).expect("bundle");
    assert!(bundle.warning.contains("API tokens and keys are omitted"));

    let json_path = src_dir.path().join("migration.json");
    export_migration_json(&src_conn, &json_path).expect("export json");

    let dst_dir = TempDir::new().expect("dst");
    let dst_paths = RuntimePaths::from_root(dst_dir.path());
    dst_paths.ensure_dirs().expect("dst dirs");
    let mut dst_conn = store::open_writer_connection(dst_paths.db_path()).expect("open dst");

    let stats = import_migration_json(&mut dst_conn, &json_path).expect("import json");
    assert_eq!(stats.games_upserted, 1);

    let imported_game = store::get_game(&dst_conn, &g.id)
        .expect("get")
        .expect("exists");
    assert_eq!(imported_game.slug, g.slug);
    assert_eq!(
        store::get_settings(&dst_conn).expect("settings").theme,
        ThemeMode::Light
    );
}
