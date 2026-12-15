# Graph Report - playfolio  (2026-12-15)

## Corpus Check
- 54 files · ~46,119 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 6 file(s) not represented in the graph (top: .slint 4, (none) 2)

## Summary
- 675 nodes · 1455 edges · 67 communities (30 shown, 37 thin omitted)
- Extraction: 93% EXTRACTED · 7% INFERRED · 0% AMBIGUOUS · INFERRED: 97 edges (avg confidence: 0.86)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `d90f4223`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- Core Guardrails & Constraints
- Backup, Covers & Publishing
- Modular Feature & Test Specs
- imports.rs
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
- lib.rs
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
- app.rs
- store.rs
- main.rs
- AppContext
- writer.rs
- store_integration.rs
- CoreError
- migrations.rs
- ActiveRenderer
- ImportKind
- sync_windows_autostart
- TrayHandle

## God Nodes (most connected - your core abstractions)
1. `RuntimePaths` - 34 edges
2. `AppContext` - 26 edges
3. `CoreError` - 26 edges
4. `WriteCommand` - 23 edges
5. `Game` - 22 edges
6. `WriteHandle` - 21 edges
7. `SecretStore` - 19 edges
8. `Result` - 18 edges
9. `SecretKey` - 18 edges
10. `ImportSource` - 17 edges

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

## Communities (67 total, 37 thin omitted)

### Community 0 - "Core Guardrails & Constraints"
Cohesion: 0.09
Nodes (22): Playfolio v1.0 Hard Guardrails, C-03 SQLite Single-Writer Constraint, C-09 Runtime Data Directory (%LOCALAPPDATA%\Playfolio\), Constraints, Guardrails & Security Rules, NF-S06 Windows Credential Manager Isolation, Product, Scope, and Frozen Decisions, Batched First-Paint Query, Data Model, Storage & Credential Boundaries (+14 more)

### Community 1 - "Backup, Covers & Publishing"
Cohesion: 0.22
Nodes (9): Encrypted Backup & Restore Flow, Unencrypted JSON Data Migration, Cover Fetch & Display-Size Thumbnail Cache, Deterministic Static Site Structure, Age Passphrase Backup, Cloudflare Pages Publisher, Developer Mode (Loopback Axum Server), Static Site Exporter (+1 more)

### Community 2 - "Modular Feature & Test Specs"
Cohesion: 0.22
Nodes (9): Feature Spec: Backup & Migration, Feature Spec: Covers & Imports, Feature Spec: Library, Profile & Achievements, Feature Spec: Playtime Tracking, Feature Spec: Settings, Tray & Auto-Tray, Feature Spec: Static Site & Publish, Verification Spec: Acceptance & Release Checklist, Verification Spec: Performance & Reliability (+1 more)

### Community 3 - "imports.rs"
Cohesion: 0.16
Nodes (21): extract_vdf_apps_playtime(), GameLookup, GameLookup<'a>, ImportRowError, JsonImportRow, manual_hours_minutes_to_seconds(), parse_csv_import(), parse_json_import() (+13 more)

### Community 4 - "SecretKey"
Cohesion: 0.17
Nodes (8): KEYRING_SERVICE, KeyringSecretStore, MemorySecretStore, SecretKey, CloudflareApiToken, SteamGridDbApiKey, SecretStore, SecretValue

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
Nodes (12): DEFAULT_POLL_CADENCE, TrackerEvent, AutoRestoreCompleted, ForegroundSample, SessionLockChanged, SetGlobalPaused, UserManualClose, UserShow (+4 more)

### Community 34 - "lib.rs"
Cohesion: 0.07
Nodes (48): create_encrypted_backup(), CreateBackupOptions, import_manual_cover(), load_thumbnail_bytes_if_available(), escape_html(), export_static_site(), ExportSummary, format_playtime() (+40 more)

### Community 35 - "dev_server.rs"
Cohesion: 0.09
Nodes (3): notify_existing_instance(), SingleInstanceGuard, DevServerHandle

### Community 37 - "backup.rs"
Cohesion: 0.17
Nodes (7): BackupManifest, is_safe_rel_path(), MediaManifestEntry, remove_wal_sidecars(), restore_encrypted_backup(), RestoreSummary, Result

### Community 38 - "tracker_integration.rs"
Cohesion: 0.12
Nodes (13): extract_exe_name(), normalize_exe_path(), ProcessKey, ActiveSession, CRASH_HANDLER_MARKERS, IGNORED_EXES, IndexedGame, is_ignored_process() (+5 more)

### Community 43 - "AutoTrayStateMachine"
Cohesion: 0.12
Nodes (7): AutoTrayAction, HideToTray, None, RestoreWindow, AutoTrayStateMachine, DEFAULT_FOREGROUND_GRACE_MS, ForegroundSample

### Community 46 - ".snapshot"
Cohesion: 0.50
Nodes (3): query_limited_process_info(), utf16_z_to_string(), Win32ProcessEnumerator

