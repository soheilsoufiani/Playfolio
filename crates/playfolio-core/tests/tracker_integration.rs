//! Phase 2 integration tests for process-tree tracking, ignored filters, recovery, and auto-tray.

use std::collections::HashSet;
use std::sync::mpsc;

use playfolio_core::store;
use playfolio_core::{
    AutoTrayAction, AutoTrayStateMachine, DEFAULT_FOREGROUND_GRACE_MS,
    DEFAULT_HEARTBEAT_INTERVAL_MS, ForegroundSample, MonotonicClock, NewGame, ProcessEnumerator,
    ProcessInfo, RuntimePaths, SessionEvent, TrackerEvent, TrackerNotification, TrackerStepHost,
    TrackingEngine, finalize_unclosed_sessions, is_ignored_process, write_channel,
};
use tempfile::TempDir;

struct MockEnumerator {
    snapshots: Vec<Vec<ProcessInfo>>,
    cursor: usize,
}

impl MockEnumerator {
    fn new(snapshots: Vec<Vec<ProcessInfo>>) -> Self {
        Self {
            snapshots,
            cursor: 0,
        }
    }
}

impl ProcessEnumerator for MockEnumerator {
    fn snapshot(&mut self) -> playfolio_core::Result<Vec<ProcessInfo>> {
        let idx = self.cursor.min(self.snapshots.len().saturating_sub(1));
        self.cursor += 1;
        Ok(self.snapshots[idx].clone())
    }
}

struct MockClock {
    now: std::sync::atomic::AtomicU64,
}

impl MockClock {
    fn new(start_ms: u64) -> Self {
        Self {
            now: std::sync::atomic::AtomicU64::new(start_ms),
        }
    }

    fn set(&self, ms: u64) {
        self.now.store(ms, std::sync::atomic::Ordering::SeqCst);
    }
}

impl MonotonicClock for MockClock {
    fn now_ms(&self) -> u64 {
        self.now.load(std::sync::atomic::Ordering::SeqCst)
    }
}

fn proc_entry(
    pid: u32,
    parent_pid: u32,
    creation_time: u64,
    exe_path: Option<&str>,
    exe_name: &str,
) -> ProcessInfo {
    ProcessInfo {
        pid,
        parent_pid,
        creation_time,
        exe_path: exe_path.map(str::to_owned),
        exe_name: exe_name.to_owned(),
    }
}

#[test]
fn ignored_processes_cover_browsers_and_crash_handlers() {
    assert!(is_ignored_process("chrome.exe"));
    assert!(is_ignored_process(r"C:\Windows\System32\WerFault.exe"));
    assert!(is_ignored_process("UnityCrashHandler64.exe"));
    assert!(is_ignored_process("CrashReportClient.exe"));
    assert!(is_ignored_process("BsSndRpt64.exe"));
    assert!(is_ignored_process("MyGame_CrashHandler.exe"));
    assert!(!is_ignored_process(r"C:\Games\Hollow\hollow_knight.exe"));
}

#[test]
fn same_exe_name_in_two_folders_is_distinguished_by_full_path() {
    let temp = TempDir::new().expect("tempdir");
    let paths = RuntimePaths::from_root(temp.path());
    paths.ensure_dirs().expect("ensure_dirs");
    let mut conn = store::open_writer_connection(paths.db_path()).expect("open writer");

    let g1 = store::add_game(
        &mut conn,
        NewGame {
            display_name: "Game One".to_owned(),
            exe_paths: vec![r"C:\Games\One\game.exe".to_owned()],
            steam_app_id: None,
            cover_path: None,
            cover_source: None,
            comment: String::new(),
        },
    )
    .expect("add g1");

    let g2 = store::add_game(
        &mut conn,
        NewGame {
            display_name: "Game Two".to_owned(),
            exe_paths: vec![r"D:\Games\Two\game.exe".to_owned()],
            steam_app_id: None,
            cover_path: None,
            cover_source: None,
            comment: String::new(),
        },
    )
    .expect("add g2");

    let games = store::list_all_games(&conn).expect("list_all_games");
    let mut engine = TrackingEngine::new(DEFAULT_HEARTBEAT_INTERVAL_MS);
    engine.reload_games(&games);

    let snap = vec![proc_entry(
        101,
        10,
        1000,
        Some(r"D:\Games\Two\game.exe"),
        "game.exe",
    )];

    let events = engine.step(&mut conn, &snap, 10_000).expect("step 1");
    assert_eq!(events.len(), 1);
    assert!(matches!(&events[0], SessionEvent::Started { game_id, .. } if game_id == &g2.id));
    assert!(!engine.active_game_ids().contains(&g1.id));
}

