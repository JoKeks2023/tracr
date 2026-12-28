# T-0080 Check of the setup

- *Check* shows a ring with the score and a word, three cards (errors, warnings, notes) that filter, and the rules in groups: by category, by rule or by file. Groups open and close, a rule lists its places on request, a field filters by rule, name or file. A finding about a session opens it.
- `health.rs` (one submodule per category) holds the check; `environment.rs` only reads. 62 rules, plus the four `setup.*` rules for repositories, which until now stood on their own page only. Before: 17.
- What a finding may carry is unchanged: names, paths, sizes, counts, permission rules. No secret, environment value, hook command line, MCP argument, URL beyond its host. Canon records are given by number, never by title.
- `Health.tsx` is self-contained; the page of the tools (T-0076) only calls it. Opening a text does not run the check.

## Score
100 minus 10 for each rule with an error and 3 for each rule with a warning; a rule counts once, however many places it hits, and notes do not count. The view says so under the ring. Words: excellent from 90, good from 75, fair from 50, else poor.

## Rules
E error, W warning, N note. Pages are those of code.claude.com/docs/en, read on 2026-12-27. "own" marks a limit or a judgement of tracr.

| Rule | | Finds | Basis |
|---|---|---|---|
| SEC-01 | E | default mode `bypassPermissions` in settings.json | permission-modes |
| SEC-02 | E | `Bash` or `Bash(*)` allowed | permissions |
| SEC-03 | W | Bash rule with `*` before the subcommand or after an interpreter or runner | permissions |
| SEC-04 | W | no `Read` deny rule that covers `.env` | permissions |
| SEC-05 | W | sandbox on, with a setting that opens it | settings-reference |
| SEC-06 | W | `enableAllProjectMcpServers` | mcp |
| SEC-07 | W | plain http to another machine (plugin MCP server, http hook) | own |
| SEC-08 | W | literal value under `*_TOKEN`, `*_SECRET`, `*_PASSWORD`, `*_API_KEY` and similar in `env` | own |
| SEC-09 | W | own agent with `permissionMode: bypassPermissions` | sub-agents |
| SES-01 | W | estimated cost above the limit of the cost alerts, else 25 | costs, own |
| SES-02 | W | 5 or more compactions | own |
| SES-03 | N | pause over 60 minutes, then 100,000 or more tokens written to the cache again | prompt-caching, own |
| SES-04 | N | a request with more than 400,000 tokens of context | own |
| SKL-01 | W | skill without a description | skills |
| SKL-02 | N | skill name differs from its folder | skills |
| SKL-03 | W | description and `when_to_use` over 1,536 characters (or your own limit) | skills |
| SKL-04 | N | skill name used more than once | skills |
| SKL-05 | W | header block not on the first line or not closed (skill, command, agent) | skills |
| SKL-06 | W/N | name with refused characters / not lower case with hyphens | skills |
| SKL-07 | N | own skill: description under 40 characters or without a "when" | skills, own |
| SKL-08 | N | own skill over 500 lines | skills |
| SKL-09 | W | own skill links to a missing file | own |
| SKL-10 | W/N | list of skills over its room with a 1M / 200K window | skills |
| CMD-01 | W | command over 20 KB | own |
| AGT-01 | E | agent without name or description | sub-agents |
| HOOK-01 | W | program not found | own |
| HOOK-02 | W | same hook more than once | hooks |
| HOOK-03 | W | unknown event | hooks |
| HOOK-04 | N | matcher on an event without matchers | hooks |
| HOOK-05 | W | matcher that can never match | hooks |
| HOOK-06 | W | timeout over 3,600 seconds | hooks, own |
| HOOK-07 | W | `disableAllHooks` while hooks exist | hooks |
| HOOK-08 | W | program not executable | own |
| CFG-01 | E | settings file is not valid JSON | settings |
| CFG-02 | W | rule allowed and also asked or denied | permissions |
| CFG-03 | N | more than 3 settings backups | own |
| CFG-04 | W | permission rule that is skipped | permissions |
| CFG-05 | W | path rule on Write, NotebookEdit, MultiEdit, Glob or Grep | permissions |
| CFG-06 | W | tool name one letter or its capitals off | permissions |
| CFG-07 | W | full path with one `/` | permissions |
| CFG-08 | N | deprecated or removed key | settings-reference |
| CFG-09 | W | `mcpServers` in settings | mcp |
| CFG-10 | W | invalid value (4 keys) | settings-reference |
| CFG-11 | N | setup over about 10,000 tokens per session (estimate) | own |
| PLG-01 | E | enabled, not installed | plugins-reference |
| PLG-02 | E | folder missing | plugins-reference |
| PLG-03 | N | installed, switched off | own |
| PLG-04 | E | needs a plugin that is missing or off | plugin-dependencies |
| PLG-05 | N | plugins that need each other | follows from PLG-04 |
| PLG-06 | N | enabled plugin without components | components |
| PLG-07 | E | manifest invalid or without a name | manifest-reference |
| MCP-01 | N | same server from several plugins | mcp |
| MEM-01 | W | instruction file over 40,000 characters | memory |
| MEM-02 | W | auto-memory index over 200 lines or 25 KB | memory |
| INS-01 | N | CLAUDE.md over 200 lines | memory |
| INS-02 | W | `@` import of a missing file | memory |
| INS-03 | W | `paths` pattern with an open `[` | memory |
| INS-04 | W | rule tied to files by a field Claude Code does not read | memory |
| CAN-01 | W | canon without `.claude/rules/canon.md` | canon protocol |
| CAN-02 | W | canon ignored by git | canon protocol |
| CAN-03 | W | record without a complete line of facts | canon protocol |
| CAN-04 | W | superseded by a title that does not exist | canon protocol |
| setup.no_instructions | N | neither CLAUDE.md nor AGENTS.md | memory |
| setup.single_instruction_file | N | only CLAUDE.md | own |
| setup.instructions_unlinked | W | both files, neither names the other | own |
| setup.reference_missing | W | import of a missing file | memory |

