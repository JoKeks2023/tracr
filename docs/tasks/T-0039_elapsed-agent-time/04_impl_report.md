# T-0039 Elapsed agent time

Asked for on 2026-12-22: parallel sessions should show the time that really passed, 10:27 to 11:10 counted once.

- **Human time** already did this: one timeline, each instant at most once. Unchanged.
- **Agent time** was the sum over agents. It now shows the elapsed time, in which at least one agent ran: Today, menu bar window, Sessions, Projects and the day's facts. The sum follows as "7h 36m added up" where there is room, else in the tooltip, and only if it differs.
- One session with parallel subagents counts the same way.
- `tracr day` prints the elapsed minutes above the sum.
- **Not changed:** the CSV export (one row per agent, so no total), and the time per agent in a session's sheet. Sessions are still listed one by one and never merged (AC-13).
- `ProjectEntry.elapsed_ms` is new; `agent_ms` stays the sum.

# Update fixes found by T-0036
- An update after a grandchild thread grew dropped the top session's prompts, turns and usage. Scopes now cover whole thread trees.
- One request stored in two sessions under different record IDs was counted twice after an update. The update now also takes in sessions that hold one of its usage identities, through a new index (derived schema 8, so the first start rebuilds once).
- Both lasted until the next full rebuild. The two tests that showed them are active and pass.

## Validation (2026-12-22)
- `cargo fmt --check`, clippy with `-D warnings`, 263 workspace tests (none ignored), `tsc`: pass.
- Walkthrough C (three parallel sessions, 141 minutes added up): the project figure equals a count second by second and stays within the 80 minutes of the clock.
- Real app on invented demo data, driven by a script in its page: 6h 47m elapsed, equal to a separate count, with "7h 36m added up"; shown in Sessions, Projects and the day's facts. "Take back" in Settings brings the suggestion back to the session's sheet (T-0035).
- Light theme (T-0037) seen in the app: Sessions, timeline, Limits, day view, Environment.
- **Not verified:** the menu bar window (elapsed time, green running timer, light colours), the sheets in the light theme, a real ledger.
