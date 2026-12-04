# Feature Spec — Static Site Export, Telegram, Dev Mode & Cloudflare Publish

> **Source:** [srs.md](../../srs.md) §4.7 (`FR-W01..FR-W07`), §4.8 (`FR-TG01..FR-TG04`), §4.11 (`FR-D01..FR-D04`), §9 (`§9.1–§9.3`).

---

## 1. Static Site Structure & Deterministic Export (`FR-W01`, `FR-C04`, §9.1–§9.3)

Every export writes to a clean `%LOCALAPPDATA%\Playfolio\export\` directory, **rebuilt from scratch** each time (deterministic, idempotent, zero stale files).

```text
<export-dir>/
  index.html                     # profile + game tiles
  games/<game-slug>/index.html   # one page per non-hidden game
  assets/covers/<file>           # user-provided / user-key-fetched covers + avatar as plain files
  assets/style.css               # single responsive stylesheet (no CSS/JS framework)
```

### Content & Markup Rules
- **Pure static HTML + single `assets/style.css`:** Zero JS framework, zero backend, zero analytics, zero visitor comments widget, zero posts, zero video embeds (`FR-W01`, §9.1).
- **Responsive layout + OpenGraph:** `assets/style.css` supports desktop and mobile viewports. Every HTML page (`index.html` and `games/<game-slug>/index.html`) includes OpenGraph meta tags (`og:title`, `og:description`, `og:image` when cover/avatar is set).
- **Every page includes:** Profile header (`display_name`, avatar, `bio`), Telegram button (if `telegram_username` non-empty), and footer noting the data is the user's own record.
- **Game filtering & data rules (§9.3):**
  - `hidden = 1` games are **excluded** from export.
  - `paused = 1` games **remain visible** on export.
  - Total Steam-like Time per game only — **no individual session timestamps** on the public site (`§7.4`, `§9.3`).
  - If **Disable achievements** (toggle #6) is ON, omit all achievement badges/percentages from all generated pages.
  - Game slugs (`games.slug`) are locked to the game's canonical lowercase GUID (`games.id`), generated once on creation and never changed when `display_name` is edited — guaranteeing global uniqueness and URL stability.
  - Only user-provided or user-key-fetched artwork (`FR-C04`). If a referenced local `cover_path` or `avatar_path` is missing on disk (e.g., after restoring a DB-only encrypted backup), skip copying that asset cleanly without erroring and omit broken image/`og:image` tags for it.

---

## 2. Telegram Button (`FR-TG01..FR-TG04`, `FR-W06`)

| ID | Pri | Requirement |
|---|---|---|
| **FR-TG01** | M | Store one plain string in `profile.telegram_username` (or normalized URL). Normalize input: strip `@`, `https://t.me/`, `http://t.me/`, and trailing `/`. Empty = no button. |
| **FR-TG02** | M | Button renders as a plain link `<a href="https://t.me/<username>">`. Private channel invite (`t.me/+<random>`) MAY be accepted as a URL if explicitly entered, but public channel username is the default flow. |
| **FR-TG03** | M | UI warnings: (a) renaming Telegram username immediately breaks the old link — republish after renaming; (b) Playfolio `slug` and Telegram username are independent namespaces — label field `"Your public Telegram channel username, not your page address"`; (c) never use `t.me/+<phone-number>` (leaks phone number). |
| **FR-TG04 / FR-W06** | M | Zero Telegram API calls, ever. No bot, no token, no content fetch, zero moderation burden on Playfolio. |

---

## 3. Developer Mode (`FR-D01..FR-D04`)

| ID | Pri | Requirement |
|---|---|---|
| **FR-D01** | M | Built-in Rust `axum` HTTP server bound strictly to `127.0.0.1` (ephemeral port, never `0.0.0.0`), serving a **clean rebuild of the exact production export directory** (`export/`). |
| **FR-D02** | M | SHALL NOT use `file://` (breaks relative roots/CORS parity) and SHALL NOT require Wrangler CLI as the primary path. |
| **FR-D03** | M | Flow: Export -> serve on `127.0.0.1` -> open in browser -> verify -> Publish to Cloudflare Pages. Zero outbound network in Developer Mode. |
| **FR-D04** | S | Show export directory path, local preview URL, and active Slint renderer in the diagnostics/Publish view. |

---

## 4. Cloudflare Pages Publish & Slug Rules (`FR-W02..FR-W05`, `FR-W07`, §9.2)

| ID | Pri | Requirement |
|---|---|---|
| **FR-W02** | M | Direct upload (Wrangler-compatible Cloudflare Pages API) using user's **Cloudflare API token** from Windows Credential Manager (in-app guide specifies required `Account -> Cloudflare Pages -> Edit` permission). On publish: auto-detect Account ID via `GET /client/v4/accounts` (prompt account picker only if token sees multiple accounts), create the Pages project on first publish if absent, and direct-upload the export directory (does not consume the 500/month Git builds quota). |
| **FR-W03** | M | If project name/slug is taken, fail cleanly with actionable message: `"That address is taken — try another one."` Never promise a slug is free before Cloudflare confirms it. |
| **FR-W04** | M | $0 and no card required (Cloudflare Pages free tier: unlimited static bandwidth/requests, 20,000 files/site, 25 MB/file, 100 projects, 100 custom domains/project with free TLS). |
| **FR-W05** | M | Cloudflare Pages (free tier) is the **sole publish target in v1**. GitHub Pages deferred to post-v1; Netlify and Vercel Hobby SHALL NOT be used. |
| **FR-W07** | M | On-demand publish from UI showing last publish timestamp + published URL. If background auto-publish (toggle #3 ON) fails (e.g. offline), record a non-intrusive status badge on the Publish screen (and optional tray tooltip) — **never** spawn a modal error dialog that could disrupt a game. |
