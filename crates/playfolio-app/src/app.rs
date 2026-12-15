//! Slint UI controller, window lifecycle (create on demand / destroy on close-to-tray),
//! and background worker wiring (SRS §3.1, §4.10, §8).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use playfolio_core::{
    AppSettings, AutoTrayAction, CoverSource, CoverWorkerPool, CreateBackupOptions,
    DEFAULT_THUMBNAIL_MAX_SIDE, DevServerHandle, GameUpdate, ImportSource, KeyringSecretStore,
    NewGame, NewImportedSession, Profile, PublishStatus, RuntimePaths, SecretKey, SecretStore,
    SecretValue, SessionEvent, ThemeMode, TrackerEvent, TrackerHandle, TrackerNotification,
    cleanup_game_media_files, create_encrypted_backup, export_migration_json, export_static_site,
    fetch_cover_for_game, import_manual_cover, import_migration_json, list_cloudflare_accounts,
    manual_hours_minutes_to_seconds, normalize_telegram_username, parse_csv_import,
    parse_json_import, parse_steam_json_import, parse_steam_localconfig_vdf,
    publish_to_cloudflare_pages, restore_encrypted_backup, store,
};
use slint::{CloseRequestResponse, ComponentHandle, Image, ModelRc, SharedPixelBuffer, VecModel};

use crate::autostart::sync_windows_autostart;
use crate::renderer::{ActiveRenderer, show_native_fatal_dialog};
use crate::tray::TrayHandle;

slint::include_modules!();

/// Shared non-UI application state surviving `MainWindow` destruction in tray-only mode.
pub struct AppContext {
    pub paths: RuntimePaths,
    pub renderer: ActiveRenderer,
    pub tracker: TrackerHandle,
    pub secrets: KeyringSecretStore,
    pub cover_pool: CoverWorkerPool,
    pub tray: Mutex<Option<TrayHandle>>,
    pub dev_server: Mutex<Option<DevServerHandle>>,
    pub publish_status: Mutex<PublishStatus>,
    pub active_window: Rc<RefCell<Option<MainWindow>>>,
    pub global_paused: Mutex<bool>,
}

impl AppContext {
    /// Opens or shows the `MainWindow` (recreating it if destroyed on close-to-tray).
    ///
    /// When `automatic_restore` is true (`FR-TR07`), avoids stealing focus.
    pub fn show_window(self: &Rc<Self>, automatic_restore: bool) {
        if let Some(win) = self.active_window.borrow().as_ref() {
            if !automatic_restore {
                let _ = win.show();
            }
            return;
        }

        match self.build_window() {
            Ok(win) => {
                if let Err(err) = win.show() {
                    show_native_fatal_dialog(
                        "Playfolio Display Error",
                        &format!("Failed to open Playfolio window: {err}"),
                    );
                    return;
                }
                *self.active_window.borrow_mut() = Some(win);
            }
            Err(err) => {
                show_native_fatal_dialog(
                    "Playfolio Display Error",
                    &format!("No usable graphics renderer could initialize: {err}"),
                );
            }
        }
    }

    /// Destroys the `MainWindow` completely, releasing GPU/GL context and textures (`FR-TR02`).
    pub fn destroy_window(self: &Rc<Self>) {
        let win = self.active_window.borrow_mut().take();
        drop(win);
    }

    /// Handles a notification emitted by the Tracker worker thread.
    pub fn handle_tracker_notification(self: &Rc<Self>, note: TrackerNotification) {
        match note {
            TrackerNotification::AutoTray(AutoTrayAction::HideToTray { .. }) => {
                self.destroy_window();
            }
            TrackerNotification::AutoTray(AutoTrayAction::RestoreWindow { .. }) => {
                self.show_window(true);
                let _ = self.tracker.send_event(TrackerEvent::AutoRestoreCompleted);
            }
            TrackerNotification::Session(SessionEvent::Ended { .. }) => {
                self.maybe_refresh_open_window();
                self.maybe_auto_publish_background();
            }
            TrackerNotification::Session(SessionEvent::Started { .. }) => {
                self.maybe_refresh_open_window();
            }
            TrackerNotification::FatalError(msg) => {
                if let Some(win) = self.active_window.borrow().as_ref() {
                    win.set_banner_is_error(true);
                    win.set_banner_message(format!("Tracker error: {msg}").into());
                }
            }
        }
    }

    fn maybe_refresh_open_window(self: &Rc<Self>) {
        if let Some(win) = self.active_window.borrow().as_ref() {
            let _ = populate_library_from_db(self, win);
        }
    }

