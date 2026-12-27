# T-0079 The Analytics page

- New area *Analytics* (*Auswertung*), after *Today*. On the left every project of the range with its estimated cost, most expensive first, and a filter field; choosing one limits the page to it. On the right the range (today, 7, 30, 90 days, all, custom) and three tabs.
- *Overview*: sessions, your prompts and the requests they led to, tokens with the cache apart, estimated cost; input and output, and cache read and written, over time; cost by project; models by share of requests.
- *Cache*: share read from the cache, writes for 5 minutes and 1 hour, savings, cold restarts, the sessions with the lowest share (a click opens the session).
- *Models*: cost over time by model, the table by model, the what-if, and "What the cost was for" (T-0071), which now follows the chosen project.
- *Limits* keeps quota, credits and the status line switch. Its cost panels are the ones above; its period control had nothing left to act on and is gone.

## How
- `analytics.rs`: `Scope` holds the project filter; per day and for the range tokens by kind, sessions, prompts, requests; `projects` always covers the whole range, so the list stays when one is chosen.
- The project of a session is decided in one place, `projects::entry_of`, for the projects page, the analytics and the cost split.
- `CostChart.tsx` has one stacked chart for cost and tokens: hover or arrow keys read a column, "As a table" has all values. `buckets.ts` adds days up: columns are days up to 100 days, then weeks, then months. A single day is a list with bars.

## Behaviour that changed
- A request that runs past midnight at the end of the range is no longer in the analytics. The projects page, the session list and MCP already leave it out (AD-16); now the figures are the same.
- Sonnet is teal and Haiku blue in charts (before: the other way round). Opus and Sonnet are next to each other in a stack, and purple beside blue is not told apart with red-green colour blindness.

## Defaults and limits
- The ring counts requests, not cost, so a model without a price is in it.
- Codex does not state cache writes. The number of such requests is written below the figures, and the sums are marked "≥".
- Weeks and months show no session count: a session on two days would count twice.
- The projects page marks a cost "≥" when a session contains one of Claude Code's own `<synthetic>` messages (no tokens, no price); the analytics leave these out. The amount is the same, the mark is not.
- Not added: a command in the palette, a menu item and a shortcut.

## Validation (2026-12-27)
- `tests/analytics.rs`: days add up to the totals, projects add up to all, each project equals the projects page, unpriced stays unpriced, the request past midnight. `tests/breakdown.rs`: the project filter. fmt, clippy, 324 tests, check of the desktop crate, type check, UI build: pass.
- 300,000 invented requests in 1,500 sessions and 40 projects, release build: a month in 0.56 to 0.66 s, one project of it 0.46 to 0.48 s, 7 days 0.13 s.
- Page in a browser without a window with invented data, German dark and English light, 1280 and 960 px: all tabs, 90 and 420 days, one day, a project without a price, a project without sessions in the range, a refused custom range, opening a session.
- Colours checked for colour blindness with the existing variables: neighbours in each stack are told apart; in dark mode they are lighter than the check recommends.
- Not verified: the page in the app itself (WebKit, its date fields), and real data.
