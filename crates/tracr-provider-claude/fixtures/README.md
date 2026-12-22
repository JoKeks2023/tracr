# Claude Code transcript fixtures

Structure-only fixtures reduced from real local Claude Code transcripts on 2026-09-29 (architecture §12.1). One directory per producer version: 2.1.231, 2.1.236, 2.1.267 and 2.1.281. Together they validate the manifest range `2.1.231..=2.1.281` (AD-19).

2.1.316, 2.1.335 and 2.1.355 were added on 2026-12-22 and validate `2.1.316..=2.1.355` (T-0041, see below).

| File | Contents |
|---|---|
| `main.jsonl` | Contiguous prefix (≤ 200 lines) of one real session transcript |
| `records.jsonl` | Up to 2 samples per structural signature (record type, content shape and leading tag, meta/origin markers, entrypoint, …) across all sessions of that version |
| `subagent.jsonl` | Prefix (≤ 60 lines) of one subagent or workflow-agent transcript |
| `expected.json` | Outcome counts from the reference classifier in `sanitize.py`, a Python re-implementation of the documented rule (a check that the Rust code implements the rule, not an independent oracle) |

`sanitize.py` produced these files. It remaps IDs consistently and replaces paths and branch names with fixture values. It keeps enum-like fields, model names, builtin tool names, token counts and timestamps. Every other string becomes a unique identifier-shaped sentinel `cx<n>zz`, preserving only a leading envelope tag from the adapter's allowlist. The sentinel passes the extractor's identifier validators on purpose, so a leak through a marker, link or tool-name channel would be caught. `tests/extract.rs` asserts that no retained fact contains a sentinel.

To regenerate the four older versions: `python3 sanitize.py ~/.claude/projects .` (reads local transcripts; review the diff before committing).

## 2.1.316, 2.1.335 and 2.1.355

These have the same files, except that 2.1.316 has no `subagent.jsonl` (no subagent transcript of that version was available). They are stricter than the older ones: only the structure is real, meaning record order, key names, JSON types, booleans, and enum and model values from a fixed list. Everything else is invented:

- IDs, times, token counts and other numbers are counters. Records of one message share one set of token counts, as in real transcripts.
- Tool names are `Bash` or `mcp__example__tool`.
- Objects tracr does not read, such as tool inputs and results, are reduced to one sentinel key.
- `main.jsonl` has at most 120 lines, `records.jsonl` has at most 2 samples per signature, and `compact_boundary` has one sample per set of metadata keys.

The one-off script that made them is not in the repo, and `sanitize.py` does not regenerate them. `expected.json` comes from the reference classifier in `sanitize.py`.