#[test]
fn duplicate_instances_and_multiple_exe_paths_count_once_per_game() {
    let temp = TempDir::new().expect("tempdir");
    let paths = RuntimePaths::from_root(temp.path());
    paths.ensure_dirs().expect("ensure_dirs");
    let mut conn = store::open_writer_connection(paths.db_path()).expect("open writer");

    let g1 = store::add_game(
        &mut conn,
        NewGame {
            display_name: "MultiExe".to_owned(),
            exe_paths: vec![
                r"C:\Games\Multi\dx11.exe".to_owned(),
                r"C:\Games\Multi\dx12.exe".to_owned(),
            ],
            steam_app_id: None,
            cover_path: None,
            cover_source: None,
            comment: String::new(),
        },
    )
    .expect("add g1");

    let games = store::list_all_games(&conn).expect("list_all_games");
    let mut engine = TrackingEngine::new(DEFAULT_HEARTBEAT_INTERVAL_MS);
    engine.reload_games(&games);

    // Two instances running simultaneously.
    let snap1 = vec![
        proc_entry(201, 10, 1000, Some(r"C:\Games\Multi\dx11.exe"), "dx11.exe"),
        proc_entry(202, 10, 1005, Some(r"C:\Games\Multi\dx12.exe"), "dx12.exe"),
    ];
    let started = engine.step(&mut conn, &snap1, 5_000).expect("start");
    assert_eq!(started.len(), 1);

    // First exits, second still running -> session must stay open.
    let snap2 = vec![proc_entry(
        202,
        10,
        1005,
        Some(r"C:\Games\Multi\dx12.exe"),
        "dx12.exe",
    )];
    let mid = engine.step(&mut conn, &snap2, 25_000).expect("mid");
    assert!(mid.is_empty());
    assert!(engine.active_game_ids().contains(&g1.id));

    // Last exits -> single session ends with 30 s total (not 60 s).
    let ended = engine.step(&mut conn, &[], 35_000).expect("end");
    assert_eq!(
        ended,
        vec![SessionEvent::Ended {
            game_id: g1.id.clone(),
            session_id: match &started[0] {
                SessionEvent::Started { session_id, .. } => session_id.clone(),
                _ => unreachable!(),
            },
            duration_s: 30,
        }]
    );

    let summaries = store::list_games_batched(&conn).expect("batched");
    assert_eq!(summaries[0].playtime_s, 30);
}

#[test]
fn crash_handlers_never_keep_session_alive_while_valid_child_tree_survives_bootstrapper() {
    let temp = TempDir::new().expect("tempdir");
    let paths = RuntimePaths::from_root(temp.path());
    paths.ensure_dirs().expect("ensure_dirs");
    let mut conn = store::open_writer_connection(paths.db_path()).expect("open writer");

    let g1 = store::add_game(
        &mut conn,
        NewGame {
            display_name: "Bootstrapped Game".to_owned(),
            exe_paths: vec![r"C:\Games\Boot\bootstrap.exe".to_owned()],
            steam_app_id: None,
            cover_path: None,
            cover_source: None,
            comment: String::new(),
        },
    )
    .expect("add g1");

    let games = store::list_all_games(&conn).expect("list");
    let mut engine = TrackingEngine::new(DEFAULT_HEARTBEAT_INTERVAL_MS);
    engine.reload_games(&games);

    // Bootstrapper spawns real game worker child + crash handler.
    let snap1 = vec![
        proc_entry(300, 10, 1000, Some(r"C:\Games\Boot\bootstrap.exe"), "bootstrap.exe"),
        proc_entry(301, 300, 1050, Some(r"C:\Games\Boot\game_bin.exe"), "game_bin.exe"),
        proc_entry(302, 301, 1060, Some(r"C:\Games\Boot\UnityCrashHandler64.exe"), "UnityCrashHandler64.exe"),
    ];
    engine.step(&mut conn, &snap1, 1_000).expect("start");
    assert!(engine.active_game_ids().contains(&g1.id));

    // Bootstrapper exits, valid child survives -> session stays active.
    let snap2 = vec![
        proc_entry(301, 300, 1050, Some(r"C:\Games\Boot\game_bin.exe"), "game_bin.exe"),
        proc_entry(302, 301, 1060, Some(r"C:\Games\Boot\UnityCrashHandler64.exe"), "UnityCrashHandler64.exe"),
    ];
    engine.step(&mut conn, &snap2, 11_000).expect("child alive");
    assert!(engine.active_game_ids().contains(&g1.id));

    // Game binary exits, only crash handler lingers -> session MUST end immediately.
    let snap3 = vec![proc_entry(
        302,
        301,
        1060,
        Some(r"C:\Games\Boot\UnityCrashHandler64.exe"),
        "UnityCrashHandler64.exe",
    )];
    let ended = engine.step(&mut conn, &snap3, 21_000).expect("crash handler only");
    assert_eq!(ended.len(), 1);
    assert!(engine.active_game_ids().is_empty());
}

