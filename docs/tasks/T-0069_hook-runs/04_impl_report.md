# T-0069 Hook runs of a session

- The tab *Tools* of a session has a section *Hooks* below the permissions: per hook the runs, failures, runs whose outcome is unknown, total and longest duration, the slowest in total first. It is left out when no run is recorded.
- `hookruns.rs` reads this on demand from the approved transcripts. Nothing new is stored. A hook's command, output and error text never leave the module. Hooks that share a name are told apart by the file name of their program, then by a number.
- Failed means an exit code other than 0. A Stop hook without a recorded duration has an unknown outcome, not a good one; so do the Stop hooks of a summary with an error that no record assigns to one of them.
- A failed Stop hook is in the summary and in a record of its own: it counts once. Copied records count once, and a run copied from another session stays with that session.

## Limits
- Claude Code only, per session. Apart from Stop hooks, every successful run in the transcripts at hand had returned something, so silent runs seem not to be recorded at all. A hook can therefore show failures only although it mostly works; the note below the table says so.
- `UserPromptSubmit`: context added by hooks is there without a run record. It is not counted as a run.
- The total is no waiting time: hooks of one event can run side by side.
- A blocking hook error was not in any transcript. Hook records of an unknown kind count as a run only if they state an exit code or a duration, otherwise they are counted and named separately.
- Permissions on the same tab still count calls copied from another session; hook runs do not.

## Validation (2026-12-27)
- `tests/hookruns.rs`: success, failure, duration, Stop summaries, copies, unknown kinds, a missing transcript, a session without hooks, no command, output or path in the result. fmt, clippy, 313 tests, type check, UI build: pass.
- All real sessions on one Mac against a separate count by a script, printing only equal or not: runs, failures, unknown outcomes and total duration equal in every session, no slash in any result.
- Section in a browser without a window with invented figures: German dark, English light, and left out without runs.
- Not verified: the tab in the app itself.
