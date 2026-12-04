# Playfolio v1.0 — Phased Build Roadmap (Context-Anchored)

> **Purpose:** Ordered build phases so implementation proceeds cleanly from headless core -> Windows tracker -> export/publish/backup -> Slint UI & tray -> Windows verification & MSI installer. Each phase lists the exact spec files to load into context before writing code.
> **Rule:** Always also apply [playfolio-guardrails](../../.agents/skills/playfolio-guardrails/SKILL.md) (and `rust-skills` / `sqlite-best-practices` where applicable).

---

## Phase 1 — Workspace Scaffolding, Guardrails CI & SQLite Store (`playfolio-core`)

**Load into context:**
- [constraints-and-guardrails.md](../00-overview/constraints-and-guardrails.md)
- [system-architecture.md](../01-architecture/system-architecture.md)
- [data-model-and-storage.md](../01-architecture/data-model-and-storage.md)

**Deliverables:**
1. Cargo workspace (`Cargo.toml`, `crates/playfolio-core`, `crates/playfolio-app`, `migrations/`, `scripts/`, `ui/`).
2. Pin Slint (`>= 1.17`) in `Cargo.toml`; verify `playfolio-core` has **zero UI dependencies**.
3. CI / local script (`scripts/check_banned_apis.sh` / `.ps1`) failing build if any banned Win32 symbol (`NF-S01`) appears anywhere in the codebase.
4. Runtime directory resolution under `%LOCALAPPDATA%\Playfolio\` (`playfolio.db`, `covers/`, `cache/`, `export/`, `logs/`).
5. Numbered SQLite migration runner (`migrations/0001_initial.sql`) with WAL mode, `synchronous=NORMAL`, foreign keys (`ON DELETE CASCADE` on `sessions.game_id`), safety-copy-before-migrate (`D-03`), single-writer bounded typed write-command channel (`mpsc` + `oneshot` reply), batched first-paint query, GUID helpers, and canonical lowercase GUID `slug`.
6. Windows Credential Manager wrapper (`keyring`) for Cloudflare API token + SteamGridDB key (`FR-S03`, `NF-S06`).
7. Unit/integration tests for store CRUD, migrations, GUIDs, and batched query.

---

## Phase 2 — Process-Tree Tracker & Foreground Auto-Tray Engine (`playfolio-core` / Win32)

**Load into context:**
- [constraints-and-guardrails.md](../00-overview/constraints-and-guardrails.md)
- [playtime-tracking.md](../02-features/playtime-tracking.md)
- [settings-tray-lifecycle.md](../02-features/settings-tray-lifecycle.md)

**Deliverables:**
1. Win32 process enumerator (`CreateToolhelp32Snapshot` / `EnumProcesses` + `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `QueryFullProcessImageNameW` + `GetProcessTimes`), strictly standard-user and strictly using allowed APIs (`NF-S02`).
2. Process-tree tracker:
   - Root PID + descendants keyed by `(PID, creation_time)`.
   - Ignored process/descendant filters (launchers, browsers, standalone & game-specific crash reporters/crash-handler helpers from `FR-T02`/`FR-T06`).
   - Short-lived bootstrapper survival, full normalized path identity (`FR-T03`), single active session per `game_id` (`FR-T04`), multi-game independence.
   - Degraded admin mode (`szExeFile`, `degraded = 1`) when `OpenProcess` is denied (`FR-T09`).
3. Monotonic clock (`GetTickCount64`), in-memory accumulation, 10–30 s heartbeat flush, sleep/hibernate reconciliation, deterministic startup `ended_mono IS NULL` finalization (preserve `started_mono`, `ended_mono = started_mono + duration_s * 1000`, totals strictly from `SUM(sessions.duration_s)` — `FR-T08`, `FR-L02`).
4. Foreground watcher (`SetWinEventHook(EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)`, `GA_ROOT`, `IsIconic`, `DWMWA_CLOAKED`, `WTSRegisterSessionNotification` lock/UAC pause) + 2 s foreground grace + `auto_hidden_by_game` / `user_override_until_game_exit` state machine (`FR-TR04..FR-TR10`).
5. Headless tests for process-tree matching, duplicate suppression, crash/reboot finalization, and auto-tray latch transitions.

---

## Phase 3 — Covers, Progress Imports, Backup/`age`, Static Site Export, Dev Server & Publish

**Load into context:**
- [covers-and-imports.md](../02-features/covers-and-imports.md)
- [backup-and-migration.md](../02-features/backup-and-migration.md)
- [static-site-and-publish.md](../02-features/static-site-and-publish.md)

