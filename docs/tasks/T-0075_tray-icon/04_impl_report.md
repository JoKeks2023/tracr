# T-0075 A menu bar icon in one colour

- *Settings › Appearance › Menu bar icon*: in colour (default, as before) or single colour. The single-colour one is a template image, so macOS picks black or white to suit the menu bar.
- It shows the four bars of the app icon without its dark square, drawn at run time in `mark.rs`: no further image file to keep in step.

## Validation (2026-12-27)
- `mark.rs`: size, edges, the two bars of the middle row and their opacity; looked at the drawn shape as text. fmt, clippy, 322 tests, type check, UI build: pass.
- Setting in a browser without a window, German and English.
- Not verified: the icon in the menu bar itself, in both choices.
