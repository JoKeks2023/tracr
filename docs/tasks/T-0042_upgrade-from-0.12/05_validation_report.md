# T-0042 Upgrade from 0.12.0: validation report

2026-12-22, macOS, invented data only. Old: tag `v0.12.0`. New: main `0827f6e`. Ledger schema v3 → v4, derived schema 6 → 8. No product code changed.

**Result:** the upgrade keeps every ledger row and every figure 0.12.0 derives from them. Two faults around it (below); neither damages the ledger.

## Data
- **Small** (1 MB, 691 observations, 5 days, Europe/Berlin): Claude and Codex in parallel, subagent, fork, reviewer and spawned child threads, a compressed thread, compaction, all correction kinds with undo and split, manual entries (edited, deleted), timers (one running), projects renamed, deleted and mapped, a crash, a lost range, a damaged line, a key conflict, an ended source, lock, idle and sleep, a session over midnight and one over the end of summer time. Reviews: r1; r2 after a late difference; one open difference; one dismissed.
- **Large** (374 MB, 226,033 observations, 58 days, 30 reviewed).
- Not in the data because 0.12.0 has no code that writes them: `observation_tombstone`, `binding_rev`.

## Checks
| Check | Result |
|---|---|
| Backup exists, `integrity ok`, v3, all tables equal to the ledger before | ok |
| Migration v3 → v4: five indexes, nothing else; the second start makes no backup | ok |
| Old rows of all 17 tables, all columns, before and after (small and large) | 0 changed, 0 lost |
| Same after a start of the collector (`tracr run`), which imports too | 0 lost; only `source_cursor`, `source_locator` and `sqlite_sequence` move on, as at every start; 0 transcript rows added |
| Figures at the same time of derivation: day views, sessions, analytics, projects, targets, timer, both CSV exports | equal, except the fields below |
| Reviewed days | same state; no new difference (small 4, large 30), except the case in "Figures" |
| 0.12.0 opens the backup | same figures as before the upgrade |
| Backup put back in the upgraded folder | 0.12.0 asks for `tracr rebuild`, then same figures; upgrading again works |
| 0.12.0 on the upgraded ledger: `import`, `rebuild`, `run`, `roots add` | refused ("ledger schema v4 is newer than this tracr build (v3)"), file hash unchanged; `day`, `days`, `export` say "derived store out of date"; `stats`, `sources` still read |
| Killed (SIGKILL) at 17 moments from 0.1 s to 8.5 s: backup, index step, rebuild | ledger always `ok` and v3 or v4; next start finishes; 0 rows lost; figures equal (compared for the last one) |
| Backup folder not writable, or a file in its place | start refused with the path, or only "File exists"; ledger stays v3, 0.12.0 still works; fine once writable |
| Started twice at once (large), three times at once (small, 20 rounds) | one backup, one migration; the other waits up to 1 s, then "another tracr process holds …" |
| New version while 0.12.0 still collects | refused, ledger stays v3 |

## Figures that differ, and why
- **New fields, no old figure:** `elapsed_ms` per project, `compactions`, `suggestions`, `bound_to`. `tracr day` has a new line for the minutes with at least one agent running; the old sum is the same number, now worded "added up" (T-0039). Compactions already in a 0.12.0 ledger are counted without a new import.
- **0.12.0 showed a wrong figure:** its updates had two faults (T-0036, fixed in T-0039). The first start rebuilds everything and so corrects them. Tried with a grandchild Codex thread and a request stored in two sessions: 5 → 17 counted minutes, 0 → 10 unknown, cost halved. **A day reviewed in that state then shows a difference** (+12 min). `tracr rebuild` of 0.12.0 gives the same new figures, so this is not the migration. The reviewed revision itself stays.

## Time and memory (large ledger, release build, warm file cache, load average about 10)
| | Time | Peak memory |
|---|---|---|
| Migration with backup | 1.7–2.4 s | 10 MB |
| First rebuild | 7.6–9.0 s | 1.15 GB |
| Both in one start | 9.1 s | 1.15 GB |
| Collector start as in the app (import, both, git) | 11.6 s | 1.14 GB |
| 0.12.0 rebuild, to compare | 8.5 s | 1.09 GB |

Disk: the backup is as large as the ledger (364 MB), the ledger grows by 32 MB, and the rebuild needs room for a second derived store (356 MB).

## Findings
1. **An interrupted backup looks like a finished one.** `VACUUM INTO` writes to the final name (`crates/tracr-store/src/migrate.rs`, `migrate`). Killed there, an incomplete `ledger-premigration-v3-….sqlite` stays, with a `-journal` file. The next start adds a good backup beside it and says nothing. Whoever goes back with the incomplete one gets "file is not a database", or, if the journal is copied too, an **empty ledger without any error**. Test: `tracr-store/tests/interrupted_backup.rs`; it stops the backup with a damaged page instead of a kill. **Fixed since:** the backup is written as `….sqlite.partial` and renamed when it is complete.
2. **The desktop app never upgrades a ledger without approved provider roots** (read, not run). `start_runtime` returns early (`apps/desktop/src-tauri/src/main.rs:98`), so nothing migrates or rebuilds. Shown with the CLI on such a ledger: the reader answers "derived store out of date … run `tracr rebuild`", where 0.12.0 showed the days. Concerns users who removed all roots but kept their history. Any derived schema change does this.
3. **First start of the desktop app** (read, not run): the migration runs in `setup` on the main thread, so the window waits for the backup. Until the rebuild is done, day views get the "out of date" error.

## Regression tests
- `crates/tracr-app/tests/upgrade_012.rs` with `tests/fixtures/ledger-0.12.0` (192 KB): backup, rows, one migration, every figure, new records after the upgrade. Two faults put in for a moment (another stall limit; a migration that adds a row) made it fail.
- If the bundled prices change, the test leaves out costs, analytics and the agent sessions CSV; the rest stays compared.
- `cargo fmt`, clippy with `-D warnings` and all tests of `tracr-app` and `tracr-store`: pass. The test for finding 1 was ignored until its fix.

## Not verified
- A real ledger, and the binary from the 0.12.0 release (built from the tag instead).
- The desktop app itself, its messages during the upgrade, and an update over the running app.
- Power loss, a full disk, a cold file cache, a Mac with 8 GB.
- Linux and Windows.
- Preference files beside the ledger (limits, cost alerts, hooks).
