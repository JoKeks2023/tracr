# T-0060 Jump to the terminal tab of a session

- Cards of running sessions on *Today* have a *Go to terminal* button. In the menu bar window a session that needs you has the same as an icon. An ended session keeps *Copy resume command*.
- `terminal::Processes` reads one `ps` and finds a session's tty and the terminal app above its process. The button appears only if that app is Terminal, iTerm2 or Ghostty. One `ps` for all sessions replaces one per session.
- `fleet::show_terminal`, command `show_terminal`: looks the session up again and selects the tab with that tty through `osascript`. The tty is passed as an argument. Nothing is read from a terminal or typed into it.
- macOS asks once per terminal app whether tracr may control it. The app now has the text for that question (`Info.plist`) and `sign-release.sh` signs it with `packaging/macos/tracr.entitlements`. The script stops if the notarized app has lost the entitlement.
- If macOS refuses or the tab is gone, the window says so. The menu bar window then opens the session in tracr.
- Fixed on the same cards: figures ran over the right edge in narrow columns, and "waiting since 3 min ago" now reads "waiting for 3m".

## Limits
- No button in tmux, an editor's terminal or over ssh: there is no tab with the session's tty.
- Claude Code only: Codex has no registry of running sessions.
- Not in here: the jump from a notice and by a system-wide shortcut.

## Validation (2026-12-27)
- Tests in `terminal.rs` (which app, no app, a loop in the table, the answers of `osascript`) and in `tests/fleet.rs`; fmt, clippy, 298 tests, type check, UI build: pass.
- Six real sessions in Terminal: the tty of each was found, nothing was switched. The script for Terminal compiles.
- The page in a browser without a window, with invented sessions and the answers of the real reader: button, both error texts, menu bar icon; German dark and light, English.
- An ad-hoc signed copy carries the entitlement, and the new check in `sign-release.sh` tells it from an app without.
- One real jump in Terminal, through `fleet::show_terminal` started from a shell: the right tab came to the front in 0.3 s.
- Not verified: the jump out of the tracr app, a minimized window, the question macOS asks, a notarized build with the entitlement. iTerm2 and Ghostty are not installed here. Their scripts follow the documentation. Ghostty's `tty` is in the scripting definition of its main branch, and it is not known which release has it.
