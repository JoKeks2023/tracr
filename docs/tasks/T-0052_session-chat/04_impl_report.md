# T-0052 Chat tab: the conversation of a session

[Roadmap](../../roadmap.md) stage 1, decided in [T-0015](../T-0015_ai-workbench/00_brief.md).

- A session has a tab **Chat**: your prompts, automatic input, answers, recorded thinking, tool calls with their results, compactions and API errors. Tools, thinking, summaries and automatic input are folded to one line.
- What counts as *your* prompt is decided by the same rule as your working time (the adapter's classification), so both views agree.
- Tokens and estimated cost stand once per request, on its first entry. Unpriced stays "unpriced", never zero.
- **Search** over the whole conversation of the chosen agent, tool input and results included, with next and previous match.
- **Subagents** have their own chat: chosen in a list, or opened from the call that started them.
- The Files tab has *Show in chat* for every edit.
- **Read on demand** from the transcripts below the approved folders, not stored; a test looks for the text in tracr's files. One page holds 200 entries. Long texts are cut and say by how much; *Show all* loads the rest.
- Works for Claude Code and Codex.
- Code: `crates/tracr-app/src/chat.rs`, `transcripts.rs` (now shared with the Files tab), command `session_chat`, `Chat.tsx`.

## Limits
- Text is shown as written: Markdown is not rendered, images are counted but not shown.
- Codex: no usage per answer, and failed calls are not marked. Codex's own subagent threads are separate sessions.
- Missing compared with Claudoscope: focus mode (only prompts and answers).
- Every page change reads the whole transcript again.

## Validation (2026-12-25)
- fmt, clippy, 286 tests, type check: pass. Tests: `crates/tracr-app/tests/chat.rs`.
- Demo app with invented sessions, German in dark and light, English in dark: pages, search across pages, *Show all*, subagent, jump from the Files tab.
- Invented transcript of 243 MB with 12,500 entries (debug build): open 1.4 s, search 0.3 s including the typing pause.
- **Not verified:** a Codex conversation in the window (only in a test), a real session.
