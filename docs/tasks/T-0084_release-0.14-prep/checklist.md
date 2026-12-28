# Checklist: release 0.14.0

**Prepared, not approved.** Publishing and the upload to Apple each need a yes from Joris. Steps follow [docs/release.md](../../release.md) and the [checklist of 0.13.0](../T-0038_release-0.13-prep/checklist.md), section 3.

## Before
- [x] Version 0.14.0 in all files, `Cargo.lock` included.
- [x] Release notes, README, privacy text of the website (English and German).
- [ ] The branches T-0076 to T-0084 are pushed, reviewed by CI and merged.
- [ ] One `release-build` run with the current dependencies (new since 0.13.0: `tauri-plugin-global-shortcut`, `objc2-user-notifications`).
- [ ] The app tried by a person, see below.
- [ ] Joris approves the release.

## Release
- [ ] Tag `v0.14.0` on `main`; `release-build` is green.
- [ ] `packaging/macos/sign-release.sh 0.14.0` (opens Finder windows; signs with the Xcode account; the upload needs a yes). It stops if the entitlement for the terminal jump is missing.
- [ ] Personal data check of the binaries: 0 hits.
- [ ] GitHub release with the notes, then the files listed in section 3 of the old checklist, Homebrew, website.
- [ ] README: "New since 0.13.0, not in a release yet" becomes "New in 0.14.0".

## Needs a person
- [ ] A notice on screen, its sound, a click on it, the shortcut, the notice about a key.
- [ ] The menu bar icon in one colour, light and dark menu bar.
- [ ] The new pages in the app: "Open in editor", "Show in Finder", the date fields of *Analytics*.
- [ ] The update from 0.13.0 with a real ledger (web searches: the rebuild).
- [ ] iTerm2 and Ghostty.
