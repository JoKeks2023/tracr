# T-0053 Failed, blocked and refused tool calls, cost over time

[Roadmap](../../roadmap.md) stage 1.

- **Trace:** calls that did not go through are red, and a list below names each with time, tool and outcome; *Show in chat* opens the call. A curve shows the estimated cost adding up on the same time axis. "≥" as everywhere when a request has no full price.
- **Tools:** failed and stopped calls per tool, with their share.
- **Chat:** states the same outcome.
- Three outcomes: *failed* (it ran and reported an error), *blocked* (a permission rule or Claude Code's automatic check), *refused by you*. Source: `is_error` and `toolDenialKind` in the transcript. Older transcripts lack the second; there Claude Code's own fixed first sentence decides.
- **Read on demand** from the approved folders, not stored. If a transcript cannot be read, the figures are left out instead of being too low.
- Code: `crates/tracr-app/src/outcomes.rs`, command `session_outcomes`, `SessionInsights.tsx`. The trace now carries call IDs and cost per request from the derived store; no new tables.
- Along the way: the chat's cost query now names the price revision, like every other query.

## Limits
- Codex rollouts do not state the outcome per call; the views say so.
- Interrupted calls without any result are not counted.
- Why something was blocked is stage 3 (Permissions).

## Validation (2026-12-25)
- fmt, clippy, 287 tests, type check: pass. Tests: `crates/tracr-app/tests/outcomes.rs`, `sessions.rs`.
- Demo app with an invented session, German, dark and light.
- Structure-only count on local transcripts: about 2,000 results carry the error flag, always in the spelling the quick filter looks for.
- **Not verified:** the new texts in English, a real session in the window.