    fn maybe_auto_publish_background(self: &Rc<Self>) {
        let Ok(reader) = store::open_reader_connection(self.paths.db_path()) else {
            return;
        };
        let Ok(settings) = store::get_settings(&reader) else {
            return;
        };
        if !settings.auto_publish_after_session {
            return;
        }
        let Ok(profile) = store::get_profile(&reader) else {
            return;
        };
        let Some(slug) = profile.slug.filter(|s| !s.trim().is_empty()) else {
            return;
        };

        let ctx = Rc::downgrade(self);
        let paths = self.paths.clone();
        std::thread::Builder::new()
            .name("playfolio-autopublish".to_owned())
            .spawn(move || {
                let res = (|| -> playfolio_core::Result<String> {
                    let conn = store::open_reader_connection(paths.db_path())?;
                    let export = export_static_site(&paths, &conn)?;
                    let secrets = KeyringSecretStore;
                    let accounts = list_cloudflare_accounts(&secrets)?;
                    let account = accounts.first().ok_or_else(|| {
                        playfolio_core::CoreError::Validation(
                            "No Cloudflare account found for API token".to_owned(),
                        )
                    })?;
                    let pub_res = publish_to_cloudflare_pages(
                        &secrets,
                        &account.id,
                        &slug,
                        &export.export_dir,
                    )?;
                    Ok(pub_res.url)
                })();

                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ctx) = ctx.upgrade() else {
                        return;
                    };
                    match res {
                        Ok(url) => {
                            if let Ok(mut st) = ctx.publish_status.lock() {
                                *st = PublishStatus::Published { url: url.clone() };
                            }
                            if let Some(win) = ctx.active_window.borrow().as_ref() {
                                win.set_last_publish_url(url.into());
                                win.set_publish_status_is_error(false);
                                win.set_publish_status_badge("Auto-published successfully.".into());
                            }
                        }
                        Err(err) => {
                            // Non-intrusive status badge only, never modal dialog (`FR-W07`).
                            let msg = format!("Auto-publish failed: {err}");
                            if let Ok(mut st) = ctx.publish_status.lock() {
                                *st = PublishStatus::BackgroundFailed {
                                    message: msg.clone(),
                                };
                            }
                            if let Some(win) = ctx.active_window.borrow().as_ref() {
                                win.set_publish_status_is_error(true);
                                win.set_publish_status_badge(msg.into());
                            }
                        }
                    }
                });
            });
    }

    fn build_window(self: &Rc<Self>) -> anyhow::Result<MainWindow> {
        let win = MainWindow::new()?;
        win.set_active_renderer_name(self.renderer.as_str().into());
        win.set_export_dir_path(self.paths.export_dir().to_string_lossy().as_ref().into());

        // First paint = one batched SQLite query + profile/settings (`§3.3` rule 2, `§8.3`).
        populate_initial_state(self, &win)?;

        // Destroy window on close-to-tray (`FR-TR02`).
        {
            let ctx = Rc::clone(self);
            win.window().on_close_requested(move || {
                let _ = ctx.tracker.send_event(TrackerEvent::UserManualClose);
                let ctx_drop = Rc::clone(&ctx);
                let _ = slint::invoke_from_event_loop(move || {
                    ctx_drop.destroy_window();
                });
                CloseRequestResponse::HideWindow
            });
        }

        self.bind_wizard_callbacks(&win);
        self.bind_library_and_game_callbacks(&win);
        self.bind_settings_and_backup_callbacks(&win);
        self.bind_publish_callbacks(&win);

        Ok(win)
    }

    fn bind_wizard_callbacks(self: &Rc<Self>, win: &MainWindow) {
        let weak = win.as_weak();
        win.on_wizard_pick_exe(move || {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Game Executable", &["exe"])
                .pick_file()
                && let Some(w) = weak.upgrade()
            {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Game")
                    .to_owned();
                w.set_wizard_game_exe(path.to_string_lossy().as_ref().into());
                if w.get_wizard_game_name().trim().is_empty() {
                    w.set_wizard_game_name(stem.into());
                }
            }
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_wizard_finish(move |slug, name, exe, tg| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let slug_opt = non_empty_opt(&slug);
            let tg_opt = normalize_telegram_username(&tg);
            let profile = Profile {
                display_name: slug_opt.clone(),
                slug: slug_opt,
                avatar_path: None,
                bio: None,
                telegram_username: tg_opt,
            };
            if let Err(err) = ctx.tracker.writer.upsert_profile(profile) {
                set_banner(&w, true, &err.to_string());
                return;
            }
            if !exe.trim().is_empty() {
                let display = if name.trim().is_empty() {
                    Path::new(exe.as_str())
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Game")
                        .to_owned()
                } else {
                    name.to_string()
                };
                if let Err(err) = ctx.tracker.writer.add_game(NewGame {
                    display_name: display,
                    exe_paths: vec![exe.to_string()],
                    steam_app_id: None,
                    cover_path: None,
                    cover_source: None,
                    comment: String::new(),
                }) {
                    set_banner(&w, true, &err.to_string());
                    return;
                }
            }
            w.set_show_wizard(false);
            let _ = populate_initial_state(&ctx, &w);
        });

        let weak = win.as_weak();
        win.on_wizard_skip(move || {
            if let Some(w) = weak.upgrade() {
                w.set_show_wizard(false);
            }
        });
    }

    fn bind_library_and_game_callbacks(self: &Rc<Self>, win: &MainWindow) {
        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_search_changed(move |_| {
            if let Some(w) = weak.upgrade() {
                let _ = populate_library_from_db(&ctx, &w);
            }
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_sort_changed(move |_| {
            if let Some(w) = weak.upgrade() {
                let _ = populate_library_from_db(&ctx, &w);
            }
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_open_game_page(move |game_id| {
            if let Some(w) = weak.upgrade() {
                if let Err(err) = populate_game_detail(&ctx, &w, game_id.as_str()) {
                    set_banner(&w, true, &err.to_string());
                } else {
                    w.set_active_screen(1);
                }
            }
        });

        // Add Game
        let weak = win.as_weak();
        win.on_pick_add_exe(move || {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Game Executable", &["exe"])
                .pick_file()
                && let Some(w) = weak.upgrade()
            {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Game")
                    .to_owned();
                w.set_add_exe_path(path.to_string_lossy().as_ref().into());
                if w.get_add_name().trim().is_empty() {
                    w.set_add_name(stem.into());
                }
            }
        });

        let weak = win.as_weak();
        win.on_pick_add_cover(move || {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Image", &["png", "jpg", "jpeg", "webp"])
                .pick_file()
                && let Some(w) = weak.upgrade()
            {
                w.set_add_cover_path(path.to_string_lossy().as_ref().into());
            }
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_submit_add_game(move |name, exe, app_id_str, cover_src, comment| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let steam_app_id = app_id_str.trim().parse::<i64>().ok();
            let created = match ctx.tracker.writer.add_game(NewGame {
                display_name: name.to_string(),
                exe_paths: vec![exe.to_string()],
                steam_app_id,
                cover_path: None,
                cover_source: None,
                comment: comment.to_string(),
            }) {
                Ok(g) => g,
                Err(err) => {
                    set_banner(&w, true, &err.to_string());
                    return;
                }
            };

            if !cover_src.trim().is_empty()
                && let Ok(rel) =
                    import_manual_cover(&ctx.paths, &created.id, Path::new(cover_src.as_str()))
            {
                let _ = ctx.tracker.writer.update_game(GameUpdate {
                    id: created.id.clone(),
                    display_name: created.display_name,
                    exe_paths: created.exe_paths,
                    steam_app_id: created.steam_app_id,
                    cover_path: Some(rel),
                    cover_source: Some(CoverSource::Manual),
                    comment: created.comment,
                    paused: created.paused,
                    hidden: created.hidden,
                });
            }

            w.set_add_name("".into());
            w.set_add_exe_path("".into());
            w.set_add_steam_app_id("".into());
            w.set_add_cover_path("".into());
            w.set_add_comment("".into());
            w.set_active_screen(0);
            let _ = populate_library_from_db(&ctx, &w);
            set_banner(&w, false, "Game added.");
        });

        // Edit / Save Game
        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_save_game_edits(move |id, name, exe_multi, app_id_str, comment, paused, hidden| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let exe_paths: Vec<String> = exe_multi
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect();
            let steam_app_id = app_id_str.trim().parse::<i64>().ok();

            let Ok(reader) = store::open_reader_connection(ctx.paths.db_path()) else {
                return;
            };
            let Ok(Some(existing)) = store::get_game(&reader, id.as_str()) else {
                return;
            };

            match ctx.tracker.writer.update_game(GameUpdate {
                id: id.to_string(),
                display_name: name.to_string(),
                exe_paths,
                steam_app_id,
                cover_path: existing.cover_path,
                cover_source: existing.cover_source,
                comment: comment.to_string(),
                paused,
                hidden,
            }) {
                Ok(_) => {
                    let _ = populate_library_from_db(&ctx, &w);
                    let _ = populate_game_detail(&ctx, &w, id.as_str());
                    set_banner(&w, false, "Game changes saved.");
                }
                Err(err) => set_banner(&w, true, &err.to_string()),
            }
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_save_game_achievements(move |id, unlocked_s, total_s| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let Ok(unlocked) = unlocked_s.trim().parse::<u32>() else {
                set_banner(&w, true, "Unlocked count must be a non-negative number.");
                return;
            };
            let Ok(total) = total_s.trim().parse::<u32>() else {
                set_banner(&w, true, "Total count must be a non-negative number.");
                return;
            };
            match ctx
                .tracker
                .writer
                .update_achievements(id.to_string(), unlocked, total)
            {
                Ok(()) => {
                    let _ = populate_library_from_db(&ctx, &w);
                    let _ = populate_game_detail(&ctx, &w, id.as_str());
                    set_banner(&w, false, "Achievements updated.");
                }
                Err(err) => set_banner(&w, true, &err.to_string()),
            }
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_pick_game_cover(move |id| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let Some(src) = rfd::FileDialog::new()
                .add_filter("Image", &["png", "jpg", "jpeg", "webp"])
                .pick_file()
            else {
                return;
            };
            match import_manual_cover(&ctx.paths, id.as_str(), &src) {
                Ok(rel) => {
                    if let Ok(reader) = store::open_reader_connection(ctx.paths.db_path())
                        && let Ok(Some(g)) = store::get_game(&reader, id.as_str())
                    {
                        let _ = ctx.tracker.writer.update_game(GameUpdate {
                            id: g.id,
                            display_name: g.display_name,
                            exe_paths: g.exe_paths,
                            steam_app_id: g.steam_app_id,
                            cover_path: Some(rel),
                            cover_source: Some(CoverSource::Manual),
                            comment: g.comment,
                            paused: g.paused,
                            hidden: g.hidden,
                        });
                    }
                    let _ = populate_library_from_db(&ctx, &w);
                    let _ = populate_game_detail(&ctx, &w, id.as_str());
                }
                Err(err) => set_banner(&w, true, &err.to_string()),
            }
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_refresh_game_cover(move |id| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let Ok(reader) = store::open_reader_connection(ctx.paths.db_path()) else {
                return;
            };
            let Ok(Some(g)) = store::get_game(&reader, id.as_str()) else {
                return;
            };
            let Ok(settings) = store::get_settings(&reader) else {
                return;
            };
            match fetch_cover_for_game(
                &ctx.paths,
                &ctx.secrets,
                &g.id,
                &g.display_name,
                g.steam_app_id,
                settings.cover_auto_fetch,
            ) {
                Ok(Some((rel, src))) => {
                    let _ = ctx.tracker.writer.update_game(GameUpdate {
                        id: g.id.clone(),
                        display_name: g.display_name,
                        exe_paths: g.exe_paths,
                        steam_app_id: g.steam_app_id,
                        cover_path: Some(rel),
                        cover_source: Some(src),
                        comment: g.comment,
                        paused: g.paused,
                        hidden: g.hidden,
                    });
                    let _ = populate_library_from_db(&ctx, &w);
                    let _ = populate_game_detail(&ctx, &w, &g.id);
                    set_banner(&w, false, "Cover refreshed.");
                }
                Ok(None) => set_banner(&w, false, "No cover found (or Cover auto-fetch is OFF)."),
                Err(err) => set_banner(&w, true, &err.to_string()),
            }
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_import_manual_playtime(move |id, hours_s, mins_s| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let hours = hours_s.trim().parse::<u32>().unwrap_or(0);
            let mins = mins_s.trim().parse::<u32>().unwrap_or(0);
            match manual_hours_minutes_to_seconds(hours, mins) {
                Ok(secs) => {
                    if let Err(err) = ctx.tracker.writer.import_sessions(vec![NewImportedSession {
                        game_id: id.to_string(),
                        duration_s: secs,
                        import_source: ImportSource::Manual,
                    }]) {
                        set_banner(&w, true, &err.to_string());
                        return;
                    }
                    let _ = populate_library_from_db(&ctx, &w);
                    let _ = populate_game_detail(&ctx, &w, id.as_str());
                    set_banner(&w, false, "Imported prior playtime.");
                }
                Err(err) => set_banner(&w, true, &err.to_string()),
            }
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_confirm_remove_game(move |id| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            match ctx.tracker.writer.remove_game(id.to_string()) {
                Ok(assets) => {
                    cleanup_game_media_files(
                        &ctx.paths,
                        id.as_str(),
                        assets.cover_path.as_deref(),
                        assets.cover_still_referenced,
                    );
                    w.set_active_screen(0);
                    let _ = populate_library_from_db(&ctx, &w);
                    set_banner(&w, false, "Game removed from Playfolio.");
                }
                Err(err) => set_banner(&w, true, &err.to_string()),
            }
        });
    }

    fn bind_settings_and_backup_callbacks(self: &Rc<Self>, win: &MainWindow) {
        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_pick_profile_avatar(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            if let Some(src) = rfd::FileDialog::new()
                .add_filter("Image", &["png", "jpg", "jpeg", "webp"])
                .pick_file()
            {
                let _ = ctx.paths.ensure_dirs();
                let ext = src
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("png")
                    .to_ascii_lowercase();
                let rel = format!("covers/avatar.{ext}");
                let dest = ctx.paths.root().join(&rel);
                if std::fs::copy(&src, &dest).is_ok() {
                    w.set_profile_avatar_path(rel.into());
                }
            }
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_save_profile(move |name, slug, avatar, bio, tg| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let normalized_tg = normalize_telegram_username(&tg);
            w.set_profile_telegram(normalized_tg.clone().unwrap_or_default().into());
            let profile = Profile {
                display_name: non_empty_opt(&name),
                slug: non_empty_opt(&slug),
                avatar_path: non_empty_opt(&avatar),
                bio: non_empty_opt(&bio),
                telegram_username: normalized_tg,
            };
            match ctx.tracker.writer.upsert_profile(profile) {
                Ok(()) => set_banner(&w, false, "Profile saved."),
                Err(err) => set_banner(&w, true, &err.to_string()),
            }
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_save_toggles(
            move |auto_tray, restore, auto_pub, cover_fetch, start_win, disable_ach, dark| {
                let Some(w) = weak.upgrade() else {
                    return;
                };
                if let Err(err) = sync_windows_autostart(start_win) {
                    set_banner(&w, true, &err.to_string());
                    return;
                }
                let settings = AppSettings {
                    auto_tray_on_game: auto_tray,
                    restore_on_game_exit: restore,
                    auto_publish_after_session: auto_pub,
                    cover_auto_fetch: cover_fetch,
                    start_with_windows: start_win,
                    disable_achievements: disable_ach,
                    theme: if dark {
                        ThemeMode::Dark
                    } else {
                        ThemeMode::Light
                    },
                };
                match ctx.tracker.writer.save_settings(settings) {
                    Ok(()) => {
                        let _ = populate_library_from_db(&ctx, &w);
                        set_banner(&w, false, "Settings saved.");
                    }
                    Err(err) => set_banner(&w, true, &err.to_string()),
                }
            },
        );

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_save_secrets(move |cf_token, sgdb_key| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let save_one = |key: SecretKey, raw: &str| -> playfolio_core::Result<()> {
                if raw.trim().is_empty() {
                    ctx.secrets.delete(key)
                } else {
                    let val = SecretValue::new(raw.trim().to_owned())?;
                    ctx.secrets.set(key, &val)
                }
            };
            if let Err(err) = save_one(SecretKey::CloudflareApiToken, cf_token.as_str())
                .and_then(|()| save_one(SecretKey::SteamGridDbApiKey, sgdb_key.as_str()))
            {
                set_banner(&w, true, &err.to_string());
            } else {
                set_banner(&w, false, "Secrets saved in Windows Credential Manager.");
            }
        });

        // Create & Restore Backup
        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_submit_create_backup(move |include_media, passphrase| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let Some(dest) = rfd::FileDialog::new()
                .set_file_name("playfolio-backup.tar.age")
                .add_filter("Encrypted Backup", &["age"])
                .save_file()
            else {
                return;
            };
            match create_encrypted_backup(
                &ctx.paths,
                Some(&ctx.tracker.writer),
                &dest,
                passphrase.as_str(),
                CreateBackupOptions { include_media },
            ) {
                Ok(()) => set_banner(&w, false, "Encrypted backup created."),
                Err(err) => set_banner(&w, true, &err.to_string()),
            }
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_submit_restore_backup(move |passphrase| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let Some(src) = rfd::FileDialog::new()
                .add_filter("Encrypted Backup", &["age"])
                .pick_file()
            else {
                return;
            };
            match restore_encrypted_backup(&ctx.paths, &src, passphrase.as_str()) {
                Ok(_) => {
                    let _ = populate_initial_state(&ctx, &w);
                    set_banner(&w, false, "Backup restored.");
                }
                Err(err) => set_banner(&w, true, &err.to_string()),
            }
        });

        // Imports
        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_trigger_csv_import(move || {
            run_progress_import(&ctx, &weak, ImportKind::Csv);
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_trigger_json_import(move || {
            run_progress_import(&ctx, &weak, ImportKind::Json);
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_trigger_steam_vdf_import(move || {
            run_progress_import(&ctx, &weak, ImportKind::SteamVdf);
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_trigger_steam_json_import(move || {
            run_progress_import(&ctx, &weak, ImportKind::SteamJson);
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_trigger_json_migration_export(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let Some(dest) = rfd::FileDialog::new()
                .set_file_name("playfolio-migration.json")
                .add_filter("JSON", &["json"])
                .save_file()
            else {
                return;
            };
            let res = store::open_reader_connection(ctx.paths.db_path())
                .and_then(|conn| export_migration_json(&conn, &dest));
            match res {
                Ok(()) => set_banner(&w, false, "Unencrypted JSON migration exported (API secrets omitted)."),
                Err(err) => set_banner(&w, true, &err.to_string()),
            }
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_trigger_json_migration_import(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let Some(src) = rfd::FileDialog::new()
                .add_filter("JSON", &["json"])
                .pick_file()
            else {
                return;
            };
            let res = store::open_writer_connection(ctx.paths.db_path())
                .and_then(|mut conn| import_migration_json(&mut conn, &src));
            match res {
                Ok(stats) => {
                    let _ = populate_initial_state(&ctx, &w);
                    set_banner(
                        &w,
                        false,
                        &format!(
                            "Imported {} games and {} sessions.",
                            stats.games_upserted, stats.sessions_upserted
                        ),
                    );
                }
                Err(err) => set_banner(&w, true, &err.to_string()),
            }
        });
    }

    fn bind_publish_callbacks(self: &Rc<Self>, win: &MainWindow) {
        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_trigger_export(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let res = store::open_reader_connection(ctx.paths.db_path())
                .and_then(|conn| export_static_site(&ctx.paths, &conn));
            match res {
                Ok(sum) => {
                    w.set_publish_status_is_error(false);
                    w.set_publish_status_badge(
                        format!("Exported {} game pages.", sum.game_pages_written).into(),
                    );
                }
                Err(err) => {
                    w.set_publish_status_is_error(true);
                    w.set_publish_status_badge(err.to_string().into());
                }
            }
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_toggle_dev_server(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let Ok(mut guard) = ctx.dev_server.lock() else {
                return;
            };
            if let Some(srv) = guard.take() {
                srv.shutdown();
                w.set_dev_server_running(false);
                w.set_dev_server_url("".into());
                return;
            }
            let res = store::open_reader_connection(ctx.paths.db_path())
                .and_then(|conn| export_static_site(&ctx.paths, &conn))
                .and_then(|sum| DevServerHandle::start(&sum.export_dir));
            match res {
                Ok(srv) => {
                    let url = srv.url();
                    *guard = Some(srv);
                    w.set_dev_server_running(true);
                    w.set_dev_server_url(url.into());
                }
                Err(err) => set_banner(&w, true, &err.to_string()),
            }
        });

        let ctx = Rc::clone(self);
        let weak = win.as_weak();
        win.on_trigger_publish(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let Ok(reader) = store::open_reader_connection(ctx.paths.db_path()) else {
                return;
            };
            let Ok(profile) = store::get_profile(&reader) else {
                return;
            };
            let Some(slug) = profile.slug.filter(|s| !s.trim().is_empty()) else {
                set_banner(&w, true, "Set a page slug in Profile before publishing.");
                return;
            };

            w.set_publish_status_is_error(false);
            w.set_publish_status_badge("Publishing to Cloudflare Pages...".into());

            let paths = ctx.paths.clone();
            let weak_bg = weak.clone();
            std::thread::Builder::new()
                .name("playfolio-publish".to_owned())
                .spawn(move || {
                    let res = (|| -> playfolio_core::Result<String> {
                        let conn = store::open_reader_connection(paths.db_path())?;
                        let export = export_static_site(&paths, &conn)?;
                        let secrets = KeyringSecretStore;
                        let accounts = list_cloudflare_accounts(&secrets)?;
                        let account = accounts.first().ok_or_else(|| {
                            playfolio_core::CoreError::Validation(
                                "No Cloudflare account found for API token".to_owned(),
                            )
                        })?;
                        let pub_res = publish_to_cloudflare_pages(
                            &secrets,
                            &account.id,
                            &slug,
                            &export.export_dir,
                        )?;
                        Ok(pub_res.url)
                    })();

                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(w) = weak_bg.upgrade() {
                            match res {
                                Ok(url) => {
                                    w.set_last_publish_url(url.into());
                                    w.set_publish_status_is_error(false);
                                    w.set_publish_status_badge("Published!".into());
                                }
                                Err(err) => {
                                    w.set_publish_status_is_error(true);
                                    w.set_publish_status_badge(err.to_string().into());
                                }
                            }
                        }
                    });
                });
        });
    }
}

#[derive(Clone, Copy)]
enum ImportKind {
    Csv,
    Json,
    SteamVdf,
    SteamJson,
}

fn run_progress_import(ctx: &Rc<AppContext>, weak: &slint::Weak<MainWindow>, kind: ImportKind) {
    let Some(w) = weak.upgrade() else {
        return;
    };
    let Some(src) = rfd::FileDialog::new().pick_file() else {
        return;
    };
    let Ok(bytes) = std::fs::read(&src) else {
        set_banner(&w, true, "Failed to read import file.");
        return;
    };
    let Ok(reader) = store::open_reader_connection(ctx.paths.db_path()) else {
        return;
    };
    let Ok(games) = store::list_all_games(&reader) else {
        return;
    };

    let parsed = match kind {
        ImportKind::Csv => parse_csv_import(&bytes, &games, ImportSource::Csv),
        ImportKind::Json => parse_json_import(&bytes, &games, ImportSource::Playnite),
        ImportKind::SteamVdf => {
            let text = String::from_utf8_lossy(&bytes);
            parse_steam_localconfig_vdf(&text, &games)
        }
        ImportKind::SteamJson => parse_steam_json_import(&bytes, &games),
    };

    match parsed {
        Ok(batch) => {
            let skipped = batch.row_errors.len();
            match ctx.tracker.writer.import_sessions(batch.valid_sessions) {
                Ok(inserted) => {
                    let _ = populate_library_from_db(ctx, &w);
                    set_banner(
                        &w,
                        false,
                        &format!("Imported {inserted} entries ({skipped} skipped/invalid rows)."),
                    );
                }
                Err(err) => set_banner(&w, true, &err.to_string()),
            }
        }
        Err(err) => set_banner(&w, true, &err.to_string()),
    }
}

fn populate_initial_state(ctx: &Rc<AppContext>, win: &MainWindow) -> anyhow::Result<()> {
    let reader = store::open_reader_connection(ctx.paths.db_path())?;
    let profile = store::get_profile(&reader)?;
    let settings = store::get_settings(&reader)?;

    win.set_profile_display_name(profile.display_name.clone().unwrap_or_default().into());
    win.set_profile_slug(profile.slug.clone().unwrap_or_default().into());
    win.set_profile_avatar_path(profile.avatar_path.clone().unwrap_or_default().into());
    win.set_profile_bio(profile.bio.clone().unwrap_or_default().into());
    win.set_profile_telegram(profile.telegram_username.clone().unwrap_or_default().into());

    win.set_toggle_auto_tray(settings.auto_tray_on_game);
    win.set_toggle_restore_on_exit(settings.restore_on_game_exit);
    win.set_toggle_auto_publish(settings.auto_publish_after_session);
    win.set_toggle_cover_auto_fetch(settings.cover_auto_fetch);
    win.set_toggle_start_with_windows(settings.start_with_windows);
    win.set_toggle_disable_achievements(settings.disable_achievements);
    Theme::get(win).set_dark_mode(settings.theme == ThemeMode::Dark);

    if let Ok(Some(cf)) = ctx.secrets.get(SecretKey::CloudflareApiToken) {
        win.set_secret_cloudflare_token(cf.expose().into());
    }
    if let Ok(Some(sgdb)) = ctx.secrets.get(SecretKey::SteamGridDbApiKey) {
        win.set_secret_steamgriddb_key(sgdb.expose().into());
    }

    if let Ok(st) = ctx.publish_status.lock() {
        match &*st {
            PublishStatus::Idle => {}
            PublishStatus::Published { url } => win.set_last_publish_url(url.as_str().into()),
            PublishStatus::BackgroundFailed { message } => {
                win.set_publish_status_is_error(true);
                win.set_publish_status_badge(message.as_str().into());
            }
        }
    }

    let count = populate_library_from_db(ctx, win)?;
    if count == 0 && profile.slug.as_deref().unwrap_or("").is_empty() {
        win.set_show_wizard(true);
    }
    Ok(())
}

fn populate_library_from_db(ctx: &Rc<AppContext>, win: &MainWindow) -> anyhow::Result<usize> {
    let reader = store::open_reader_connection(ctx.paths.db_path())?;
    let mut summaries = store::list_games_batched(&reader)?;

    let query = win.get_search_query().trim().to_ascii_lowercase();
    if !query.is_empty() {
        summaries.retain(|g| g.display_name.to_ascii_lowercase().contains(&query));
    }

    match win.get_sort_mode() {
        1 => summaries.sort_by(|a, b| b.playtime_s.cmp(&a.playtime_s)),
        _ => summaries.sort_by(|a, b| {
            a.display_name
                .to_ascii_lowercase()
                .cmp(&b.display_name.to_ascii_lowercase())
        }),
    }

    let count = summaries.len();
    let tiles: Vec<GameTileData> = summaries
        .iter()
        .map(|g| {
            let ach_label = if g.achievements_total > 0 {
                let pct = (u64::from(g.achievements_unlocked) * 100)
                    / u64::from(g.achievements_total);
                format!("{pct}% ({}/{})", g.achievements_unlocked, g.achievements_total)
            } else {
                String::new()
            };
            GameTileData {
                id: g.id.clone().into(),
                slug: g.slug.clone().into(),
                display_name: g.display_name.clone().into(),
                playtime_label: format_duration_s(g.playtime_s).into(),
                achievement_label: ach_label.into(),
                has_cover: false,
                cover: Image::default(),
                paused: g.paused,
                hidden: g.hidden,
                has_degraded: g.has_degraded,
            }
        })
        .collect();

    let model = Rc::new(VecModel::from(tiles));
    win.set_library_games(ModelRc::from(model.clone()));

    // Decode display-size thumbnails off the UI thread via bounded 2-worker pool (`FR-C02`).
    for (idx, g) in summaries.into_iter().enumerate() {
        if g.cover_path.is_none() {
            continue;
        }
        let weak = win.as_weak();
        let model_ref = Rc::clone(&model);
        let _ = ctx.cover_pool.submit(
            ctx.paths.clone(),
            g.id,
            g.cover_path,
            DEFAULT_THUMBNAIL_MAX_SIDE,
            move |res| {
                if let Ok(Some(png_bytes)) = res {
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(_w) = weak.upgrade()
                            && let Some(img) = decode_png_bytes_to_slint_image(&png_bytes)
                            && let Some(mut row) = slint::Model::row_data(&*model_ref, idx)
                        {
                            row.has_cover = true;
                            row.cover = img;
                            slint::Model::set_row_data(&*model_ref, idx, row);
                        }
                    });
                }
            },
        );
    }

    Ok(count)
}

fn populate_game_detail(
    ctx: &Rc<AppContext>,
    win: &MainWindow,
    game_id: &str,
) -> anyhow::Result<()> {
    let reader = store::open_reader_connection(ctx.paths.db_path())?;
    let Some(game) = store::get_game(&reader, game_id)? else {
        return Ok(());
    };
    let sessions = store::list_sessions_for_game(&reader, game_id)?;
    let total_s: i64 = sessions.iter().map(|s| s.duration_s).sum();
    let has_degraded = sessions.iter().any(|s| s.degraded);

    win.set_detail_id(game.id.clone().into());
    win.set_detail_slug(game.slug.into());
    win.set_detail_name(game.display_name.into());
    win.set_detail_exe_paths_multiline(game.exe_paths.join("\n").into());
    win.set_detail_steam_app_id(
        game.steam_app_id
            .map(|v| v.to_string())
            .unwrap_or_default()
            .into(),
    );
    win.set_detail_playtime_label(format_duration_s(total_s).into());
    win.set_detail_has_degraded(has_degraded);
    win.set_detail_comment(game.comment.into());
    win.set_detail_paused(game.paused);
    win.set_detail_hidden(game.hidden);
    win.set_detail_ach_unlocked(game.achievements_unlocked.to_string().into());
    win.set_detail_ach_total(game.achievements_total.to_string().into());
    let pct_label = if game.achievements_total > 0 {
        let pct = (u64::from(game.achievements_unlocked) * 100)
            / u64::from(game.achievements_total);
        format!("({pct}% manual)")
    } else {
        String::new()
    };
    win.set_detail_ach_pct_label(pct_label.into());

    win.set_detail_has_cover(false);
    win.set_detail_cover(Image::default());
    if let Some(rel) = game.cover_path {
        let full = playfolio_core::resolve_media_path(&ctx.paths, &rel);
        if full.is_file()
            && let Ok(img) = Image::load_from_path(&full)
        {
            win.set_detail_has_cover(true);
            win.set_detail_cover(img);
        }
    }

    let rows: Vec<SessionRowData> = sessions
        .into_iter()
        .map(|s| SessionRowData {
            id: s.id.into(),
            started_label: format!("Unix {}", s.created_at).into(),
            duration_label: format_duration_s(s.duration_s).into(),
            degraded: s.degraded,
            imported: s.imported,
            import_source: s
                .import_source
                .map(|src| src.as_str().to_owned())
                .unwrap_or_default()
                .into(),
        })
        .collect();
    win.set_detail_sessions(ModelRc::from(Rc::new(VecModel::from(rows))));
    Ok(())
}

fn decode_png_bytes_to_slint_image(bytes: &[u8]) -> Option<Image> {
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    let buf = SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(img.as_raw(), w, h);
    Some(Image::from_rgba8(buf))
}

fn format_duration_s(total_s: i64) -> String {
    let s = total_s.max(0);
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let sec = s % 60;
    if h > 0 {
        format!("{h}h {m}m {sec}s")
    } else if m > 0 {
        format!("{m}m {sec}s")
    } else {
        format!("{sec}s")
    }
}

fn non_empty_opt(s: &str) -> Option<String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn set_banner(win: &MainWindow, is_error: bool, msg: &str) {
    win.set_banner_is_error(is_error);
    win.set_banner_message(msg.into());
}
