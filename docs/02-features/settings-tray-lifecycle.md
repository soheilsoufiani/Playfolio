# Feature Spec — Settings, Toggles, Tray & Auto-Tray Lifecycle

> **Source:** [srs.md](../../srs.md) §4.9 (`FR-S01..FR-S03`), §4.10 (`FR-TR01..FR-TR10`), §2.5, §12 (`D-02`, `D-04`, `D-05`).

---

## 1. Settings & Toggles (`FR-S01..FR-S03`)

**Hard cap (`FR-S01`, `D-02`):** Exactly **6 coarse toggles** in v1 (plus Dark/Light gamer theme selector and Create/Restore Backup buttons). Do NOT add extra toggles.

| # | Toggle Name | Default | Behavior & One-Line Plain-Language Description |
|---|---|---|---|
| 1 | **Auto-tray when a game opens** | **ON** (`D-05`) | Automatically close the Playfolio window to the system tray when a tracked game comes to the foreground. |
| 2 | **Restore window when the game exits** | **OFF** (`D-04`) | Re-open the Playfolio window after a game exits if Playfolio auto-hid it earlier. |
| 3 | **Auto-publish after a session** | **OFF** | Automatically export and publish your site to Cloudflare Pages when a game session ends. |
| 4 | **Cover auto-fetch** | **ON** | Automatically fetch covers from Steam CDN / SteamGridDB (OFF = manual covers only). |
| 5 | **Start with Windows (minimized to tray)** | **OFF** | Register/remove standard-user `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` entry launching `playfolio.exe --minimized` (no admin). |
| 6 | **Disable achievements** | **OFF** | Hide manual achievement entry and percentages in both the desktop app and exported static site. |

Additional Settings page items (`FR-S02`, `FR-S03`):
- Dark / Light gamer theme selector (§8.4).
- **Create Backup** and **Restore Backup** buttons (§4.12); the **Create Backup** dialog (NOT Settings toggles) holds the optional `"Include covers & avatar"` checkbox (**OFF / unchecked by default**).
- API secrets inputs (Cloudflare API token, SteamGridDB API key) stored ONLY in **Windows Credential Manager** via `keyring`, never in SQLite `settings`, never logged, never exported/backed up.
- Non-secret settings stored in SQLite `settings` table as JSON values and included in backups/exports.

---

## 2. Tray & Window Destruction (`FR-TR01..FR-TR03`)

| ID | Pri | Requirement |
|---|---|---|
| **FR-TR01** | M | System tray using Slint's built-in `SystemTrayIcon` (Slint >= 1.17; no third-party tray crate). Minimum menu items: **Show**, **Pause tracking** (global toggle/indicator), **Quit**. |
| **FR-TR02** | M | Closing the window to tray SHALL **destroy the Slint window object** (releasing GPU/OpenGL context, textures, and decoded thumbnails). NEVER merely hide/minimize it. |
| **FR-TR03** | M | Tray-only state = tracker thread + tray icon + Win32 message loop only. Target budget: **< 15 MB** private RAM, **~0%** CPU (`NF-P02`, `NF-P04`). |

---

## 3. Auto-Tray State Machine & Focus Protection (`FR-TR04..FR-TR10`)

| ID | Pri | Requirement |
|---|---|---|
| **FR-TR04** | M | **Trigger:** `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT \| WINEVENT_SKIPOWNPROCESS)` checking `GetAncestor(hwnd, GA_ROOT)`, `IsIconic`, `DwmGetWindowAttribute(DWMWA_CLOAKED)` to confirm the foreground root window belongs to a tracked game's process tree. Do NOT trigger on process start alone. Hook callback forwards via `Waker`/`EventLoopProxy` to UI thread — NEVER call UI/window functions directly from hook callback. |
| **FR-TR05** | M | When auto-tray fires while a Playfolio window is visible, destroy the window (tray only) and set `auto_hidden_by_game = true` + record which game triggered it. |
| **FR-TR06** | M | **Manual-override latch:** A user-initiated Show (tray click or single-instance relaunch) while a game is running sets `user_override_until_game_exit = true`. The hook SHALL NOT immediately re-hide the window. Latch clears only on game exit (process exit, NOT alt-tab). If the user closes the window manually, it goes to tray normally (and clears `auto_hidden_by_game` so restore-on-exit won't unexpectedly fire unless auto-hidden). |
| **FR-TR07** | M | **Never steal focus:** Create window hidden (`visible: false` / `SWP_NOACTIVATE`); never call `set_focus()` on automatic show (e.g., restore-on-exit). Must not minimize an exclusive-fullscreen game. |
| **FR-TR08** | M | **Transition + grace:** Auto-hide arms only on a **transition** of foreground into the game (not merely "game is running"). Alt-tabbing back to Playfolio does not re-hide until the game becomes foreground again. Apply a **~2 s continuous foreground grace** before auto-hiding. |
| **FR-TR09** | M | **Restore-on-exit (default OFF):** If toggle #2 is ON, restore window on game exit ONLY if `auto_hidden_by_game == true` AND user did not manually hide/show in between. Fires on game process exit only, never on alt-tab. |
| **FR-TR10** | M | **UAC / secure desktop / lock screen:** Monitor via `WTSRegisterSessionNotification`; treat lock/secure desktop as pause for auto-tray. Never auto-hide or auto-show on those transitions. |
