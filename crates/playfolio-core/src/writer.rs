//! Single-writer SQLite command pipeline (SRS C-03, D-04, system-architecture §2).
//!
//! All UI and background mutations route through a bounded `mpsc` channel owned by the
//! single SQLite writer (the Tracker thread). Each command carries a per-request reply
//! channel so errors propagate deterministically back to the caller.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::thread::{self, JoinHandle};

use rusqlite::Connection;

use crate::error::{CoreError, Result};
use crate::models::{AppSettings, Game, GameUpdate, NewGame, Profile, RemovedGameAssets};
use crate::store::{self, NewImportedSession};

/// Default bounded capacity for the single-writer command queue.
pub const DEFAULT_WRITE_QUEUE_CAPACITY: usize = 64;

type ReplyTx<T> = SyncSender<Result<T>>;

/// Typed write commands processed sequentially in FIFO order by the single SQLite writer.
#[derive(Debug)]
pub enum WriteCommand {
    AddGame {
        input: NewGame,
        reply: ReplyTx<Game>,
    },
    UpdateGame {
        update: GameUpdate,
        reply: ReplyTx<Game>,
    },
    UpdateAchievements {
        game_id: String,
        unlocked: u32,
        total: u32,
        reply: ReplyTx<()>,
    },
    RemoveGame {
        game_id: String,
        reply: ReplyTx<RemovedGameAssets>,
    },
    UpsertProfile {
        profile: Profile,
        reply: ReplyTx<()>,
    },
    SaveSettings {
        settings: AppSettings,
        reply: ReplyTx<()>,
    },
    ImportSessions {
        sessions: Vec<NewImportedSession>,
        reply: ReplyTx<usize>,
    },
    SnapshotDatabase {
        dest_path: PathBuf,
        reply: ReplyTx<()>,
    },
    CheckpointWal {
        reply: ReplyTx<()>,
    },
    Shutdown {
        reply: ReplyTx<()>,
    },
}

/// Cloneable handle used by UI and background threads to send writes to the single SQLite writer.
#[derive(Debug, Clone)]
pub struct WriteHandle {
    tx: SyncSender<WriteCommand>,
}

/// Receiver half owned exclusively by the single SQLite writer thread.
#[derive(Debug)]
pub struct WriteReceiver {
    rx: Receiver<WriteCommand>,
}

/// Creates a bounded `(WriteHandle, WriteReceiver)` pair.
#[must_use]
pub fn write_channel(capacity: usize) -> (WriteHandle, WriteReceiver) {
    let (tx, rx) = mpsc::sync_channel(capacity.max(1));
    (WriteHandle { tx }, WriteReceiver { rx })
}

impl WriteHandle {
    /// Registers a new game via the single-writer queue.
    pub fn add_game(&self, input: NewGame) -> Result<Game> {
        self.send_and_wait(|reply| WriteCommand::AddGame { input, reply })
    }

    /// Updates an existing game via the single-writer queue.
    pub fn update_game(&self, update: GameUpdate) -> Result<Game> {
        self.send_and_wait(|reply| WriteCommand::UpdateGame { update, reply })
    }

    /// Updates manual achievement counts via the single-writer queue.
    pub fn update_achievements(&self, game_id: String, unlocked: u32, total: u32) -> Result<()> {
        self.send_and_wait(|reply| WriteCommand::UpdateAchievements {
            game_id,
            unlocked,
            total,
            reply,
        })
    }

    /// Hard-deletes a game and its cascaded sessions via the single-writer queue.
    pub fn remove_game(&self, game_id: String) -> Result<RemovedGameAssets> {
        self.send_and_wait(|reply| WriteCommand::RemoveGame { game_id, reply })
    }

    /// Upserts the singleton user profile via the single-writer queue.
    pub fn upsert_profile(&self, profile: Profile) -> Result<()> {
        self.send_and_wait(|reply| WriteCommand::UpsertProfile { profile, reply })
    }

    /// Persists non-secret application settings via the single-writer queue.
    pub fn save_settings(&self, settings: AppSettings) -> Result<()> {
        self.send_and_wait(|reply| WriteCommand::SaveSettings { settings, reply })
    }

    /// Inserts imported playtime sessions via the single-writer queue (`FR-I01..FR-I04`).
    pub fn import_sessions(&self, sessions: Vec<NewImportedSession>) -> Result<usize> {
        self.send_and_wait(|reply| WriteCommand::ImportSessions { sessions, reply })
    }

    /// Writes a consistent online SQLite backup snapshot to `dest_path` (`FR-B01`).
    pub fn snapshot_database(&self, dest_path: PathBuf) -> Result<()> {
        self.send_and_wait(|reply| WriteCommand::SnapshotDatabase { dest_path, reply })
    }

