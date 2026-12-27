# T-0070 Find keys in the transcripts

- *Setup › Keys in transcripts*: a button searches all approved Claude Code and Codex transcripts, compressed ones too, for known kinds of keys. The list says which kind, folder, main conversation or subagent, date, number of records, and opens the session. It advises replacing the key, because deleting the transcript does not undo the exposure.
- Rules: Anthropic, OpenAI, GitHub, GitLab, AWS access key ID, Google, Slack, Stripe live, npm, PEM private key. Each checks prefix, alphabet, length and word borders; documented examples and placeholders are skipped.
- `secrets.rs` in `tracr-app`, no new dependency. One buffer of about 1 MiB per file, whatever the length of a line.
- The key never leaves the module: the type that holds it can only be compared, a finding has no field for it, its length, a hash or the text around it, and read errors are only counted.

## Defaults
- Never automatic. The result is shown and not stored; a new scan starts over. The window keeps the last result in memory until tracr quits, so the list is still there after opening a session.
- One finding per different key, session and main or subagent, with the time of the first record. It counts records, not places in the text, because one record often repeats the same text in two fields.
- AWS: long-lived IDs (`AKIA`) only, temporary ones expire by themselves. Private keys: only with key data after the header, because code names the header alone.
- No findings reads "No known format found", with the formats that were searched, not "safe".

## Limits
- No live alerts yet. Passwords, keys without a fixed prefix, encoded keys, and a key glued to a word or directly after a terminal colour code are not found.
- Whether a key is still valid is not checked.
- Covers what tracr has imported. Transcripts that are gone or not approved any more are counted and named. If a file fails while being read, it counts as not readable and its findings are dropped.
- Compressed transcripts are unpacked into a temporary file without a name, as everywhere in tracr; the system removes it when it is closed.
- Sessions of automatic reviews are hidden in the project list by default; "Open session" then only leads to that list.

## Validation (2026-12-27)
- `tests/secrets.rs` and a unit test, all with invented keys built at run time: every rule in six surroundings, examples and longer words, a key at every position around a buffer border, counts and places for Claude Code, Codex, compressed and subagents, a removed folder, a broken file. No six characters in a row of a key are in the result, serialized or printed. Four mistakes put in on purpose were each caught.
- fmt, clippy, 317 tests, type check, UI build: pass.
- Speed: 3.8 GB of invented plain transcripts in 2.7 s (1.4 GB/s, release build, files in the system's cache). Compressed files were not measured and are slower.
- Pane in a browser without a window with invented findings: German dark, English light and narrow, running, nothing found, opening a session and coming back.
- Not verified: the pane in the app itself, and real transcripts (deliberately not read), so also how many false alarms there are in practice.
