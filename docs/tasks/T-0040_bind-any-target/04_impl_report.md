# T-0040 Bind a session or its repository to any target

The session sheet could only accept a suggested issue key. It now binds the session, or its whole repository, to any project, category or label, and ends or changes a binding.

## What
- `SessionSheet.tsx`, "What this session is for": the open bindings of the session and of its repository with End; a choice of when ending or changing takes effect; a choice of what to bind; `TargetSelect` ("Other…" opens a text field) with Bind or Change. The suggestion rows are unchanged.
- `bindings.ts` (new): the rules the sheet needs, and `changeBinding`.
- `App.tsx`: opening a session in the timeline loads the targets; before, the list could be empty there.
- `Binding::overlaps`: a binding ended at its own start no longer counts as valid that day. It never applied to any time, but the day still listed its target.
- `README.md`: the paragraph on bindings.

## Decisions
- **Two open bindings with different targets are conflicting, never replaced**, also session against repository: both are the same precedence level, and the time counts for neither. The sheet says so before you bind (`bindClash`) and when it is the case (`bindConflict`). It does not forbid it.
- **Change = end, then bind, at the same instant.** No gap and no moment with both. The other order would conflict in between.
- **If the second step fails**, the sheet reads what is stored. If nothing took the place of the old binding, it binds the old target again from that instant and says that nothing changed. If that fails too, it says that the old one is ended and the new one is missing.
- **From now on (default) or from its start**, for End and Change. "Now" alone does nothing for a finished session. "From its start" moves earlier time too; the old binding stays on record with its end at its start.
- **A session binding starts** at the session's first activity, as the suggestion does, or where its last binding ended. Otherwise the two would conflict in the past.
- **A repository binding starts now** (the backend's default), so opening an old session does not move months of time. The sentence in the sheet says so.
- Repositories are not offered as targets: the backend refuses them.

## Limits
- A binding ended "from now on" cannot be moved afterwards. Time before that keeps its target; a correction still changes it.
- Bind on a suggestion takes the same way as the form: it changes the one binding there is, or starts where the last one ended. With several open bindings it is disabled until all but one are ended.
- A label used only in bindings is not offered under "Used before" (`Reader::targets` reads corrections only).

## Validation (2026-12-22)
- `cargo test --locked -p tracr-app --lib --test bindings --test search --test import_invariants`: 21, 14 (5 new), 1 and 7 passed. The "from its start" test fails without the `overlaps` change.
- `cargo clippy --locked -p tracr-app --all-targets -- -D warnings`, `cargo fmt --check`, `tsc --noEmit`, `vite build`: pass.
- `changeBinding` run in Node against a stand-in for the backend's rules, with each step refused or stored with an error: 8 cases as expected, never two open bindings. Not kept in the repository, which has no UI test setup.
- Demo app on invented data, driven by a script in its page (German, dark): bind to a free label, change from its start, bind the repository with the warning and the conflict note, end one, accept a suggestion on a bound session; nothing overflows.
- German texts now say "Zuordnung" throughout; "Bindung" and "gebunden" are gone.
- The same sheet in English with light styles, with a long label: it is cut with the full text in the tooltip, nothing overflows.
- **Not verified:** a real ledger, the error paths in the app.