    /// Checkpoints the WAL file into the main SQLite database.
    pub fn checkpoint_wal(&self) -> Result<()> {
        self.send_and_wait(|reply| WriteCommand::CheckpointWal { reply })
    }

    /// Requests an orderly shutdown of the writer loop.
    pub fn shutdown(&self) -> Result<()> {
        self.send_and_wait(|reply| WriteCommand::Shutdown { reply })
    }

    fn send_and_wait<T, F>(&self, build: F) -> Result<T>
    where
        F: FnOnce(ReplyTx<T>) -> WriteCommand,
    {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        self.tx
            .send(build(reply_tx))
            .map_err(|_| CoreError::WritePipeline("writer channel closed".to_owned()))?;
        reply_rx
            .recv()
            .map_err(|_| CoreError::WritePipeline("writer dropped reply without response".to_owned()))?
    }
}

impl WriteReceiver {
    /// Drains and executes all currently queued write commands in strict FIFO order.
    ///
    /// Returns `Ok(true)` if a [`WriteCommand::Shutdown`] command was received, `Ok(false)` otherwise.
    pub fn drain_pending(&self, conn: &mut Connection) -> Result<bool> {
        loop {
            match self.rx.try_recv() {
                Ok(cmd) => {
                    if execute_command(conn, cmd) {
                        return Ok(true);
                    }
                }
                Err(TryRecvError::Empty) => return Ok(false),
                Err(TryRecvError::Disconnected) => return Ok(true),
            }
        }
    }

    /// Blocks until commands arrive, executing them in FIFO order until shutdown or disconnect.
    pub fn run_blocking(&self, conn: &mut Connection) {
        while let Ok(cmd) = self.rx.recv() {
            if execute_command(conn, cmd) {
                break;
            }
        }
    }
}

/// Spawns a dedicated single-writer thread for `db_path` (useful for headless testing and Phase 1).
///
/// In the full desktop app, the Tracker thread owns the [`WriteReceiver`] and calls
/// [`WriteReceiver::drain_pending`] on its loop.
pub fn spawn_writer_thread(db_path: PathBuf) -> Result<(WriteHandle, JoinHandle<()>)> {
    let mut conn = store::open_writer_connection(&db_path)?;
    let (handle, receiver) = write_channel(DEFAULT_WRITE_QUEUE_CAPACITY);
    let join = thread::Builder::new()
        .name("playfolio-sqlite-writer".to_owned())
        .spawn(move || {
            receiver.run_blocking(&mut conn);
        })?;
    Ok((handle, join))
}

fn execute_command(conn: &mut Connection, cmd: WriteCommand) -> bool {
    match cmd {
        WriteCommand::AddGame { input, reply } => {
            let _ = reply.send(store::add_game(conn, input));
            false
        }
        WriteCommand::UpdateGame { update, reply } => {
            let _ = reply.send(store::update_game(conn, update));
            false
        }
        WriteCommand::UpdateAchievements {
            game_id,
            unlocked,
            total,
            reply,
        } => {
            let _ = reply.send(store::update_achievements(conn, &game_id, unlocked, total));
            false
        }
        WriteCommand::RemoveGame { game_id, reply } => {
            let _ = reply.send(store::remove_game(conn, &game_id));
            false
        }
        WriteCommand::UpsertProfile { profile, reply } => {
            let _ = reply.send(store::upsert_profile(conn, &profile));
            false
        }
        WriteCommand::SaveSettings { settings, reply } => {
            let _ = reply.send(store::save_settings(conn, &settings));
            false
        }
        WriteCommand::ImportSessions { sessions, reply } => {
            let _ = reply.send(store::add_imported_sessions(conn, &sessions));
            false
        }
        WriteCommand::SnapshotDatabase { dest_path, reply } => {
            let res = (|| -> Result<()> {
                let mut dst = Connection::open(&dest_path)?;
                let backup = rusqlite::backup::Backup::new(conn, &mut dst)?;
                backup.run_to_completion(100, std::time::Duration::from_millis(5), None)?;
                Ok(())
            })();
            let _ = reply.send(res);
            false
        }
        WriteCommand::CheckpointWal { reply } => {
            let res = conn
                .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
                .map_err(CoreError::from);
            let _ = reply.send(res);
            false
        }
        WriteCommand::Shutdown { reply } => {
            let res = conn
                .execute_batch("PRAGMA wal_checkpoint(PASSIVE);")
                .map_err(CoreError::from);
            let _ = reply.send(res);
            true
        }
    }
}
