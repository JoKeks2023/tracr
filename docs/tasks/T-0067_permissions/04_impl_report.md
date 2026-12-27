# T-0067 Permissions of a session

- The *Tools* tab of a session shows who decided whether calls may run (you, the automatic check, a rule, Claude Code's own protection, a hook, the mode), with allowed and stopped calls, and lists every stopped call with its tool and what the automatic check saw in it.
- `outcomes.rs` reads it from `permissionDecision` and `toolDenialKind` in the same pass as the failed calls: on demand, never stored, no text.

## Limits
- Claude Code only, per session; no view over several sessions yet.
- Calls without a recorded decision are not counted. If a version records none, the section is left out.
- The words of the automatic check are shown as recorded, in English.

## Validation (2026-12-27)
- `tests/outcomes.rs`: all kinds that matter, a copied record counts once, a missing decision counts nowhere. fmt, clippy, 309 tests, type check, UI build: pass.
- One real session, counts only: about 1,200 decisions read in 0.45 s with a debug build.
- Tab in a browser without a window with invented figures: German dark, English light.
- Not verified: the tab in the app itself.
