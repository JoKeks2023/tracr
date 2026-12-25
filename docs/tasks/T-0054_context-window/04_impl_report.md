# T-0054 Context tab: share of the window, and what fills it

[Roadmap](../../roadmap.md) stage 1.

- **Share of the window** for the largest and the latest request. Codex states the window in its rollouts. Claude Code does not, so tracr uses the documented window of the last model used (`pricing/context_windows.toml`, with source and date). A model that is not listed, or a request larger than the documented window, gets no percentage.
- **What fills the latest request:** system prompt, built-in tools and agents, MCP servers, skills, CLAUDE.md and memory, prompts and answers, tool inputs, tool results, automatic notes. These are estimates from the length of the recorded texts at 2.5 characters per token (the documented rough figure), never more than the stated size of the request.
- What no recorded text explains is shown as **not assignable**: thinking, images and the error of the estimate.
- **Compactions** with the sizes the transcript states, and whether they were automatic.
- **Read on demand** from the approved folders, not stored.
- Code: `crates/tracr-app/src/context.rs`, command `session_context`, `ContextView` in `SessionInsights.tsx`.

## How good the estimate is
Structure-only check on 58 local sessions: the recorded texts have a median of 2.4 characters per stated token (80% between 1.7 and 3.1). The order of the parts is meaningful, single figures are not exact. Tool definitions and code take more tokens per character than plain text, so their share is rather too low.

## Limits
- Main conversation only; subagents have their own context.
- Codex: window only, no split.
- Claude Code versions that did not record the system prompt: no split.
- MCP tools are recognised by `mcp__` in the definition.
- The window list is maintained by hand, like the prices.

## Validation (2026-12-25)
- fmt, clippy, 292 tests, type check: pass. Tests: `crates/tracr-app/tests/context.rs` and in the module.
- Demo app with an invented session: German in dark and light. English: window and compactions; the split's texts were not seen in English.
- **Not verified:** a real session and a Codex session in the window.
