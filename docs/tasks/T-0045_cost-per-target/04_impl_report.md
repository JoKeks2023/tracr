# T-0045 Agent time and cost per target

A binding moved only human time. Projects now has a second view, **Targets**, with agent time, tokens and estimated API cost per target.

## Rules
- **OQ-P-17 decided:** a usage record counts for the target bound when it starts, as human time does. Agent time is cut at the same instants.
- Without a binding: the mapped project, else the repository, else *Not assigned*.
- Disagreeing bindings: one line *Conflicting bindings*. Nothing is split and no target gets it.
- A project is one line, whether its repository is mapped or a session is bound to it.
- Corrections and manual entries move nothing here (AT-10).
- Every record is in exactly one line, so the lines add up to the session list. Elapsed time does not add up across lines: two targets can have agents running at the same time.

## Code
- `crates/tracr-app/src/targets.rs`, `Reader::target_overview`, Tauri command `target_overview`.
- `usage_sums_starting_in`: a part of a range takes the records that start in it.
- `v2/Projects.tsx`: switch Projects / Targets. A session with several targets is marked "part of the session" and shows its part.
- Arriving from a session card opens its project once. Before, every reload jumped back to it.

## Not included
- Human time in this view: reviewed days keep saved figures, which this view does not read.
- Targets in the CSV export and in `tracr day`.
- Projects still groups by repository and ignores bindings.

## Validation (2026-12-22)
- `tests/targets.rs`: a binding from the middle of a session, a conflict and its end, a mapped and bound project, a deleted project. Each step checks cost, unpriced tokens and agent time against the session list.
- Demo app on invented data (German, dark), by script: lines equal the session list to the nano-dollar, conflict line, opening a session and going back.
- Same data in English and light: a binding ended in the middle of its session. Both parts are marked and add up to the session's former cost.
- Workspace: clippy and all 277 tests pass, none ignored.
- **Not verified:** a real ledger.
