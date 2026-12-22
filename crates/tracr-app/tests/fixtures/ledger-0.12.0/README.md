# A data directory written by tracr 0.12.0

Used by `tests/upgrade_012.rs`. All of it is invented.

| File | Content |
|---|---|
| `ledger.sqlite.zst` | the ledger, schema v3 |
| `derived.sqlite.zst` | the derived store, schema v6 |
| `figures.json.zst` | what `Reader` of 0.12.0 returned for it: days, day views, sessions, analytics, projects, targets, CSV exports |

A throwaway program at the tag `v0.12.0` drove its `Collector` and `App` with a set clock over 2026-10-22 to 2026-10-26 (Europe/Berlin), then read the figures. The provider files and git repositories lay on a small disk image, so every path starts with `/Volumes/tracr-demo`. No value was edited afterwards.

Do not regenerate it with a later version: its worth is that 0.12.0 wrote it. For a later release add a folder of its own.

Look inside: `zstd -dc ledger.sqlite.zst > /tmp/l.sqlite && sqlite3 /tmp/l.sqlite .tables`.
