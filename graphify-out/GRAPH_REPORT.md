# Graph Report - playfolio  (2026-12-06)

## Corpus Check
- 48 files · ~40,816 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 3 file(s) not represented in the graph (top: (none) 2, .slint 1)

## Summary
- 569 nodes · 1223 edges · 54 communities (19 shown, 35 thin omitted)
- Extraction: 94% EXTRACTED · 6% INFERRED · 0% AMBIGUOUS · INFERRED: 71 edges (avg confidence: 0.86)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `710dede8`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- Core Guardrails & Constraints
- Backup, Covers & Publishing
- Modular Feature & Test Specs
- lib.rs
- SecretKey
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
- tracker.rs
- store.rs
- dev_server.rs
- WriteHandle
- backup.rs
- tracker_integration.rs
- playfolio-app
- check_banned_apis.sh script
- AutoTrayStateMachine
- WinEventHookGuard
- Win32MonotonicClock
- .snapshot
- AtomicBool
- inspect_foreground_window
- covers.rs
- publisher.rs
- tracker_integration.rs
- spawn_tracker_thread
- MonotonicClock

## God Nodes (most connected - your core abstractions)
1. `RuntimePaths` - 31 edges
2. `CoreError` - 26 edges
3. `WriteCommand` - 23 edges
4. `Game` - 22 edges
5. `WriteHandle` - 21 edges
6. `Result` - 19 edges
7. `SecretStore` - 19 edges
8. `SecretKey` - 18 edges
9. `ImportSource` - 17 edges
10. `AppSettings` - 17 edges

## Surprising Connections (you probably didn't know these)
- `NF-S01 Banned Keylogger and Injection APIs` --semantically_similar_to--> `Banned Win32 APIs`  [INFERRED] [semantically similar]
  docs/00-overview/constraints-and-guardrails.md → .agents/skills/playfolio-guardrails/SKILL.md
- `NF-S02 Allowed Tracking and Foreground APIs` --semantically_similar_to--> `Allowed Win32 APIs`  [INFERRED] [semantically similar]
  docs/00-overview/constraints-and-guardrails.md → .agents/skills/playfolio-guardrails/SKILL.md
- `failed_migration_restores_pre_migration_database()` --calls--> `run_migrations()`  [INFERRED]
  crates/playfolio-core/tests/store_integration.rs → crates/playfolio-core/src/migrations.rs
- `Playfolio v1.0 Broken-Down SRS Index` --references--> `Playfolio`  [EXTRACTED]
  docs/README.md → README.md
- `Feature Spec: Backup & Migration` --references--> `Playfolio SRS v1.0`  [EXTRACTED]
  docs/02-features/backup-and-migration.md → srs.md

## Import Cycles
- None detected.

## Hyperedges (group relationships)
- **Crash-Safe Single-Writer Playtime Tracking** — srs_tracker_component, srs_single_writer_channel, docs_02_features_playtime_tracking_process_tree_matching, docs_02_features_playtime_tracking_startup_reconciliation [EXTRACTED 1.00]
- **Low-Resource Tray & Auto-Tray Focus-Safe Lifecycle** — srs_slint_ui, srs_foreground_watcher, srs_window_destruction_on_tray, docs_02_features_settings_tray_lifecycle_auto_tray_latch [EXTRACTED 1.00]
- **Single-Writer SQLite Architecture** — docs_01_architecture_system_architecture_tracker, docs_01_architecture_system_architecture_write_command_pipeline, docs_01_architecture_system_architecture_sqlite_store, docs_00_overview_constraints_and_guardrails_c_03_sqlite_single_writer [EXTRACTED 1.00]
- **Static Site Export, Preview & Publish Flow** — docs_01_architecture_system_architecture_exporter, docs_01_architecture_system_architecture_dev_server, docs_01_architecture_system_architecture_publisher, docs_00_overview_product_and_scope_cloudflare_pages_target [EXTRACTED 1.00]
- **Static Site Export, Preview & Cloudflare Publish Flow** — srs_sqlite_store, srs_static_exporter, srs_dev_mode_axum, srs_cloudflare_publisher [EXTRACTED 1.00]
- **Tray & On-Demand Slint Window Lifecycle** — _agents_skills_playfolio_guardrails_skill_destroy_on_close_to_tray, docs_01_architecture_system_architecture_slint_ui, docs_01_architecture_system_architecture_foreground_watcher, docs_03_ui_slint_ui_and_theming_repaint_on_change [INFERRED 0.85]

## Communities (54 total, 35 thin omitted)

### Community 0 - "Core Guardrails & Constraints"
Cohesion: 0.09
Nodes (22): Playfolio v1.0 Hard Guardrails, C-03 SQLite Single-Writer Constraint, C-09 Runtime Data Directory (%LOCALAPPDATA%\Playfolio\), Constraints, Guardrails & Security Rules, NF-S06 Windows Credential Manager Isolation, Product, Scope, and Frozen Decisions, Batched First-Paint Query, Data Model, Storage & Credential Boundaries (+14 more)

### Community 1 - "Backup, Covers & Publishing"
Cohesion: 0.22
Nodes (9): Encrypted Backup & Restore Flow, Unencrypted JSON Data Migration, Cover Fetch & Display-Size Thumbnail Cache, Deterministic Static Site Structure, Age Passphrase Backup, Cloudflare Pages Publisher, Developer Mode (Loopback Axum Server), Static Site Exporter (+1 more)

