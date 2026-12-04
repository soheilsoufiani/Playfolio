# Playfolio v1.0 — Constraints, Guardrails & Security Rules

> **Source:** [srs.md](../../srs.md) §2.4 (Design & Implementation Constraints), §3.3 (Key Design Rules), §7.3 (Security & Antivirus), §7.4 (Privacy), §7.6 (Maintainability & Portability).
> **Reference Skill:** [playfolio-guardrails](../../.agents/skills/playfolio-guardrails/SKILL.md)

---

## 1. Design and Implementation Constraints (§2.4)

| ID | Constraint |
|---|---|
| **C-01** | Language: **Rust** (stable). Single binary + installer. `cargo build --release`. Installer via `cargo-wix` -> real MSI. |
| **C-02** | UI: **Slint** (`>= 1.17`, pin exact version in `Cargo.toml`). Renderer: FemtoVG (GPU) by default, software renderer as automatic fallback. **Never use Tauri / WebView2 / Dioxus / Electron.** |
| **C-03** | Database: local SQLite via `rusqlite` (preferred) or `sqlx`. Bundled SQLite, single `.db` file, WAL mode, numbered migrations, single-writer (only the tracker thread writes; UI/background mutations route through the tracker's bounded typed write-command channel; UI reads via a read-only connection or through the tracker). |
| **C-04** | No admin: the app must never request elevation. All tracking APIs must work as a standard user. |
| **C-05** | No banned APIs anywhere in the codebase (see §3 below). A CI grep/lint must fail the build if they appear. |
| **C-06** | Single instance: a second launch must show the existing window, never start a second tracker. Named mutex + named pipe / loopback port carrying a `show` verb. |
| **C-07** | Open source, Apache-2.0. Ship `LICENSE` (already present). No proprietary-only dependency may be required to build v1. |
| **C-08** | Total cost to the user for the v1 web side: **$0, no card required** (Cloudflare Pages free tier, GitHub Releases for the installer). |
| **C-09** | Runtime data directory: all mutable application files (`playfolio.db`, `covers/`, `cache/`, `export/`, `logs/`) SHALL live under `%LOCALAPPDATA%\Playfolio\`. Never write mutable files into the installation directory (`Program Files`). |

---

## 2. Five Non-Negotiable Architecture Design Rules (§3.3)

1. **Destroy window on close-to-tray, never merely hide it.** Tray-only state = tracker thread + tray icon + Win32 message loop only.
2. **First paint = shell + one batched SQLite query only.** No filesystem scan, no cover decode, no network, no update check before first paint.
3. **Repaint on change only.** No continuous render loop, no `requestAnimationFrame`-style loop, no infinite animations. Session-time counter updates at most 1x/s and only its text rectangle.
4. **Never trust a sleep/shutdown handler to save data.** Save session start + heartbeat every 10–30 s. After sleep/hibernate (same boot), reconcile with `GetTickCount64()`. After cold reboot/power outage (`GetTickCount64()` resets to `0`), finalize any unclosed session (`ended_mono IS NULL`) on startup deterministically: preserve `started_mono`, set `ended_mono = started_mono + (duration_s * 1000)`, and derive all playtime totals exclusively from `SUM(sessions.duration_s)` (never cross-boot `ended_mono - started_mono`).
5. **One writer, one instance, one metric.** One SQLite writer, one running instance, one displayed playtime number (Steam-like Time).

---

## 3. Security & Antivirus Hard Rules (§7.3)

| ID | Rule |
|---|---|
| **NF-S01** | **BANNED — never call, never import, CI must fail if present:** `SetWindowsHookEx` (any `WH_*`, especially `WH_KEYBOARD_LL` / `WH_MOUSE_LL`), `GetAsyncKeyState`, `GetKeyboardState`, `GetKeyState`, keyboard Raw Input (`RegisterRawInputDevices` for keyboard), `XInputGetKeystroke`, `ReadProcessMemory`, `WriteProcessMemory`, `CreateRemoteThread`, `PROCESS_ALL_ACCESS`, `PROCESS_VM_READ`. Rationale: canonical keylogger/injection APIs (MITRE ATT&CK T1056.001, DET0102). |
| **NF-S02** | **ALLOWED (and only these) for foreground/window state & process tracking:** Process polling: `CreateToolhelp32Snapshot`, `EnumProcesses`, `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)`, `QueryFullProcessImageNameW`, `GetProcessTimes`, `GetTickCount64`. Foreground/auto-tray only: `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT \| WINEVENT_SKIPOWNPROCESS)`, `GetForegroundWindow`, `GetAncestor(hwnd, GA_ROOT)`, `IsIconic`, `DwmGetWindowAttribute(DWMWA_CLOAKED)`, `WTSRegisterSessionNotification`. Unused input/gamepad APIs (`GetLastInputInfo`, `XInputGetState`) SHALL NOT be imported or linked in v1. |
| **NF-S03** | Run as standard user, least privilege, no elevation, no driver, no service, no injection. |
| **NF-S04** | Release hygiene: code-sign every release (SignPath Foundation or Azure Trusted Signing Basic; commercial OV fallback). Timestamped, unchanged file per release. Scan every release on VirusTotal BEFORE publishing and record the result. Maintain a false-positive submission runbook (Microsoft WDSI + per-vendor FP forms). |
| **NF-S05** | **Honest claim only:** "Playfolio uses no keylogger, mouse-hook, or input-reading APIs; no key or input is ever read, stored, or sent." NEVER claim "no antivirus will ever flag this". Include first-release SmartScreen note ("Windows protected your PC — click More info -> Run anyway"). |
| **NF-S06** | Secrets (SteamGridDB API key, Cloudflare API token) SHALL be stored in **Windows Credential Manager** only (`keyring` crate) — never in SQLite, never logged, never included in JSON/backup exports, never published in the static site, and never sent anywhere except the service they belong to. The backup passphrase SHALL NOT be stored or recoverable by design — document this. |

---

## 4. Privacy, Maintainability & Portability (§7.4, §7.6)

- **Local-first privacy (§7.4):** All playtime, sessions, and settings live in local SQLite. Nothing leaves the machine except:
  1. Cover fetch the user triggered (Steam CDN / SteamGridDB)
  2. Static site publish the user triggered (Cloudflare Pages)
  3. Backup destination the user chose (local file in v1)
- **Public site privacy (§7.4):** Export includes total playtime per game only (like Steam) and SHALL NOT publish individual session timestamps in v1. No telemetry or crash reporting without explicit opt-in.
- **Slint version pinning (§7.6):** Pin the exact Slint version (`>= 1.17`, avoiding unverified upgrades such as reported 1.18 RAM regression) and benchmark in CI.
- **Headless core (`playfolio-core`):** Must have **no UI dependencies**, so tracking, store, export, backup, and publish can be tested headlessly.
- **Deterministic exporter:** Static site generated from DB with no hand-maintained HTML per game; deterministic and idempotent.
- **Platform:** Windows 10/11 only in v1 (x86-64). No cross-platform promise in v1.
