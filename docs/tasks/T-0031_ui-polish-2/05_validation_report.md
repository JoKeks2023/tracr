# T-0030 and T-0031 validation report

Run on 2026-12-22 by Claude on the integration branch: the real desktop binary (debug build, macOS, German, dark) with its real backend, on a throwaway ledger of invented data (`demo_day`). Clicks were made by a script inside the app's page, not with the mouse.

| Check | Result | What was seen |
|---|---|---|
| Resolve list | Pass | columns line up, selects complete; "Other…" with a free label, Break and Work each resolve one window |
| Session search | Pass | 4 sessions; every value of every filter, free text, reset |
| Bind from the session sheet | Pass | session time moves to ACME-142, counted total unchanged |
| Reject a suggestion | Pass | gone from the sheet, listed in Settings |
| End a binding | Pass after a fix | the ended binding stayed in the list as active until the page was reopened |
| Review, difference, accept as r2 | Pass | an added entry shows "+30m", accepting clears it; ending another session's binding does not change the reviewed day |
| Add time, timer start and stop | Pass | |
| Environment, Repositories | Pass | instruction files, missing reference, linked `AGENTS.md` not reported as unlinked, plans as a count |
| Projects, Limits, palette, export sheet | Pass | nothing overflows at 1280×820; export day selects complete |

Also fixed: the bindings note said a binding counts *agent* time; it is the person's work time.

## Not verified
- Menu bar icon and popover, the macOS save panel behind "Export…" and the folder panel: a script in the page cannot reach them.
- Real mouse and keyboard input, the light theme, and a real ledger.

## Noted, not changed
- Environment → Repositories needs the Claude folder to be approved, although it reads the repository folders.
- When `AGENTS.md` is a link to `CLAUDE.md`, a missing reference is listed once per file.
