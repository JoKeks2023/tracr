# T-0055 Focus mode in the chat

- *Only prompts and answers* hides tools, thinking and automatic input. Summaries, compactions and API errors stay.
- Pages, positions and search count only what is shown, so a page is always full.
- The usage of a request stands on its first shown entry; a request that only called tools shows none here.
- Opening a call from the Files tab or the trace shows the full chat.

## Validation (2026-12-25)
- Test `focus_leaves_only_what_was_said`; fmt, clippy, 293 tests, type check: pass.
- Demo app with an invented session, German, dark.
