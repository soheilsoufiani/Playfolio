# UI Spec — Slint Desktop UI, Rendering, Themes & Usability

> **Source:** [srs.md](../../srs.md) §7.5 (`NF-U01..NF-U04`), §8 (`§8.1–§8.5`).

---

## 1. Stack Decision (`§8.1`, `C-02`)

- **Framework:** Slint (`>= 1.17`, exact version pinned in `Cargo.toml` and benchmarked in CI).
- **Renderer priority:** **FemtoVG** (GPU / 2D OpenGL ES 2.0) by default, with **software renderer** as automatic fallback (built-in fallback chain: Skia if compiled in -> FemtoVG -> software).
- **Windows OpenGL probe:** Probe OpenGL before creating the window. Log the active renderer and expose it in diagnostics (`FR-D04`, `NF-U04`) so a silent software fallback is always visible. If no renderer can draw at all, show a native Windows dialog naming the cause (`NF-U04`).
- **Rejected for v1 (do not use):** Tauri / WebView2 / Dioxus / Electron / egui / iced / GPUI / GTK / Qt / Flutter / Avalonia.

---

## 2. Screens & Window Dimensions (`§8.2`)

### Window Geometry
- **Default dimensions on first open:** `1024×680` logical pixels.
- **Minimum window size:** `800×560` logical pixels.
- **Creation & Focus (`FR-TR07`):** Create hidden (`visible: false` / `SWP_NOACTIVATE`); never `set_focus()` on automatic show.

### Screens (v1)
1. **Library** — virtualized grid of game tiles: cover thumbnail (display size ~240 px max), `display_name`, Steam-like Time, manual achievement `%` (hidden if toggle #6 ON). Search/filter by name (S) and sort by name / most played / recently played (S).
2. **Game page** — cover (with clean placeholder fallback if local file missing after DB-only restore), `display_name`, Steam-like Time (single number + `"Runtime — like Steam: from game open to game close, even if you alt-tab or go AFK."` label + yellow `⚠️` icon with `"Running as Administrator"` hover tooltip when applicable), achievements (`X of Y` + `%`, hidden if toggle #6 ON), player's own comment (editable), session history (start/end, duration, `⚠️` admin indicator, imported label), **Pause tracking** toggle, **Mark as hidden** toggle, **Edit / Remove** (confirmation dialog; hard-deletes game, session history, and unreferenced local cover/thumbnail cache; external disk uninstall leaves history intact). Also manual playtime entry / single-cover refresh.
3. **Profile & Settings** — `display_name`, `slug` (with cannot-rename warning `FR-P02`), `avatar` (placeholder fallback if missing), `bio`, `telegram_username` (with namespace/rename/phone-leak warnings `FR-TG03`), the **exact 6 coarse toggles**, Dark/Light gamer theme selector, **Create Backup** button (opens backup dialog with `"Include covers & avatar"` checkbox, **unchecked / OFF by default**, NOT a Settings toggle) / **Restore Backup** button (plus passphrase warning), JSON Import/Export, Steam/CSV/Playnite import triggers, Credential Manager secret inputs (Cloudflare API token, SteamGridDB key).
4. **Add game / First-run wizard** — `.exe` file picker with explicit instruction to pick the **actual game `.exe`** (not a launcher executable; `exe_paths` remains editable on the Game page if a launcher was picked by mistake), `display_name` edit, optional Steam App ID, cover pick (auto/manual).
   - **First-run guided wizard (`NF-U01`):** (1) pick a page `slug` (with Cloudflare cannot-rename warning), (2) add the first game by picking its **actual game `.exe`** (with the no-launcher guidance), (3) optionally set a Telegram username, (4) optionally set a backup passphrase (or defer to Settings; remember passphrase is never stored). No account, card, or Cloudflare login required to finish setup and start tracking.
5. **Publish / Developer Mode** — export status, last publish timestamp + published URL, Developer Mode toggle/controls (`127.0.0.1` preview URL, export dir path, active renderer diagnostic), Publish button, non-intrusive status badge for background auto-publish failures (`FR-W07`).

---

## 3. Rendering & Performance Rules (`§8.3`)

- **Repaint on change only:** No continuous render loop, no timer-driven animations. Slint's `animate` runs only while a property is changing, then stops.
- **First paint:** Shell + **one batched SQLite query** (`JOIN`/`GROUP BY` for games + `SUM(duration_s)`). Zero filesystem scans, zero cover decodes, zero network before first paint.
- **Cover loading:** Off UI thread, bounded 2-worker/serial pool, display size only (~240 px), disk thumbnail cache (`cache/`), prefetch at most 1 screen ahead under LRU byte budget (never evict visible rows), cancel scrolled-away requests.
- **Window destruction (`FR-TR02`):** Closing to tray drops the Slint window instance, GL context, and decoded thumbnails completely.
- **Live session counter:** Updates at most **1×/s**, updating only its text rectangle.

---

## 4. Theming & Animations (`§8.4`)

- Use Slint globals as theme tokens + `slint-themekit` (a single `Theme` global restyles the whole UI).
- Ship at least **two built-in gamer themes**: Dark (default) and Light (Catppuccin-style palette tokens — Mocha/Latte reference).
- All themes must work under **FemtoVG** (full styling freedom: rotations, scaling, shadows, `Path`). Do not tailor themes down to software-renderer limits or require software renderer.
- **Finite, state-driven animations only:** Hover/press feedback and `150–250 ms` page transitions via Slint `animate`.
- **BANNED animations:** Infinite loops (pulsing dot, idle spinner, continuous repaint) and any animation running while hidden/minimized. Any spinner MUST be tied to active background work and stop when work finishes.

---

## 5. Accessibility & Usability (`§8.5`, `NF-U01..NF-U04`)

- Keep Slint accessibility support enabled.
- Keyboard navigation MUST work for the Library and Settings screens.
- Minimum text/background contrast: **4.5:1** for body text across all shipped themes.
- **Honest labeling (`NF-U02`):** Every number is labelled with what it means (`"Runtime — like Steam"`, `"manual entry"`, `"imported"`, `"Running as Administrator"`).
- **Plain-language errors (`NF-U03`):** Actionable messages (e.g. `"That address is taken — try another one."`, `"Wrong passphrase — your current data was not touched"`), never a raw error code alone.
