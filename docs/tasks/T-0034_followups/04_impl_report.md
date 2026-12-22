# T-0034 Follow-ups from the app test

Branched from the integration branch (PR #62), so it is reviewed after that one.

- **rusqlite 0.43** (#50): merged; only rusqlite and its SQLite packages change in `Cargo.lock`.
- **CI:** the UI job compares major.minor of the `tauri` crate and `@tauri-apps/api`. `tauri build` refuses to run when they differ, and no check on a pull request ran it.
- **Environment → Repositories** no longer needs the Claude folder to be approved. The other panes still ask for it, now inside the page instead of replacing it.
- **Setup findings:** when `AGENTS.md` is a link to `CLAUDE.md`, a missing reference is reported once, not once per name.
- **German:** timeline tooltips, actor labels, coverage and device states and the day's quality notices were English only. Two screen-reader labels in Settings too.
- **Wording:** an interval's tooltip in the timeline uses the same words as its sheet ("inferred", "your timer", "confirmed by you") instead of always "counted (inferred, provisional)". The attribution level is no longer in the tooltip; the sheet has it.
- **Layout:** the rail is 84 px wide (was 72), so "Einstellungen" no longer touches its edges; the session search field has the height of the dropdowns and fits its placeholder.
- Singular for one plan and one warning; the empty text in Sessions is centred.

## Still English
- Reasons for coverage and stream gaps come from the collector as codes and are shown with spaces instead of underscores.

## Validation (2026-12-22)
- `cargo fmt --check`, clippy with `-D warnings`, 253 workspace tests, `tsc`: pass. The new assertion for linked instruction files fails without the fix.
- Real app on invented demo data (debug build, German, dark), driven by a script in its page: Environment with and without the approved folder, one warning for the linked pair, German tooltips and quality notices, rail and search row at 1280×820.
- **Not verified:** the centred empty text (changed after that run, typecheck only), the light theme, the CI step on GitHub (its command was run locally and passes), an existing real ledger opened with the newer SQLite.
