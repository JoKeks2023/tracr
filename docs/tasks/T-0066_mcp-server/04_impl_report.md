# T-0066 Claude asks tracr (read-only MCP server)

- `tracr mcp` answers over MCP on stdin and stdout: `get_time`, `list_sessions`, `get_cost`, `list_running`, `get_limits`. All of them only read.
- Off by default. The switch is under *Settings › Recording and data › Claude asks tracr* and is looked at for every call, so switching it off works at once, also for a session that is already connected.
- With the switch on, the settings offer the command that makes tracr known to Claude Code. tracr does not change Claude's configuration itself.
- `mcp.rs` in `tracr-app`, no new dependency. At most 92 days and 100 sessions per call.

## What leaves the Mac
Canon "tracr is local-first": tracr itself still uploads nothing. But what Claude asks for becomes part of its conversation and goes to Anthropic. The switch says so. Answers hold figures and the names of folders, repositories, projects and branches. They hold no prompts, messages, session titles, job descriptions or paths; an internal error is replaced by a general sentence because it could name a path.

Canon "Cost is labelled as estimated API cost, not spend", "Unpriced is never zero" and "Agent time is not human time": the answers carry these notes, so that Claude does not add the two times or call the estimate spend.

## Limits
- Claude Code, or another client that starts a local command. Not claude.ai in the browser.
- The command points at the tool inside the app. If the app is moved, it has to be registered again.

## Validation (2026-12-27)
- `tests/mcp.rs`: protocol, off by default, no prompt and no path in any answer or error, day ranges, quoting. fmt, clippy, 308 tests, type check, UI build: pass.
- Claude Code connected to the debug build on invented data, called three of the tools and answered with the right figures. Switched off, the same call returned only the hint.
- Settings in a browser without a window: German dark, English light, with and without the command line tool.
- Not verified: the copied command with the signed app, real data.
