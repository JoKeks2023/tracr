# T-0065 Background jobs on session cards

- The card of a running Claude Code session on *Today* lists what it has running in the background: commands and subagents, with Claude's description and how long they run. Three are shown, the rest as a number.
- A job starts with the result of its call and ends with Claude Code's own notice or a stop. A text that only quotes such a notice ends nothing. Jobs from before the session's process started are left out.
- `jobs.rs` reads the transcript of a running session once in full, then only where it grew. The state is kept in memory while the session runs, never stored.
- New direct dependency `memchr` (was already in the lock file through others).

## Task lists: left out
None of the 60 newest transcripts on this Mac contains a task list, and Claude's `tasks` and `todos` folders are empty. Building it would mean guessing the format. The roadmap keeps it as open.

## Limits
- Claude Code only. Jobs that `Monitor` starts are not recognised.
- A finished subagent that is continued by a message is not listed again.
- When Claude Code records no end (7 of 823 real jobs), the job stays listed until the session's process ends.

## Validation (2026-12-27)
- `tests/jobs.rs`: start, description, both kinds, notice, stop, quoted notice, half-written line, job older than the process. fmt, clippy, 305 tests, type check, UI build: pass.
- Real transcripts, counts only: 471 MB read in 0.14 s the first time, below 0.1 ms after that. In the session that built this, the two jobs found were the two really running.
- Cards with invented jobs in a browser without a window, German dark.
- Not verified: the list in the app itself.