#[test]
fn degraded_admin_mode_and_deterministic_reboot_finalization() {
    let temp = TempDir::new().expect("tempdir");
    let paths = RuntimePaths::from_root(temp.path());
    paths.ensure_dirs().expect("ensure_dirs");
    let mut conn = store::open_writer_connection(paths.db_path()).expect("open writer");

    let g1 = store::add_game(
        &mut conn,
        NewGame {
            display_name: "Elevated Game".to_owned(),
            exe_paths: vec![r"C:\Games\Admin\admin_game.exe".to_owned()],
            steam_app_id: None,
            cover_path: None,
            cover_source: None,
            comment: String::new(),
        },
    )
    .expect("add g1");

    let games = store::list_all_games(&conn).expect("list");
    let mut engine = TrackingEngine::new(10_000);
    engine.reload_games(&games);

    // Elevated process: exe_path is None, matched by exe_name.
    let snap = vec![proc_entry(400, 10, 0, None, "admin_game.exe")];
    engine.step(&mut conn, &snap, 50_000).expect("start");
    // Advance past 10 s heartbeat so duration_s=15 is flushed while ended_mono remains NULL.
    engine.step(&mut conn, &snap, 65_000).expect("heartbeat");

    // Simulate power outage / reboot: drop engine without closing session, then run startup reconciliation.
    drop(engine);
    let finalized = finalize_unclosed_sessions(&mut conn).expect("finalize");
    assert_eq!(finalized, 1);

    let sessions = store::list_sessions_for_game(&conn, &g1.id).expect("sessions");
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].started_mono, 50_000);
    assert_eq!(sessions[0].ended_mono, Some(50_000 + 15_000));
    assert_eq!(sessions[0].duration_s, 15);
    assert!(sessions[0].degraded);

    let summaries = store::list_games_batched(&conn).expect("batched");
    assert_eq!(summaries[0].playtime_s, 15);
    assert!(summaries[0].has_degraded);
}

