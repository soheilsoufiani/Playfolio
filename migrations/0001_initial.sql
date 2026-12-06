-- Playfolio v1.0 Initial Schema (append-only numbered migration)
-- All ids are canonical lowercase GUIDs (TEXT).
-- Times are monotonic ticks (GetTickCount64) / Unix seconds for record-keeping.
-- Durations are integer SECONDS; SUM(sessions.duration_s) is the sole source of playtime totals.

CREATE TABLE IF NOT EXISTS games (
    id                    TEXT PRIMARY KEY,
    slug                  TEXT NOT NULL UNIQUE,
    display_name          TEXT NOT NULL,
    exe_paths             TEXT NOT NULL,
    steam_app_id          INTEGER,
    cover_path            TEXT,
    cover_source          TEXT,
    comment               TEXT NOT NULL DEFAULT '',
    achievements_unlocked INTEGER NOT NULL DEFAULT 0,
    achievements_total    INTEGER NOT NULL DEFAULT 0,
    paused                INTEGER NOT NULL DEFAULT 0,
    hidden                INTEGER NOT NULL DEFAULT 0,
    created_at            INTEGER NOT NULL,
    updated_at            INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions (
    id            TEXT PRIMARY KEY,
    game_id       TEXT NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    started_mono  INTEGER NOT NULL,
    ended_mono    INTEGER,
    duration_s    INTEGER NOT NULL DEFAULT 0,
    degraded      INTEGER NOT NULL DEFAULT 0,
    imported      INTEGER NOT NULL DEFAULT 0,
    import_source TEXT,
    created_at    INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sessions_game_id ON sessions(game_id);

CREATE TABLE IF NOT EXISTS profile (
    id                TEXT PRIMARY KEY CHECK (id = 'me'),
    display_name      TEXT,
    slug              TEXT,
    avatar_path       TEXT,
    bio               TEXT,
    telegram_username TEXT
);

CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
