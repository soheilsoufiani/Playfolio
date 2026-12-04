# Playfolio v1.0 — Product, Scope, and Frozen Decisions

> **Source:** [srs.md](../../srs.md) §1 (Introduction), §2.1–2.3, §2.5, §11 (Out of Scope), §12 (Settled Decisions), Appendix A (Glossary).
> **Status:** v1 scope **FROZEN**. Do not re-open settled decisions without asking the owner (`soheil`).
> **Language:** English-only in v1 (SRS, Slint UI copy, and generated static site HTML; no RTL or multi-language localization in v1).

---

## 1. Purpose & Product Perspective

Playfolio is an open-source (Apache-2.0), local-first Windows desktop application that records how long the user plays standalone `.exe` games and publishes a personal static web page from that data.

```text
Desktop app (Rust, single process, local SQLite)
  Headless tracker thread: 1s process-tree polling
  + Foreground hook ONLY for auto-tray (SetWinEventHook)
  + Slint UI window, created on demand, DESTROYED on close-to-tray
  -> Static site export (profile + tiles + game pages + own comment + Telegram button)
  -> Cloudflare Pages (free, direct upload)
  -> Cover/avatar: plain files inside the Pages deploy (no R2)
  -> Telegram button: t.me/username link (no API)
  -> Local DB is the source of truth; export/import = device migration
  -> Backup: one standard age-encrypted file (passphrase-protected; DB + non-secret settings by default, covers/avatar optional)
  -> Achievements: manual entry (unlocked/total); Steam-only auto-sync is post-v1
```

Key perspective rules:
- Tracker runs from app start (in the tray).
- The UI window is **not** kept alive while hidden — it is created when opened and destroyed when sent to tray.
- No second process, no IPC protocol between app processes (except single-instance `show` wakeup), and no webview in v1.

---

## 2. User Class & Operating Environment

### 2.1 User Class (§2.2)
Single user class: a PC gamer on Windows 10/11 who plays standalone `.exe` games, wants an accurate Steam-like playtime record and a personal page for it, and can complete a short guided setup (pick a page slug, optionally add a SteamGridDB key, optionally set a backup passphrase).
- No admin rights required or requested.
- No account creation required inside the app.

### 2.2 Operating Environment (§2.3)
- **OS:** Windows 10 / 11, standard (non-admin) user, x86-64.
- **Hardware target (normal laptop baseline):** Intel Core i5-1135G7 / Ryzen 5 5500U class, 8–16 GB RAM, Intel UHD / Iris Xe integrated graphics, SSD.
- **Fallback GPU requirement:** Must open without crashing on a machine with no usable GPU driver (Microsoft Basic Display Adapter) via Slint's software-renderer fallback.
- **Runtime dependencies:** None beyond what ships in the installer (no .NET runtime, no WebView2 runtime, no Node/Electron runtime).
- **Network:** Only on explicit user actions (cover fetch, publish, manual update check if any). No telemetry, no background network at startup, no network at window-open.

---

## 3. Definitions & Glossary (§1.3, Appendix A)

| Term | Definition |
|---|---|
| **Steam-like Time** | The **ONLY** playtime metric in v1. Total time a game's process tree is running, from process creation to process exit, regardless of focus, input, menu, pause, alt-tab, minimize, second monitor, or AFK. Seconds precision, stored locally immediately. |
| **Game** | A user-registered entry: display name + one or more known executable paths (full paths). Identity is by full exe path, never by exe name alone. |
| **Session** | One continuous run of a game's process tree (process start -> process exit), recorded with start/end monotonic timestamps and accumulated seconds. |
| **Process tree** | Root PID + all descendants, matched by Parent PID and process creation time. |
| **Publish** | Generating the static site files and uploading them to the user's Cloudflare Pages project. One-way export, **NOT** sync. |
| **Backup** | One encrypted file containing the full local database + non-secret settings (and optionally local cover/avatar files when selected in Create Backup, OFF by default), portable to another device. |
| **Developer Mode** | A local preview mode that serves a clean rebuild of the exact production export on `127.0.0.1` for browser inspection before publishing. |
| **Slug** | The page address chosen by the user (e.g. `myname` in `myname.pages.dev`). Unique only inside the chosen host's namespace, first-come-first-served. |
| **AFK** | Away from keyboard (no input). Counts toward Steam-like Time in v1. |
| **FemtoVG** | Slint's default desktop renderer (OpenGL ES 2.0 2D canvas). |
| **WAL** | SQLite Write-Ahead Logging. |
| **age** | Modern file encryption format (`scrypt` passphrase KDF) used for backups. |

---

## 4. Settled Product Decisions for v1 (§2.5, §12)

These decisions are confirmed by the owner and **locked for v1**:

| # | Decision | Confirmed v1 Rule |
|---|---|---|
| **D-01** | Backup destination in v1 | Local encrypted file only (no card required; cloud destinations deferred to post-v1). |
| **D-02** | Settings toggle cap | Exactly **6 coarse toggles** in v1 (plus Dark/Light theme selector and Create/Restore Backup buttons). |
| **D-03** | Backup encryption format | Standard `age` passphrase format (`scrypt` KDF, CLI-portable with official `age` tools). |
| **D-04** | Restore on game exit default | **OFF**. |
| **D-05** | Auto-tray default | **ON**, with the manual-override latch (§4.10). |

Additional frozen behavior from §2.5:
- Steam's server quirks (minute rounding, ~30–60 min sync delay, loss of unpublished time on a killed session) are **NOT** mimicked; Playfolio uses seconds precision and immediate local persistence.

---

## 5. Out of Scope for v1 (§11 — Do Not Build)

- Posts and visitor comments (and giscus); post videos (and YouTube embeds). Replaced by the single Telegram-channel button.
- Launcher integrations (Steam / Epic / GOG) — bare `.exe` only.
- Live multi-device sync, CRDTs, a central account, a registry/directory of usernames, likes/follows/feeds.
- Automatic achievements (any engine, any repo — e.g. `Achievements`, `Lymalink`, `Achievement-Watcher-Fixed` are reference material only, never dependencies). Manual entry only.
- Foreground Time / Active Time as displayed metrics. Only Steam-like Time is displayed.
- AFK detection for counting (AFK counts).
- UWP / Microsoft Store games (`ApplicationFrameHost.exe`).
- Video hosting, R2/object storage for the site, any paid tier as a v1 requirement.
- Global hotkeys / push-to-talk / overlay shortcuts (post-v1 only; separate AV impact).
- Cross-platform (macOS/Linux) builds in v1. Windows only.
- GitHub Pages publish target (deferred post-v1; Cloudflare Pages is sole v1 target).

---

## 6. Document Notes & Discrepancies to Track

- `README.md` currently describes the website as "hosted on GitHub Pages", which predates the frozen SRS decision (`FR-W05`: Cloudflare Pages is the sole publish target in v1; GitHub Pages deferred to post-v1). Update `README.md` during build/cleanup, keeping [srs.md](../../srs.md) as authoritative.
- `playfolio-final-validation-fa.md` (referenced in [srs.md](../../srs.md) §1.4 and Appendix B as historical pre-SRS validation background) is an external document not shipped in this repository; [srs.md](../../srs.md) itself is self-contained and authoritative for all v1 requirements.