### Community 2 - "Modular Feature & Test Specs"
Cohesion: 0.22
Nodes (9): Feature Spec: Backup & Migration, Feature Spec: Covers & Imports, Feature Spec: Library, Profile & Achievements, Feature Spec: Playtime Tracking, Feature Spec: Settings, Tray & Auto-Tray, Feature Spec: Static Site & Publish, Verification Spec: Acceptance & Release Checklist, Verification Spec: Performance & Reliability (+1 more)

### Community 3 - "lib.rs"
Cohesion: 0.08
Nodes (41): DEFAULT_THUMBNAIL_MAX_SIDE, looks_like_phone_telegram_link(), extract_vdf_apps_playtime(), GameLookup, GameLookup<'a>, ImportRowError, JsonImportRow, manual_hours_minutes_to_seconds() (+33 more)

### Community 4 - "SecretKey"
Cohesion: 0.11
Nodes (12): KEYRING_SERVICE, KeyringSecretStore, MemorySecretStore, SecretKey, CloudflareApiToken, SteamGridDbApiKey, SecretStore, SecretValue (+4 more)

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

### Community 33 - "tracker.rs"
Cohesion: 0.16
Nodes (13): ForegroundSample, DEFAULT_POLL_CADENCE, TrackerEvent, AutoRestoreCompleted, ForegroundSample, SessionLockChanged, SetGlobalPaused, UserManualClose (+5 more)

### Community 34 - "store.rs"
Cohesion: 0.07
Nodes (53): escape_html(), export_static_site(), ExportSummary, format_playtime(), normalize_telegram_username(), push_footer(), push_head(), push_profile_header() (+45 more)

### Community 37 - "backup.rs"
Cohesion: 0.07
Nodes (30): BackupManifest, collect_media_file(), create_encrypted_backup(), CreateBackupOptions, is_safe_rel_path(), MediaManifestEntry, remove_wal_sidecars(), restore_encrypted_backup() (+22 more)

### Community 38 - "tracker_integration.rs"
Cohesion: 0.12
Nodes (14): extract_exe_name(), normalize_exe_path(), ProcessKey, ActiveSession, CRASH_HANDLER_MARKERS, DEFAULT_HEARTBEAT_INTERVAL_MS, IGNORED_EXES, IndexedGame (+6 more)

### Community 43 - "AutoTrayStateMachine"
Cohesion: 0.12
Nodes (6): AutoTrayAction, HideToTray, None, RestoreWindow, AutoTrayStateMachine, DEFAULT_FOREGROUND_GRACE_MS

### Community 46 - ".snapshot"
Cohesion: 0.50
Nodes (3): query_limited_process_info(), utf16_z_to_string(), Win32ProcessEnumerator

### Community 49 - "covers.rs"
Cohesion: 0.07
Nodes (25): CancelToken, cleanup_game_media_files(), COVER_WORKER_COUNT, CoverCallback, CoverJob, CoverWorkerPool, ensure_thumbnail_cached(), fetch_cover_for_game() (+17 more)

### Community 50 - "publisher.rs"
Cohesion: 0.13
Nodes (19): build_client(), CF_API_BASE, CfDeployment, CfEnvelope, CfErrorItem, CloudflareAccount, collect_export_files(), ensure_pages_project() (+11 more)

### Community 51 - "tracker_integration.rs"
Cohesion: 0.22
Nodes (11): ProcessEnumerator, ProcessInfo, finalize_unclosed_sessions(), write_channel(), crash_handlers_never_keep_session_alive_while_valid_child_tree_survives_bootstrapper(), degraded_admin_mode_and_deterministic_reboot_finalization(), duplicate_instances_and_multiple_exe_paths_count_once_per_game(), MockEnumerator (+3 more)

### Community 52 - "spawn_tracker_thread"
Cohesion: 0.27
Nodes (5): spawn_tracker_thread(), TrackerNotification, AutoTray, FatalError, Session

## Knowledge Gaps
- **110 isolated node(s):** `playfolio-core`, `Idle`, `Published`, `BackgroundFailed`, `LBrace` (+105 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 242 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **35 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `CoreError` connect `backup.rs` to `store.rs`, `lib.rs`, `dev_server.rs`, `SecretKey`, `win32.rs`, `covers.rs`, `publisher.rs`?**
  _High betweenness centrality (0.087) - this node is a cross-community bridge._
- **What connects `playfolio-core`, `Idle`, `Published` to the rest of the system?**
  _110 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `Core Guardrails & Constraints` be split into smaller, more focused modules?**
  _Cohesion score 0.09486166007905138 - nodes in this community are weakly interconnected._
- **Why does `Result` connect `backup.rs` to `tracker.rs`, `store.rs`, `lib.rs`, `dev_server.rs`, `SecretKey`, `tracker_integration.rs`, `win32.rs`, `covers.rs`, `publisher.rs`?**
  _High betweenness centrality (0.079) - this node is a cross-community bridge._
- **Should `lib.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.07744107744107744 - nodes in this community are weakly interconnected._
- **Why does `RuntimePaths` connect `covers.rs` to `store.rs`, `lib.rs`, `SecretKey`, `backup.rs`, `tracker_integration.rs`?**
  _High betweenness centrality (0.043) - this node is a cross-community bridge._
- **Should `SecretKey` be split into smaller, more focused modules?**
  _Cohesion score 0.1066066066066066 - nodes in this community are weakly interconnected._