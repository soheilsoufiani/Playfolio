# Graph Report - playfolio  (2026-12-04)

## Corpus Check
- Corpus is ~21,978 words - fits in a single context window. You may not need a graph.

## Summary
- 92 nodes · 63 edges · 33 communities (9 shown, 24 thin omitted)
- Extraction: 81% EXTRACTED · 19% INFERRED · 0% AMBIGUOUS · INFERRED: 12 edges (avg confidence: 0.92)
- Token cost: 0 input · 0 output

## Community Hubs (Navigation)
- Core Guardrails & Constraints
- Backup, Covers & Publishing
- Modular Feature & Test Specs
- Tracker & Write Pipeline
- SQLite Schema & Slint UI
- Workspace Crates & Migrations
- Process Tree & WAL Store
- Release Gates & Budgets
- Static Export & Cloudflare
- Allowed Win32 APIs
- Banned Keylogger APIs
- Encrypted Age Backup
- Loopback Dev Server
- Profile Slug & Telegram
- Startup Session Reconciliation
- Auto-Tray Foreground Latch
- Core and App Crates
- Steam-like Time Metric
- Telegram Channel Button
- Profile Storage Table
- Settings Storage Table
- Single Instance Enforcement
- Progress Import Pipeline
- Game Library Entity
- Manual Achievements Entry
- Degraded Admin Tracking
- Ignored Launchers & Reporters
- Six Coarse Toggles Cap
- Bounded Cover Cache Pool
- FemtoVG & Software Fallback
- Slint Gamer Themes

## God Nodes (most connected - your core abstractions)
1. `Playfolio SRS v1.0` - 8 edges
2. `Playfolio v1.0 Broken-Down SRS Index` - 7 edges
3. `Data Model, Storage & Credential Boundaries` - 5 edges
4. `Slint Desktop UI, Rendering, Themes & Usability` - 4 edges
5. `Constraints, Guardrails & Security Rules` - 3 edges
6. `Batched First-Paint Query` - 3 edges
7. `Single-Writer SQLite Command Pipeline` - 3 edges
8. `Tracker Component` - 3 edges
9. `Static Site Exporter` - 3 edges
10. `Windows Credential Manager (keyring)` - 3 edges

## Surprising Connections (you probably didn't know these)
- `NF-S01 Banned Keylogger and Injection APIs` --semantically_similar_to--> `Banned Win32 APIs`  [INFERRED] [semantically similar]
  docs/00-overview/constraints-and-guardrails.md → .agents/skills/playfolio-guardrails/SKILL.md
- `NF-S02 Allowed Tracking and Foreground APIs` --semantically_similar_to--> `Allowed Win32 APIs`  [INFERRED] [semantically similar]
  docs/00-overview/constraints-and-guardrails.md → .agents/skills/playfolio-guardrails/SKILL.md
- `Playfolio v1.0 Broken-Down SRS Index` --references--> `Playfolio`  [EXTRACTED]
  docs/README.md → README.md
- `Feature Spec: Backup & Migration` --references--> `Playfolio SRS v1.0`  [EXTRACTED]
  docs/02-features/backup-and-migration.md → srs.md
- `Feature Spec: Covers & Imports` --references--> `Playfolio SRS v1.0`  [EXTRACTED]
  docs/02-features/covers-and-imports.md → srs.md

## Hyperedges (group relationships)
- **Single-Writer SQLite Architecture** — docs_01_architecture_system_architecture_tracker, docs_01_architecture_system_architecture_write_command_pipeline, docs_01_architecture_system_architecture_sqlite_store, docs_00_overview_constraints_and_guardrails_c_03_sqlite_single_writer [EXTRACTED 1.00]
- **Static Site Export, Preview & Publish Flow** — docs_01_architecture_system_architecture_exporter, docs_01_architecture_system_architecture_dev_server, docs_01_architecture_system_architecture_publisher, docs_00_overview_product_and_scope_cloudflare_pages_target [EXTRACTED 1.00]
- **Tray & On-Demand Slint Window Lifecycle** — _agents_skills_playfolio_guardrails_skill_destroy_on_close_to_tray, docs_01_architecture_system_architecture_slint_ui, docs_01_architecture_system_architecture_foreground_watcher, docs_03_ui_slint_ui_and_theming_repaint_on_change [INFERRED 0.85]
- **Static Site Export, Preview & Cloudflare Publish Flow** — srs_sqlite_store, srs_static_exporter, srs_dev_mode_axum, srs_cloudflare_publisher [EXTRACTED 1.00]
- **Low-Resource Tray & Auto-Tray Focus-Safe Lifecycle** — srs_slint_ui, srs_foreground_watcher, srs_window_destruction_on_tray, docs_02_features_settings_tray_lifecycle_auto_tray_latch [EXTRACTED 1.00]
- **Crash-Safe Single-Writer Playtime Tracking** — srs_tracker_component, srs_single_writer_channel, docs_02_features_playtime_tracking_process_tree_matching, docs_02_features_playtime_tracking_startup_reconciliation [EXTRACTED 1.00]

