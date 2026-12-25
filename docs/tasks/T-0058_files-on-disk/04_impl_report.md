# T-0058 Files that changed after the session

- The Files tab marks a file as *changed since* when it was written more than two seconds after the session's last edit, and as *gone* when it is not there any more.
- tracr looks at existence and time of change only, never at the content, and only below the approved repository folders. The tab says how many files it did not check.
- `files::on_disk`, command `session_files_on_disk`. It runs apart from the list, so a slow volume does not hold up the tab. Nothing is stored.

## Limits
- *Changed since* does not say by whom: you, a later session, a formatter and a git checkout look the same. A file written again with the same content is marked too.
- A volume that is not mounted shows its files as gone.
- Claude Code only, as the Files tab itself.

## Validation (2026-12-25)
- Test `files_written_after_the_session_are_marked_below_approved_folders_only`; fmt, clippy, 295 tests, type check, UI build: pass.
- Demo app with an unchanged, a changed, a missing and an unapproved file: German, dark and light.
- Not verified: a slow or missing network volume, real sessions, the English texts in the window.
