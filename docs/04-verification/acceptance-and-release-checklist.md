# Verification Spec — Definition of Done, Test Checklist & Requirement Coverage

> **Source:** [srs.md](../../srs.md) §10 (`§10.1–§10.2`), Appendix B (Traceability).

---

## 1. Definition of Done — v1 (`§10.1`)

v1 is complete when **all 11 items** pass on the baseline Windows laptop (§7.1) with a real build (not mocks):

1. **Core tracking accuracy:** Add a bare `.exe` game by picking its file; launch it; Steam-like Time accrues in seconds; alt-tab to browser, minimize game, go AFK for 10 minutes — time keeps accruing; close game — time stops; total equals `(exit - start) ± 2 s` per session.
2. **Concurrent distinct games:** Run two distinct games simultaneously — each accrues its full time independently.
3. **Duplicate exe instances:** Run the same `.exe` twice simultaneously — counted **once**, not summed.
4. **Crash / power-loss resilience:** Kill the app mid-session (`taskkill`) or simulate a sudden power outage / cold reboot and restart (including Windows startup into tray) — at most the last 10–30 s heartbeat is lost, DB opens cleanly, and total playtime is immediately up to date.
5. **Resource & latency budgets:** Warm open `< 1 s`, cold open `< 2 s`, idle `< 1%` CPU, `<= 90 MB` private RAM with 100 games; tray-only `< 15 MB` RAM, `~0%` CPU; exactly **1** process.
6. **Window destruction & auto-tray:** Close to tray destroys the window object (no GPU context/textures retained; reopening recreates it). Auto-tray fires when a tracked game becomes foreground; user-initiated Show during a game is NOT immediately re-hidden (latch); restore-on-exit stays OFF by default.
7. **Export, Dev Mode & Cloudflare publish:** Export -> Developer Mode on `127.0.0.1` serves the **byte-identical** export directory that publish uploads (verify by diff). Publish to a fresh Cloudflare Pages project succeeds with `$0` / no card; taken slug fails with `"That address is taken — try another one."`.
8. **Backup & restore:** Backup with passphrase (both DB + settings only default and optional media-included variant) -> restore on a clean machine -> identical `SUM(duration_s)` per game before/after (missing local covers/avatar on DB-only restore fall back cleanly in UI and export). Wrong passphrase fails cleanly with current DB untouched.
9. **Imports:** Manual entry + CSV + JSON + Steam `playtime_forever` all land as labelled imported time (`imported = 1`), never mixed silently into tracked time.
10. **Security & standard-user compliance:** CI grep for banned Win32 APIs (`NF-S01`) returns zero matches. VirusTotal scan of release build is recorded. Runs as standard user with zero elevation prompts.
11. **Software renderer fallback:** On a machine with no usable GPU driver (Microsoft Basic Display Adapter), app opens via software renderer and logs active renderer without crashing.

---

## 2. Minimum Pre-Release Test Checklist (`§10.2`)

- [ ] Tracking accuracy test (§10.1 #1) with a real `.exe`.
- [ ] Double-counting tests (two distinct games, two instances of same `.exe`, same `.exe` filename in two different folders).
- [ ] Crash/heartbeat test (`taskkill` mid-session + cold-reboot `ended_mono IS NULL` finalization).
- [ ] Performance gates (§7.1) cold + warm, with and without a game running.
- [ ] Tray destroy test + auto-tray latch test + exclusive-fullscreen focus test (window never steals focus or minimizes the game).
- [ ] Export determinism test (two exports -> identical file trees).
- [ ] Publish test to a throwaway Cloudflare Pages project (free tier) + slug-taken test.
- [ ] Backup/restore round-trip + wrong-passphrase test.
- [ ] Banned-API CI grep + VirusTotal scan recorded.
- [ ] Slint version pinned; active renderer logged in diagnostics.

---

## 3. Master SRS Requirement Coverage Map

| SRS Section | Requirement IDs | Broken-Down Spec File |
|---|---|---|
| §1, §2.1–2.3, §2.5, §11, §12, App. A | `D-01..D-05` (product decisions), scope, glossary | [product-and-scope.md](../00-overview/product-and-scope.md) |
| §2.4, §3.3, §7.3, §7.4, §7.6 | `C-01..C-09`, Design Rules 1–5, `NF-S01..NF-S06` | [constraints-and-guardrails.md](../00-overview/constraints-and-guardrails.md) |
| §3.1–3.2, §4.14, §6 | `FR-L01..FR-L03`, Components, Repo layout, External Interfaces | [system-architecture.md](../01-architecture/system-architecture.md) |
| §5.1–5.2, §4.9 (`FR-S03`), §7.3 (`NF-S06`) | `games`, `sessions`, `profile`, `settings`, `D-01..D-05` (data rules) | [data-model-and-storage.md](../01-architecture/data-model-and-storage.md) |
| §4.1 | `FR-T01..FR-T12` | [playtime-tracking.md](../02-features/playtime-tracking.md) |
| §4.2, §4.3, §4.4 | `FR-G01..FR-G05`, `FR-P01..FR-P03`, `FR-A01..FR-A03` | [library-profile-achievements.md](../02-features/library-profile-achievements.md) |
| §4.5, §4.6 | `FR-C01..FR-C05`, `FR-I01..FR-I05` | [covers-and-imports.md](../02-features/covers-and-imports.md) |
| §4.9, §4.10 | `FR-S01..FR-S03`, `FR-TR01..FR-TR10` | [settings-tray-lifecycle.md](../02-features/settings-tray-lifecycle.md) |
| §4.7, §4.8, §4.11, §9 | `FR-W01..FR-W07`, `FR-TG01..FR-TG04`, `FR-D01..FR-D04`, §9.1–9.3 | [static-site-and-publish.md](../02-features/static-site-and-publish.md) |
| §4.12, §4.13 | `FR-B01..FR-B05`, `FR-X01..FR-X02` | [backup-and-migration.md](../02-features/backup-and-migration.md) |
| §7.5, §8.1–8.5 | `NF-U01..NF-U04`, UI Screens, FemtoVG/Software fallback, Themes, A11y | [ui-and-theming.md](../03-ui-slint/ui-and-theming.md) |
| §7.1, §7.2 | `NF-P01..NF-P11`, `NF-R01..NF-R03` | [performance-and-reliability.md](./performance-and-reliability.md) |
| §10.1, §10.2, App. B | DoD 1–11, Release checklist, Traceability | This file |
