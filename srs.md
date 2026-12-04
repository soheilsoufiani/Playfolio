# Playfolio — Software Requirements Specification (SRS) v1.0

**For:** Claude Code (implementing agent) + the human owner (soheil)  

**Date:** 30 November 2026  

**Status:** v1 scope FROZEN. All architectural and product decisions in §12 are confirmed by the owner. Do not re-open settled decisions without asking the owner.  

**Source of truth:** `srs.md` itself is the self-contained, authoritative v1 specification. Earlier feasibility notes (`playfolio-final-validation-fa.md`, 29 Nov 2026) are historical pre-SRS background not shipped in this repository.

**Language note:** This SRS, the Slint desktop UI copy, and the generated static site HTML are English-only in v1 (no RTL or multi-language localization in v1).

> **Instruction to Implementing Agent:** Implement v1 exactly as specified here. This SRS (`srs.md`) is the sole authoritative v1 specification — do not add features from the "Out of scope" list (§11). Do not invent a second playtime metric, a comment system, a live-sync service, or a launcher integration. If a requirement is ambiguous in a way that changes behaviour, stop and ask; do not guess on: playtime definition, renderer choice, tray behaviour, backup format, or publish flow.

---

## 1. Introduction

### 1.1 Purpose

Playfolio is an open-source, local-first Windows desktop application that records how long the user plays their games and publishes a personal static web page from that data. This SRS specifies v1 completely enough to build it: what it must do, what it must not do, the exact playtime definition, the UI stack, the data model, the publish/backup flows, and the measurable acceptance criteria.

### 1.2 Scope

v1 is a **single-user, single-machine, local-first** application:

- Tracks playtime of **bare standalone `.exe` games** (no launcher integration).
- Shows the library, per-game pages, and the user's own comment about each game in a native desktop UI.
- Exports a **static personal website** (profile, game tiles, game pages, Telegram-channel button) and publishes it to the user's own Cloudflare Pages project.
- Backs up all data in one encrypted file so progress survives a device change.
- Includes a Developer Mode to preview the exact published site locally before publishing.

v1 has **no central account, no server, no backend, no live sync, no social features, no video hosting, and no automatic achievement detection** (see §11).

### 1.3 Definitions

| Term | Meaning |
|---|---|
| Steam-like Time | The ONLY playtime metric in v1. Total time a game's process tree is running, from process creation to process exit, regardless of focus, input, menu, pause, alt-tab, minimize, second monitor, or AFK. Seconds precision, stored locally immediately. See §4.1. |
| Game | A user-registered entry: display name + one or more known executable paths (full paths). Identity is by full exe path, never by exe name alone. |
| Session | One continuous run of a game's process tree (process start → process exit), recorded with start/end monotonic timestamps and accumulated seconds. |
| Process tree | Root PID + all descendants, matched by Parent PID and process creation time. |
| Publish | Generating the static site files and uploading them to the user's Cloudflare Pages project. This is a one-way export, NOT sync. |
| Backup | One encrypted file containing the full local database + non-secret settings (and optionally local cover/avatar files when selected in Create Backup, OFF by default), portable to another device. |
| Developer Mode | A local preview mode that serves a clean rebuild of the exact production export on `127.0.0.1` for inspection in a browser before publishing. |
| Slug | The page address chosen by the user (e.g. `myname` in `myname.pages.dev`). Unique only inside the chosen host's namespace, first-come-first-served. |

### 1.4 References

- Historical background: `playfolio-final-validation-fa.md` (pre-SRS feasibility validation, 29 Nov 2026 — external historical document not shipped in this repository; `srs.md` is self-contained and authoritative for all v1 requirements). Underlying external references: Microsoft Learn Win32 docs, Slint docs, Dawloom Tauri/Electron/WPF benchmark Oct 2026, Gitust/Slint measurements Nov 2026, Clypy hidden-window CPU Oct 2026, Cloudflare Pages limits 28 Nov 2026, Telegram FAQ, GitHub achievement repos (reference only, never dependencies): PSerban93/Achievements MIT, Morsomus/Lymalink GPL-3.0, RomanGumeniuk/Achievement-Watcher-Fixed LGPL-3.0.
- License: Apache-2.0 (recommended). A repository without a LICENSE file is not open source — ship `LICENSE` (Apache-2.0) from day one.

### 1.5 Overview

The rest of this document: §2 overall description, §3 architecture, §4 functional requirements (numbered FR-xx, each testable), §5 data model, §6 external interfaces, §7 non-functional requirements, §8 UI requirements, §9 static-site requirements, §10 verification and acceptance criteria, §11 out of scope, §12 settled product decisions for v1.

---

## 2. Overall Description

### 2.1 Product Perspective

```
Desktop app (Rust, single process, local SQLite)
  Headless tracker thread: 1s process-tree polling
  + Foreground hook ONLY for auto-tray (SetWinEventHook)
  + Slint UI window, created on demand, DESTROYED on close-to-tray
  → Static site export (profile + tiles + game pages + own comment + Telegram button)
  → Cloudflare Pages (free, direct upload)
  → Cover/avatar: plain files inside the Pages deploy (no R2)
  → Telegram button: t.me/username link (no API)
  → Local DB is the source of truth; export/import = device migration
  → Backup: one standard age-encrypted file (passphrase-protected; DB + non-secret settings by default, covers/avatar optional)
  → Achievements: manual entry (unlocked/total); Steam-only auto-sync is post-v1
```

The tracker runs from app start (in the tray). The UI window is **not** kept alive while hidden — it is created when the user opens it and destroyed when it goes to tray. There is no second process, no IPC protocol, and no webview in v1.

### 2.2 User Classes

One user class: a PC gamer on Windows 10/11 who plays standalone `.exe` games, wants an accurate Steam-like playtime record and a personal page for it, and can do a short guided setup (pick a page slug, optionally add a SteamGridDB key, optionally set a backup passphrase). No admin rights are required or requested. No account creation is required inside the app.

### 2.3 Operating Environment

- OS: Windows 10 / 11, standard (non-admin) user, x86-64.
- Hardware target (normal laptop target): Intel Core i5-1135G7 / Ryzen 5 5500U class, 8–16 GB RAM, Intel UHD / Iris Xe integrated graphics, SSD. The app must also **open** on a machine with no usable GPU driver (Microsoft Basic Display Adapter) via the software-renderer fallback — it must not crash outright.
- Runtime dependencies: none beyond what ships in the installer. No .NET runtime, no WebView2 runtime dependency, no Node/Electron runtime.
- Network: only on explicit user actions (cover fetch, publish, update check if implemented as manual). No telemetry, no background network at startup, no network at window-open.

### 2.4 Design and Implementation Constraints

