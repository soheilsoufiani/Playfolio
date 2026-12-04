# Playfolio v1.0 — System Architecture, Interfaces & Lifecycle

> **Source:** [srs.md](../../srs.md) §3.1 (Components), §3.2 (Repository Layout), §4.14 (Single Instance, Startup, and Shutdown), §6 (External Interfaces).

---

## 1. Component & Threading Architecture (§3.1)

| Component | Responsibility | Threading |
|---|---|---|
| **Tracker** | Polls the process table every 1 s; maintains the process tree per registered game; accumulates session seconds in memory; flushes to SQLite on state change, every 10–30 s heartbeat, and on game exit. Owns the single-writer SQLite command pipeline (see §2 below). | Dedicated worker thread. Never blocks the UI thread. |
| **Foreground watcher** | `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT \| WINEVENT_SKIPOWNPROCESS)` + 1 s adaptive polling repair. Used **only** for auto-tray. Never used for counting. | Tracker thread (Win32 message pump required for out-of-context WinEvent callbacks). |
| **UI (Slint)** | Library view, game pages, profile/settings, import/export, publish, Developer Mode controls. Created on demand, destroyed on close-to-tray. | Main thread. All heavy work (cover decode, DB reads beyond first query, network) off the UI thread; all writes sent via Tracker write-command channel. |
| **Store (SQLite)** | Games, sessions, achievements (manual), profile, settings, covers metadata. WAL + `synchronous=NORMAL`. | Single writer (tracker thread via bounded typed write-command channel). UI uses read-only connection or read queries through tracker. |
| **Exporter** | Builds the static site from the DB into a clean output directory (deterministic, rebuild-from-scratch each time). | Background thread; UI shows progress, never blocks. |
| **Publisher** | Uploads the export directory to the user's Cloudflare Pages project (direct upload / Wrangler-compatible API). Reports slug-taken errors clearly. | Background thread, user-initiated only (or post-session if toggle #3 is ON). |
| **Backup** | Encrypts `playfolio.db` + non-secret settings (and local covers/avatar only when opted in via the Create Backup dialog checkbox, OFF by default) into one standard `age` passphrase-encrypted file, and restores cleanly from either variant (routing DB replacement through the single writer). | Background thread, user-initiated only. |
| **Dev server** | Built-in Rust `axum` server on `127.0.0.1` serving the exact production export directory. Loopback only. | Background thread, Developer Mode only. |

---

## 2. Single-Writer SQLite Command Pipeline (`C-03`, `D-04`)

Because SQLite allows only one writer (`playfolio.db` in WAL mode) and the Tracker thread is the sole writer (`C-03`, `D-04`), all mutations from the UI or background workers MUST go through a deterministic command pipeline:

1. **Channel topology:** A bounded typed command channel (e.g., `std::sync::mpsc::sync_channel<WriteCommand>` or `tokio::sync::mpsc::channel` with bounded capacity such as 64–128) owned by the Tracker thread. Every `WriteCommand` variant carries a typed payload and a per-request reply `oneshot::Sender<Result<T, StoreError>>` (or `sync_channel(1)` reply).
2. **Covered mutations:** Game CRUD (add, edit `display_name`/`exe_paths`/`cover`/`comment`/pause/hide, hard-delete), profile edits, settings toggle/theme updates, manual achievement updates, progress imports (`manual`/`csv`/`json`/`steam`/`playnite`), JSON migration import, backup restore DB swap, and shutdown flush.
3. **Ordering & serialization:** The Tracker thread services incoming write commands sequentially in strict FIFO order on its worker loop, interleaved cleanly with its 1 s poll/heartbeat cycle — guaranteeing zero `SQLITE_BUSY` write contention.
4. **Transaction boundaries:** Each write command executes inside an explicit SQLite transaction (`BEGIN IMMEDIATE ... COMMIT`, automatic `ROLLBACK` on any error). Multi-row imports and game removals (`sessions` cascade + unreferenced local media cleanup planning) commit atomically. Backup restore pauses tracking/checkpoints WAL cleanly before swapping `playfolio.db` with safety-copy rollback on failure.
5. **Error propagation:** The Tracker thread never panics or silently drops a failed write command; it returns `Result<T, StoreError>` over the reply channel so the UI/caller can surface plain-language actionable errors (`NF-U03`).

