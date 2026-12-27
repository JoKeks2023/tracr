# T-0072 Light or dark

- *Settings › Appearance*: like the system (default), light or dark. Kept with the other display settings, so an unknown value from a newer version means the system's.
- tracr sets the appearance of the whole app instead of a class in the page. The pages follow it through `prefers-color-scheme` as before; title bar, menus and the popover are meant to follow too. No new styles.
- *About* no longer says that nothing leaves the Mac, but that tracr sends nothing: with "Claude asks tracr" on, Claude Code passes tracr's answers on.

## Validation (2026-12-27)
- `tests/quota.rs`: round trip, unknown value. fmt, clippy, 320 tests, type check, UI build: pass.
- Setting in a browser without a window, German and English. The demo app started hidden with light and with dark, ran and wrote no errors.
- Not verified: the change of colours in the app itself, in the window as well as in the popover.
