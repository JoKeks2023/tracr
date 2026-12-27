# T-0071 What the cost of a period was for

- *Limits* has a panel "What the cost was for": the split of T-0068 by effort, skill, MCP server and subagent type, for all Claude Code sessions of the chosen day, week or month.
- It runs when asked, because it reads the transcripts of all these sessions, four at a time. Nothing is stored; another period starts over.
- The number of sessions is stated, and so is how many Codex sessions are not in it.
- `breakdown.rs` now takes a list of sessions and a time range; the *Cost* tab of a session uses the same code.

## Limits
- Same as T-0068: Claude Code's own attribution, estimates only.
- Permissions still exist per session only.

## Validation (2026-12-27)
- `tests/breakdown.rs`: a day equals its only session, the next day is empty. fmt, clippy, 310 tests, type check, UI build: pass.
- Real data, read-only, counts only: day, week and month took 0.14 to 0.26 s in a release build, no request missing, all splits with the same sum.
- Panel in a browser without a window with invented figures: German dark after the split, English light before it.
- Not verified: the panel in the app itself.