#[test]
fn auto_tray_enforces_grace_manual_override_latch_lock_pause_and_restore() {
    let mut sm = AutoTrayStateMachine::new(true, true, true);
    let mut active = HashSet::new();
    active.insert("g1".to_owned());

    let fg_game = ForegroundSample {
        foreground_game_id: Some("g1".to_owned()),
        is_minimized: false,
        is_cloaked: false,
    };

    // Enters game foreground -> arms grace timer, does not hide immediately.
    assert_eq!(sm.on_foreground_sample(&fg_game, 1_000), AutoTrayAction::None);
    assert_eq!(
        sm.on_foreground_sample(&fg_game, 1_000 + DEFAULT_FOREGROUND_GRACE_MS - 1),
        AutoTrayAction::None
    );

    // Grace elapsed -> HideToTray.
    assert_eq!(
        sm.on_foreground_sample(&fg_game, 1_000 + DEFAULT_FOREGROUND_GRACE_MS),
        AutoTrayAction::HideToTray {
            game_id: "g1".to_owned()
        }
    );
    assert_eq!(sm.auto_hidden_by_game(), Some("g1"));

    // User manually clicks Show while game is running -> sets manual-override latch.
    sm.on_user_show(&active);
    assert!(sm.is_user_override_active());
    assert_eq!(sm.on_foreground_sample(&fg_game, 10_000), AutoTrayAction::None);

    // Game exits -> clears latch; restore does NOT fire because user overrode.
    active.clear();
    assert_eq!(sm.on_game_exited("g1", &active), AutoTrayAction::None);
    assert!(!sm.is_user_override_active());

    // Second run without user override -> auto-hides, then restores on exit.
    active.insert("g1".to_owned());
    assert_eq!(sm.on_foreground_sample(&fg_game, 20_000), AutoTrayAction::None);
    assert_eq!(
        sm.on_foreground_sample(&fg_game, 22_000),
        AutoTrayAction::HideToTray {
            game_id: "g1".to_owned()
        }
    );

    // Lock screen pauses transitions cleanly.
    sm.on_session_lock_changed(true);
    active.clear();
    assert_eq!(sm.on_game_exited("g1", &active), AutoTrayAction::None);
    sm.on_session_lock_changed(false);

    // Normal exit when unlocked & restore_on_exit=true restores window.
    active.insert("g1".to_owned());
    sm.on_auto_restore_completed();
    assert_eq!(sm.on_foreground_sample(&fg_game, 30_000), AutoTrayAction::None);
    assert_eq!(
        sm.on_foreground_sample(&fg_game, 32_000),
        AutoTrayAction::HideToTray {
            game_id: "g1".to_owned()
        }
    );
    active.clear();
    assert_eq!(
        sm.on_game_exited("g1", &active),
        AutoTrayAction::RestoreWindow {
            game_id: "g1".to_owned()
        }
    );
}

#[test]
fn tracker_step_host_integrates_write_commands_and_notifications() {
    let temp = TempDir::new().expect("tempdir");
    let paths = RuntimePaths::from_root(temp.path());
    paths.ensure_dirs().expect("ensure_dirs");

    let (write_handle, write_rx) = write_channel(16);
    let (event_tx, event_rx) = mpsc::sync_channel(16);

    let mut host = TrackerStepHost::initialize(
        &paths.db_path().to_path_buf(),
        write_rx,
        event_rx,
        true,
    )
    .expect("initialize");

    // Add game asynchronously on another thread via WriteHandle (reply arrives when tick drains).
    let handle_clone = write_handle.clone();
    let add_thread = std::thread::spawn(move || {
        handle_clone
            .add_game(NewGame {
                display_name: "Test Title".to_owned(),
                exe_paths: vec![r"C:\Games\Test\test.exe".to_owned()],
                steam_app_id: None,
                cover_path: None,
                cover_source: None,
                comment: String::new(),
            })
            .expect("add_game")
    });

    // Give the sender a moment to enqueue before tick drains.
    std::thread::sleep(std::time::Duration::from_millis(20));

    let mut enumerator = MockEnumerator::new(vec![
        vec![proc_entry(900, 1, 100, Some(r"C:\Games\Test\test.exe"), "test.exe")],
        vec![],
    ]);
    let clock = MockClock::new(1_000);
    let mut notifications = Vec::new();

    assert!(!host
        .tick(&mut enumerator, &clock, &mut |n| notifications.push(n))
        .expect("tick 1"));
    let added = add_thread.join().expect("join add");

    assert!(notifications.iter().any(|n| matches!(
        n,
        TrackerNotification::Session(SessionEvent::Started { game_id, .. }) if game_id == &added.id
    )));

    // Pause tracking globally -> closes active session cleanly.
    event_tx
        .send(TrackerEvent::SetGlobalPaused(true))
        .expect("send pause");
    clock.set(6_000);
    assert!(!host
        .tick(&mut enumerator, &clock, &mut |n| notifications.push(n))
        .expect("tick 2"));

    assert!(notifications.iter().any(|n| matches!(
        n,
        TrackerNotification::Session(SessionEvent::Ended { game_id, duration_s: 5, .. }) if game_id == &added.id
    )));
}
