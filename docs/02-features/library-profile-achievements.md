# Feature Spec — Game Library, Profile & Manual Achievements

> **Source:** [srs.md](../../srs.md) §4.2 (`FR-G01..FR-G05`), §4.3 (`FR-P01..FR-P03`), §4.4 (`FR-A01..FR-A03`).

---

## 1. Game Library (`FR-G01..FR-G05`)

| ID | Pri | Requirement |
|---|---|---|
| **FR-G01** | M | User adds a game manually via `.exe` file picker. Add Game and First-Run Wizard UI SHALL explicitly instruct the user to select the **actual game `.exe`** (not a launcher executable) and allow editing `exe_paths` later if a launcher was picked by mistake. Fields: `display_name` (default = exe filename without `.exe`, editable), permanent GUID-based URL `slug` (locked to canonical lowercase `games.id`, auto-generated on creation, unique, immutable when `display_name` changes), `exe_paths` (one or more full exe paths, editable list), optional `steam_app_id` (for Steam CDN covers), `cover` (auto or manual), `comment` (free text). |
| **FR-G02** | M | Library view lists all games with: cover thumbnail, `display_name`, Steam-like Time (single metric), and manual achievement % (`FR-A01`, omitted when "Disable achievements" is ON). List SHALL be **virtualized/paginated**: render only visible rows + 1 screen of prefetch. Search/filter by name (S) and sort by name / most played / recently played (S). |
| **FR-G03** | M | Game page shows: `display_name`, cover, Steam-like Time (single number + plain-language label + yellow `⚠️` icon with hover tooltip `"Running as Administrator"` if currently active in degraded mode or has degraded sessions), achievements (manual `X of Y` + `%`, hidden when "Disable achievements" is ON), player's own comment (editable static text), session history (start/end, duration, `⚠️` admin indicator where `degraded = 1`, imported label where `imported = 1`), Pause tracking toggle, Mark as hidden toggle, Edit / Remove. |
| **FR-G04** | M | User can edit a game's `display_name`, `exe_paths`, cover, and comment, and remove a game from inside Playfolio. Deleting or uninstalling game files on disk outside Playfolio SHALL keep the game entry and its playtime/session history intact. Explicitly removing a game **from inside Playfolio** (after confirmation) SHALL hard-delete it completely from everywhere (`games` row + all `sessions` rows via `ON DELETE CASCADE`, cleanup of unreferenced local cover/thumbnail cache files, and exclusion from future static exports — no soft-delete `deleted_at` and no orphaned history). |
| **FR-G05** | M | Two independent per-game controls: (a) **Pause tracking** (`paused = 1`: stops recording new playtime, keeps game visible on published website), (b) **Mark as hidden** (`hidden = 1`: hides game from exported static website while keeping local data/tracking). |

---

## 2. Profile (`FR-P01..FR-P03`)

| ID | Pri | Requirement |
|---|---|---|
| **FR-P01** | M | Profile fields (singleton row `id = 'me'`): `display_name`, `slug` (username / page address), `avatar_path` (local image file), `bio` (short text), `telegram_username` (see [static-site-and-publish.md](./static-site-and-publish.md)). Stored locally; published only via static export. |
| **FR-P02** | M | Setup wizard (and Profile slug editor) SHALL warn that the slug must be chosen carefully: on Cloudflare Pages a `*.pages.dev` address **cannot be renamed** — fixing a typo means deleting and recreating the project (losing the old URL). |
| **FR-P03** | M | Avatar SHALL be a plain image file copied into the export (`assets/covers/...`); no image-hosting service required. |

---

## 3. Achievements — Manual Only in v1 (`FR-A01..FR-A03`)

| ID | Pri | Requirement |
|---|---|---|
| **FR-A01** | M | Manual entry only per game: `achievements_unlocked` (`X`) and `achievements_total` (`Y`), editable by the user (`0 <= unlocked <= total`, validate inputs). When "Disable achievements" toggle (#6) is OFF (default), tile, game page, and exported static site show `%` (and `X of Y` on game page); if `achievements_total == 0`, show nothing (never divide by zero). Label clearly as `"manual entry"`. When toggle #6 is ON, hide all achievement UI in both app and exported site. |
| **FR-A02** | M | SHALL NOT claim automatic achievement detection in v1. Zero achievement-engine dependencies. |
| **FR-A03** | — | Post-v1 only (out of scope): optional Steam-only auto-sync with user's own API key; optional opt-in emulator save watching. Do not build in v1. |
