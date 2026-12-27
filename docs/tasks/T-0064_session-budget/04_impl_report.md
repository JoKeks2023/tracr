# T-0064 Budget per session, 24-hour activity

- The card of a running session on *Today* shows its requests per hour of the last 24 hours as small bars, subagents included.
- With cost alerts on and a limit per session set, the card also shows the estimated cost of the last 24 hours against that limit: amber from 80 %, red from 100 %.
- There is no second setting: the budget is the existing limit per session under *Settings › Notices › Cost alerts*. Alerts are off by default, so by default there are only the bars.
- `fleet.rs`: `SessionStat.cost_day_nano` and `.activity`, `Fleet.session_budget`. One query for all sessions.

## Limits
- One limit for all sessions, not one per session or project.
- It warns; it does not stop a session.
- The bars are scaled to the busiest hour of the same session, so two cards cannot be compared by height.
- Costs are API-equivalent estimates. Requests of models without a price count in the bars, not in the cost.

## Validation (2026-12-27)
- `tests/fleet.rs`: day cost, newest hour last, one hour later the bar has moved, limit only with alerts on. fmt, clippy, 304 tests, type check, UI build: pass.
- Cards with invented figures in a browser without a window: German dark (1280 and 900 px wide), English light.
- Not verified: cards of real sessions in the app.
