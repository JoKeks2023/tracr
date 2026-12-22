# T-0043 Prices for Opus 5.6, Sonnet 5.6 and Fable 5.2

The catalog was of 2026-10-27 and had no rule for these models, so their usage was unpriced.

- `pricing/catalog.toml`, catalog 2026-12-22.1, from the official page read that day. USD per MTok (input / 5m write / 1h write / cache read / output):
  - `claude-fable-5-2`: 8 / 10 / 16 / 0.20 / 40, fast 16 / 20 / 32 / 0.40 / 80
  - `claude-opus-5-6`: 4 / 5 / 8 / 0.20 / 20, fast 8 / 10 / 16 / 0.40 / 40
  - `claude-sonnet-5-6`: 2 / 2.50 / 4 / 0.10 / 10
- The page states fast prices for input and output; the cache prices follow from its multipliers.
- All other Claude rules were compared with the page and are unchanged. The fast price of Opus 4.8 is no longer listed. It stays for older sessions, with its own source and the old date.
- OpenAI prices were not read again and keep their date.

Test: `current_models_are_priced` in `crates/tracr-app/tests/cost.rs`.