| ID | Constraint |
|---|---|
| C-01 | Language: **Rust** (stable). Single binary + installer. `cargo build --release`. Installer via `cargo-wix` → real MSI. |
| C-02 | UI: **Slint** (pin the exact version in `Cargo.toml`; see §8). Renderer: FemtoVG (GPU) by default, software renderer as automatic fallback. **Do NOT use Tauri / WebView2 / Dioxus / Electron.** |
| C-03 | Database: local SQLite via `rusqlite` (preferred) or `sqlx`. Bundled SQLite, single `.db` file, WAL mode, numbered migrations, single-writer (only the tracker thread writes; UI/background mutations route through the tracker's bounded typed write-command channel; UI reads via a read-only connection or through the tracker). |
| C-04 | No admin: the app must never request elevation. All tracking APIs must work as a standard user. |
| C-05 | No banned APIs anywhere in the codebase (see §7.3). A CI grep/lint must fail the build if they appear. |
| C-06 | Single instance: a second launch must show the existing window, never start a second tracker. Named mutex + named pipe / loopback port carrying a `show` verb. |
| C-07 | Open source, Apache-2.0. No proprietary-only dependency may be required to build v1. |
| C-08 | Total cost to the user for the v1 web side: **$0, no card required** (Cloudflare Pages free tier, GitHub Releases for the installer). |
| C-09 | Runtime data directory: all mutable application files (`playfolio.db`, `covers/`, `cache/`, `export/`, `logs/`) SHALL live under `%LOCALAPPDATA%\Playfolio\`. Never write mutable files into the installation directory (`Program Files`). |

### 2.5 Confirmed Product Decisions (see §12)

- Backup destination in v1: local encrypted file only (no card required; remote cloud destinations are out of v1).
- Coarse toggles capped at **6** in v1 (plus theme selector and backup buttons).
- Backup format: standard `age` passphrase encryption (CLI-portable with official `age` tools).
- Auto-tray default **ON** (with manual-override latch); restore-on-game-exit default **OFF**.
- Steam's server quirks (minute rounding, ~30–60 min sync delay, loss of unpublished time on a killed session) are **NOT** mimicked; the local equivalent uses seconds precision and immediate local persistence.

---

## 3. System Architecture

### 3.1 Components

| Component | Responsibility | Threading |
|---|---|---|
| Tracker | Polls the process table every 1 s; maintains the process tree per registered game; accumulates session seconds in memory; flushes to SQLite on state change, every 10–30 s heartbeat, and on game exit. Owns the single-writer bounded typed write-command channel (`mpsc` + per-request reply `oneshot`) and executes all DB mutations sequentially inside transactions. | Dedicated worker thread. Never blocks the UI thread. |
| Foreground watcher | `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT \| WINEVENT_SKIPOWNPROCESS)` + 1 s adaptive polling repair. Used **only** for auto-tray. Never used for counting. | Tracker thread (message pump required for out-of-context WinEvent callbacks). |
| UI (Slint) | Library view, game pages, profile/settings, import/export, publish, Developer Mode controls. Created on demand, destroyed on close-to-tray. | Main thread. All heavy work (cover decode, DB reads beyond the first query, network) off the UI thread. |
| Store (SQLite) | Games, sessions, achievements (manual), profile, settings, covers metadata. WAL + `synchronous=NORMAL`. All UI/background writes (game CRUD, profile, settings, manual achievements, imports, backup restore) route through the Tracker's bounded typed `mpsc` write-command channel with per-request `oneshot` reply, strict FIFO ordering, explicit SQLite transactions (rollback on error), and typed error propagation back to the caller. | Single writer (tracker). |
| Exporter | Builds the static site from the DB into a clean output directory (deterministic, rebuild-from-scratch each time). | Background thread; UI shows progress, never blocks. |
| Publisher | Uploads the export directory to the user's Cloudflare Pages project (direct upload / Wrangler-compatible API). Reports slug-taken errors clearly. | Background thread, user-initiated only. |
| Backup | Encrypts `playfolio.db` + non-secret settings (and local covers/avatar only when opted in via the Create Backup dialog checkbox, OFF by default) into one standard `age` passphrase-encrypted file, and restores cleanly from either variant. | Background thread, user-initiated only. |
| Dev server | Built-in Rust `axum` server on `127.0.0.1` serving the exact production export directory. Loopback only. | Background thread, Developer Mode only. |

### 3.2 Suggested Repository Layout (adapt, do not treat as law)

```
playfolio/
  Cargo.toml / Cargo.lock
  LICENSE (Apache-2.0)
  README.md
  crates/
    playfolio-core/      # tracking, store, export, backup, publish (no UI deps)
    playfolio-app/       # Slint UI + tray + single-instance + main()
  ui/                    # .slint files (components, theme tokens, screens)
  migrations/            # numbered SQLite migrations
  docs/                  # this SRS, validation reports, runbooks
  scripts/               # release, signing, VirusTotal scan checklist
```

### 3.3 Key Design Rules (non-negotiable)

1. **The window is destroyed on close-to-tray, never merely hidden.** A hidden window keeps rendering (measured: hidden WebView2 windows burned 16.6% of one core around the clock in a cited 2026 case; the same failure mode exists for any retained renderer). Tray-only state = tracker + tray icon only.
2. **First paint = shell + one batched SQLite query only.** No filesystem scan, no cover decode, no network, no update check before first paint.
3. **Repaint on change only.** No continuous render loop, no `requestAnimationFrame`-style loop, no infinite animations. A session-time counter updates at most 1×/s and only its text rectangle.
4. **Never trust a sleep/shutdown handler to save data.** Save session start + heartbeat every 10–30 s. After sleep/hibernate (same boot), reconcile with the monotonic clock (`GetTickCount64`). After a cold reboot or sudden power outage (where `GetTickCount64` resets to `0`), finalize any unclosed session (`ended_mono IS NULL`) on startup deterministically: preserve `started_mono`, set `ended_mono = started_mono + (duration_s * 1000)`, and derive all playtime totals exclusively from `SUM(sessions.duration_s)` (never cross-boot `ended_mono - started_mono`).
5. **One writer, one instance, one metric.** One SQLite writer, one running instance, one displayed playtime number (Steam-like Time).

---

## 4. Functional Requirements

Priority: **M** = must (v1), **S** = should (v1 if cheap, else v1.1), **—** = out of v1 (listed for traceability only).

### 4.1 Playtime Tracking (the core — Steam-like Time)

**Definition (normative).** Steam-like Time for a game = the total time its process tree is running, from process creation to process exit, regardless of focus, input, menu, pause, alt-tab, minimize, second monitor, or AFK. Multiple games running at once each count in full. Precision: seconds. Clock: monotonic tick (`GetTickCount64`); never wall-clock time.

| ID | Pri | Requirement |
|---|---|---|
| FR-T01 | M | The tracker SHALL poll the process table every 1 s as a standard user, using `EnumProcesses()` / `CreateToolhelp32Snapshot()` + `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `QueryFullProcessImageNameW()` to obtain the full exe path. ETW and WMI SHALL NOT be used (they require admin). |
| FR-T02 | M | Only the actual registered game `.exe` runtime (and valid non-ignored game child processes spawned by a registered game `.exe` or by a short-lived bootstrapper that exits after spawning the registered game `.exe`) SHALL be tracked. The tracker SHALL follow the **process tree**: root PID + descendants matched by Parent PID **and** process creation time (`GetProcessTimes`), while strictly ignoring common web browsers (`chrome.exe`, `msedge.exe`, `firefox.exe`, `brave.exe`, `opera.exe`), standalone crash reporters (`WerFault.exe`, `WerFaultSecure.exe`, `CrashReportClient.exe`, `UnityCrashHandler64.exe`, `UnityCrashHandler32.exe`, `BsSndRpt.exe`, `BsSndRpt64.exe`), and any game-specific crash-reporter / crash-handler helper executables. Ignored processes SHALL NEVER start a session or keep an active session alive after the game `.exe` exits. |
| FR-T03 | M | Identity SHALL be by **full exe path**, never by exe name alone. Two games with the same exe name (e.g. `game.exe` in two folders) MUST be distinguished by path. A game MUST be keyed by (PID + process creation time), never by PID alone, because Windows recycles PIDs. |
| FR-T04 | M | Deterministic session lifecycle: there SHALL be at most **one active session per `game_id`** at a time, even if the game has multiple registered `exe_paths` or multiple simultaneous instances running. The single active session starts when the first matching game `.exe` process runs and ends when the last matching game `.exe` (and any valid non-ignored game child process, if bootstrapped) exits, so playtime is never double-counted or summed across instances. |
| FR-T05 | M | AFK SHALL count. Alt-tab, minimize, clicking a browser on a second monitor, pause/menu, and cutscenes SHALL count. No foreground logic SHALL affect counting. No multi-monitor logic SHALL affect counting. |
| FR-T06 | M | **Launchers SHALL NOT be counted.** Time spent in a launcher alone — before the actual game `.exe` launches, or while the launcher remains open after the game `.exe` exits — SHALL NOT accrue playtime. Only the actual game `.exe` runtime counts. |
| FR-T07 | M | The tracker SHALL accumulate session seconds in memory and flush to SQLite on state change, on a 10–30 s heartbeat, and on game exit. It SHALL NOT commit + fsync every second. On a killed/crashed session, at most the last heartbeat interval may be lost. |
| FR-T08 | M | Sleep/hibernate/power-loss handlers SHALL NOT be relied on for saving (`PBT_APMSUSPEND` gives ~2 s and power cuts give 0 s). After sleep/hibernate within the same boot, the tracker SHALL reconcile with `GetTickCount64()`. After a sudden power outage, crash, or reboot (when `GetTickCount64()` resets to 0), on app startup (including Windows auto-start in the tray) any unclosed session (`ended_mono IS NULL`) SHALL be finalized deterministically: preserve the recorded `started_mono`, set `ended_mono = started_mono + (duration_s * 1000)`, and derive all playtime totals exclusively from `SUM(sessions.duration_s)` (never cross-boot `ended_mono - started_mono`). |
| FR-T09 | M | A game running with administrator rights (where `OpenProcess` / `QueryFullProcessImageNameW` is denied to a standard user) SHALL be tracked in **degraded mode** by matching the `.exe` filename from `CreateToolhelp32Snapshot` (`szExeFile`) against the filename of registered `exe_paths`, marking the session `degraded = 1`. When active or shown in session history, the UI SHALL display a yellow warning icon (`⚠️`) that shows the tooltip `"Running as Administrator"` on hover. |
| FR-T10 | M | UWP / Microsoft Store games (under `ApplicationFrameHost.exe`) are OUT of v1. The UI SHALL NOT claim to track them. |
| FR-T11 | M | The UI SHALL display **exactly one** playtime number per game: Steam-like Time. It SHALL NOT display Foreground Time or Active Time as a second number. The label next to the number SHALL read (or mean): "Runtime — like Steam: from game open to game close, even if you alt-tab or go AFK." The UI SHALL NEVER claim "100% accurate"; the honest claim is "second precision, saved locally immediately." |
| FR-T12 | M | AFK detection SHALL NOT be implemented for counting in v1. (If an optional Active Time metric is ever added post-v1, it must use only the safe APIs in §7.3.) |

