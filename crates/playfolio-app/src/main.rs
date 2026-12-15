//! Playfolio Windows desktop application entrypoint (`C-01..C-09`, `FR-L01..FR-L03`).

#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod app;
mod autostart;
mod renderer;
mod single_instance;
mod tray;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Mutex;

use anyhow::Result;
use playfolio_core::{
    COVER_WORKER_COUNT, CoverWorkerPool, KeyringSecretStore, PublishStatus, RuntimePaths,
    TrackerEvent, spawn_tracker_thread,
};

use crate::app::AppContext;
use crate::renderer::select_and_log_renderer;
use crate::single_instance::SingleInstanceGuard;
use crate::tray::{TrayCommand, spawn_tray};

thread_local! {
    static APP_CTX: RefCell<Option<Rc<AppContext>>> = const { RefCell::new(None) };
}

fn with_app_ctx<F: FnOnce(&Rc<AppContext>)>(f: F) {
    APP_CTX.with(|slot| {
        if let Some(ctx) = slot.borrow().as_ref() {
            f(ctx);
        }
    });
}

fn main() -> Result<()> {
    let start_minimized = std::env::args().any(|a| a == "--minimized");

    let paths = RuntimePaths::resolve_default()?;
    paths.ensure_dirs()?;

    // Enforce single instance before spawning tracker or UI (`FR-L01`).
    let _instance_guard = match SingleInstanceGuard::acquire(paths.root(), || {
        let _ = slint::invoke_from_event_loop(|| {
            with_app_ctx(|ctx| {
                let _ = ctx.tracker.send_event(TrackerEvent::UserShow);
                ctx.show_window(false);
            });
        });
    })? {
        Some(g) => g,
        None => return Ok(()),
    };

    // Probe OpenGL and configure FemtoVG / software fallback before creating any window (§8.1).
    let renderer = select_and_log_renderer(paths.logs_dir());

    let (tracker_handle, tracker_join) = spawn_platform_tracker(
        paths.db_path().to_path_buf(),
        !start_minimized,
        |note| {
            let _ = slint::invoke_from_event_loop(move || {
                with_app_ctx(|ctx| ctx.handle_tracker_notification(note));
            });
        },
    )?;

    let ctx = Rc::new(AppContext {
        paths,
        renderer,
        tracker: tracker_handle,
        secrets: KeyringSecretStore,
        cover_pool: CoverWorkerPool::new(COVER_WORKER_COUNT),
        tray: Mutex::new(None),
        dev_server: Mutex::new(None),
        publish_status: Mutex::new(PublishStatus::Idle),
        active_window: Rc::new(RefCell::new(None)),
        global_paused: Mutex::new(false),
    });

    APP_CTX.with(|slot| {
        *slot.borrow_mut() = Some(Rc::clone(&ctx));
    });

    let tray = spawn_tray(false, |cmd| {
        let _ = slint::invoke_from_event_loop(move || {
            with_app_ctx(|ctx| match cmd {
                TrayCommand::Show => {
                    let _ = ctx.tracker.send_event(TrackerEvent::UserShow);
                    ctx.show_window(false);
                }
                TrayCommand::TogglePause => {
                    if let Ok(mut paused) = ctx.global_paused.lock() {
                        *paused = !*paused;
                        let _ = ctx
                            .tracker
                            .send_event(TrackerEvent::SetGlobalPaused(*paused));
                        if let Ok(t) = ctx.tray.lock()
                            && let Some(tray_handle) = t.as_ref()
                        {
                            tray_handle.set_paused(*paused);
                        }
                    }
                }
                TrayCommand::Quit => {
                    if let Ok(mut srv) = ctx.dev_server.lock()
                        && let Some(s) = srv.take()
                    {
                        s.shutdown();
                    }
                    ctx.destroy_window();
                    let _ = ctx.tracker.writer.shutdown();
                    if let Ok(mut t) = ctx.tray.lock()
                        && let Some(tray_handle) = t.take()
                    {
                        tray_handle.shutdown();
                    }
                    let _ = slint::quit_event_loop();
                }
            });
        });
    })?;

    if let Ok(mut t) = ctx.tray.lock() {
        *t = Some(tray);
    }

    if !start_minimized {
        ctx.show_window(false);
    }

    slint::run_event_loop_until_quit()?;
    APP_CTX.with(|slot| {
        *slot.borrow_mut() = None;
    });
    let _ = tracker_join.join();
    Ok(())
}

#[cfg(target_os = "windows")]
fn spawn_platform_tracker<F>(
    db_path: std::path::PathBuf,
    window_visible_on_start: bool,
    on_notify: F,
) -> Result<(playfolio_core::TrackerHandle, std::thread::JoinHandle<()>)>
where
    F: FnMut(playfolio_core::TrackerNotification) + Send + 'static,
{
    use playfolio_core::win32::{Win32MonotonicClock, Win32ProcessEnumerator};
    Ok(spawn_tracker_thread(
        db_path,
        Win32ProcessEnumerator,
        Win32MonotonicClock,
        window_visible_on_start,
        on_notify,
    )?)
}

#[cfg(not(target_os = "windows"))]
fn spawn_platform_tracker<F>(
    db_path: std::path::PathBuf,
    window_visible_on_start: bool,
    on_notify: F,
) -> Result<(playfolio_core::TrackerHandle, std::thread::JoinHandle<()>)>
where
    F: FnMut(playfolio_core::TrackerNotification) + Send + 'static,
{
    struct NullEnumerator;
    impl playfolio_core::ProcessEnumerator for NullEnumerator {
        fn snapshot(&mut self) -> playfolio_core::Result<Vec<playfolio_core::ProcessInfo>> {
            Ok(Vec::new())
        }
    }
    struct StdClock;
    impl playfolio_core::MonotonicClock for StdClock {
        fn now_ms(&self) -> u64 {
            0
        }
    }
    Ok(spawn_tracker_thread(
        db_path,
        NullEnumerator,
        StdClock,
        window_visible_on_start,
        on_notify,
    )?)
}
