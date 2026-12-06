//! Core playtime tracking engine: process-tree matching, ignored filters, heartbeat, and recovery.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, TransactionBehavior};
use tracing::{debug, info, warn};

use crate::error::Result;
use crate::migrations::unix_now_s;
use crate::models::{Game, new_guid};
use crate::process::{ProcessInfo, ProcessKey, extract_exe_name, normalize_exe_path};

/// Default heartbeat flush interval in milliseconds (15 s, within SRS 10–30 s `FR-T07`).
pub const DEFAULT_HEARTBEAT_INTERVAL_MS: u64 = 15_000;

const IGNORED_EXES: &[&str] = &[
    // Common web browsers (FR-T02)
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    // Standalone crash reporters (FR-T02)
    "werfault.exe",
    "werfaultsecure.exe",
    "crashreportclient.exe",
    "unitycrashhandler64.exe",
    "unitycrashhandler32.exe",
    "bssndrpt.exe",
    "bssndrpt64.exe",
];

const CRASH_HANDLER_MARKERS: &[&str] = &[
    "crashhandler",
    "crashreport",
    "crashreporter",
    "bugsplat",
    "crashpad",
    "breakpad",
];

/// Returns `true` if `exe_name_or_path` is a browser or crash-reporter/handler helper
/// that MUST NEVER start a session or keep a session alive (`FR-T02`).
#[must_use]
pub fn is_ignored_process(exe_name_or_path: &str) -> bool {
    let name = extract_exe_name(exe_name_or_path);
    if IGNORED_EXES.contains(&name.as_str()) {
        return true;
    }
    let stem = name.strip_suffix(".exe").unwrap_or(&name);
    CRASH_HANDLER_MARKERS.iter().any(|marker| stem.contains(marker))
}

/// Deterministic startup reconciliation for unclosed sessions left by crash/reboot/power loss
/// (`FR-T08`, `FR-L02`, `NF-R03`).
///
/// Preserves `started_mono`, sets `ended_mono = started_mono + (duration_s * 1000)`, and leaves
/// `SUM(sessions.duration_s)` as the sole source of playtime totals.
pub fn finalize_unclosed_sessions(conn: &mut Connection) -> Result<usize> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let count = tx.execute(
        "UPDATE sessions
         SET ended_mono = started_mono + (duration_s * 1000)
         WHERE ended_mono IS NULL",
        [],
    )?;
    tx.commit()?;
    if count > 0 {
        info!(finalized_sessions = count, "finalized unclosed sessions on startup");
    }
    Ok(count)
}

/// Precomputed normalized executable index for registered, unpaused games.
#[derive(Debug, Clone)]
struct IndexedGame {
    game_id: String,
    normalized_paths: HashSet<String>,
    exe_names: HashSet<String>,
}

/// In-memory state for a single active `game_id` session (`FR-T04`).
#[derive(Debug, Clone)]
pub struct ActiveSession {
    pub session_id: String,
    pub game_id: String,
    pub started_mono: u64,
    pub last_flush_mono: u64,
    pub duration_s: i64,
    pub degraded: bool,
    pub tracked_processes: HashMap<ProcessKey, u32>, // key -> pid
}

/// Event emitted when a game session starts or finishes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    Started { game_id: String, session_id: String },
    Ended { game_id: String, session_id: String, duration_s: i64 },
}

/// Stateful playtime tracker managing active sessions, process trees, and heartbeat persistence.
#[derive(Debug)]
pub struct TrackingEngine {
    heartbeat_interval_ms: u64,
    global_paused: bool,
    indexed_games: Vec<IndexedGame>,
    active_sessions: HashMap<String, ActiveSession>,
    last_tick_mono: Option<u64>,
}