### 4.2 Game Library (manual registration in MVP)

| ID | Pri | Requirement |
|---|---|---|
| FR-G01 | M | The user SHALL add a game manually in the MVP by picking its `.exe` (file picker). The Add Game and First-Run Wizard UI SHALL explicitly instruct the user to select the **actual game `.exe`** (not a launcher executable) and allow editing `exe_paths` later if a launcher was picked by mistake. Fields: display name (default = exe file name without extension, editable), permanent GUID-based URL `slug` (locked to the game's canonical lowercase GUID `games.id`, auto-generated on creation, unique, immutable when `display_name` changes), `exe_paths` — a game may have more than one known exe path (editable list), optional Steam App ID (for Steam CDN covers), cover (auto or manual, §4.5), own comment (free text). |
| FR-G02 | M | The library view SHALL list all games with cover thumbnail, name, Steam-like Time, and achievement % (manual, §4.4). The list SHALL be virtualized/paginated: only visible rows (+1 screen of prefetch) are rendered. |
| FR-G03 | M | The game page SHALL show: name, cover, Steam-like Time (the single number, plus yellow `⚠️` icon with hover tooltip `"Running as Administrator"` if tracked in degraded mode), achievements (manual unlocked/total + %, hidden when "Disable achievements" is ON), the player's own comment (editable static text), and session history (list of sessions with start/end, duration, and `⚠️` admin indicator where applicable). |
| FR-G04 | M | The user SHALL be able to edit a game's display name, exe path list, cover, and comment, and to remove a game from inside Playfolio. Deleting or uninstalling game files on disk outside Playfolio SHALL keep the game entry and all playtime/session history intact. Explicitly removing a game **from inside Playfolio** (after confirmation) SHALL hard-delete it completely from everywhere (`games` row + all `sessions` rows via `ON DELETE CASCADE` / transactional delete, cleanup of unreferenced local cover/thumbnail cache files, and exclusion from future static exports; no soft-delete `deleted_at` and no orphaned history). |
| FR-G05 | M | Per game, the user SHALL have two independent controls: (a) **Pause tracking** (stops recording new playtime for that game, while keeping the game visible on the published website), and (b) **Mark as hidden** (hides the game from the exported static website). |

### 4.3 Profile

| ID | Pri | Requirement |
|---|---|---|
| FR-P01 | M | Profile fields: display name, username (= page slug, §9.2), avatar (image file, user-provided), short bio. All stored locally; published only via the static export. |
| FR-P02 | M | The setup wizard SHALL warn that the slug must be chosen carefully: on Cloudflare Pages a `*.pages.dev` address **cannot be renamed** — fixing a typo means deleting and recreating the project (losing the old URL). |
| FR-P03 | M | Avatar SHALL be a plain image file included in the export; no image-hosting service is required. |

### 4.4 Achievements (manual only in v1)

| ID | Pri | Requirement |
|---|---|---|
| FR-A01 | M | Achievements per game SHALL be manual entry only: unlocked count and total count (X of Y), editable by the user. When "Disable achievements" is OFF (default), the tile, game page, and exported static site show the resulting %; when ON, achievement UI is hidden everywhere. |
| FR-A02 | M | The app SHALL NOT claim automatic achievement detection in v1. No achievement-engine dependency SHALL be added (the three repos checked — PSerban93/Achievements, Morsomus/Lymalink, RomanGumeniuk/Achievement-Watcher-Fixed — are reference material only, not dependencies; see validation §7). |
| FR-A03 | — | Post-v1 (out of scope): optional Steam-only auto-sync with the user's own API key; optional emulator save-file watching, explicitly opt-in and labelled "fragile / emulator-dependent, separate from the bare-.exe core". Do not build these in v1. |

### 4.5 Covers

| ID | Pri | Requirement |
|---|---|---|
| FR-C01 | M | Cover source order: (1) Steam CDN, (2) SteamGridDB with the user's own API key, (3) manual image file chosen by the user. The user SHALL be able to override any cover manually at any time. |
| FR-C02 | M | Covers SHALL be decoded off the UI thread, at display size only (e.g. max side ~240 px for tiles), from a disk thumbnail cache (encoded bytes cached; decoded pixels never cached unboundedly). Bounded worker pool (2 workers / serial queue — never one thread per image). Requests for rows scrolled away SHALL be cancelled; a placeholder shows until the thumbnail arrives. |
| FR-C03 | M | A 600×900 cover decoded at full size (~2 MB of pixels; 100 at once ≈ 200 MB) SHALL NEVER be decoded to show a 120 px tile. Thumbnails SHALL be dropped when the window is destroyed. |
| FR-C04 | M | The public site SHALL show only user-uploaded artwork (covers/avatars the user provided or that were fetched with the user's own key). No scraped artwork SHALL be published without that provenance. |
| FR-C05 | S | The user SHOULD be able to refresh a single game's cover on demand. No bulk re-download at startup. |

### 4.6 Import of Previous Progress

| ID | Pri | Requirement |
|---|---|---|
| FR-I01 | M | The user SHALL be able to enter previous playtime manually per game (hours/minutes, added to the tracked total and labelled as imported). |
| FR-I02 | M | Import SHALL support CSV and JSON files (documented format in the repo: game identifier = exe path or display name + seconds). Invalid rows SHALL be reported per-row and skipped, never abort the whole import silently. |
| FR-I03 | M | Import from Steam data SHALL support both local Steam `localconfig.vdf` files on disk and Steam JSON exports (`playtime_forever`), as both use the same Process Time metric. Imported Steam time SHALL be labelled as imported-from-Steam. |
| FR-I04 | S | Import from Playnite SHOULD be supported (same CSV/JSON path if Playnite export maps to it; otherwise a documented mapping). |
| FR-I05 | M | For a bare `.exe` with no prior record, there is no automatic history to import. The UI SHALL say so rather than inventing data. |

### 4.7 Static Site Export and Publish (Cloudflare Pages)

| ID | Pri | Requirement |
|---|---|---|
| FR-W01 | M | Export SHALL generate a complete static site into a clean output directory, rebuilt from scratch on every export (deterministic; no stale files from a previous export). Contents: profile page, game tiles (index), one page per game, the user's own comment per game, Telegram button. No JavaScript framework, no backend, no comments, no posts, no video. |
| FR-W02 | M | Publish SHALL upload the export directory to the user's own Cloudflare Pages project by direct upload (Wrangler-compatible API) using a user-provided **Cloudflare API token** (stored in Windows Credential Manager; in-app guide specifies the required `Account → Cloudflare Pages → Edit` permission). On publish, Playfolio SHALL auto-detect the Account ID via `GET /client/v4/accounts` (showing an account picker only if the token has access to multiple accounts) and create the Pages project via API on first publish if it does not yet exist. Direct uploads MUST NOT consume the 500/month Git builds budget, so "publish after every session" stays free. |
| FR-W03 | M | If the chosen project name/slug is taken, publish SHALL fail with a clear, actionable error: "That address is taken — try another one." It SHALL NEVER promise a slug is free before the host confirms it. |
| FR-W04 | M | The site SHALL be publishable with **$0 and no card**: Cloudflare Pages free tier (unlimited static bandwidth/requests, 20,000 files per site, 25 MB per file, 100 projects, 100 custom domains per project with free TLS). A 100-game library (~10–30 MB) is far below every limit. |
| FR-W05 | M | Cloudflare Pages (free tier) SHALL be the sole publish target in v1. GitHub Pages is deferred to post-v1. Netlify (300 credits/month limit) and Vercel Hobby (non-commercial restriction) SHALL NOT be used. |
| FR-W06 | M | The export SHALL include the Telegram button as a plain link (see §4.8). No Telegram API calls SHALL be made by the app, ever. |
| FR-W07 | M | The user SHALL be able to publish on demand from the UI and see the last publish time + published URL. Auto-publish after a session is controlled by toggle #3 (default OFF, §4.9). If a background auto-publish fails (e.g. offline), Playfolio SHALL record a non-intrusive status badge on the Publish screen (and optional tray tooltip) and SHALL NOT spawn a modal error dialog that could disrupt another game. |

### 4.8 Telegram Button

| ID | Pri | Requirement |
|---|---|---|
| FR-TG01 | M | The profile/site SHALL store exactly one plain string: the Telegram username without `@` (or a full `t.me/…` URL). The app SHALL normalize input: strip `@`, `https://t.me/`, `http://t.me/`, and trailing `/`. Empty = no button. |
| FR-TG02 | M | The button target SHALL be the public-channel link `t.me/username` (or `username.t.me`). A private channel's invite link (`t.me/+<random>`) MAY be accepted as a URL but SHALL NOT be the default flow; the UI SHALL prefer the public-channel flow. |
| FR-TG03 | M | The UI SHALL warn: (a) changing the Telegram username **immediately breaks the old link** — republish the Playfolio page after renaming; (b) the Playfolio slug and the Telegram username are **independent namespaces** and need not match — label the field "Your public Telegram *channel* username, not your page address"; (c) never use the `t.me/+<phone-number>` form — it leaks the phone number. |
| FR-TG04 | M | Moderation burden on Playfolio: **zero**. The channel is the user's own Telegram space; Playfolio never fetches channel content and makes no Telegram API calls. |

### 4.9 Settings and Toggles

| ID | Pri | Requirement |
|---|---|---|
| FR-S01 | M | Settings SHALL be coarse toggles the user can disable. **Cap: exactly 6 toggles total in v1.** Do not ship 20 toggles. |
| FR-S02 | M | Settings SHALL contain exactly **6 coarse toggles** (each with a one-line plain-language description): (1) **Auto-tray when a game opens** (default ON, §4.10); (2) **Restore window when the game exits** (default OFF); (3) **Auto-publish after a session** (default OFF); (4) **Cover auto-fetch** (default ON; OFF = manual covers only); (5) **Start with Windows (minimized to tray)** (default OFF; registers a standard-user `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` entry launching `--minimized`, no admin); (6) **Disable achievements** (default OFF; hides achievement tracking in both the app and published site). Settings SHALL also include the Dark/Light gamer theme selector (§8.4) and **Create Backup** / **Restore Backup** buttons (§4.12). |
| FR-S03 | M | Non-secret settings SHALL be stored locally in the SQLite `settings` table and included in backups/exports. API secrets (Cloudflare API token, SteamGridDB API key) SHALL be stored in **Windows Credential Manager** (via the `keyring` crate), never in SQLite, and SHALL be excluded from JSON exports and backups. |

### 4.10 Tray and Auto-Tray

| ID | Pri | Requirement |
|---|---|---|
| FR-TR01 | M | The app SHALL live in the system tray with a menu: Show, Pause tracking, Quit (minimum). The tray icon SHALL use Slint's built-in `SystemTrayIcon` (Slint ≥ 1.17); no third-party tray crate. |
| FR-TR02 | M | Closing the window to tray SHALL **destroy the window** (release GPU context, textures, webview — there is none — and the Slint window object). It SHALL NOT merely hide/minimize it. Rationale: a hidden window can keep rendering (measured 16.6% of one core around the clock in a cited 2026 case). |
| FR-TR03 | M | Tray-only state (window destroyed) SHALL be: tracker thread + tray icon + Win32 message loop only. Target: < 15 MB RAM, ~0% CPU (see §7.1). |
| FR-TR04 | M | Auto-tray trigger: the **foreground event** — `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)`, root window (`GA_ROOT`) belonging to a tracked game's process tree. Do NOT trigger on process start alone (a starting launcher/child process is not "a game opened in front of the user"). The hook callback SHALL forward via `Waker`/`EventLoopProxy` to the UI thread; it SHALL NEVER call UI/window functions directly. |
| FR-TR05 | M | When auto-tray fires and a Playfolio window is currently visible, the window SHALL be destroyed (tray only) and `auto_hidden_by_game = true` + the game recorded, so restore logic knows it was automatic, not manual. |
| FR-TR06 | M | **Manual-override latch:** a user-initiated Show (tray click) while a game is running SHALL set `user_override_until_game_exit = true`. The hook SHALL NOT immediately re-hide the window. The latch clears on game exit (process exit, not alt-tab). If the user then closes the window themselves, it goes to tray normally. |
| FR-TR07 | M | The Playfolio window SHALL NEVER steal focus: create it hidden (`visible: false` / `SWP_NOACTIVATE`); never `set_focus()` on automatic show. A hidden window that grabs focus once can minimize an exclusive-fullscreen game. Test on exclusive fullscreen. |
| FR-TR08 | M | Auto-hide SHALL re-arm only on a **transition** of the foreground into the game, not on "game is running". Alt-tabbing back to Playfolio is one foreground change away from the game; do not re-hide until the game becomes foreground again. Consider a small grace: auto-hide only if the game has been continuously foreground for ~2 s. |
| FR-TR09 | M | Restore-on-exit (default OFF): restore the window only if `auto_hidden_by_game` is set **and** the user did not manually hide/show in between. Restore on game exit only, not on alt-tab. |
| FR-TR10 | M | UAC / secure desktop / lock screen: the hook cannot see the secure desktop; treat as a pause. Never auto-hide/show on those transitions. |

### 4.11 Developer Mode

| ID | Pri | Requirement |
|---|---|---|
| FR-D01 | M | Developer Mode SHALL start a built-in Rust `axum` server on `127.0.0.1` (loopback only, never `0.0.0.0`) serving a **clean rebuild of the exact production export** — the same output directory that would be uploaded to Cloudflare Pages, not a separate rendering. |
| FR-D02 | M | Developer Mode SHALL NOT use `file://` (different behaviour for CORS, local fetch, relative roots — a false test) and SHALL NOT use Wrangler as the primary path (it drags in an external CLI and a Cloudflare account). |
| FR-D03 | M | Flow: Export → serve locally on `127.0.0.1` → open in the browser → verify → Publish to Pages. No data SHALL leave the machine in Developer Mode; the server listens on loopback only. |
| FR-D04 | S | Developer Mode SHOULD show the export directory path and the local URL, and SHOULD log the active renderer (see §8.3) in the same diagnostics view. |

### 4.12 Backup and Restore (device change)

| ID | Pri | Requirement |
|---|---|---|
| FR-B01 | M | Backup SHALL pack the full local database (`playfolio.db`) and non-secret settings into an uncompressed `.tar` archive and encrypt it into **one file** using standard `age` passphrase encryption (`scrypt` KDF, compatible with official `age` CLI tools so backups are never locked to Playfolio). Including referenced local cover and avatar image files (`covers/` and avatar) SHALL be user-selectable via a checkbox in the **Create Backup** dialog, **OFF (unchecked) by default** (NOT a Settings toggle, preserving the 6-toggle cap in `FR-S01` / `D-02`). |
| FR-B02 | M | Backup destination in v1 SHALL be a local file (user picks the save location via file dialog). Cloud backup destinations (GitHub repo, WebDAV, R2) are deferred to post-v1. |
| FR-B03 | M | Restore SHALL take a backup file + passphrase, decrypt and unpack it, and replace `playfolio.db` + non-secret settings under `%LOCALAPPDATA%\Playfolio\` (with a safety copy of the current DB kept aside, restorable automatically on failure). For backups created **with media**, restore also restores the bundled `covers/` and avatar files under `%LOCALAPPDATA%\Playfolio\`. For **DB + settings only** backups (the default), restore leaves existing local media untouched and ensures any missing local `cover_path` / `avatar_path` files fall back gracefully to placeholders in the UI and are skipped cleanly without error during static-site export. A wrong passphrase SHALL fail with a clear error and SHALL NOT corrupt the current DB. |
| FR-B04 | M | The web page SHALL NOT be the backup mechanism. Progress survives a device change via the backup file, not via the published site. The UI SHALL say so. |
| FR-B05 | M | The README / UI SHALL warn that a lost passphrase means a lost backup (no recovery path by design). |

### 4.13 Import / Export of Data (migration)

| ID | Pri | Requirement |
|---|---|---|
| FR-X01 | M | Export data (full library + sessions + profile + non-secret settings) to a documented JSON file, and import it back, for device migration without the encrypted backup (unencrypted export SHALL carry a clear warning and SHALL omit all API tokens/keys). |
| FR-X02 | M | Every entity SHALL have a stable GUID (games, sessions, profile, achievements). Never use auto-increment IDs as cross-device identity. |

### 4.14 Single Instance, Startup, and Shutdown

| ID | Pri | Requirement |
|---|---|---|
| FR-L01 | M | Single instance enforced (named mutex + named pipe / loopback `show` verb). A second launch SHALL show the existing window. A second tracker SHALL NEVER start (two trackers = double-counted playtime + SQLite lock contention). |
| FR-L02 | M | Startup SHALL NOT do heavy work on the UI thread: no filesystem scan, no cover fetch, no network, no update check at window-open. When launched at Windows startup (`--minimized`), the app SHALL start directly in the system tray without creating the Slint window, and the tracker thread SHALL immediately finalize any unclosed session (`ended_mono IS NULL`) left by a previous power outage or crash deterministically: preserve `started_mono`, set `ended_mono = started_mono + (duration_s * 1000)`, and keep `SUM(sessions.duration_s)` as the sole source of playtime totals. |
| FR-L03 | M | Shutdown/quit SHALL flush in-memory session segments to SQLite before exit. Quit from the tray menu SHALL be explicit; closing the window SHALL go to tray, not quit (unless the user disabled tray behaviour — do not add that toggle in v1 without asking). |

---

## 5. Data Requirements

### 5.1 Entities (SQLite, WAL mode)

```sql
-- All ids are GUIDs (TEXT). Times are monotonic ticks / Unix seconds for
-- stored session boundaries; durations are integer SECONDS.
-- Never store wall-clock time as the source of a duration.

games(
  id            TEXT PRIMARY KEY,          -- GUID
  slug          TEXT NOT NULL UNIQUE,      -- permanent GUID-based URL slug (= canonical lowercase games.id) for static site
  display_name  TEXT NOT NULL,
  exe_paths     TEXT NOT NULL,             -- JSON array of full paths
  steam_app_id  INTEGER,                   -- optional Steam App ID for CDN cover fetch
  cover_path    TEXT,                      -- local file / cache key; NULL = none
  cover_source  TEXT,                      -- 'steam-cdn' | 'steamgriddb' | 'manual' | NULL
  comment       TEXT DEFAULT '',           -- player's own comment
  achievements_unlocked INTEGER DEFAULT 0,
  achievements_total    INTEGER DEFAULT 0,
  paused        INTEGER DEFAULT 0,         -- 1 = paused from tracking (still visible on site)
  hidden        INTEGER DEFAULT 0,         -- 1 = hidden from published website
  created_at    INTEGER NOT NULL,          -- unix seconds (record-keeping only)
  updated_at    INTEGER NOT NULL
);

sessions(
  id            TEXT PRIMARY KEY,          -- GUID
  game_id       TEXT NOT NULL REFERENCES games(id) ON DELETE CASCADE,
  started_mono  INTEGER NOT NULL,          -- GetTickCount64 at session start (0 only for imported=1 rows)
  ended_mono    INTEGER,                   -- NULL while running; 0 for imported=1 rows; on crash/reboot finalization set to started_mono + (duration_s * 1000)
  duration_s    INTEGER NOT NULL DEFAULT 0,-- accumulated seconds (heartbeat-updated; sole source for playtime totals)
  degraded      INTEGER DEFAULT 0,         -- 1 = tracked as admin game by exe filename
  imported      INTEGER DEFAULT 0,         -- 1 = manual/Steam import, not tracked
  import_source TEXT,                      -- 'manual' | 'steam' | 'csv' | 'json' | 'playnite' | NULL
  created_at    INTEGER NOT NULL
);
CREATE INDEX idx_sessions_game_id ON sessions(game_id);


profile(
  id            TEXT PRIMARY KEY CHECK (id = 'me'),
  display_name  TEXT,
  slug          TEXT,                      -- page address; unique only on the host
  avatar_path   TEXT,
  bio           TEXT,
  telegram_username TEXT                  -- stored without '@'; empty = no button
);

settings(
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL                      -- JSON value; 6 coarse toggles, §4.9
);
-- Derived, never stored as the source of truth:
--   game.playtime_s = SUM(sessions.duration_s) WHERE game_id = ?  (sole source of totals; NEVER compute cross-boot ended_mono - started_mono)
--   achievement %   = unlocked/total (total = 0 -> show nothing, never divide by zero)
```

### 5.2 Data Rules

- **D-01** Durations are integer seconds, accumulated from the monotonic clock. Wall-clock time is record-keeping only and never the source of a duration.
- **D-02** The DB file is the source of truth. The published site is a derived, disposable export. The backup file is the portable copy.
- **D-03** Migrations are numbered files, applied in order, never edited after release. A failed migration must leave the previous DB intact (safety copy first).
- **D-04** Only the tracker thread writes to SQLite. All UI and background mutations (game CRUD, profile, settings, manual achievements, imports, backup restore) route through the tracker thread's bounded typed write-command channel (`mpsc` + per-request reply `oneshot`), executed sequentially inside transactions. The UI reads via a read-only connection or through the tracker; it never writes concurrently.
- **D-05** No telemetry, no analytics, no user data leaves the machine except: (a) cover fetch the user triggered, (b) publish the user triggered, (c) backup destination the user chose. Nothing else.

---

## 6. External Interfaces

| Interface | Protocol / API | Notes |
|---|---|---|
| Win32 process tracking | `EnumProcesses` / `CreateToolhelp32Snapshot`, `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)`, `QueryFullProcessImageNameW`, `GetProcessTimes` | Standard user only. No `PROCESS_ALL_ACCESS`, no `PROCESS_VM_READ`, no `ReadProcessMemory` / `WriteProcessMemory` / `CreateRemoteThread`. |
| Win32 foreground (auto-tray only) | `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT \| WINEVENT_SKIPOWNPROCESS)`, `GetForegroundWindow`, `GetAncestor(hwnd, GA_ROOT)`, `IsIconic`, `DwmGetWindowAttribute(DWMWA_CLOAKED)`, `WTSRegisterSessionNotification` for lock/unlock | Never used for counting. |
| Steam CDN (covers) | HTTPS GET of cover art by Steam app id (when the game is a Steam game and the user linked it) | User-triggered / lazy only. |
| SteamGridDB (covers) | HTTPS API with the **user's own API key** | Key stored locally, never published, never logged. No key = skip to manual. |
| Cloudflare Pages (publish) | Direct upload of the export directory (Wrangler-compatible API) to the user's own project using a pasted Cloudflare API token | User-triggered only. Token stored locally, never logged. Slug-taken error surfaced verbatim + plain-language fix. No card required on the free tier. |
| GitHub Releases (app distribution) | Release assets (installer MSI) | Up to 1,000 assets per release, each < 2 GiB, no bandwidth cap. Never commit the installer into the repo (GitHub blocks pushes of files > 100 MB). |
| Telegram | **No API.** Plain `https://t.me/<username>` link only. | No bot, no token, no fetch. |
| Local loopback (Developer Mode) | Built-in `axum` HTTP server on `127.0.0.1`, ephemeral port, serving the export directory | Loopback only. No external binding. |

