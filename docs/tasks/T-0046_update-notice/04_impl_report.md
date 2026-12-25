# T-0046 A notice while tracr updates its data

After an update with a new derived schema, the window showed "Nothing derived yet" and the raw error "derived store out of date … run `tracr rebuild`" until the rebuild was done (GH #64, T-0042 finding 3).

- The window now says that it is updating its data and that recorded data stays as it is. It goes away by itself after the rebuild.
- If the collector runs elsewhere, is stopped or reports an error, the old message stays, because then nothing here does the rebuild.
- Code: `apps/desktop/ui/src/App.tsx`, `i18n.ts`.

## Validation (2026-12-22)
- Demo app on invented data, German, dark: derived store marked as the older schema, window reloaded, notice shown; after a rebuild the days were back.
- **Not verified:** a real update from 0.12.0 in the app, English, the menu bar window during the rebuild.

## Still open in #64
- The migration and its backup run on the main thread, so the window waits for them at the first start.
- History is not reachable without approved folders.
