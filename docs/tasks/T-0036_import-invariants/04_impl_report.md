# T-0036 Import invariants (INV-6)

Open S1 exit item: "a second import adds 0" and "a rebuild equals the incremental store". Tests only, no product change: `crates/tracr-app/tests/import_invariants.rs`.

**Result:** both hold for the invented day below, except in two cases where an incremental update gives wrong figures. Both have an ignored, failing test.

## Already covered
| Test | Proves | Did not cover |
|---|---|---|
| `import.rs::import_needs_an_approved_root_and_is_idempotent` | second import inserts 0 | one Claude file, no derived figures |
| `reconcile_f.rs::restart_and_replay_change_nothing`, `f4_partial_trailing_line…` | replay from 0 and a completed partial line insert once | ingestion only, Claude only |
| `derive.rs::rebuild_is_deterministic_and_reimport_changes_nothing` | rebuild = rebuild, also after a re-import | Claude only, 2 sessions |
| `derive.rs::incremental_update_equals_a_fresh_rebuild_…` | one update = rebuild, all derived rows | Claude only, no collector, no user records |
| `codex.rs::a_late_child_updates_its_parent_session_incrementally` | late child keeps the parent | totals only, one level of nesting |
| `runtime.rs::review_freezes_the_day…` | reviewed day has no difference after a rebuild | same store, no binding or manual entry |
| Import order | not covered | |

## New
The day: Claude session with streamed usage, subagent and a fork; Codex thread with a reviewer child; an older Codex thread with cumulative counters and one damaged line; two files cut in the middle of a line.

| Test | Proves |
|---|---|
| `a_second_import_of_claude_and_codex_files_adds_nothing_and_changes_no_figure` | nothing added, every derived row and the day view identical; also when files are rewritten with the same content and read again |
| `growing_files_imported_in_steps_equal_one_import_and_a_rebuild` | store = rebuild after each of 7 imports and at the end; the day view equals a second ledger that read the finished files once |
| `user_records_survive_steps_and_rebuild_and_a_reviewed_day_shows_no_difference` | the same with a correction, a manual entry and a binding that starts and ends; the reviewed day shows no difference after a rebuild hours later |
| `late_evidence_on_a_reviewed_day_gives_the_same_difference_after_a_rebuild` | a real difference is the same updated or rebuilt |
| `the_order_in_which_files_are_imported_does_not_matter` | 4 orders (copy before original, child before parent, subagent before session) give the same day view |

Within one ledger nothing is excluded. Between two views these fields are, each with its reason in the code:
- **IDs** of sessions, actors, corrections, entries and revisions are renamed, not removed: they are random or hash the random machine ID. Usage lines and cost notes, which are listed in ID order, are sorted.
- **`reported[].recorded_at`**: when tracr read the figure; the provider states no time.
- **`quality.recovered_records`** (steps vs at once): counts records read late, which is the difference being tested. Asserted separately.
- **`derived_as_of`, `ingestion_verified_through`, `coverage`** (import an hour later only): they say up to when tracr looked.

Each main invariant was broken once in the product code (record key per read, no copy peers in an update, derivation time in the review fingerprint, copy election by import order). The matching tests failed each time, and the code was restored.

## Broken: incremental update differs from a rebuild
Both are in `dirty_sources` (`crates/tracr-app/src/derive.rs:210`), which picks the sessions an update derives again. A full rebuild gives the right figures.

1. **A child of a child thread (Codex) empties the top session.** `a_growing_grandchild_thread_keeps_the_top_session`. When the grandchild gets new lines, the scope is the grandchild and its parent thread (`derive.rs:245`), but not the top thread. The parent thread belongs to the top session, so that session is deleted (`derive.rs:415`) and written again without the top thread's own prompts, turns and usage. The same gap loses a grandchild when its parent thread is not linked (unvalidated version) and grows; tried once, not kept as a test.
2. **Usage of the same request in two sessions is counted twice.** `usage_shared_without_a_shared_record_is_counted_once_after_an_update`. A rebuild compares usage identities across all streams (`derive.rs:385`). The update only adds sessions that share a record ID (`derive.rs:256`, `crates/tracr-store/src/ledger.rs:915`). `docs/architecture.md:732` asks for both.

From reading the code, the wrong figures stay until a full rebuild or until the missing session is itself derived again.

## Not verified
- A real ledger: whether nested Codex threads, or Claude requests repeated under new record IDs, occur in real files is unknown.
- File systems without creation times. There, which of two forked sessions keeps the shared history depends on import order (`crates/tracr-core/src/copy.rs`), and the order test would fail.
- Linux and Windows; run on macOS only. The rest of the workspace suite was not run.
- 60 random growth histories (8 steps each, no nested children or shared requests) showed no further difference. That run was a one-off and is not in the suite.

## Later (2026-12-22)
Both broken invariants are fixed; the two tests are no longer ignored. See [T-0039](../T-0039_elapsed-agent-time/04_impl_report.md).