---

## 7. Non-Functional Requirements

### 7.1 Performance (measurable budgets — verify, do not assume)

Test machine (normal laptop): Intel Core i5-1135G7 / Ryzen 5 5500U class, 8–16 GB RAM, Intel UHD / Iris Xe, SSD, Windows 11, AC power, balanced plan. All numbers below are CI gates on that machine with Playfolio's real UI, not claims borrowed from other apps.

| ID | Metric | Budget |
|---|---|---|
| NF-P01 | Idle private memory, window open (100 games, thumbnails at display size) | **≤ 90 MB** |
| NF-P02 | Idle private memory, tray only (window destroyed) | **< 15 MB**, ~0% CPU |
| NF-P03 | Idle CPU, window open, no interaction | **< 1% of one core** |
| NF-P04 | Idle CPU, tray only | **~0%** (tracker poll only; target < 0.5%) |
| NF-P05 | Time to first paint, warm (daemon already in tray) | **< 1 s** (median of 5 runs) |
| NF-P06 | Time to first paint, cold (after reboot) | **< 2 s** (median of 5 runs) |
| NF-P07 | Processes (whole tree) | **1** |
| NF-P08 | Binary (single file) | ~15–20 MB |
| NF-P09 | GPU % idle (after animations finish) | 0% (finite spikes during transitions/scroll allowed) |
| NF-P10 | Disk reads at window-open | **< 10 MB** (covers come from the thumbnail disk cache, not re-decoded originals) |
| NF-P11 | Tracker poll cost | 1 s cadence, microseconds of Win32 calls per poll; no per-second fsync (see §3.3 rule 4) |

