# T-0086 Models of subagents

- *Agents › Models*: requests and estimated cost of the last 30 days by subagent type and model; the default for subagents (`CLAUDE_CODE_SUBAGENT_MODEL` in the user's settings); the model of each agent in `~/.claude/agents`.
- Both are changed with a dropdown. A copy of the file is made in `backups/` first. In an agent file only the `model` line changes, every other byte stays.
- tracr notes in `agent-models.json` what stood there before, so *Undo* brings it back. A model changed by hand since is no longer shown as tracr's.
- Refused: files that are not the user's own agents, names Claude Code does not know, heads without an end or with a model over several lines.
- `routing.rs` in `tracr-app`; `Breakdown.agent_model`; commands `agent_models`, `agent_model_set`.

## Defaults
- No advice which agent should run on which model: tracr sees the cost, not the quality.
- Claudoscope installs agents of its own for cheaper models. tracr installs none.

## Limits
- *Explore* and *Plan* do not follow the default. Claude can name another model when it starts a subagent.
- A default set in the shell instead of the settings is not seen.
- Agents of plugins and projects are not changed.
- Follows the documentation of 2026-12-27; not tried against a running Claude Code.
