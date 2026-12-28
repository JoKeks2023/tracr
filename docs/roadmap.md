# Roadmap

**Goal (product owner, 2026-12-25):** in the end tracr can also do everything the native [Claudoscope](https://github.com/cordwainersmith/Claudoscope) can, next to what only tracr has: your own working time, review, targets, quota and Codex.

Compared with Claudoscope 1.5.0 (README and changelog, not clicked through) and tracr 0.13.0. The order is a proposal. There are no dates.

## Rules for all of it
- **Content is read on demand and not stored.** Chat and diffs are read from the approved folders when you open them. The ledger keeps metadata only ([T-0015](tasks/T-0015_ai-workbench/00_brief.md)).
- **Nothing leaves the Mac.** The one exception is the update check, and it can be switched off.
- **tracr changes `~/.claude` only on your click,** with a backup first and a way back. This applies to stage 5 and replaces the default "no installer" of T-0015.
- **Codex too,** wherever its files contain the information.
- No code is taken from Claudoscope (MIT), only the ideas.

## Stage 1: see what the agent did
| Item | Today |
|---|---|
| Web searches in the cost estimate (#73) | done, [T-0050](tasks/T-0050_web-search-cost/04_impl_report.md) |
| Files tab: changed files with a diff per edit, subagents included, open and show in Finder, copy patch | done for Claude Code, [T-0051](tasks/T-0051_session-files/04_impl_report.md) |
| Files tab: jump into the chat | done, [T-0052](tasks/T-0052_session-chat/04_impl_report.md) |
| Files tab: mark files that changed on disk afterwards | done for Claude Code, [T-0058](tasks/T-0058_files-on-disk/04_impl_report.md) |
| Chat view: conversation, tool calls and results, cost per answer | done (Codex without cost per answer), [T-0052](tasks/T-0052_session-chat/04_impl_report.md) |
| Chat view: focus mode | done, [T-0055](tasks/T-0055_chat-focus/04_impl_report.md) |
| Chat view: Markdown | done, [T-0056](tasks/T-0056_chat-markdown/04_impl_report.md) |
| Sessions by project with their titles, the open one next to the list | done, [T-0077](tasks/T-0077_sessions-list/04_impl_report.md) |
| Every tool over all sessions: calls, how they ended, duration | done, [T-0081](tasks/T-0081_tools-page/04_impl_report.md) |
| Hook runs of all sessions | done, [T-0083](tasks/T-0083_hook-runs-all-sessions/04_impl_report.md) |
| Search inside an open conversation | done, [T-0052](tasks/T-0052_session-chat/04_impl_report.md) |
| Trace: failed, blocked and refused calls, cumulative cost, jump to the chat | done for Claude Code, [T-0053](tasks/T-0053_tool-outcomes/04_impl_report.md) |
| Trace: which call started which subagent | done for Claude Code, [T-0057](tasks/T-0057_session-about/04_impl_report.md) |
| Context: share of the model's window, what fills it (system, tools, MCP, conversation) | done, estimated (Codex: window only), [T-0054](tasks/T-0054_context-window/04_impl_report.md) |
| Tools: error rate | done for Claude Code, [T-0053](tasks/T-0053_tool-outcomes/04_impl_report.md); files are in the Files tab |
| Worktree, fork, pull request and Claude's own title on a session | done for Claude Code except forks, [T-0057](tasks/T-0057_session-about/04_impl_report.md) |

## Stage 2: react while it runs
| Item | Today |
|---|---|
| Jump to the terminal tab of a session (Ghostty, iTerm2, Terminal) | done for Claude Code, [T-0060](tasks/T-0060_jump-to-terminal/04_impl_report.md); iTerm2 and Ghostty not tried |
| The same jump from a notice and by a system-wide shortcut | built, not tried by hand yet: [T-0061](tasks/T-0061_shortcut-and-notice/04_impl_report.md) |
| Wait timer, time in state, last tool call and "bypass" mark on the cards | done for Claude Code, [T-0062](tasks/T-0062_card-state/04_impl_report.md) |
| Budget per agent, 24-hour activity | done with one limit for all sessions, [T-0064](tasks/T-0064_session-budget/04_impl_report.md) |
| Mute a project, quiet hours, sound | done, [T-0063](tasks/T-0063_quiet-notices/04_impl_report.md) |
| Background jobs | done for Claude Code, [T-0065](tasks/T-0065_background-jobs/04_impl_report.md) |
| Task lists | missing; no example to build against yet |
| Read-only MCP server, off by default: ask Claude about time, sessions and cost | done, [T-0066](tasks/T-0066_mcp-server/04_impl_report.md) |

## Stage 3: understand usage
| Item | Today |
|---|---|
| A page for usage and cost: by day, project and model, cache | done, [T-0079](tasks/T-0079_analytics/04_impl_report.md) |
| Permissions: what was allowed, blocked or refused, and why | done per session and for the last 30 days for Claude Code, [T-0067](tasks/T-0067_permissions/04_impl_report.md), [T-0073](tasks/T-0073_range-permissions/04_impl_report.md) |
| Cost by effort, skill, MCP tool and subagent type | done per session and period for Claude Code, by MCP server instead of tool, [T-0068](tasks/T-0068_cost-breakdown/04_impl_report.md), [T-0071](tasks/T-0071_range-breakdown/04_impl_report.md) |
| Model fallbacks | missing; no example to build against yet |
| Insights from `/insights` (outcome, friction) | missing; no example to build against yet |
| Hook runs: count, failures, duration | done per session for Claude Code, [T-0069](tasks/T-0069_hook-runs/04_impl_report.md) |
| Vertex AI prices | missing |
| Cowork sessions | missing; no example to build against yet |

## Stage 4: check the setup
| Item | Today |
|---|---|
| One place per tool, and the content of skills, commands, agents, memory, plans and canon | done, [T-0076](tasks/T-0076_tool-rail/04_impl_report.md) |
| Project level `.claude/`, plugin components, MCP sign-in state | done except the sign-in state, [T-0076](tasks/T-0076_tool-rail/04_impl_report.md) |
| Rules: 72 plus drift checks in Claudoscope, among them settings, sessions, plugins, canon | 63 rules with a score, by category, rule or file, [T-0080](tasks/T-0080_health/04_impl_report.md); of the drift checks one: a safeguard that is gone (T-0085) |
| Secret scan: whole history and live alerts. Only the rule and the place are kept, never the secret | done, [T-0070](tasks/T-0070_secret-scan/04_impl_report.md), [T-0074](tasks/T-0074_key-notice/04_impl_report.md) |

## Stage 5: change the setup
| Item | Today |
|---|---|
| Hardening baseline: permission rules, hooks, trusted sources, drift checks, revert and uninstall | partly: seven groups of permission rules, each added and taken back with a click (T-0085); hooks and trusted sources are missing |
| Agent routing: agents for cheaper models, revert and uninstall | done in another way: the default model for subagents and the model of your own agents can be chosen and taken back, next to what they cost, [T-0086](tasks/T-0086_agent-models/04_impl_report.md); tracr brings no agents of its own |
| Switch canon on and off per project | missing |

## Any time
- Update inside the app, check can be switched off
- Share card of a session as an image, without text from the transcript: done, [T-0087](tasks/T-0087_share-card/04_impl_report.md)
- Choose light or dark in the settings: done, [T-0072](tasks/T-0072_appearance/04_impl_report.md)
- Single-colour menu bar icon: done as a choice, [T-0075](tasks/T-0075_tray-icon/04_impl_report.md)

## Only in tracr, and staying
Your own working time, timer, corrections and day review; bindings, targets and cost per issue; plan limits with a forecast; Codex; CSV export; the Intel build. Still open there: GitHub and Huly context, finalizing and deleting, Windows ([mvp.md](mvp.md)).