**How to verify (CI):** cold + warm runs, with and without a game running; Task Manager / Resource Monitor for a first pass; Windows Performance Recorder + Analyzer (WPR/WPA) to attribute any spike to a thread and call stack; HWiNFO for CPU package temperature / fan RPM where exposed. A regression that adds a startup scan or a continuous animation MUST fail the gate, not ship with a note.

### 7.2 Reliability

| ID | Requirement |
|---|---|
| NF-R01 | A crash of the UI window SHALL NOT lose more than the last heartbeat interval (10–30 s) of tracked time, and SHALL NOT corrupt the DB (WAL + heartbeat + safety copy on migration). |
| NF-R02 | A crash of the tracker thread SHALL be visible (tray icon state / log) and SHALL NOT silently stop counting while the icon claims otherwise. |
| NF-R03 | On wake from sleep/hibernate, the tracker SHALL reconcile active sessions via `GetTickCount64()`. On startup after an app crash, reboot, or sudden power outage, the tracker SHALL finalize any unclosed session (`ended_mono IS NULL`) deterministically: preserve `started_mono`, set `ended_mono = started_mono + (duration_s * 1000)`, and derive all playtime totals exclusively from `SUM(sessions.duration_s)` without underflow or double-counting. |

### 7.3 Security and Antivirus (hard rules)

