# T-0068 Cost of a session by effort, skill, MCP server and subagent type

- A session has a new tab *Cost* with up to four tables: by effort, by skill, by MCP server, by subagent type, each with requests, estimated cost and share. A table is left out when no request states anything for it.
- Claude Code writes these on every answer. `breakdown.rs` reads them on demand from the approved transcripts and joins them with the cost tracr already has for the same request (`request/message`). Nothing new is stored.
- Every table covers the same requests, so each one adds up to the same total. Requests whose transcript is gone are counted and named, not guessed.
- Canon "Unpriced is never zero" and "Cost is labelled as estimated API cost, not spend" apply: a part without a price says so, a part with gaps shows "≥".

## Limits
- Claude Code only, per session and always for the whole session, not for the chosen period. No view over several sessions yet.
- What counts for a skill or a server is Claude Code's own attribution; tracr does not check it.

## Validation (2026-12-27)
- `tests/breakdown.rs`: all four splits add up to the session's cost, a copied answer counts once, a model without a price, a missing transcript. fmt, clippy, 310 tests, type check, UI build: pass.
- 40 real main and 150 real subagent transcripts, structure only: no request states two different values.
- One real session, sums only: 378 requests, none missing, all four sums equal, 0.2 s with a debug build.
- Tab in a browser without a window with invented figures: German dark, English light.
- Not verified: the tab in the app itself.