impl TrackingEngine {
    /// Creates a new [`TrackingEngine`] with the specified heartbeat interval.
    #[must_use]
    pub fn new(heartbeat_interval_ms: u64) -> Self {
        Self {
            heartbeat_interval_ms: heartbeat_interval_ms.max(1_000),
            global_paused: false,
            indexed_games: Vec::new(),
            active_sessions: HashMap::new(),
            last_tick_mono: None,
        }
    }

    /// Replaces the tracked game index from the current database `games` list.
    pub fn reload_games(&mut self, games: &[Game]) {
        self.indexed_games = games
            .iter()
            .filter(|g| !g.paused)
            .map(|g| {
                let normalized_paths: HashSet<String> = g
                    .exe_paths
                    .iter()
                    .map(|p| normalize_exe_path(p))
                    .filter(|p| !p.is_empty())
                    .collect();
                let exe_names: HashSet<String> = normalized_paths
                    .iter()
                    .map(|p| extract_exe_name(p))
                    .collect();
                IndexedGame {
                    game_id: g.id.clone(),
                    normalized_paths,
                    exe_names,
                }
            })
            .collect();
    }

    /// Returns the set of `game_id`s currently running.
    #[must_use]
    pub fn active_game_ids(&self) -> HashSet<String> {
        self.active_sessions.keys().cloned().collect()
    }

    /// Resolves which registered `game_id` owns a given foreground process, if any.
    #[must_use]
    pub fn match_process_to_game(&self, proc_info: &ProcessInfo) -> Option<(String, bool)> {
        if is_ignored_process(
            proc_info
                .exe_path
                .as_deref()
                .unwrap_or(&proc_info.exe_name),
        ) {
            return None;
        }

        if let Some(full_path) = &proc_info.exe_path {
            let norm = normalize_exe_path(full_path);
            for game in &self.indexed_games {
                if game.normalized_paths.contains(&norm) {
                    return Some((game.game_id.clone(), false));
                }
            }
            return None;
        }

        // Access denied (elevated game): degraded admin fallback by filename (`FR-T09`).
        let exe_name = proc_info.exe_name.to_ascii_lowercase();
        for game in &self.indexed_games {
            if game.exe_names.contains(&exe_name) {
                return Some((game.game_id.clone(), true));
            }
        }
        None
    }

    /// Resolves which `game_id` owns a foreground process, including active tracked descendants.
    #[must_use]
    pub fn game_for_process_key(&self, key: ProcessKey) -> Option<&str> {
        for (game_id, session) in &self.active_sessions {
            if session.tracked_processes.contains_key(&key) {
                return Some(game_id.as_str());
            }
        }
        None
    }

    /// Enables or disables global tracking pause (`FR-TR01`).
    pub fn set_global_paused(
        &mut self,
        conn: &mut Connection,
        paused: bool,
        now_mono: u64,
    ) -> Result<Vec<SessionEvent>> {
        self.global_paused = paused;
        if paused {
            return self.close_all_active_sessions(conn, now_mono);
        }
        Ok(Vec::new())
    }

    /// Returns whether global tracking is paused.
    #[must_use]
    pub const fn is_global_paused(&self) -> bool {
        self.global_paused
    }

