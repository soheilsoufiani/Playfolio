# Verification Spec — Performance Budgets & Reliability

> **Source:** [srs.md](../../srs.md) §7.1 (`NF-P01..NF-P11`), §7.2 (`NF-R01..NF-R03`).

---

## 1. Performance Budgets (`NF-P01..NF-P11`)

### Baseline Test Machine
Intel Core i5-1135G7 / Ryzen 5 5500U class, 8–16 GB RAM, Intel UHD / Iris Xe, SSD, Windows 11, AC power, Balanced power plan. All budgets are **CI gates** against Playfolio's real UI.

| ID | Metric | Budget |
|---|---|---|
| **NF-P01** | Idle private memory, window open (100 games, thumbnails at display size) | **<= 90 MB** |
| **NF-P02** | Idle private memory, tray only (window destroyed) | **< 15 MB**, ~0% CPU |
| **NF-P03** | Idle CPU, window open, no interaction | **< 1% of one core** |
| **NF-P04** | Idle CPU, tray only | **~0%** (tracker poll only; target **< 0.5%**) |
| **NF-P05** | Time to first paint, warm (daemon already in tray) | **< 1 s** (median of 5 runs) |
| **NF-P06** | Time to first paint, cold (after reboot) | **< 2 s** (median of 5 runs) |
| **NF-P07** | Processes (whole tree) | **1** |
| **NF-P08** | Binary (single file) | ~15–20 MB |
| **NF-P09** | GPU % idle (after animations finish) | **0%** (finite spikes during transitions/scroll allowed) |
| **NF-P10** | Disk reads at window-open | **< 10 MB** (covers from thumbnail disk cache, not re-decoded originals) |
| **NF-P11** | Tracker poll cost | **1 s** cadence, microseconds of Win32 calls per poll; **no per-second fsync** |

### CI Verification Method (§7.1)
- Test cold + warm runs, with and without a game running.
- First pass via Task Manager / Resource Monitor; attribute any CPU/disk/memory spike to thread & call stack via **Windows Performance Recorder + Analyzer (WPR/WPA)**; verify thermal/power via HWiNFO where exposed.
- Any regression introducing a startup scan or continuous animation MUST fail the CI gate.

---

## 2. Reliability Requirements (`NF-R01..NF-R03`)

| ID | Requirement |
|---|---|
| **NF-R01** | A crash of the UI window SHALL NOT lose more than the last heartbeat interval (**10–30 s**) of tracked time, and SHALL NOT corrupt SQLite (WAL mode + heartbeat + safety copy before migrations). |
| **NF-R02** | A crash of the tracker thread SHALL be visible (tray icon state / log) and SHALL NOT silently stop counting while the icon claims otherwise. |
| **NF-R03** | On wake from sleep/hibernate, reconcile active sessions via `GetTickCount64()`. On startup after crash, reboot, or sudden power outage, finalize any unclosed session (`ended_mono IS NULL`) deterministically: preserve `started_mono`, set `ended_mono = started_mono + (duration_s * 1000)`, and derive all playtime totals exclusively from `SUM(sessions.duration_s)` without underflow or double-counting. |
