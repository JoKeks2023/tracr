# T-0031 UI polish, second pass (TRACR-31, GH #8)

Stacked on T-0030.

- **Resolve list:** an open window takes two lines (time, duration and reason; then Work, Break and the target), so the columns line up and the target select is no longer clipped.
- **Bug fixed:** "Other…" in the resolve list sent an empty correction and ended in "nothing to record". It now shows a text field and a Set button.
- **Target dropdown:** one empty choice instead of two where the caller brings its own ("Work on…", "Leave as is").
- **Token table:** the actor and model wrap instead of being cut; column headings may wrap, so the cost column stays inside the sheet.
- **Interval sheet:** time attributed by a binding says so (the UI did not know the level `binding`).

## Validation
- `tsc` and `vite build` pass (scratch copy, dependencies from npm, not the pnpm lockfile).
- Resolve list and session sheet rendered in Chrome at 1280×820 with sample data (dark, German), including "Other…".
- **Not verified:** the running app (WKWebView, real backend), the light theme, recording an "Other…" target end to end.
