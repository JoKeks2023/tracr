# T-0073 Permissions of the last 30 days

- *Setup › Permissions* shows above the rules what they led to in the last 30 days: who decided (allowed, stopped), where you were asked by tool, and what was stopped without asking you, with the automatic check's fixed word for the reason.
- `permissions.rs` reads the transcripts of all Claude Code sessions of the time on demand, four at a time, when the page is opened. Nothing is stored. Only tool names, fixed words and counts leave the module.
- A call copied by a resume counts once, also across sessions. Who decided is read as on the Tools tab (T-0067).
- Reading many transcripts at once is now shared with the cost split (T-0071).

## Defaults and limits
- 30 days, not adjustable.
- Claude Code only; the number of Codex sessions is stated.
- A call counts once tracr has imported it, like everywhere else in the app. With the app closed for days, the newest calls are missing until it runs again.
- Tools, not commands: which command was asked for is not shown.

## Validation (2026-12-27)
- `tests/outcomes.rs`: the same calls per session and per day, copies, the next day empty. fmt, clippy, 320 tests, type check, UI build: pass.
- Real data, read-only, counts and shares only: 30 days in 0.6 s in a release build. Every decided call that tracr has imported was matched to its tool; the rest were newer than the last import.
- Page in a browser without a window with invented figures, German dark and English light.
- Not verified: the page in the app itself.