| ID | Requirement |
|---|---|
| NF-S01 | **BANNED — never call, never import, CI must fail if present:** `SetWindowsHookEx` (any `WH_*`, especially `WH_KEYBOARD_LL` / `WH_MOUSE_LL`), `GetAsyncKeyState` / `GetKeyboardState` / `GetKeyState` in a polling loop, keyboard Raw Input (`RegisterRawInputDevices` for keyboard), `XInputGetKeystroke`, `ReadProcessMemory` / `WriteProcessMemory` / `CreateRemoteThread`, `PROCESS_ALL_ACCESS`, `PROCESS_VM_READ`. Rationale: these are the canonical keylogger/injection APIs (MITRE ATT&CK T1056.001, DET0102). Even unused, their presence is a high-fidelity EDR signal. |
| NF-S02 | **ALLOWED (and only these) for foreground/window state:** `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, OUTOFCONTEXT \| SKIPOWNPROCESS)`, `GetForegroundWindow()` + `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `QueryFullProcessImageNameW()`. Unused input/gamepad APIs (`GetLastInputInfo`, `XInputGetState`) SHALL NOT be imported or linked in v1. |
| NF-S03 | The app SHALL run as a standard user, least privilege, no elevation, no driver, no service, no injection. |
| NF-S04 | Release hygiene: code-sign every release (SignPath Foundation — $0 for qualifying OSS — or Azure Trusted Signing Basic; commercial OV $150–300/year as fallback). Same signing identity, timestamped, unchanged file per release. Scan every release on VirusTotal BEFORE publishing and record the result. Maintain a false-positive submission runbook (Microsoft WDSI file submission + per-vendor FP forms; 1–5 business days per vendor). |
| NF-S05 | **Honest claim only:** "Playfolio uses no keylogger, mouse-hook, or input-reading APIs; no key or input is ever read, stored, or sent." NEVER claim "no antivirus will ever flag this" — zero flags cannot be guaranteed (a new unsigned Rust binary can trip a generic ML heuristic, e.g. `!ml`). SmartScreen is separate from Defender antivirus: signing + reputation reduce it over time; only the Microsoft Store removes it entirely. Budget an installer note for first releases: "Windows protected your PC — click More info → Run anyway." |
| NF-S06 | Secrets (SteamGridDB key, Cloudflare API token) SHALL be stored in Windows Credential Manager only — never in SQLite, never logged, never included in JSON/backup exports, never published in the static site, and never sent anywhere except the service they belong to. The backup passphrase SHALL NOT be stored or recoverable by design — document this. |

### 7.4 Privacy

- Local-first: all playtime, sessions, and settings live in the local SQLite DB. Nothing is uploaded except what the user explicitly publishes (static site) or backs up (encrypted file to a destination they chose).
- The published site contains only what the user chose to publish (profile, non-hidden games, covers, own comment, Telegram link). The export SHALL include total playtime per game (like Steam) and SHALL NOT publish individual session timestamps in v1.
- No telemetry, no crash reporting that leaves the machine without explicit opt-in.

### 7.5 Usability

| ID | Requirement |
|---|---|
| NF-U01 | First-run setup SHALL be a short guided wizard: (1) pick a page slug (with the cannot-rename warning, §4.3/FR-P02), (2) add the first game by picking its `.exe`, (3) optionally set a Telegram username, (4) optionally set a backup passphrase. No account, no card, no GitHub/Cloudflare login is required to finish setup and start tracking. |
| NF-U02 | Every number SHALL be labelled with what it means. Playtime: "Runtime — like Steam". Achievement %: "manual entry". Imported time: "imported". Degraded-mode tracking: labelled as such. |
| NF-U03 | Errors SHALL be plain-language and actionable ("That address is taken — try another one", "Wrong passphrase — your current data was not touched"). Never a raw error code as the only message. |
| NF-U04 | The app SHALL be usable with no usable GPU driver (software-renderer fallback, with the active renderer logged and shown in diagnostics). If no renderer can draw at all, show a native dialog naming the cause. |

### 7.6 Maintainability and Portability

- Pin the Slint version; benchmark in CI (a reported Slint 1.18 RAM regression — 19 → 155 MB in one report — is the reason).
- The core crate (`playfolio-core`) SHALL have no UI dependencies, so tracking/store/export/backup can be tested headlessly.
- The static site SHALL be generated from the DB with no hand-maintained HTML per game; the exporter is deterministic and idempotent.
- Windows only in v1. No cross-platform promise in v1.

---

## 8. UI Requirements (Slint)

### 8.1 Stack Decision (final — do not revisit without the owner)

**Slint, FemtoVG (GPU) renderer by default, software renderer as automatic fallback.** Built-in fallback chain: Skia (if compiled in) → FemtoVG → software. On Windows, probe OpenGL before creating the window. Log the active renderer and expose it in diagnostics, so a silent software fallback is visible, not mysterious. **Rejected for v1:** Tauri / WebView2 / Dioxus (Chromium-class: 142 MB private / 7 processes for a counter app in the Dawloom Oct 2026 benchmark — exactly the heaviness the owner ruled out), egui (fastest and lightest, but utilitarian developer-tool looks and weaker styling — the fallback only), iced (good structure, no unified styling system, no AccessKit in 0.14), GPUI (Windows not production-ready), GTK/Qt/Flutter/Avalonia (wrong platform/language fit for this Rust v1).

**Target resource profile:** ~70–90 MB idle private memory, single process, < 1% idle CPU, GPU-accelerated, full declarative theming. The ~78 MB FemtoVG fixed cost (font caches, GPU/driver resources, GL context, framebuffers — measured: ~10 MB software vs ~88 MB with an OpenGL context for the same UI) buys full theme freedom: rotations, scaling, inner shadows, drop shadows, `Path` elements — all unavailable in the software renderer.

### 8.2 Screens (v1)

1. **Library** — game tiles in a virtualized grid: cover thumbnail, name, Steam-like Time, achievement %. Search/filter by name (should). Sort by name / most played / recently played (should).
2. **Game page** — cover, name, Steam-like Time (single number + plain-language label + yellow `⚠️` icon with `"Running as Administrator"` hover tooltip when applicable), achievements (manual X of Y + %, hidden when "Disable achievements" is ON), own comment (editable), session history, Pause tracking toggle, Mark as hidden toggle, Edit / Remove.
3. **Profile & Settings** — display name, slug (with cannot-rename warning), avatar, bio, Telegram username, the 6 coarse toggles, backup/restore, import/export, publish, Developer Mode.
4. **Add game** — file picker for the `.exe`, display-name edit, cover pick (auto/manual), first-run wizard variant of the same flow.
5. **Publish / Developer Mode** — export status, last publish time + URL, local preview URL, publish button.
6. **Default window dimensions:** `1024×680` logical pixels on first open, with a minimum window size of `800×560` logical pixels.

### 8.3 Rendering and Performance Rules (Slint-specific)

- Repaint on change only. No continuous loop. Slint's `animate` runs only while a property is changing, then stops — use that; never drive animation from a timer.
- First paint = shell + one batched SQLite query (`JOIN`/`GROUP BY` for games + `SUM(duration)` — no N+1 query per game).
- Covers lazy/paged/at display size/off the UI thread (§4.5). Prefetch at most one screen ahead, under a byte budget with LRU eviction; never evict what is on screen.
- Drop textures when the window is destroyed.
- The session-time counter updates at most 1×/s, text rectangle only.
- FemtoVG is a 2D OpenGL ES 2.0 canvas with a small fixed shader set — there is no wgpu/DX12-style pipeline-compile cost to fear at first open (the egui 0.37 case cost ~40 ms first-frame; FemtoVG does not have an equivalent). First-open cost is GL context + driver load, paid once per window creation.

### 8.4 Theming ("gamer themes")

- Theme via Slint globals as theme tokens + `slint-themekit` (a single `Theme` global restyles the whole UI). Ship at least two built-in themes: a dark gamer theme (default) and a light theme. Catppuccin-style palettes (Latte/Mocha/Frappé/Macchiato) are the reference example — a theme is a palette + tokens, not a rewrite.
- All themes must work under the **FemtoVG** renderer (full freedom). Do not design a theme that depends on the software renderer's limits, and do not design one that requires the software renderer.
- Animations: finite and state-driven only — hover/press feedback, 150–250 ms page transitions, easing via Slint `animate`. **Banned:** infinite loops (pulsing dot, spinner with no work behind it, continuous repaint) and any animation running while the window is hidden/minimized. Any spinner is tied to actual work and stops when the work stops.

### 8.5 Accessibility

- Slint ships accessibility support; keep it on. Keyboard navigation for the library and settings must work. Do not ship a theme with text/background contrast below 4.5:1 for body text.

---

## 9. Static-Site Requirements

### 9.1 Structure (generated, deterministic)

```
<export-dir>/
  index.html            # profile + game tiles
  games/<game-slug>/index.html   # one page per game
  assets/covers/<file>  # covers + avatar as plain files
  assets/style.css      # single stylesheet (no framework)