    /// Processes one 1 s snapshot poll, updating active sessions and flushing SQLite on state
    /// changes or heartbeat intervals (`FR-T01..FR-T08`).
    pub fn step(
        &mut self,
        conn: &mut Connection,
        snapshot: &[ProcessInfo],
        now_mono: u64,
    ) -> Result<Vec<SessionEvent>> {
        if let Some(prev) = self.last_tick_mono
            && now_mono.saturating_sub(prev) > 5_000
        {
            debug!(
                elapsed_ms = now_mono.saturating_sub(prev),
                "reconciling monotonic jump after sleep/hibernate"
            );
        }
        self.last_tick_mono = Some(now_mono);

        if self.global_paused {
            return self.close_all_active_sessions(conn, now_mono);
        }

        let unpaused_ids: HashSet<&str> = self
            .indexed_games
            .iter()
            .map(|g| g.game_id.as_str())
            .collect();

        // Map live processes by key and by pid for fast tree traversal.
        let mut live_by_key: HashMap<ProcessKey, &ProcessInfo> =
            HashMap::with_capacity(snapshot.len());
        let mut children_by_ppid: HashMap<u32, Vec<&ProcessInfo>> = HashMap::new();
        for proc_info in snapshot {
            live_by_key.insert(proc_info.key(), proc_info);
            children_by_ppid
                .entry(proc_info.parent_pid)
                .or_default()
                .push(proc_info);
        }

        // Collect all currently matched processes per game_id.
        let mut matched_per_game: HashMap<String, (HashMap<ProcessKey, u32>, bool)> = HashMap::new();

        // 1. Seed from direct registered game executable matches.
        for proc_info in snapshot {
            if let Some((game_id, degraded)) = self.match_process_to_game(proc_info) {
                let entry = matched_per_game
                    .entry(game_id)
                    .or_insert_with(|| (HashMap::new(), false));
                entry.0.insert(proc_info.key(), proc_info.pid);
                entry.1 |= degraded;
            }
        }

        // 2. Carry forward surviving non-ignored processes from already-active game trees
        //    (supports short-lived bootstrapper exit after spawning the game `.exe`, FR-T02).
        for (game_id, session) in &self.active_sessions {
            if !unpaused_ids.contains(game_id.as_str()) {
                continue;
            }
            for &key in session.tracked_processes.keys() {
                if let Some(proc_info) = live_by_key.get(&key) {
                    let name = proc_info
                        .exe_path
                        .as_deref()
                        .unwrap_or(&proc_info.exe_name);
                    if !is_ignored_process(name) {
                        let entry = matched_per_game
                            .entry(game_id.clone())
                            .or_insert_with(|| (HashMap::new(), session.degraded));
                        entry.0.insert(key, proc_info.pid);
                    }
                }
            }
        }

        // 3. Expand each game's process tree to non-ignored descendants matched by PPID +
        //    creation_time >= parent.creation_time (`FR-T02`, `FR-T03`).
        for (procs, _) in matched_per_game.values_mut() {
            let mut queue: Vec<ProcessKey> = procs.keys().copied().collect();
            while let Some(parent_key) = queue.pop() {
                let Some(parent_proc) = live_by_key.get(&parent_key) else {
                    continue;
                };
                if let Some(children) = children_by_ppid.get(&parent_proc.pid) {
                    for child in children {
                        if child.creation_time < parent_proc.creation_time {
                            continue;
                        }
                        let child_name = child.exe_path.as_deref().unwrap_or(&child.exe_name);
                        if is_ignored_process(child_name) {
                            continue;
                        }
                        let child_key = child.key();
                        if !procs.contains_key(&child_key) {
                            procs.insert(child_key, child.pid);
                            queue.push(child_key);
                        }
                    }
                }
            }
        }

        let mut events = Vec::new();

        // 4. Close sessions for games that no longer have any live non-ignored process (or were paused).
        let exited_games: Vec<String> = self
            .active_sessions
            .keys()
            .filter(|gid| !matched_per_game.contains_key(*gid))
            .cloned()
            .collect();

        if !exited_games.is_empty() {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            for gid in exited_games {
                if let Some(session) = self.active_sessions.remove(&gid) {
                    let final_s =
                        ((now_mono.saturating_sub(session.started_mono)) / 1000) as i64;
                    tx.execute(
                        "UPDATE sessions
                         SET ended_mono = ?2, duration_s = ?3, degraded = ?4
                         WHERE id = ?1",
                        rusqlite::params![
                            session.session_id,
                            now_mono as i64,
                            final_s,
                            i64::from(session.degraded),
                        ],
                    )?;
                    events.push(SessionEvent::Ended {
                        game_id: gid,
                        session_id: session.session_id,
                        duration_s: final_s,
                    });
                }
            }
            tx.commit()?;
        }

        // 5. Update active sessions and flush heartbeats when due.
        let mut heartbeat_updates: Vec<(String, i64, bool)> = Vec::new();
        for (gid, (procs, degraded)) in &matched_per_game {
            if let Some(session) = self.active_sessions.get_mut(gid) {
                session.tracked_processes = procs.clone();
                session.degraded |= *degraded;
                session.duration_s =
                    ((now_mono.saturating_sub(session.started_mono)) / 1000) as i64;
                if now_mono.saturating_sub(session.last_flush_mono) >= self.heartbeat_interval_ms {
                    session.last_flush_mono = now_mono;
                    heartbeat_updates.push((
                        session.session_id.clone(),
                        session.duration_s,
                        session.degraded,
                    ));
                }
            }
        }

        if !heartbeat_updates.is_empty() {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            for (sid, duration_s, degraded) in heartbeat_updates {
                tx.execute(
                    "UPDATE sessions SET duration_s = ?2, degraded = ?3 WHERE id = ?1",
                    rusqlite::params![sid, duration_s, i64::from(degraded)],
                )?;
            }
            tx.commit()?;
        }

        // 6. Start new sessions for newly detected games (single active session per game_id, FR-T04).
        let new_games: Vec<(String, HashMap<ProcessKey, u32>, bool)> = matched_per_game
            .into_iter()
            .filter(|(gid, _)| !self.active_sessions.contains_key(gid))
            .map(|(gid, (procs, degraded))| (gid, procs, degraded))
            .collect();

        if !new_games.is_empty() {
            let now_unix = unix_now_s();
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            for (gid, procs, degraded) in new_games {
                let sid = new_guid();
                tx.execute(
                    "INSERT INTO sessions (
                         id, game_id, started_mono, ended_mono, duration_s,
                         degraded, imported, import_source, created_at
                     ) VALUES (?1, ?2, ?3, NULL, 0, ?4, 0, NULL, ?5)",
                    rusqlite::params![
                        sid,
                        gid,
                        now_mono as i64,
                        i64::from(degraded),
                        now_unix,
                    ],
                )?;
                if degraded {
                    warn!(game_id = %gid, "tracking elevated game in degraded admin mode");
                }
                self.active_sessions.insert(
                    gid.clone(),
                    ActiveSession {
                        session_id: sid.clone(),
                        game_id: gid.clone(),
                        started_mono: now_mono,
                        last_flush_mono: now_mono,
                        duration_s: 0,
                        degraded,
                        tracked_processes: procs,
                    },
                );
                events.push(SessionEvent::Started {
                    game_id: gid,
                    session_id: sid,
                });
            }
            tx.commit()?;
        }

        Ok(events)
    }

    /// Flushes and closes all currently active sessions (called on shutdown or global pause).
    pub fn close_all_active_sessions(
        &mut self,
        conn: &mut Connection,
        now_mono: u64,
    ) -> Result<Vec<SessionEvent>> {
        if self.active_sessions.is_empty() {
            return Ok(Vec::new());
        }

        let drained: Vec<(String, ActiveSession)> = self.active_sessions.drain().collect();
        let mut events = Vec::with_capacity(drained.len());
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for (gid, session) in drained {
            let final_s = ((now_mono.saturating_sub(session.started_mono)) / 1000) as i64;
            tx.execute(
                "UPDATE sessions
                 SET ended_mono = ?2, duration_s = ?3, degraded = ?4
                 WHERE id = ?1",
                rusqlite::params![
                    session.session_id,
                    now_mono as i64,
                    final_s,
                    i64::from(session.degraded),
                ],
            )?;
            events.push(SessionEvent::Ended {
                game_id: gid,
                session_id: session.session_id,
                duration_s: final_s,
            });
        }
        tx.commit()?;
        Ok(events)
    }
}
