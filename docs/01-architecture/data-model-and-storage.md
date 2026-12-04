# Playfolio v1.0 — Data Model, Storage & Credential Boundaries

> **Source:** [srs.md](../../srs.md) §2.4 (`C-03`, `C-09`), §4.9 (`FR-S03`), §5 (Data Requirements), §7.3 (`NF-S06`).

---

## 1. Runtime Data Directory (`C-09`)

All mutable application files SHALL live under `%LOCALAPPDATA%\Playfolio\`:
- `%LOCALAPPDATA%\Playfolio\playfolio.db` (+ `-wal` / `-shm`)
- `%LOCALAPPDATA%\Playfolio\covers\` (imported/downloaded cover & avatar originals)
- `%LOCALAPPDATA%\Playfolio\cache\` (display-size thumbnail disk cache)
- `%LOCALAPPDATA%\Playfolio\export\` (deterministic static site output directory)
- `%LOCALAPPDATA%\Playfolio\logs\` (diagnostic logs, including active Slint renderer)

Never write mutable files into the installation directory (`Program Files`).

---

## 2. SQLite Configuration & Rules (`C-03`, §5.1, §5.2)

- **Engine:** Bundled SQLite via `rusqlite` (preferred) or `sqlx`.
- **Journal / durability:** `PRAGMA journal_mode = WAL;` and `PRAGMA synchronous = NORMAL;` + `PRAGMA foreign_keys = ON;`.
- **Single-writer discipline (`D-04`):** Only the tracker thread writes to SQLite. All UI and background mutations route through the tracker's bounded typed `mpsc` write-command channel (with per-request `oneshot` reply and explicit transaction boundaries; see [system-architecture.md](./system-architecture.md) §2). The UI reads via a read-only connection or read queries through the tracker and never writes concurrently.
- **Numbered migrations (`D-03`):** Stored in `migrations/` (`0001_initial.sql`, etc.), applied sequentially in order, **never edited after release**. Before running pending migrations on an existing DB, create a safety copy so a failed migration leaves the previous DB intact.

---

## 3. Canonical Schema (§5.1)

```sql
-- All ids are GUIDs (TEXT).
-- Times are monotonic ticks (GetTickCount64) / Unix seconds for record-keeping.
-- Durations are integer SECONDS. Never store wall-clock time as the source of a duration.

CREATE TABLE games (
  id                    TEXT PRIMARY KEY,          -- GUID
  slug                  TEXT NOT NULL UNIQUE,      -- permanent GUID-based URL slug (= canonical lowercase games.id) for static site
  display_name          TEXT NOT NULL,
  exe_paths             TEXT NOT NULL,             -- JSON array of full paths
  steam_app_id          INTEGER,                   -- optional Steam App ID for CDN cover fetch
  cover_path            TEXT,                      -- local file / cache key; NULL = none
  cover_source          TEXT,                      -- 'steam-cdn' | 'steamgriddb' | 'manual' | NULL
  comment               TEXT DEFAULT '',           -- player's own comment
  achievements_unlocked INTEGER DEFAULT 0,
  achievements_total    INTEGER DEFAULT 0,
  paused                INTEGER DEFAULT 0,         -- 1 = paused from tracking (still visible on site)
  hidden                INTEGER DEFAULT 0,         -- 1 = hidden from published website
  created_at            INTEGER NOT NULL,          -- unix seconds (record-keeping only)
  updated_at            INTEGER NOT NULL
);

CREATE TABLE sessions (
  id            TEXT PRIMARY KEY,                  -- GUID
  game_id       TEXT NOT NULL REFERENCES games(id) ON DELETE CASCADE,
  started_mono  INTEGER NOT NULL,                  -- GetTickCount64 at session start (0 only for imported=1 rows)
  ended_mono    INTEGER,                           -- NULL while running; 0 for imported=1 rows; on crash/reboot finalization set to started_mono + (duration_s * 1000)
  duration_s    INTEGER NOT NULL DEFAULT 0,        -- accumulated seconds (heartbeat-updated; sole source for playtime totals)
  degraded      INTEGER DEFAULT 0,                 -- 1 = tracked as admin game by exe filename
  imported      INTEGER DEFAULT 0,                 -- 1 = manual/Steam import, not tracked
  import_source TEXT,                              -- 'manual' | 'steam' | 'csv' | 'json' | 'playnite' | NULL
  created_at    INTEGER NOT NULL                   -- unix seconds (record-keeping only)
);
CREATE INDEX idx_sessions_game_id ON sessions(game_id);

CREATE TABLE profile (
  id                TEXT PRIMARY KEY CHECK (id = 'me'),
  display_name      TEXT,
  slug              TEXT,                          -- page address; unique only on the host
  avatar_path       TEXT,
  bio               TEXT,
  telegram_username TEXT                           -- stored without '@'; empty = no button
);

CREATE TABLE settings (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL                              -- JSON value; 6 coarse toggles + theme, §4.9
);
```

### Derived Values (Never Stored as Source of Truth)
- `game.playtime_s = SUM(sessions.duration_s) WHERE game_id = ?` — **sole source of playtime totals** (never compute cross-boot `ended_mono - started_mono`, because `GetTickCount64` resets to 0 on reboot).
  - Can also split/label `imported = 1` vs `imported = 0` and flag any session with `degraded = 1` in UI history while displaying **one** combined Steam-like Time number on the tile/game page (`FR-T11`, `FR-I01`, `FR-I03`).
- `achievement_pct = unlocked / total` (if `total == 0`, show nothing — **never divide by zero**).

### Deletion & Disk Uninstall Semantics (`FR-G04`)
- Removing a game **from inside Playfolio** (after confirmation) executes a hard delete on `games` inside a transaction (`ON DELETE CASCADE` deletes all matching `sessions` rows) and cleans up unreferenced local cover/thumbnail cache files. No soft-delete (`deleted_at`) or orphaned session history is kept.
- Uninstalling or deleting `.exe` files from disk outside Playfolio does NOT modify `games` or `sessions`; history stays intact.

### Batched First-Paint Query (§8.3)
First paint executes **one batched SQLite query** (`LEFT JOIN sessions` + `GROUP BY games.id` for `COALESCE(SUM(sessions.duration_s), 0)`) — no N+1 per-game queries.

---

## 4. Data Integrity & Secret Isolation Rules (`D-01..D-05`, `FR-S03`, `NF-S06`)

| ID | Rule |
|---|---|
| **D-01** | Durations are integer seconds accumulated from the monotonic clock (`GetTickCount64`). Wall-clock time (`created_at`) is record-keeping only and never the source of a duration. |
| **D-02** | The DB file (`playfolio.db`) is the source of truth. The published site is a derived, disposable export. The backup file is the portable copy. |
| **D-03** | Migrations are numbered files, applied in order, never edited after release. Safety copy before migration. |
| **D-04** | Only the tracker thread writes to SQLite via the bounded typed write-command channel (`mpsc` + `oneshot` reply). |
| **D-05** | No telemetry, analytics, or unrequested outbound data. |
| **FR-S03 / NF-S06** | **Credential isolation:** Cloudflare API token and SteamGridDB API key live ONLY in **Windows Credential Manager** (via `keyring` crate). Never stored in SQLite `settings`, never logged, never included in JSON exports or encrypted backups, never published to the static site. Backup passphrase is never stored or recoverable. |
