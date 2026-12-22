# T-0033 Review of the unreleased code since 0.12.0

Read: `bindings.rs`, `search.rs`, `setup.rs`, and the changes to `derive_human.rs`, `runtime.rs`, the store and the Claude provider.

## Fixed
- **Bindings cut unrelated work.** Every binding start or end cut the work of every session. The interval bounds are part of a review's fingerprint, so a reviewed day could show a difference although nothing about it had changed. Work is now cut only at bindings of its own session or repository.
- **Parts without a prompt lost their repository.** A part cut out between two prompts now uses the git context of the piece it came from.
- **False setup warning.** `CLAUDE.md` and `AGENTS.md` being the same file (a link) is no longer reported as unlinked instructions.

## Dependencies
- jiff 1.0: `to_zoned` is now `to_zoned_datetime`; no other call was affected.
- The cargo group update raises tauri to 2.13, which needs `@tauri-apps/api` 2.13 from the npm group update. With only one of them `tauri build` stops with a version mismatch. The pull request checks do not run `tauri build`, so they stay green. Merge both together.

## Validation
- 253 workspace tests, clippy with `-D warnings` and `cargo fmt --check` pass on the integration branch (before the npm update, which changes no Rust code).
- The two binding tests fail without the fix.
- `tauri build --debug --bundles app` passes with both updates.
- **Not verified:** a click-through of the running app; `cargo-deny` (not installed here, left to CI).
