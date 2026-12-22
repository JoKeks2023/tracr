# T-0044 Check stored versions against the current ranges

The ledger stores per record whether its producer version was validated when it was imported. The derived store used that result, so a range added later (T-0041) did nothing for sessions imported before.

- `derive.rs` now checks the stored producer version against the ranges of the running tracr version. The ledger is unchanged and still says what the import found.
- The ranges are part of the mark a derived store is built with. A tracr version with other ranges rebuilds the store once at its first update. No normalizer version bump, so event IDs stay the same.
- `Normalizer::manifest()` is new; both normalizers already held their manifest.
- Works in both directions: a version taken out of a range would count as unvalidated again.

Test: `records_imported_before_their_version_was_validated_are_checked_again` (`crates/tracr-app/tests/cost.rs`). It fails with the old rule.

Not verified: a real ledger.
