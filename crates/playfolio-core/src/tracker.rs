//! Tracker worker coordinating the 1 s process poll, single-writer SQLite pipeline,
//! and auto-tray state machine (SRS §3.1, §4.1, §4.10).

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rusqlite::Connection;
use tracing::{error, info};

use crate::auto_tray::{AutoTrayAction, AutoTrayStateMachine, ForegroundSample};
use crate::error::Result;
use crate::process::{MonotonicClock, ProcessEnumerator};
use crate::store;
use crate::tracking_engine::{
    DEFAULT_HEARTBEAT_INTERVAL_MS, SessionEvent, TrackingEngine, finalize_unclosed_sessions,
};
use crate::writer::{DEFAULT_WRITE_QUEUE_CAPACITY, WriteHandle, WriteReceiver, write_channel};

/// Default 1 s process-table polling cadence (`FR-T01`, `NF-P11`).
pub const DEFAULT_POLL_CADENCE: Duration = Duration::from_secs(1);

/// Control events sent from UI/tray/WinEvent hooks to the Tracker thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackerEvent {
    UserShow,
    UserManualClose,
    AutoRestoreCompleted,
    SessionLockChanged(bool),
    SetGlobalPaused(bool),
    ForegroundSample(ForegroundSample),
}

/// Notifications emitted by the Tracker thread to the UI / tray controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackerNotification {
    AutoTray(AutoTrayAction),
    Session(SessionEvent),
    /// Visible error signal if the tracker loop encounters a fatal failure (`NF-R02`).
    FatalError(String),
}

/// Handle returned when spawning the Tracker worker thread.
#[derive(Debug, Clone)]
pub struct TrackerHandle {
    pub writer: WriteHandle,
    events_tx: SyncSender<TrackerEvent>,
}

impl TrackerHandle {
    /// Sends a UI/tray/hook event to the Tracker thread.
    pub fn send_event(&self, event: TrackerEvent) -> Result<()> {
        self.events_tx.send(event).map_err(|_| {
            crate::error::CoreError::WritePipeline("tracker event channel closed".to_owned())
        })
    }
}

/// Drives one tick of the tracker loop (poll + write drain + auto-tray evaluation).
pub struct TrackerStepHost {
    conn: Connection,
    write_rx: WriteReceiver,
    event_rx: Receiver<TrackerEvent>,
    engine: TrackingEngine,
    auto_tray: AutoTrayStateMachine,
    last_fg_sample: ForegroundSample,
}

impl TrackerStepHost {
    /// Initializes the single-writer connection, reconciles any unclosed sessions (`FR-T08`),
    /// and loads the game index and settings.
    pub fn initialize(
        db_path: &PathBuf,
        write_rx: WriteReceiver,
        event_rx: Receiver<TrackerEvent>,
        window_visible_on_start: bool,
    ) -> Result<Self> {
        let mut conn = store::open_writer_connection(db_path)?;
        finalize_unclosed_sessions(&mut conn)?;

        let games = store::list_all_games(&conn)?;
        let settings = store::get_settings(&conn)?;

        let mut engine = TrackingEngine::new(DEFAULT_HEARTBEAT_INTERVAL_MS);
        engine.reload_games(&games);

        let auto_tray = AutoTrayStateMachine::new(
            settings.auto_tray_on_game,
            settings.restore_on_game_exit,
            window_visible_on_start,
        );

        Ok(Self {
            conn,
            write_rx,
            event_rx,
            engine,
            auto_tray,
            last_fg_sample: ForegroundSample {
                foreground_game_id: None,
                is_minimized: false,
                is_cloaked: false,
            },
        })
    }