### Community 47 - "AtomicBool"
Cohesion: 0.22
Nodes (5): TrayCommand, Quit, Show, TogglePause, FOREGROUND_DIRTY

### Community 49 - "covers.rs"
Cohesion: 0.07
Nodes (23): collect_media_file(), CancelToken, cleanup_game_media_files(), COVER_WORKER_COUNT, CoverCallback, CoverJob, CoverWorkerPool, DEFAULT_THUMBNAIL_MAX_SIDE (+15 more)

### Community 50 - "publisher.rs"
Cohesion: 0.18
Nodes (15): build_client(), CF_API_BASE, CfDeployment, CfEnvelope, CfErrorItem, CloudflareAccount, collect_export_files(), ensure_pages_project() (+7 more)

### Community 51 - "tracker_integration.rs"
Cohesion: 0.24
Nodes (11): ProcessEnumerator, ProcessInfo, finalize_unclosed_sessions(), write_channel(), crash_handlers_never_keep_session_alive_while_valid_child_tree_survives_bootstrapper(), degraded_admin_mode_and_deterministic_reboot_finalization(), duplicate_instances_and_multiple_exe_paths_count_once_per_game(), MockEnumerator (+3 more)

### Community 52 - "spawn_tracker_thread"
Cohesion: 0.27
Nodes (6): get_settings(), spawn_tracker_thread(), TrackerNotification, AutoTray, FatalError, Session

### Community 55 - "store.rs"
Cohesion: 0.27
Nodes (15): unix_now_s(), Game, new_guid(), add_game(), add_imported_sessions(), get_game(), list_all_games(), open_reader_connection() (+7 more)

### Community 56 - "main.rs"
Cohesion: 0.14
Nodes (8): main(), spawn_platform_tracker(), with_app_ctx(), spawn_tray(), PublishStatus, BackgroundFailed, Idle, Published

### Community 57 - "AppContext"
Cohesion: 0.34
Nodes (8): AppContext, format_duration_s(), non_empty_opt(), populate_game_detail(), populate_initial_state(), populate_library_from_db(), run_progress_import(), set_banner()

### Community 58 - "writer.rs"
Cohesion: 0.13
Nodes (15): RemovedGameAssets, NewImportedSession, DEFAULT_WRITE_QUEUE_CAPACITY, ReplyTx, WriteCommand, AddGame, CheckpointWal, ImportSessions (+7 more)

### Community 59 - "store_integration.rs"
Cohesion: 0.15
Nodes (4): spawn_writer_thread(), failed_migration_restores_pre_migration_database(), guid_and_game_slug_are_canonical_lowercase_and_immutable(), writer_pipeline_propagates_validation_errors_and_persists_profile_and_settings()

### Community 60 - "CoreError"
Cohesion: 0.17
Nodes (12): CoreError, Backup, Database, Image, Io, Json, Network, NotFound (+4 more)

### Community 61 - "migrations.rs"
Cohesion: 0.32
Nodes (8): apply_pending(), configure_connection(), Migration, MIGRATIONS, remove_wal_sidecars(), run_migrations(), safety_backup_path(), open_writer_connection()

### Community 62 - "ActiveRenderer"
Cohesion: 0.32
Nodes (6): ActiveRenderer, FemtoVg, Software, probe_opengl_available(), select_and_log_renderer(), show_native_fatal_dialog()

### Community 63 - "ImportKind"
Cohesion: 0.40
Nodes (5): ImportKind, Csv, Json, SteamJson, SteamVdf

## Knowledge Gaps
- **119 isolated node(s):** `playfolio-app`, `Csv`, `Json`, `SteamVdf`, `SteamJson` (+114 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 297 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **37 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `CoreError` connect `CoreError` to `lib.rs`, `imports.rs`, `dev_server.rs`, `backup.rs`, `SecretKey`, `win32.rs`, `covers.rs`, `publisher.rs`, `store.rs`, `writer.rs`, `store_integration.rs`?**
  _High betweenness centrality (0.073) - this node is a cross-community bridge._
- **What connects `playfolio-app`, `Csv`, `Json` to the rest of the system?**
  _119 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `Core Guardrails & Constraints` be split into smaller, more focused modules?**
  _Cohesion score 0.09486166007905138 - nodes in this community are weakly interconnected._
- **Why does `RuntimePaths` connect `covers.rs` to `lib.rs`, `backup.rs`, `tracker_integration.rs`, `app.rs`, `main.rs`, `AppContext`, `store_integration.rs`?**
  _High betweenness centrality (0.064) - this node is a cross-community bridge._
- **Should `lib.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.07459207459207459 - nodes in this community are weakly interconnected._
- **Why does `Result` connect `backup.rs` to `tracker.rs`, `lib.rs`, `imports.rs`, `dev_server.rs`, `SecretKey`, `tracker_integration.rs`, `win32.rs`, `covers.rs`, `publisher.rs`, `store.rs`, `writer.rs`, `migrations.rs`?**
  _High betweenness centrality (0.058) - this node is a cross-community bridge._
- **Should `dev_server.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.08735632183908046 - nodes in this community are weakly interconnected._