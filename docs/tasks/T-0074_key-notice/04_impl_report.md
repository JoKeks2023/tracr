# T-0074 A notice when a key turns up

- *Settings › Notices*: "Tell me about new keys", off by default. Every 30 seconds tracr looks at what the approved, uncompressed transcripts of Claude Code and Codex gained and sends a notice for a key in a known format, with its kind and the session's folder, never the key.
- Same rules as the scan (T-0070). What was there when it was switched on is history and is left to the scan, and so are old records that a resume copies.
- Each key is told once until tracr quits. For that the found keys stay in memory, in the type that can be neither printed nor serialized. Nothing is stored.
- The notice keeps an identifier of its own: a later notice of the session does not replace it, and an answer does not take it back. A click leads to the session. Muted projects and quiet hours count here too.

## Limits
- A notice in quiet hours or for a muted project does not come later; the scan still finds the key.
- A new transcript is looked at once the collector has imported it.
- At most 64 MB per transcript and look; the next look goes on from there.

## Validation (2026-12-27)
- `tests/secrets.rs`: history, a half-written line, the same key again, a copied old record, a folder that is not approved any more. fmt, clippy, 321 tests, type check, UI build: pass.
- One look over all transcripts of a real Mac without growth: 5 ms, sizes only, no content read.
- Setting in a browser without a window, German and English.
- Not verified: the notice on the screen.
