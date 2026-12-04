# Feature Spec — Playtime Tracking (Steam-like Time)

> **Source:** [srs.md](../../srs.md) §4.1 (`FR-T01..FR-T12`), §3.3 rule 4, §7.2 (`NF-R01..NF-R03`), §7.3 (`NF-S01..NF-S02`).

---

## 1. Normative Metric Definition

**Steam-like Time** is the **only** playtime metric in v1:
- Total time a game's process tree is running, from process creation to process exit, regardless of focus, input, menu, pause, alt-tab, minimize, second monitor, or AFK.
- Multiple distinct games running simultaneously each count in full.
- Precision: integer **seconds**.
- Clock source: monotonic tick (`GetTickCount64`), never wall-clock time.

---

## 2. Requirements (`FR-T01..FR-T12`)

| ID | Pri | Requirement |
|---|---|---|
| **FR-T01** | M | Poll process table every **1 s** as a standard user using `EnumProcesses()` / `CreateToolhelp32Snapshot()` + `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `QueryFullProcessImageNameW()` for full exe path. ETW and WMI SHALL NOT be used (require admin). |
| **FR-T02** | M | Only the actual registered game `.exe` runtime (and valid non-ignored game child processes spawned by a registered game `.exe` or by a short-lived bootstrapper that exits after spawning the registered game `.exe`) SHALL be tracked. Follow the **process tree**: root PID + descendants matched by Parent PID **and** process creation time (`GetProcessTimes`), while strictly ignoring common web browsers, standalone crash reporters, and any game-specific crash-reporter / crash-handler helper executables (see §3). Ignored processes SHALL NEVER start a session or keep an active session alive after the game `.exe` exits. |
| **FR-T03** | M | Identity SHALL be by **full exe path** (case-insensitive normalized Windows path), never by exe name alone (except degraded admin fallback `FR-T09`). Two games with the same exe name (e.g. `game.exe` in two folders) MUST be distinguished by full path. Active process tracking MUST be keyed by `(PID, process_creation_time)`, never by PID alone, because Windows recycles PIDs. |
| **FR-T04** | M | **Deterministic session lifecycle:** At most **one active session per `game_id`** at a time, even if the game has multiple registered `exe_paths` or multiple simultaneous instances running. The single active session starts when the first matching game `.exe` process runs and ends when the last matching game `.exe` (and any valid non-ignored game child process, if bootstrapped) exits, so playtime is never double-counted or summed across instances. |
| **FR-T05** | M | AFK SHALL count. Alt-tab, minimize, clicking a browser on a second monitor, pause/menu, and cutscenes SHALL count. No foreground logic or multi-monitor logic SHALL affect counting. |
| **FR-T06** | M | **Launchers SHALL NOT be counted.** Time spent in a launcher alone — before the actual game `.exe` launches, or while the launcher stays open after the game `.exe` exits — SHALL NOT accrue playtime. Only the actual game `.exe` runtime counts. |
| **FR-T07** | M | Accumulate session seconds in memory and flush to SQLite on state change (start/exit), on a **10–30 s heartbeat**, and on game exit/app quit. SHALL NOT commit + fsync every second. At most one heartbeat interval may be lost on crash/kill. |
| **FR-T08** | M | Do NOT rely on `PBT_APMSUSPEND` / sleep / shutdown handlers (`~2 s` or `0 s` on power loss). After sleep/hibernate within the same boot, reconcile with `GetTickCount64()`. After a cold reboot, crash, or power outage (`GetTickCount64()` resets to `0`), on app startup (including `--minimized` auto-start) finalize every unclosed session (`ended_mono IS NULL`) deterministically: preserve `started_mono`, set `ended_mono = started_mono + (duration_s * 1000)`, and derive all playtime totals exclusively from `SUM(sessions.duration_s)` (never cross-boot `ended_mono - started_mono`). |
| **FR-T09** | M | **Degraded admin mode:** If a game runs elevated and `OpenProcess` / `QueryFullProcessImageNameW` returns access denied to a standard user, track in degraded mode by matching `.exe` filename from `CreateToolhelp32Snapshot` (`szExeFile`) against filenames of registered `exe_paths`, marking `sessions.degraded = 1`. When active or shown in session history, UI SHALL show a yellow warning icon (`⚠️`) with hover tooltip `"Running as Administrator"`. |
| **FR-T10** | M | UWP / Microsoft Store games (under `ApplicationFrameHost.exe`) are OUT of v1. UI SHALL NOT claim to track them. |
| **FR-T11** | M | Display **exactly one** playtime number per game: Steam-like Time. Do NOT display Foreground Time or Active Time. Label next to the number SHALL read (or mean): `"Runtime — like Steam: from game open to game close, even if you alt-tab or go AFK."` NEVER claim `"100% accurate"`; honest claim is `"second precision, saved locally immediately."` |
| **FR-T12** | M | AFK detection SHALL NOT be implemented for counting in v1. |

---

## 3. Exact Ignored Processes & Descendants (`FR-T02`, `FR-T06`)

Ignored processes SHALL NEVER start a session, count toward playtime, or keep a game's process tree/session alive after the actual game `.exe` exits:
- **Launchers (`FR-T06`):** Any launcher executable before the registered game `.exe` starts or after it exits.
- **Web browsers:** `chrome.exe`, `msedge.exe`, `firefox.exe`, `brave.exe`, `opera.exe` (case-insensitive).
- **Standalone & game-specific crash reporters:** `WerFault.exe`, `WerFaultSecure.exe`, `CrashReportClient.exe`, `UnityCrashHandler64.exe`, `UnityCrashHandler32.exe`, `BsSndRpt.exe`, `BsSndRpt64.exe`, plus any game-specific crash-reporter or crash-handler helper executables (case-insensitive).

---

## 4. Tracker State Machine Rules

1. **Single active session per `game_id` (`FR-T04`):** Maintain at most one active `sessions` row per `game_id` regardless of how many registered `exe_paths` or simultaneous instances of that game are running. Open the session when the first matching game `.exe` starts; close it (`ended_mono = now_mono`) only when the last matching game `.exe` (and any valid non-ignored game child process, if bootstrapped) exits.
2. **Deterministic startup reconciliation (`FR-T08`, `FR-L02`):** Query `SELECT id, started_mono, duration_s FROM sessions WHERE ended_mono IS NULL`.
   - Since only one tracker instance runs (`FR-L01`), any row with `ended_mono IS NULL` on startup came from an unclean exit, crash, reboot, or power cut.
   - Finalize every such row deterministically before starting the 1 s poll loop: **preserve `started_mono`**, and execute `UPDATE sessions SET ended_mono = started_mono + (duration_s * 1000) WHERE id = ? AND ended_mono IS NULL`.
   - All playtime totals MUST be derived exclusively from `SUM(sessions.duration_s)` (never from cross-boot `ended_mono - started_mono`).
3. **Sleep/hibernate reconciliation (same boot):** Measure elapsed monotonic ms via `GetTickCount64()`. If `now_mono - last_tick_mono` jumps by e.g. > 5 s due to sleep while the process remained alive across wake (or exited during sleep — check if process still exists), reconcile carefully so running processes keep accurate `GetTickCount64()` elapsed seconds and exited processes stop cleanly.
4. **Paused games (`FR-G05`):** If `games.paused == 1`, do not open/accumulate new sessions for that game.
5. **Error visibility (`NF-R02`):** If the tracker thread panics or fails fatally, update tray icon state / log visibly; never silently stop tracking while pretending to run.
