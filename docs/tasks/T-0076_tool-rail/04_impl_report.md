# T-0076 One place per tool, with its text

Asked for by the product owner on 2026-12-27: tracr should be laid out like Claudoscope and its tools should work the same way. Own code, colours and icons.

- The rail has an entry per tool: what the agents do on top (Today, Projects, Sessions, Time, Limits, Plans), how they are set up below (Hooks, Commands, MCP, Skills, Agents, Plugins, Memory, Canon, Permissions, Check). It scrolls when the window is low. The area "Setup" with its sub-menu is gone; ⌘5 opens Check, and the command palette knows every tool.
- Every tool has three columns: rail, list with filter (and origin: yours, plugins, projects), and the chosen entry in full.
- Skills, commands, agents, memory files and plans show their text, formatted or as source, and open in the text editor or in Finder. A plugin's parts are links to their entries.
- Canon shows the records of each repository as cards, by kind, superseded ones on request.
- Project level is new: `.claude/skills`, `commands`, `agents`, `rules`, hooks in settings and `.mcp.json` of repositories tracr has seen in sessions under an approved repository folder. Worktrees Claude made are left out.
- Check holds the setup check, the key scan and the instructions per repository.

## Privacy
- `library.rs` lists names, titles and sizes. A text is read when you open the entry, shown, and not stored, exported or offered to the MCP server.
- Only files the listing names can be read; any other path is refused, also one with `..` in it.
- Hook command lines, environment values and MCP arguments are still never shown.
- This replaces two earlier limits: "no file body leaves the module" (T-0016) and "plan names are not shown" (TRACR-23). Both now hold for everything that is stored or exported, not for the window.

## Defaults and limits
- 512 KB per text. MCP servers you added yourself live in `~/.claude.json`, outside the approved folder, and stay unread.
- Not there yet: hook runs across all sessions, MCP sign-in state.

## Validation (2026-12-27)
- `tests/library.rs`: listing without text, reading listed files, refusing others, cutting long ones. 324 tests, clippy, fmt, type check, UI build: pass.
- Real data, read-only, counts only: listing in 5 ms, one text in about 20 ms.
- All pages in a browser without a window with invented data, German dark, English light, 1280 and 960 px.
- Not verified: the pages in the app itself, "Open in editor" and "Show in Finder".
