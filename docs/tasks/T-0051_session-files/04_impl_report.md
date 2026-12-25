# T-0051 Files tab: what a session changed

First larger item of the [roadmap](../../roadmap.md), decided in [T-0015](../T-0015_ai-workbench/00_brief.md).

- A session has a tab **Files**: every file it changed with the edit tools, its edits in order, each with its diff. Edits of subagents are included and marked, as are edits you changed before allowing them.
- *Copy patch*, *Show in Finder*, *Open in text editor*. The app opens a file only if this session changed it, and as text, because opening a script with its default app could run it.
- **Read on demand** from the transcripts below the approved folders, not stored. A test looks for the text in tracr's files. If a folder is not approved any more, the tab says that the transcripts cannot be read.
- Counts are complete. Shown are at most 2,000 lines per edit and 40,000 per session; what is left out is stated.
- Code: `crates/tracr-app/src/files.rs`, `ledger::sources_of_native_session`, commands `session_files` and `open_changed_file`, `SessionFiles.tsx`.

## Limits
- **Codex:** none of the local rollouts records a file change, so the tab says that Codex sessions do not record them.
- Changes by shell commands and in notebooks (`NotebookEdit`) are not listed.
- Not there yet, compared with Claudoscope: a mark for files that changed on disk after the session, and the jump into the chat (there is no chat view yet).
- The "copy patch" text lists the edits one after another. It is for reading; applying it in one go is not tested.

## Validation (2026-12-26)
- fmt, clippy, all tests, type check: pass. Tests: `crates/tracr-app/tests/files.rs`.
- Demo app with an invented session, German and dark: list, diffs, subagent, long path, a file that is gone.
- Invented transcript of 243 MB with 625 edits in 97 files: the tab is there after 0.4 s (debug build).
- **Not verified:** Finder and the text editor with an existing file, the clipboard, English, light theme.
