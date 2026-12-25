# T-0057 What a session is about

- The session page shows the title (your own name for the session wins over Claude Code's), the worktree and the pull requests. A click opens the pull request on github.com.
- The trace lists the subagents: when each was started, by whom, its task and run time, with a jump to the call and to its chat. The chat's list of conversations uses the task names.
- `crates/tracr-app/src/about.rs`, commands `session_about` and `open_pull_request`. Read on demand from the approved folders, never stored: titles and task names are content.
- The address of a pull request is built from the checked repository name and the number. The address in the transcript is not used, and only pull requests of this session can be opened.

## Limits
- Claude Code only. Codex sessions show nothing here.
- Forks are not shown: the 250 newest local transcripts contain no fork record to build on.
- The page shows the eight newest pull requests and the number of the others.

## Validation (2026-12-25)
- Test `a_session_says_what_it_is_about_and_nothing_of_it_is_stored`; fmt, clippy, 294 tests, type check: pass.
- Demo app with an invented session: German, dark and light. Both jumps from the trace land on the right entry.
- An invented 243 MB session is read in 1.6 s in a debug build; the page does not wait for it.
- Not verified: opening a pull request in the browser, real sessions in the window, a subagent started by a subagent, the English texts.