    /// Executes one poll/drain/auto-tray cycle. Returns `Ok(true)` if shutdown was requested.
    pub fn tick(
        &mut self,
        enumerator: &mut dyn ProcessEnumerator,
        clock: &dyn MonotonicClock,
        notify: &mut dyn FnMut(TrackerNotification),
    ) -> Result<bool> {
        let now_mono = clock.now_ms();

        // 1. Drain queued UI/background SQLite write commands in FIFO order.
        let shutdown = self.write_rx.drain_pending(&mut self.conn)?;
        if shutdown {
            let events = self
                .engine
                .close_all_active_sessions(&mut self.conn, now_mono)?;
            for ev in events {
                notify(TrackerNotification::Session(ev));
            }
            return Ok(true);
        }

        // Reload game index & settings cleanly after any write batch.
        let games = store::list_all_games(&self.conn)?;
        self.engine.reload_games(&games);
        let settings = store::get_settings(&self.conn)?;
        self.auto_tray
            .update_settings(settings.auto_tray_on_game, settings.restore_on_game_exit);

        // 2. Poll processes and update active playtime sessions.
        let snapshot = enumerator.snapshot()?;
        let session_events = self.engine.step(&mut self.conn, &snapshot, now_mono)?;
        let active_games = self.engine.active_game_ids();

        for ev in &session_events {
            notify(TrackerNotification::Session(ev.clone()));
            if let SessionEvent::Ended { game_id, .. } = ev {
                let action = self.auto_tray.on_game_exited(game_id, &active_games);
                if action != AutoTrayAction::None {
                    notify(TrackerNotification::AutoTray(action));
                }
            }
        }

        // 3. Process pending UI/hook control events.
        loop {
            match self.event_rx.try_recv() {
                Ok(TrackerEvent::UserShow) => self.auto_tray.on_user_show(&active_games),
                Ok(TrackerEvent::UserManualClose) => self.auto_tray.on_user_manual_close(),
                Ok(TrackerEvent::AutoRestoreCompleted) => self.auto_tray.on_auto_restore_completed(),
                Ok(TrackerEvent::SessionLockChanged(locked)) => {
                    self.auto_tray.on_session_lock_changed(locked);
                }
                Ok(TrackerEvent::SetGlobalPaused(paused)) => {
                    let evs = self
                        .engine
                        .set_global_paused(&mut self.conn, paused, now_mono)?;
                    for ev in evs {
                        notify(TrackerNotification::Session(ev));
                    }
                }
                Ok(TrackerEvent::ForegroundSample(sample)) => {
                    self.last_fg_sample = sample;
                }
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }

        // 4. Evaluate auto-tray grace timer.
        let action = self
            .auto_tray
            .on_foreground_sample(&self.last_fg_sample, now_mono);
        if action != AutoTrayAction::None {
            notify(TrackerNotification::AutoTray(action));
        }

        Ok(false)
    }
}

/// Spawns the dedicated Tracker worker thread owning the single SQLite writer.
pub fn spawn_tracker_thread<E, C, F>(
    db_path: PathBuf,
    mut enumerator: E,
    clock: C,
    window_visible_on_start: bool,
    mut on_notify: F,
) -> Result<(TrackerHandle, JoinHandle<()>)>
where
    E: ProcessEnumerator + 'static,
    C: MonotonicClock + 'static,
    F: FnMut(TrackerNotification) + Send + 'static,
{
    let (write_handle, write_rx) = write_channel(DEFAULT_WRITE_QUEUE_CAPACITY);
    let (events_tx, events_rx) = mpsc::sync_channel(64);

    let mut host =
        TrackerStepHost::initialize(&db_path, write_rx, events_rx, window_visible_on_start)?;

    let join = thread::Builder::new()
        .name("playfolio-tracker".to_owned())
        .spawn(move || {
            info!("tracker thread started");
            loop {
                match host.tick(&mut enumerator, &clock, &mut on_notify) {
                    Ok(true) => {
                        info!("tracker thread shutting down cleanly");
                        break;
                    }
                    Ok(false) => {}
                    Err(err) => {
                        error!(error = %err, "tracker tick failed fatally");
                        on_notify(TrackerNotification::FatalError(err.to_string()));
                        break;
                    }
                }
                thread::sleep(DEFAULT_POLL_CADENCE);
            }
        })?;

    Ok((
        TrackerHandle {
            writer: write_handle,
            events_tx,
        },
        join,
    ))
}
