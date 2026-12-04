# Feature Spec — Covers & Progress Imports

> **Source:** [srs.md](../../srs.md) §4.5 (`FR-C01..FR-C05`), §4.6 (`FR-I01..FR-I05`), §8.3 (Cover decoding/cache budget).

---

## 1. Covers (`FR-C01..FR-C05`)

| ID | Pri | Requirement |
|---|---|---|
| **FR-C01** | M | Cover source priority order: (1) **Steam CDN** (when `steam_app_id` is set and Cover auto-fetch toggle #4 is ON), (2) **SteamGridDB** using the user's own API key from Windows Credential Manager (if key present and toggle #4 ON), (3) **manual image file** chosen by the user. User can override any cover manually at any time. |
| **FR-C02** | M | Covers SHALL be decoded **off the UI thread**, at **display size only** (e.g., max side ~240 px for tiles), from a disk thumbnail cache (`%LOCALAPPDATA%\Playfolio\cache\`; encoded bytes cached, decoded pixels never cached unboundedly). Bounded worker pool (**2 workers** or serial queue — never one thread per image). Requests for rows scrolled away SHALL be cancelled; show placeholder until thumbnail arrives (and fall back cleanly to placeholder if a referenced `cover_path` is missing on disk, e.g., after a DB-only backup restore). |
| **FR-C03** | M | Never decode a full 600x900 cover (~2 MB pixels) to render a 120 px tile. Prefetch at most **1 screen ahead**, under a byte budget with LRU eviction; never evict currently visible rows. All decoded textures/thumbnails MUST be dropped when the Slint window is destroyed. |
| **FR-C04** | M | Public site SHALL show only user-provided artwork or artwork fetched with the user's own key/consent (`cover_source` provenance). |
| **FR-C05** | S | User SHOULD be able to refresh a single game's cover on demand. No bulk re-download at startup. |

---

## 2. Import of Previous Progress (`FR-I01..FR-I05`)

All imported playtime is stored as `sessions` rows with `imported = 1`, `started_mono = 0`, `ended_mono = 0`, `duration_s = <seconds>`, and `import_source` set appropriately, so it adds to total Steam-like Time while remaining clearly labelled as imported (`NF-U02`).

| ID | Pri | Requirement |
|---|---|---|
| **FR-I01** | M | **Manual entry:** User can enter previous playtime manually per game (hours + minutes -> `duration_s`), added to tracked total and labelled `"imported"` (`import_source = 'manual'`). |
| **FR-I02** | M | **CSV & JSON import:** Support CSV and JSON files with a documented schema in the repo: game identifier (`exe_path` or `display_name`) + `duration_s` (seconds). Invalid rows SHALL be reported **per-row** and skipped — never abort the whole import silently (`import_source = 'csv'` or `'json'`). |
| **FR-I03** | M | **Steam import:** Support both local Steam `localconfig.vdf` files on disk and Steam JSON exports (`playtime_forever`, converting minutes to seconds). Labelled as imported from Steam (`import_source = 'steam'`). |
| **FR-I04** | S | **Playnite import:** SHOULD be supported via the CSV/JSON path or a documented Playnite export mapping (`import_source = 'playnite'`). |
| **FR-I05** | M | **Bare `.exe` honesty:** For a bare `.exe` with no prior record, there is no automatic history to import. UI SHALL state this explicitly rather than inventing data. |