```

- One page per game; the game slug is locked to the game's canonical lowercase GUID (`games.id`), generated once on creation and never changed when `display_name` is edited — guaranteeing global uniqueness and URL stability.
- Every page: profile header (display name, avatar, bio), Telegram button if a username is set, footer noting the data is the user's own record.
- No JavaScript is required on the site. If any script is added, it must be static, local, and non-tracking. No analytics, no comments widget, no video embed.
- Layout & sharing metadata: `assets/style.css` SHALL use a responsive layout supporting both desktop and mobile viewports. Every generated HTML page (`index.html` and `games/<game-slug>/index.html`) SHALL include OpenGraph meta tags (`og:title`, `og:description`, `og:image` when a cover/avatar is set) for link previews.

### 9.2 Slug (page address)

- The slug is the page address the user chose (e.g. `myname` → `myname.pages.dev`). Unique only inside the chosen host's namespace, first-come-first-served.
- The app SHALL let the user type a desired slug, attempt to claim it on the chosen host, and show "taken — try another one" on collision. It SHALL NEVER promise a slug is free before the host confirms it.
- Cloudflare Pages: a `*.pages.dev` address **cannot be renamed** — fixing a typo means deleting and recreating the project. The wizard SHALL warn about this before first publish.
- A custom domain is the portable escape hatch (up to 100 free custom domains per Cloudflare Pages project, free TLS; the old `pages.dev` URL keeps working). Custom-domain setup is post-v1 polish, not a v1 blocker.

### 9.3 Content Rules

- Total playtime per game only (like Steam; no individual session timestamps on the public site). Games marked as **hidden** (`hidden = 1`) are excluded from the export; games marked as **paused** (`paused = 1`) remain visible. If **Disable achievements** is enabled, achievement badges/percentages are omitted from all generated pages.
- Only user-provided / user-key-fetched artwork is published.
- The Telegram button is a plain `<a href="https://t.me/<username>">` link. No Telegram script, no embed.

---

## 10. Verification and Acceptance Criteria

### 10.1 Definition of Done (v1)

v1 is done when **all** of the following pass on the normal-laptop test machine (§7.1) with a real build (not a mock):

1. Add a bare `.exe` game by picking its file; launch it; Steam-like Time accrues in seconds; alt-tab to a browser, minimize the game, go AFK for 10 minutes — time keeps accruing; close the game — time stops; the total equals (exit − start) ± 2 s per session.
2. Run two games at once — each accrues its full time independently.
3. Run the same exe twice simultaneously — counted once.
4. Kill the app mid-session (`taskkill`) or simulate a sudden power outage / cold reboot and restart (including Windows startup into tray) — at most the last 10–30 s heartbeat is lost, the DB opens cleanly, and the game's total playtime is immediately up to date.
5. Window: warm open < 1 s, cold open < 2 s, idle < 1% CPU, ≤ 90 MB private with 100 games; tray-only < 15 MB, ~0% CPU; exactly 1 process.
6. Close to tray — the window object is destroyed (verify: no GPU context / textures retained; reopening recreates it). Auto-tray fires when a tracked game becomes foreground; a user-initiated Show during a game is NOT immediately re-hidden (latch); restore-on-exit stays OFF by default.
7. Export → Developer Mode on `127.0.0.1` shows the exact files that publish produces (byte-identical export directory; diff it). Publish to a fresh Cloudflare Pages project succeeds with $0 / no card; a taken slug fails with the plain-language error.
8. Backup with a passphrase (both DB + settings only default and optional media-included variant) → restore on a clean machine → identical totals (verify by comparing `SUM(duration_s)` per game before/after; missing local covers/avatar on DB-only restore fall back cleanly in UI and export). Wrong passphrase fails cleanly with the current DB untouched.
9. Import: manual entry + CSV + JSON + Steam `playtime_forever` all land as labelled imported time, never mixed silently into tracked time.
10. CI grep for banned APIs (§7.3 NF-S01) is empty. VirusTotal scan of the release build is recorded. The app runs as a standard user with no elevation prompt, ever.
11. On a machine with no usable GPU driver (Basic Display Adapter), the app still opens via the software renderer and logs the active renderer; it does not crash outright.

### 10.2 Test Checklist (minimum, before every release)

- [ ] Tracking accuracy test (§10.1 item 1) with a real game exe (use a harmless long-running exe as a stand-in if no game is installed in CI).
- [ ] Double-counting tests (two games, two instances, same exe name in two folders).
- [ ] Crash/heartbeat test (kill mid-session).
- [ ] Performance gates (§7.1) cold + warm, with and without a game running.
- [ ] Tray destroy test + auto-tray latch test + exclusive-fullscreen focus test (window must never steal focus / minimize the game).
- [ ] Export determinism test (two exports → identical file trees except timestamps).
- [ ] Publish test to a throwaway Cloudflare Pages project (free tier) + slug-taken test.
- [ ] Backup/restore round-trip + wrong-passphrase test.
- [ ] Banned-API grep + VirusTotal scan recorded.
- [ ] Slint version pinned; renderer logged in diagnostics.

---

## 11. Out of Scope (v1 — do not build)

- Posts and visitor comments (and giscus); post videos (and YouTube embeds). Replaced by the single Telegram-channel button.
- Launcher integrations (Steam / Epic / GOG) — launchers already have their own pages. Bare `.exe` only.
- Live multi-device sync, CRDTs, a central account, a registry/directory of usernames, likes/follows/feeds.
- Automatic achievements (any engine, any repo). Manual entry only.
- Foreground Time / Active Time as displayed metrics. Only Steam-like Time is displayed.
- AFK detection for counting. (AFK counts.)
- UWP / Microsoft Store games.
- Video hosting, R2/object storage for the site, any paid tier as a v1 requirement.
- Global hotkeys / push-to-talk / overlay shortcuts (these would change the AV verdict — a separate, explicit opt-in decision with its own AV warning, post-v1 only).
- Cross-platform (macOS/Linux) builds in v1. Windows only.

---

## 12. Settled Product Decisions for v1

These five decisions have been confirmed by the owner and are locked for v1:

| # | Decision | Confirmed v1 Rule |
|---|---|---|
| D-01 | Backup destination in v1 | Local encrypted file only (no card required; cloud destinations deferred to post-v1). |
| D-02 | Settings toggle cap | Exactly 6 coarse toggles in v1 (plus Dark/Light theme selector and Create/Restore Backup buttons). |
| D-03 | Backup encryption format | Standard `age` passphrase format (`scrypt` KDF, CLI-portable with official `age` tools). |
| D-04 | Restore on game exit default | OFF. |
| D-05 | Auto-tray default | ON, with the manual-override latch (§4.10). |

---

## Appendix A. Glossary

- **AFK** — away from keyboard (no input). Counts toward Steam-like Time in v1.
- **FemtoVG** — Slint's default desktop renderer (OpenGL ES 2.0 2D canvas).
- **WAL** — SQLite Write-Ahead Logging.
- **age** — modern file encryption format (used for the backup file).

## Appendix B. Traceability (Historical Pre-SRS Background)

> Note: `playfolio-final-validation-fa.md` is an external pre-SRS feasibility validation document not shipped in this repository. All normative v1 requirements are self-contained in `srs.md`.

| SRS area | Historical validation source |
|---|---|
| Playtime definition (§4.1) | Final validation §1; user decision 29 Nov 2026 ("exactly like Steam", "only the Steam-like number") |
| Tray / auto-tray (§4.10) | Final validation §4; v3 §2 (Clypy 16.6% → 0.4%) |
| Developer Mode (§4.11) | Final validation §5; v3 §3 |
| Antivirus / banned APIs (§7.3) | Final validation §6; v3 §1 (MITRE T1056.001) |
| Achievements (§4.4) | Final validation §7; v2 §2 (three repos checked) |
| Hosting / slug / Telegram (§4.7, §4.8, §9) | Final validation §8; v2 §3–§5 |
| Backup / standard `age` encryption (§4.12) | Owner decision (CLI-portable standard `age` passphrase format) |
| Slint / FemtoVG / Resource targets (§8) | Final validation §3; v4 §9 (balance correction) |
