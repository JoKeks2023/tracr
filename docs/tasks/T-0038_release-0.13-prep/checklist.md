# Checklist: release 0.13.0

**Not approved.** Nothing here has been run. Steps follow [docs/release.md](../../release.md). Line numbers are those of this branch (based on `9800a52`).

**Starting point:** 0.12.0 is tag `v0.12.0` = `50a3479` (merge of #43, 2026-11-05), confirmed by the remote tag and `gh release view v0.12.0`.

## 0. Before the version change

- [ ] Joris approves the release and its scope.
- [ ] `t-0034-followups` is merged, or the lines marked "pending" are removed from the [release notes](release-notes-draft.md) and the README and `docs/project-and-agent-setup.md` no longer say that Setup → Repositories works without the Claude folder.
- [ ] CI on `main` is green (on 2026-12-22 `ci` was queued and `codeql` running for `95b1066`).
- [ ] One `release-build` run with the current dependencies. The last run was on 2026-11-12 (#45). Since then tauri went to 2.13, and pull requests run this workflow only if they change it or `packaging/macos/`. It can be started by hand (`workflow_dispatch`).
- [ ] Decide on `site/.wrangler/cache/wrangler-account.json`: it is tracked and contains the Cloudflare account ID. Removing it does not remove it from the public history.
- [ ] The checks by a person below.

## 1. Version numbers

Change `0.12.0` to `0.13.0`:

| File | Lines |
|---|---|
| `Cargo.toml` | 18 |
| `apps/cli/Cargo.toml` | 15, 16 |
| `apps/desktop/src-tauri/Cargo.toml` | 18 |
| `crates/tracr-app/Cargo.toml` | 18–24 |
| `crates/tracr-git/Cargo.toml` | 10 |
| `crates/tracr-ingest/Cargo.toml` | 15–17 |
| `crates/tracr-platform/Cargo.toml` | 10 |
| `crates/tracr-provider-claude/Cargo.toml` | 12 |
| `crates/tracr-provider-codex/Cargo.toml` | 11 |
| `crates/tracr-store/Cargo.toml` | 13 |
| `apps/desktop/package.json` | 5 |
| `apps/desktop/src-tauri/tauri.conf.json` | 4 |
| `apps/desktop/src-tauri/pkg/distribution.xml` | 19 |
| `Cargo.lock` | the 11 `tracr-*` packages, by `cargo update --workspace --offline` (4041, 4066, 4079, 4090, 4104, 4111, 4128, 4137, 4147, 4156, 4167) |

`packaging/macos/sign-release.sh:7,8,18` name 0.12.0 only as an example.

- [ ] `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && pnpm --dir apps/desktop typecheck`
- [ ] Personal data check on the tracked files: `.github/scripts/check-personal-data.sh` plus a search for names, IDs and private project names.
- [ ] Commit, merge to `main`.

## 2. Build, sign, publish

- [ ] `git tag -a v0.13.0 -m "tracr 0.13.0" && git push origin v0.13.0` (starts `release-build`)
- [ ] `gh run watch …`, then `packaging/macos/sign-release.sh 0.13.0`
- [ ] Read its output: "Notarized Developer ID" for every file, version 0.13.0, personal-data counts 0.
- [ ] Open one DMG in Finder and start the app from it.
- [ ] `gh release create v0.13.0 dist/tracr-0.13.0* --prerelease --generate-notes --title "tracr 0.13.0"`, with the release notes above the generated list. Name the files by version: `dist/*.dmg` from release.md also matches files left over from an earlier release.

## 3. After the upload

Values come from the output of `sign-release.sh`.

| File | Lines | What |
|---|---|---|
| `packaging/macports/sysutils/tracr/Portfile` | 6; 27–29 | version; rmd160, sha256, size |
| `site/public/_redirects` | 1–5 | version in the five URLs |
| `site/public/en/download/index.html`, `site/public/de/download/index.html` | 48, 110, 113 | version |
| the same two files | 64–68 | file names, sizes, SHA-256 |
| the same two files | 99, 100 | file name in the check commands |
| `site/public/en/index.html`, `site/public/de/index.html` | 53, 202 | version label, release link |
| `README.md` | 109 | version and release link |
| `README.md` | 128–131 | download sizes |
| `README.md` | 177 | remove "New since 0.12.0, not in a release yet" |

- [ ] Homebrew (`JoKeks2023/homebrew-tracr`): `Casks/tracr.rb` version and checksum; `Formula/tracr-cli.rb` version, checksum **and URL**. The formula's URL is fixed to `v0.10.1/tracr-0.10.0-…` and answers 404 (checked 2026-12-22), so `brew install tracr-cli` is broken today. This can be fixed before 0.13.
- [ ] Website: `npx wrangler deploy` in `site/`, then check the five download links.
- [ ] Optional: the site's status rows S3 and S4 are out of date in the same way the README's were. `docs/images/tracr-day.png` (2026-10-25) shows the interface from before 0.10.
- [ ] `brew update && brew upgrade --cask tracr`, `tracr --version`, `spctl --assess --type execute -v /Applications/tracr.app`

## Needs a person

- [ ] **Signing and notarization:** both Developer ID certificates in the login keychain, the `tracr-notary` profile, and permission for the terminal to control Finder.
- [ ] **Accounts:** pushing the Homebrew tap, Cloudflare login for the website.
- [ ] **A real ledger:** first on a copy, then live. Migration v3 → v4 with its backup, the one-time rebuild, and opening it with the SQLite of rusqlite 0.43 (pending) are not verified on real data. 0.12.0 cannot open the ledger afterwards, so keep the backup.
- [ ] **Menu bar:** icon, popover, right-click menu.
- [ ] **Native dialogs:** the save panel behind "Export…", the folder panel for approving a folder.
- [ ] **Real mouse and keyboard, light theme, English interface.** The click-through on 2026-12-22 was driven by a script, in German and dark ([report](../T-0031_ui-polish-2/05_validation_report.md)).
- [ ] **Compactions with a current Claude Code:** 2.1.316 to 2.1.355 are covered since [T-0041](../T-0041_compaction-versions/04_impl_report.md), for newly imported records. Decide whether records imported earlier should be re-checked too (needs a normalizer version bump and one rebuild).
- [ ] **Intel:** the Intel build has never run on an Intel Mac.
