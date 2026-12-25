# T-0049 History without approved folders

Whoever removed all approved folders saw only the approval screen, although the history was still there (GH #64).

- The history stays visible. A banner says that nothing new is recorded and leads to the folder settings.
- The app brings such a ledger up to date after an update of tracr, although no collector runs.
- The approval screen is shown only when there are no days yet.
- Code: `keep_history_readable` in `apps/desktop/src-tauri/src/main.rs`, `loadDays` and the banner in `App.tsx`.

## Validation (2026-12-25)
- Ledger written by 0.12.0 with invented data, folder removed with 0.12.0, opened in the desktop app: migrated and rebuilt, days, projects and banner shown, nothing cut off. The button opens the settings.
- Empty data directory: approval screen as before.
- English: banner, projects and the button checked, nothing cut off.
- **Not verified:** light theme.
