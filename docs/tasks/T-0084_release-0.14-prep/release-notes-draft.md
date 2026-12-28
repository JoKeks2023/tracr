# tracr 0.14.0: release notes (draft)

Not approved yet. Range: `v0.13.0` to `main`. The text below goes above GitHub's generated list. Task numbers in square brackets are for review; remove them before publishing.

---

Pre-release. macOS (Apple Silicon and Intel).

## New

- **A place for every tool.** Hooks, commands, MCP servers, skills, agents, plugins, memory, plans, canon and permissions each have an entry in the rail: a list with a filter, and next to it the full text. Files open in your editor or in Finder. What a repository keeps in its own `.claude` folder is included. [T-0076]
- **Sessions with their content.** Sessions are listed by project with their titles, the chosen one next to the list: conversation with search, trace, changed files with diffs, context window, tools and cost. All of it is read when you open it and not stored. [T-0051 to T-0058, T-0077]
- **Analytics.** Tokens, cache, estimated cost, models, sessions and prompts over any period, for everything or one project. [T-0079]
- **Tools, hooks and permissions over all sessions.** How often, how it ended, how long it took, and who allowed or stopped it. [T-0067, T-0069, T-0073, T-0081, T-0083]
- **What the cost was for.** By effort, skill, MCP server and subagent type, for a session or a period. [T-0068, T-0071]
- **Check.** 63 rules instead of 17, with a score, by category, rule or file. [T-0080, T-0085]
- **Safeguards.** Seven groups of permission rules for Claude Code, added and taken back with a click: files with secrets, keys, force push, deleting folders and more. tracr changes your settings only when you click, and keeps a copy. [T-0085]
- **Keys in transcripts.** A search shows where a key ended up in a transcript, never the key. A notice for new ones can be switched on. [T-0070, T-0074]
- **Go to the terminal.** From a session's card, from a notice, or with a system-wide shortcut you choose. Terminal, iTerm2 and Ghostty. macOS asks once per terminal app. [T-0060, T-0061]
- **More on running sessions.** Time in state, last tool call, background jobs, activity of the last 24 hours, cost against your limit, and a mark for sessions without permission prompts. [T-0062, T-0064, T-0065]
- **Quieter notices.** Quiet hours, muted projects, sound. [T-0063]
- **Claude asks tracr.** A read-only MCP server for times, sessions, cost and limits. Off by default; what tracr answers becomes part of that conversation. [T-0066]
- **Appearance.** Light, dark or as the system; the menu bar icon in one colour. [T-0072, T-0075]

- **Models of subagents.** What each subagent type ran on and cost, the default model for all of them, and the model of your own agents, changed with a dropdown and taken back with a click. [T-0086]
- **Share a session as an image.** Its figures on a card, to save or copy. Project name and cost are in it only if you tick them. [T-0087]

## Changed

- *Setup* is gone as an area: its parts are the entries in the rail. The cost panels moved from *Limits* to *Analytics*.
- The chart colours of Sonnet and Haiku are swapped, so that neighbours can be told apart with red-green colour blindness. [T-0079]
- Several rules of the check follow today's documentation of Claude Code and report less that is not a mistake. [T-0080]

## Fixed

- The cost estimate counts Claude's web searches (#73). Sessions read before this update keep their estimate, marked as a floor ("≥"). [T-0050]
- Figures on session cards ran over the edge in narrow columns. [T-0060]
- A request that runs past midnight at the end of a period was in the analytics but not on the projects page. [T-0079]

## Before you update

- The first start rebuilds the derived data once, so it takes longer than usual. The format of the ledger has not changed.

## Known limits

- Going to a terminal tab was tried with Terminal only, not with iTerm2 and Ghostty. [T-0060]
- Codex does not state how a call ended, who allowed it, or its hook runs. These views cover Claude Code.
- MCP servers you added yourself are in `~/.claude.json`, outside the folder you approve, and are not shown.
- There is no installer package (.pkg). Use a .dmg or Homebrew.
