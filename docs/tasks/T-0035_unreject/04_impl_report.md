# T-0035 Take a rejected suggestion back

"Not this" on a suggested issue was final. Settings → Projects → Rejected suggestions now has a "Take back" button per row.

## What
- `BindingOp::Unreject { subject, target }` in `crates/tracr-app/src/bindings.rs`, user action `setting.bindings.unreject`. It goes through the same path as `end`: `api.bindingOp`, Tauri `binding_op`, `Collector::binding_op`, a new setting revision.
- `Rejection.taken_back_at`: the entry stays in the list with the time it was taken back. Only entries without it hold a suggestion back. Rejecting again adds a second entry.
- Taking back what is not rejected is an error, like ending an ended binding.
- UI: `BindingsPanel` lists only rejections that stand; both buttons share one handler. Texts in English and German; the note above the list mentions taking back.
- `docs/attribution.md` §6: one line on taking a rejection back.

## Why this way
- Same pattern as an ended binding (`valid_to`): marked, not removed. Setting revisions are append-only, so earlier states stay in the ledger too.
- No schema migration: the field is optional inside the setting's JSON. Rejections stored before read as standing, and a standing one is written exactly as before.
- Suggestions are computed when read and the config comes from the ledger, so a rebuild cannot change the result.

## Limit
- An older tracr ignores `taken_back_at`: it shows the rejection as standing, and any binding change made there drops the field.

## Validation (2026-12-22)
- `cargo test --locked -p tracr-app --test bindings`: 9 passed (2 new: take back, rebuild, reject again, counted time unchanged; other subjects' rejections untouched).
- `cargo test --locked -p tracr-app --lib bindings`: 5 passed (1 new: a rejection in the old stored form).
- `cargo fmt --check` and `tsc --noEmit`: pass.
- **Not verified:** the button in the running app, a real ledger, clippy, the desktop crate's build (only a comment changed there), the other test suites.
