# T-0085 Safeguards

- *Permissions › Safeguards*: seven groups of permission rules for `~/.claude/settings.json`. Three deny reading (`.env` files, SSH and GPG keys, sign-in data), four ask first (force push, discarding changes, deleting folders, `sudo`).
- Nothing is written without a click on that group. The settings are copied to `backups/` in tracr's data folder before every change.
- tracr notes in `safeguards.json` which rules it added and removes only those. A rule you wrote yourself stays, and is shown as set. A rule that is already denied is not added to *ask*.
- Settings that are no valid JSON, or not of the expected shape, are left alone.
- The check reports a rule that tracr added and that is gone from the file (`SEC-10`), if the file is in an approved folder. *Remove* on the safeguard ends that.
- `hardening.rs` in `tracr-app`, commands `safeguards` and `safeguard_set`.

## Changed on the way
Writing Claude Code's settings (used by the hook switch too) now follows a symbolic link instead of replacing it, and keeps the file's permissions.

## Limits
- The rules hold for Claude's own tools and for the commands they name. A script that opens a file, or a command written another way, gets past them. The page says so.
- User settings only, no project settings. No hooks, no list of trusted sources. A missing rule is reported when the check is opened, not by a notice.
- The patterns follow the documentation of 2026-12-27; they were not tried against a running Claude Code.
