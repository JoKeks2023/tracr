# T-0062 What a running session does, on its card

- The card says the state and how long it has lasted: *working for*, *waiting for*, *your turn for*, *ready for*. It comes from the hooks, else from Claude's registry. An ended session keeps the time of its last activity.
- A line names the last tool call: *Bash for 3m* while it has no result, *last Edit, 3 min ago* after that. MCP tools read *server · tool*.
- A red mark *no permission prompts* on sessions that run with `bypassPermissions`.
- `latest::read` takes the last megabyte of the transcript, below approved provider folders only. Tool name, times and mode are used, no content, nothing is stored. `Fleet.latest` carries it to the window.

## Limits
- A call without a result either runs or waits for a permission. The transcript does not tell the two apart; the hint on the line says so.
- If neither fact is in the last megabyte, the card leaves it out. In six real sessions both were within 50 kB of the end.
- Calls of subagents are left out. Claude Code only.

## Validation (2026-12-27)
- Test `the_last_call_and_the_mode_come_from_the_end_of_the_transcript` (open and finished call, mode, a subagent's call, half a line, facts beyond the tail); fmt, clippy, 301 tests, type check, UI build: pass.
- 243 MB session: the whole fleet view in 0.07 s (debug build).
- The page in a browser without a window, on invented sessions: German dark, English light.
- Not verified: real sessions in the app, a session that really runs with `bypassPermissions`.
