# T-0047 No freeze while the first import runs

Reported 2026-12-22: tracr "crashed" when `~/.claude` was approved. The hang report of macOS shows a freeze, ended by force quit.

## Cause
Approving a folder restarts the collector. `stop_runtime` called `Runtime::stop` inside `if let Some(rt) = lock().take()`, which keeps the mutex locked. `stop` waited for the whole first import. The menu bar refresh on the main thread needs the same mutex (`collector_line`), so the window froze. `start_runtime` held the mutex during a migration in the same way.

## Changes
- The runtime mutex is only held to read or swap the value. Starts and stops are serialized by a mutex of their own that the main thread never takes.
- A stop ends a running import between two files, and a full rebuild between two sessions. The next start goes on from there. A stopped rebuild installs nothing, so the days shown before stay.
- The first start runs on its own thread, so a migration no longer holds up the window (GH #64). New collector state `starting`.
- Missing days: the window shows that the history is being read, with the file count. If the collector is stopped or reports an error, it shows that and a button, *Calculate now*, which starts the collector again if needed. The hint to run `tracr rebuild` is only in the CLI now.

## Validation (2026-12-22/23)
- `tests/runtime.rs`: a stopped import and rebuild go on at the next start; a stopped rebuild leaves finished days alone. The test found that a rebuild stopped before the first file would have installed an empty store.
- Desktop app, debug build, 1905 invented transcripts (246 MB): `~/.claude` approved during the import. Done after 0.3 s, slowest status answer in 33 s was 14 ms. After a restart the import finished with all 1905 sessions.
- Data held by another process: message and button shown; the button worked once the other process was gone.
- **Not verified:** one very large single transcript (the stop waits for the end of that file), a real migration in the app, English texts in the window.
