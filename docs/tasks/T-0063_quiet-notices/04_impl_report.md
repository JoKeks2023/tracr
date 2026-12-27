# T-0063 Quiet hours, muted projects, sound

- *Settings › Notices* has a sound switch (off, as before), quiet hours (off; from and to in full hours, also across midnight) and the list of muted projects.
- A project, repository or folder is muted on its page under *Projects*. Its sessions then give no notice. Quota and cost notices stay.
- In the quiet hours no notice comes at all. Nothing is made up for later; the menu bar and *Today* still show what waits.
- `notices.rs` keeps the settings in `notices.json` beside the data. `notice::show` in the app is the one place that checks them. `projects::keys_of` gives the keys a session goes by.

## Limits
- A repository inside a project can be muted by either of the two. Muting the project covers all its repositories.
- A session that is not imported yet counts as not muted.
- The clock is the one of this Mac, not the reporting time zone.
- The sound is the standard sound of macOS, in the bundled app only.

## Validation (2026-12-27)
- Tests in `tests/notices.rs` (hours across midnight, keys of a session, a muted folder and the key the page shows); fmt, clippy, 304 tests, type check, UI build: pass.
- Settings and mute button in a browser without a window: German dark, English light.
- The bundled debug app, started hidden with sound on and a muted project, kept running while hook events came in.
- Not verified: a sound or a notice on the screen.