## Existing rules that were not true
The ids stay; text, severity or limit follow today's documentation.
- SKL-01 was an error ("never chosen"). Claude Code takes the first line of text: now a warning.
- SKL-03 had a limit of 1,024 characters and left out `when_to_use`.
- SKL-04 was a warning. Skills of plugins have a prefix, so none is hidden: now a note.
- HOOK-02 also hit two plugins with the same text but different programs.
- MCP-01 went by name. Claude Code goes by what the server connects to: now a note on that.
- AGT-01 hit README files next to agents and plugin agents without a name, which both are fine.
- MEM-02 left out the limit of 25 KB.
- `setup.single_instruction_file` also hit a lone AGENTS.md, which Claude Code reads. `setup.reference_missing` took `@scope/package` for a file. Both show on *Repositories* too.

## Left out
- Not confirmed by the documentation: precedence of sandbox paths that are both allowed and denied, model names of agents, what happens to a header with broken YAML, `once` and `if` in settings hooks.
- True, but not a mistake one can tell from the files: a guard hook without `onFailure`, unused skills, `skipDangerousModePermissionPrompt` (Claude Code writes it itself), managed settings.
- Not read, by the rules of this page: `~/.claude.json`, URLs and arguments in a repository's `.mcp.json`, transcripts. Keys in transcripts have their own page (T-0070).

## Defaults and limits
- Sessions: last 30 days, one finding each (the first that applies, in the order SES-01 to SES-04), ten in all, from the derived store. Subagent threads and automated sessions do not count. Requests without a known price are not in the amount.
- Repositories: those seen under an approved repository folder.
- Lists of events, tools and old keys are fixed in the code and need a look when Claude Code changes.
- PLG-06 needs the marketplace's list; without it, nothing is said.

## Validation (2026-12-27)
- `tests/health.rs`: for each rule one setup with the mistake and one close to it without; no secret in a finding; sessions through import and derived store. 300 skills in 0.13 s in a debug build (limit in the test: 1 s).
- fmt, clippy, 340 tests, type check, UI build: pass.
- One read-only run on a real Claude folder, rule ids and counts only: 9 rules, 22 places, no error, no rule in bulk. Repositories and sessions were not part of it.
- Page in a browser without a window with invented findings, German dark and English light, 1280 and 960 px.
- Not verified: the page in the app itself, and opening a session there with real data.
