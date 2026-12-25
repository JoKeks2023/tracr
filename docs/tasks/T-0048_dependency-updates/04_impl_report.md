# T-0048 Dependency updates of December 2026

Dependabot #67 to #70, tested together on macOS: libc 0.2.192, notify 9.0.1, rusqlite 0.44.0 (SQLite 3.55.0), Tauri CLI 2.13.1, TypeScript 7.1.2, Vite 8.4.5.

- clippy, all tests, type check, interface build and packaged app: pass. No code change needed.
- File watching in the running app (notify is a major update): a changed transcript and a new one in a new folder were both read after about 0.5 s.
- Update from 0.12.0 in the packaged app, built with these versions: ledger of 486 MB, 900 sessions, 270,000 records. Window after 0.5 s, backup and migration done after 2.3 s, days after 21 s. Record and session counts are the same, the backup is intact. One day compared in the CLI: only the new agent time line and the price catalog differ.
- `cargo-deny` is not installed here, so the license list was not run locally. CI does that.

## License
notify 9 needs `xxhash-rust`, licensed BSL-1.0 (Boost Software License, not the Business Source License). It is permissive, OSI approved and compatible with the AGPL. `deny.toml` asks for a decision before a new license is allowed.