---

## 3. Target Repository Layout (§3.2)

Adapt as needed while maintaining the core/UI separation (`playfolio-core` has zero UI dependencies):

```text
playfolio/
  Cargo.toml / Cargo.lock
  LICENSE                    # Apache-2.0 (existing)
  README.md
  srs.md                     # Canonical frozen master SRS v1.0 (standardized filename)
  crates/
    playfolio-core/          # tracking, store, importers, covers, export, backup, publish, dev-server (no UI deps)
    playfolio-app/           # Slint UI + tray + single-instance + main()
  ui/                        # .slint files (components, theme tokens, screens)
  migrations/                # numbered SQLite migrations (0001_*.sql, ...)
  docs/                      # broken-down SRS specs, roadmap, runbooks
  scripts/                   # CI banned-API grep, release, signing, VirusTotal checklist
```

---

## 4. Single Instance, Startup & Shutdown (§4.14)

| ID | Pri | Requirement |
|---|---|---|
| **FR-L01** | M | **Single instance:** Enforced via Win32 named mutex + named pipe / loopback `show` verb. A second launch SHALL send `show` to the existing instance (opening/showing the existing window) and exit immediately. A second tracker SHALL NEVER start (prevents double-counted playtime and SQLite lock contention). |
| **FR-L02** | M | **Startup:** SHALL NOT do heavy work on the UI thread (no filesystem scan, no cover fetch, no network, no update check at window-open). When launched at Windows startup (`--minimized`), the app SHALL start directly in the system tray without creating the Slint window. On startup, the tracker thread SHALL immediately finalize any unclosed session (`ended_mono IS NULL`) left by a previous power outage or crash deterministically: preserve `started_mono`, set `ended_mono = started_mono + (duration_s * 1000)`, and keep `SUM(sessions.duration_s)` as the sole source of playtime totals. |
| **FR-L03** | M | **Shutdown / quit:** Quit (explicit action from tray menu) SHALL flush in-memory session segments to SQLite before exiting cleanly. Closing the window SHALL go to tray (destroying the Slint window), NOT quit. |

---

## 5. External Interfaces (§6)

| Interface | Protocol / API | Notes |
|---|---|---|
| **Win32 process tracking** | `EnumProcesses` / `CreateToolhelp32Snapshot`, `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)`, `QueryFullProcessImageNameW`, `GetProcessTimes`, `GetTickCount64` | Standard user only. Strictly NO `PROCESS_ALL_ACCESS`, `PROCESS_VM_READ`, `ReadProcessMemory`, `WriteProcessMemory`, `CreateRemoteThread`. |
| **Win32 foreground (auto-tray only)** | `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT \| WINEVENT_SKIPOWNPROCESS)`, `GetForegroundWindow`, `GetAncestor(hwnd, GA_ROOT)`, `IsIconic`, `DwmGetWindowAttribute(DWMWA_CLOAKED)`, `WTSRegisterSessionNotification` | Used exclusively for auto-tray and lock/UAC pause detection. Never used for playtime counting. |
| **Steam CDN (covers)** | HTTPS GET of cover art by Steam App ID (when game is linked) | User-triggered / lazy only (when Cover auto-fetch toggle is ON or on explicit refresh). |
| **SteamGridDB (covers)** | HTTPS API with **user's own API key** | Key in Windows Credential Manager; never published, never logged. No key = skip to manual. |
| **Cloudflare Pages (publish)** | Direct upload of export directory (Wrangler-compatible API) using user's Cloudflare API token; `GET /client/v4/accounts` to auto-detect Account ID; create project on first publish | User-triggered (or toggle #3 auto-publish). Token in Windows Credential Manager, never logged. Slug-taken error surfaced verbatim + plain-language fix. $0 free tier, no card required. |
| **GitHub Releases (app distribution)** | Release assets (installer MSI via `cargo-wix`) | Up to 1,000 assets/release, < 2 GiB each. Never commit installer binaries into git. |
| **Telegram** | **No API.** Plain `https://t.me/<username>` (or `t.me/+...` if manually entered) link only | No bot, no token, no API fetch. |
| **Local loopback (Developer Mode)** | Built-in `axum` HTTP server on `127.0.0.1` (ephemeral port), serving the export directory | Loopback only (`127.0.0.1`, never `0.0.0.0`). |
