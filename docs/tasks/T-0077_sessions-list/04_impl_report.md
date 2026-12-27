# T-0077 Sessions next to the open one

- *Sessions* lists the period by project on the left; the chosen session stands in full on the right: overview, chat, trace, files, context, tools, cost. The tab stays while you step through the list.
- Sessions carry their title (yours, else Claude's), time, agent time, tokens, estimated cost, model, worktree, last pull request and compactions.
- The search field also finds titles. The other filters are behind "Filter".
- Cards, notices and findings now open a session here instead of under Projects.
- "Assign…" opens the sheet with the bindings.

## Defaults and limits
- Titles are read from the transcripts of the period when the page opens, and not stored. Codex records none; its sessions show branch or time.
- With a title of its own the session's heading is the title, and the project stands below it. This also applies under Projects.

## Validation (2026-12-27)
- `tests/about.rs`: titles of a day. 324 tests, clippy, fmt, type check, UI build: pass.
- Real data, read-only, counts and times only: 30 days in 0.4 s in a release build; every Claude Code session had a title.
- Page in a browser without a window with invented data, German dark at 1280 px, English light at 960 px.
- Not verified: the page in the app itself.
