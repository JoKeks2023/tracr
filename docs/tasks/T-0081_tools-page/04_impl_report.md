# T-0081 Every tool over all sessions

- *Tools* in the rail lists every tool the agents used in the last 7, 30 or 90 days, most calls first, with a filter and "Built in" / "MCP".
- For the chosen tool: calls, failed, stopped (and how many by you), typical and longest duration, calls per day, and the sessions with the most calls. A session opens under Sessions.
- `tools.rs` takes names, days and times from the derived store. How a call ended is read from the transcripts when the page opens, four at a time, and not stored.

## Defaults and limits
- The typical duration is the median. It includes waiting for your permission; the transcripts do not separate the two.
- Codex does not state how a call ended. Its calls count, but not in the shares; the page says how many sessions that concerns.
- A call copied by a resume counts once.
- Names only: commands, files and arguments are not shown here.

## Validation (2026-12-27)
- `tests/outcomes.rs`: calls, endings, copies, days, duration, sessions of a period. 325 tests, clippy, fmt, type check, UI build: pass.
- Real data, read-only, counts and times only: 30 days in 0.4 s in a release build.
- Page in a browser without a window with invented data, German dark at 1280 px, English light at 960 px.
- Not verified: the page in the app itself.
