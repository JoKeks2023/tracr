# T-0050 Web searches in the cost estimate

Claude Code states billed web searches in `toolUseResult.searchCount`. tracr read `usage.server_tool_use.web_search_requests`, which stays 0, so the $0.01 per search was missing (GH #73).

- **Extractor (`claude-extract/5`):** keeps the count and whether the call failed. The query and the results are not kept.
- **Normalizer (`claude-normalize/3`):** adds the count to the request that made the search, so day, model, target and duplicate handling follow that request. A repeated result counts once, a failed call costs nothing. If Claude Code fills its own field one day, that figure wins.
- **Sessions imported earlier:** their count was not kept and cannot be read again (canon: "Stored facts are not re-extracted when a record already exists"). Their estimate is now a floor ("≥") with the reason "web searches read before tracr counted them".
- The first start after the update rebuilds the derived data once.

## Validation (2026-12-26)
- fmt, clippy, 279 tests, type check: pass. New test: `web_searches_are_priced_from_the_tool_result` (`crates/tracr-app/tests/cost.rs`).
- Structure-only check of local transcripts (2.1.325 to 2.1.355): every result with a count belongs to a `WebSearch` call with usage in the same file.
- **Not verified:** the reason text in the window.