## Communities (33 total, 24 thin omitted)

### Community 0 - "Core Guardrails & Constraints"
Cohesion: 0.18
Nodes (12): Playfolio v1.0 Hard Guardrails, C-03 SQLite Single-Writer Constraint, C-09 Runtime Data Directory (%LOCALAPPDATA%\Playfolio\), Constraints, Guardrails & Security Rules, NF-S06 Windows Credential Manager Isolation, Product, Scope, and Frozen Decisions, Data Model, Storage & Credential Boundaries, System Architecture, Interfaces & Lifecycle (+4 more)

### Community 1 - "Backup, Covers & Publishing"
Cohesion: 0.22
Nodes (9): Encrypted Backup & Restore Flow, Unencrypted JSON Data Migration, Cover Fetch & Display-Size Thumbnail Cache, Deterministic Static Site Structure, Age Passphrase Backup, Cloudflare Pages Publisher, Developer Mode (Loopback Axum Server), Static Site Exporter (+1 more)

### Community 2 - "Modular Feature & Test Specs"
Cohesion: 0.22
Nodes (9): Feature Spec: Backup & Migration, Feature Spec: Covers & Imports, Feature Spec: Library, Profile & Achievements, Feature Spec: Playtime Tracking, Feature Spec: Settings, Tray & Auto-Tray, Feature Spec: Static Site & Publish, Verification Spec: Acceptance & Release Checklist, Verification Spec: Performance & Reliability (+1 more)

### Community 3 - "Tracker & Write Pipeline"
Cohesion: 0.33
Nodes (6): Foreground Watcher Component, Slint UI Component, SQLite Store Component, Tracker Component, Single-Writer SQLite Command Pipeline, Phase 2: Process-Tree Tracker & Foreground Auto-Tray Engine

### Community 4 - "SQLite Schema & Slint UI"
Cohesion: 0.50
Nodes (4): Batched First-Paint Query, games Table, sessions Table, Slint Desktop UI, Rendering, Themes & Usability

### Community 5 - "Workspace Crates & Migrations"
Cohesion: 0.40
Nodes (5): Numbered SQLite Migrations, playfolio-app Crate, playfolio-core Crate, Phase 1: Workspace Scaffolding, Guardrails CI & SQLite Store, Phase 4: Slint UI, System Tray, Single Instance & Themes

### Community 6 - "Process Tree & WAL Store"
Cohesion: 0.40
Nodes (4): Process-Tree & Full-Path Identity, SQLite Store (WAL Mode), Steam-like Time, Tracker Component

### Community 7 - "Release Gates & Budgets"
Cohesion: 0.40
Nodes (4): v1 Definition of Done (11 Criteria), Performance Budgets (NF-P01..NF-P11), Banned Win32 APIs (NF-S01), Slint Desktop UI (FemtoVG + Software Fallback)

### Community 8 - "Static Export & Cloudflare"
Cohesion: 0.50
Nodes (4): Cloudflare Pages Publish Target, Static Site Exporter Component, Cloudflare Pages Publisher Component, Phase 3: Covers, Imports, Backup/age, Export, Dev Server & Publish

## Knowledge Gaps
- **59 isolated node(s):** `Playfolio v1.0 Hard Guardrails`, `Banned Win32 APIs`, `Allowed Win32 APIs`, `Playfolio`, `C-03 SQLite Single-Writer Constraint` (+54 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 65 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **24 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Playfolio v1.0 Broken-Down SRS Index` connect `Core Guardrails & Constraints` to `SQLite Schema & Slint UI`?**
  _High betweenness centrality (0.040) - this node is a cross-community bridge._
- **Are the 3 inferred relationships involving `Data Model, Storage & Credential Boundaries` (e.g. with `C-03 SQLite Single-Writer Constraint` and `C-09 Runtime Data Directory (%LOCALAPPDATA%\Playfolio\)`) actually correct?**
  _`Data Model, Storage & Credential Boundaries` has 3 INFERRED edges - model-reasoned connections that need verification._
- **What connects `Playfolio v1.0 Hard Guardrails`, `Banned Win32 APIs`, `Allowed Win32 APIs` to the rest of the system?**
  _59 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Why does `Slint Desktop UI, Rendering, Themes & Usability` connect `SQLite Schema & Slint UI` to `Core Guardrails & Constraints`, `Tracker & Write Pipeline`?**
  _High betweenness centrality (0.036) - this node is a cross-community bridge._
- **Why does `Slint UI Component` connect `Tracker & Write Pipeline` to `SQLite Schema & Slint UI`?**
  _High betweenness centrality (0.021) - this node is a cross-community bridge._