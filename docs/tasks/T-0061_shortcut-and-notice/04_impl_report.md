# T-0061 To the waiting session from a notice and by a shortcut

- A click on a notice about a session brings its terminal tab to the front. If that fails, tracr opens with the session, and says so when macOS refused. A click on any other notice opens tracr.
- *Settings › Notices* has a system-wide shortcut: none (default), ⌃⌥J, ⌃⌥T or ⌃⌥⌘J. It goes to the session that waits: questions first, the longest wait first, then finished sessions, the latest first. Pressed again within 20 seconds it goes to the next one. If nobody waits, tracr opens.
- `fleet::waiting` decides the order, from the hooks, or from Claude's registry when the hooks are off. Only sessions with a terminal tab count.
- `notice.rs` shows notices through macOS' `UserNotifications` in the bundled app. The Tauri plugin can report clicks too, but keeps a thread and a poll twice a second for every notice left in the notification centre. Elsewhere, and unbundled, the plugin still shows them, without clicks.
- A session has one notice, replaced by its next. It is taken back when you answer or the session ends.
- New dependency: `tauri-plugin-global-shortcut` (Apache-2.0 or MIT). It is used from Rust only, the window has no permission for it. The `objc2` crates were in the lock file already.

## Changed on the way
- macOS is asked for permission to notify if any kind of notice is on. Before, only the quota notices counted.
- Notices now also appear while a tracr window is in front.

## Limits
- Claude Code only, and only in Terminal, iTerm2 and Ghostty (see [T-0060](../T-0060_jump-to-terminal/04_impl_report.md)).
- macOS does not say when another app uses the same shortcut.

## Validation (2026-12-27)
- Tests for the order of waiting sessions and for the setting (off by default, an unknown value keeps the other settings); fmt, clippy, 300 tests, type check, UI build: pass.
- The setting in a browser without a window: German dark; in English with a refused shortcut the choice stays *None* and the error is shown.
- A bundled debug app, started hidden on invented data: it registered ⌃⌥⌘J without an error and kept running while three hook events came in (notice shown, replaced, taken back in code; macOS had no permission to display them).
- Not verified: a notice on the screen and a click on it, the shortcut pressed on a keyboard, the question for permission, Windows.
