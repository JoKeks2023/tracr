# T-0083 Hook runs of all sessions

- *Hooks › Last 30 days* adds up the hook runs of all sessions: runs, failures, total and longest duration, by hook. It is the first entry of the list; the hooks as they are set up follow.
- `hookruns.rs` reads one session and a period with the same code. Transcripts are read four at a time; what a hook printed is dropped at once. Nothing is stored.
- A run counts once, also when two sessions hold a copy of its record.

## Defaults and limits
- 30 days, not adjustable. Runs before that do not count, also in a session that went on.
- A run is not linked to its entry in the settings: the transcripts name the program only by its command, which can differ from the settings.
- What T-0069 says about unrecorded runs applies here too.

## Validation (2026-12-27)
- `tests/hookruns.rs`: a period has the same runs as its session, the day before none, no command or output leaves the module.
- Real data, read-only, counts and times only: 30 days in 0.4 s in a release build. Without the time limit the period has 99.8 % of the runs its sessions have one by one; the rest are the copies.
- Page in a browser without a window with invented data, German dark at 1280 px.
- Not verified: the page in the app itself.
