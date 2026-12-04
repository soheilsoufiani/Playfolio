# Playfolio v1.0 — Broken-Down SRS Index

This `docs/` tree breaks down the frozen master specification ([srs.md](../srs.md) — standardized repository filename, superseding earlier `Playfolio_SRS.md` references) into focused, modular folders so implementation agents and reviewers can load only the relevant subsystem specs alongside core guardrails without losing context or drifting from settled v1 decisions.

> **Authority:** [srs.md](../srs.md) (v1.0, status: **FROZEN**) remains the canonical source of truth. Do not re-open §12 settled decisions or implement §11 out-of-scope items without owner confirmation.

---

## Folder Structure

| Folder / File | Covers SRS Sections | When to Load |
|---|---|---|
| **[00-overview/product-and-scope.md](./00-overview/product-and-scope.md)** | §1, §2.1–2.3, §2.5, §11, §12, App. A | Every session / scope & boundary checks |
| **[00-overview/constraints-and-guardrails.md](./00-overview/constraints-and-guardrails.md)** | §2.4 (`C-01..C-09`), §3.3, §7.3 (`NF-S01..S06`), §7.4, §7.6 | Every coding & review session (paired with `playfolio-guardrails` skill) |
| **[01-architecture/system-architecture.md](./01-architecture/system-architecture.md)** | §3.1–3.2, §4.14 (`FR-L01..L03`), §6 | Workspace setup, threading, IPC, external APIs |
| **[01-architecture/data-model-and-storage.md](./01-architecture/data-model-and-storage.md)** | §5.1–5.2, §4.9 (`FR-S03`), §7.3 (`NF-S06`) | Migrations, SQLite store, Credential Manager, queries |
| **[02-features/playtime-tracking.md](./02-features/playtime-tracking.md)** | §4.1 (`FR-T01..T12`) | Implementing/testing Win32 process-tree tracker |
| **[02-features/library-profile-achievements.md](./02-features/library-profile-achievements.md)** | §4.2 (`FR-G01..G05`), §4.3 (`FR-P01..P03`), §4.4 (`FR-A01..A03`) | Library CRUD, profile, manual achievements |
| **[02-features/covers-and-imports.md](./02-features/covers-and-imports.md)** | §4.5 (`FR-C01..C05`), §4.6 (`FR-I01..I05`) | Cover pipeline, thumbnail cache, Steam/CSV/JSON/Playnite importers |
| **[02-features/settings-tray-lifecycle.md](./02-features/settings-tray-lifecycle.md)** | §4.9 (`FR-S01..S03`), §4.10 (`FR-TR01..TR10`) | 6 coarse toggles, `SystemTrayIcon`, destroy-on-close, `SetWinEventHook` auto-tray |
| **[02-features/static-site-and-publish.md](./02-features/static-site-and-publish.md)** | §4.7 (`FR-W01..W07`), §4.8 (`FR-TG01..TG04`), §4.11 (`FR-D01..D04`), §9 | HTML/CSS static exporter, Telegram link, `axum` dev server, Cloudflare Pages publisher |
| **[02-features/backup-and-migration.md](./02-features/backup-and-migration.md)** | §4.12 (`FR-B01..B05`), §4.13 (`FR-X01..X02`) | `tar` + `age` (`scrypt`) backup/restore & JSON migration |
| **[03-ui-slint/ui-and-theming.md](./03-ui-slint/ui-and-theming.md)** | §7.5 (`NF-U01..U04`), §8.1–8.5 | Slint screens, FemtoVG/software fallback, `slint-themekit`, accessibility |
| **[04-verification/performance-and-reliability.md](./04-verification/performance-and-reliability.md)** | §7.1 (`NF-P01..P11`), §7.2 (`NF-R01..R03`) | Benchmarking, WPR/WPA checks, crash/sleep recovery |
| **[04-verification/acceptance-and-release-checklist.md](./04-verification/acceptance-and-release-checklist.md)** | §10.1–10.2, App. B + Requirement Coverage Map | Pre-release verification, Definition of Done, auditability |
| **[05-implementation-plan/roadmap.md](./05-implementation-plan/roadmap.md)** | All (Phases 1–5) | Step-by-step build execution order |

---

## Notes & Remaining External References

1. **`README.md` vs `srs.md` mismatch:** [README.md](../README.md) currently says `"hosted on GitHub Pages"`, whereas frozen [srs.md](../srs.md) (`FR-W05`) designates **Cloudflare Pages** as the sole v1 publish target (GitHub Pages deferred to post-v1). Update `README.md` during repository cleanup.
2. **Historical validation reference:** [srs.md](../srs.md) §1.4 and Appendix B cite `playfolio-final-validation-fa.md` as external pre-SRS historical background (not shipped in this repository); [srs.md](../srs.md) itself is self-contained and authoritative for all v1 requirements.
3. **Standardized master SRS filename:** `srs.md` at the repository root is the canonical master SRS file (`Playfolio_SRS.md` in `.gitignore` is a historical alias). All relative links in `docs/` point to `srs.md`.