**Deliverables:**
1. **Covers (`FR-C01..FR-C05`):** Steam CDN + SteamGridDB (user key) + manual image picker; disk thumbnail cache (`cache/`) resized to display size (~240 px); bounded 2-worker decode pool with request cancellation.
2. **Imports (`FR-I01..FR-I05`):** Manual hours/minutes entry, CSV & JSON importer (documented format, per-row error reporting), Steam `localconfig.vdf` & JSON `playtime_forever` importer, Playnite mapping.
3. **Backup & JSON Migration (`FR-B01..FR-B05`, `FR-X01..FR-X02`):**
   - Uncompressed `.tar` (checkpointed `playfolio.db` + non-secret settings; local covers/avatar included only when selected in Create Backup dialog, OFF by default) encrypted via standard `age` (`scrypt` passphrase KDF).
   - Safe restore for both media-included and DB-only variants with pre-restore backup copy, clean wrong-passphrase error, and graceful UI/export fallback for missing local media.
   - Unencrypted JSON export/import omitting all secrets.
4. **Static Site Exporter (`FR-W01`, `FR-TG01..FR-TG04`, §9):**
   - Clean rebuild of `export/` (`index.html`, `games/<games.id>/index.html` using canonical lowercase GUID slug, `assets/covers/`, responsive `assets/style.css`, OpenGraph tags, Telegram `https://t.me/<username>` normalization & plain link, hidden/paused/achievements toggles respected, missing local media skipped cleanly, zero JS frameworks).
5. **Developer Mode (`FR-D01..FR-D04`):** Built-in `axum` server bound strictly to `127.0.0.1` serving `export/`.
6. **Cloudflare Pages Publisher (`FR-W02..FR-W07`):** Direct upload API, `GET /client/v4/accounts` account detection/picker, project creation on first publish, explicit `"That address is taken — try another one."` error, non-intrusive auto-publish failure status.
7. Headless tests for export determinism, Telegram normalization, `age` backup/restore round-trip + wrong passphrase, JSON migration, and CSV/Steam importers.

---

## Phase 4 — Slint UI, System Tray, Single Instance & Themes (`playfolio-app` + `ui/`)

**Load into context:**
- [ui-and-theming.md](../03-ui-slint/ui-and-theming.md)
- [library-profile-achievements.md](../02-features/library-profile-achievements.md)
- [settings-tray-lifecycle.md](../02-features/settings-tray-lifecycle.md)
- [system-architecture.md](../01-architecture/system-architecture.md)

**Deliverables:**
1. Single instance enforcement (`FR-L01`: named mutex + `show` wakeup) and `--minimized` startup + `HKCU\...\Run` toggle registration.
2. Renderer selection & OpenGL probe (FemtoVG default, software fallback, native error dialog if none works, renderer logged & exposed in diagnostics).
3. `SystemTrayIcon` (Show, Pause tracking, Quit) + destroy-on-close-to-tray lifecycle (`FR-TR01..FR-TR03`, `FR-TR07` `SWP_NOACTIVATE`).
4. `slint-themekit` globals with Dark (default) and Light gamer themes (`>= 4.5:1` contrast, finite state-driven animations only).
5. All 5 screens + First-Run Guided Wizard:
   - Library (virtualized grid, 1 batched query on open, bounded cover prefetch, search/sort)
   - Game page (single Steam-like Time + exact label + `⚠️` admin tooltip, manual achievements, editable comment, session history, pause/hide/edit/hard-delete remove confirmation)
   - Profile & Settings (exact 6 coarse toggles, theme selector, Create Backup dialog with OFF-by-default media checkbox / Restore Backup, Secrets, Imports, warnings for slug & Telegram)
   - Add Game / First-Run Wizard (explicitly instruct user to pick actual game `.exe`, not launcher)
   - Publish / Developer Mode (export/dev URL/renderer diagnostics/publish status badge)
6. Keyboard navigation & accessibility verification.

---

## Phase 5 — Windows Verification, Performance Gates & MSI Installer (`cargo-wix`)

**Load into context:**
- [performance-and-reliability.md](../04-verification/performance-and-reliability.md)
- [acceptance-and-release-checklist.md](../04-verification/acceptance-and-release-checklist.md)
- [constraints-and-guardrails.md](../00-overview/constraints-and-guardrails.md)

**Deliverables:**
1. `cargo-wix` MSI packaging (standard user install, no elevation during runtime).
2. Execute all 11 Definition of Done items (`§10.1`) and all Release Checklist items (`§10.2`) on Windows 10/11 target hardware (including WPR/WPA profiling, software-renderer test, exclusive-fullscreen focus test, `taskkill` / reboot test, and Cloudflare Pages throwaway publish test).
3. Run banned-API CI check, code-signing/VirusTotal checklist, and document release verification results.
