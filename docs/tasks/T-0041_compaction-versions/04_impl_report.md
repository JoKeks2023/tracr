# T-0041 Newer Claude Code versions in the validated range

The manifest validated 2.1.231 to 2.1.281, so the compaction note (T-0026) never appeared for a current Claude Code. It now also validates **2.1.316 to 2.1.355**.

## Evidence (2026-12-22, structure only)
A script read the local transcripts and printed counts, key names, JSON types and enum values, never content, paths or IDs.

Versions seen: 2.1.316, 2.1.325, 2.1.331 to 2.1.336, 2.1.339, 2.1.346, 2.1.348 and 2.1.353 to 2.1.355. `compact_boundary` records occur in 2.1.316, 2.1.325, 2.1.331, 2.1.333, 2.1.335, 2.1.336, 2.1.339, 2.1.354 and 2.1.355.

Nothing from 2.1.282 to 2.1.315 was available. That gap stays unvalidated, which is why there are two ranges and not one.

## Unchanged
- **Usage identity:** every non-synthetic assistant record has `requestId` and `message.id`. Messages written as several records repeat identical usage.
- **Links:** session and agent IDs match the stream they are in.
- **Compactions:** all have integer `preTokens` and `postTokens` (post < pre) and the trigger `auto` or `manual`. No assistant record falls inside a compaction's duration, so its request is still missing from the transcript.

## Differences
- **Nine new record types:** `api-request-route`, `artifact-autoreact-ledger`, `artifact-comment-monitor`, `call-started`, `custom-title`, `data-flow-incomplete`, `data-flow-records`, `derived-from`, `session-owner`. tracr quarantined them. None is a prompt, and every `call-started` ID is also a `tool_use` in the same transcript.
- **Compactions in subagent transcripts** (2.1.355). They count for the session, whose estimate includes its subagents.
- **`usage.inference_geo`** is now `global` (was `not_available`). The price catalog already has that value.
- **`usage` fields can be `null`** on `<synthetic>` records. They stay unknown, as before.
- **New fields** on known types (for example `rowSource`, `madeBy`, `precomputed`) are not read.

## Changed
- `manifest.rs`: the second range, and the nine types are ignored (same handling as in `bcea893`).
- Fixtures for 2.1.316, 2.1.335 and 2.1.355, all with `compact_boundary` records. Every value is invented; see the fixtures README. The reference classifier in `sanitize.py` knows the ignored types.
- Tests: range edges, token counts of compactions in every fixture version, the nine types, and the session's compaction count inside and outside the ranges.

**Side effect on human time:** quarantined records mark the time around them as degraded evidence. The nine types no longer do that, also for records already in the ledger, so gaps that were unknown can become counted time after the next update.

**No version bump:** the extractor and normalizer code is unchanged, and stored facts give the same normalized output. The older range keeps its label, and its fixtures and expected results are untouched.

## Checks
- `cargo test -p tracr-provider-claude`: 33 passed.
- `cargo test -p tracr-app` for `cost`, `derive`, `fleet`, `import`, `import_invariants`, `runtime`: 34 passed.
- The real extractor and normalizer over all local transcripts, counts only: nothing quarantined, every record validated except a few that precede the first version in their stream.

## Open
1. **Already imported records stay unvalidated.** The ledger stores the check result per record at import (`manifest_range`), and derivation reads that. Past compactions of 2.1.316 to 2.1.355 therefore still show no note. Fixing it means checking the stored producer version again during normalization, which needs a normalizer version bump and one full rebuild. Not done: it changes how AD-19 works.
2. `claude-opus-5-6` and `claude-sonnet-5-6` had no price rule. Fixed in [T-0043](../T-0043_prices-5.6/04_impl_report.md).
3. **A few interruption records lack `interruptedMessageId`** and count as prompts. The rule is the same as for older versions.

Not verified: the app's screen, a real ledger, other machines, and versions inside the range that were not seen.
