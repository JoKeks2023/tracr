# tracr 0.13.0: release notes

Approved on 2026-12-25. Range: `v0.12.0` (`50a3479`, 2026-11-05) to `v0.13.0` (`adb7d07`).

Earlier releases used GitHub's generated list only (0.9.0 had a short text above it). The text below goes above that list. The sources in square brackets are for review; remove them before publishing.

---

Pre-release. macOS (Apple Silicon and Intel).

## New

- **Session search.** The new *Sessions* area finds the sessions of a day, week or month by name, folder, branch, repository or ID. Dropdowns filter by provider, project, branch, model, tool, target, subagents and minimum estimated cost. [`0a46736`, `5498106`; T-0024, T-0030]
- **Issue suggestions from branch names.** If a session's branch contains an issue key (`tracr-12-checkout`), its sheet suggests `TRACR-12`. A suggestion counts for nothing until you choose *Bind*. *Not this* rejects it, and it is not suggested again for that session unless you take the rejection back under Settings → Projects. [`fb340b2`, `52d0501`, `8523bd8`, `afb2b78`; T-0023, T-0035]
- **Bindings.** Binding a session puts your work time in it on that issue, from the session's first activity on. It never changes how much time is counted, and your own corrections and manual entries win over it. Settings → Projects lists the bindings and rejected suggestions; *End* stops a binding from now on and keeps earlier time bound. [`fb340b2`, `5498106`, `f1c3802`; T-0023, T-0030, T-0033]
- **Setup → Repositories.** For repositories inside the folders you approved: size, date and `@path` references of `CLAUDE.md` and `AGENTS.md`, the number of canon records, and the names of the project's MCP servers. It warns about references to missing files and about instruction files that do not refer to each other. Plans appear as number, size and date only. [`e7ed37f`, `5498106`, `f1c3802`; T-0027, T-0030]
  - Works without an approved Claude folder. [`416f527`; T-0034]
- **Compactions are stated.** The cost note of a Claude Code session says how many context compactions the estimate leaves out, because their requests are not in the transcript. This is one reason the estimate is lower than Claude Code's own figure. [`7da9bee`, `9eeaf2c`; T-0025, T-0026]

## Changed

- **Agent time shows the time that really passed.** Parallel sessions and subagents count each minute once; the sum is shown next to it. [T-0039]
- **Prices for Claude Opus 5.6, Sonnet 5.6 and Fable 5.2.** Their usage had no cost estimate before. [T-0043]
- **Bind a session or its whole repository to any target**, from the session's sheet, and change or end a binding there. [T-0040]
- **Agent time and cost per target.** Projects has a second view, Targets: what the agents did and cost for an issue, project, category or repository in a day, week or month. [T-0045]
- **Finishing a day is faster:** 3 to 5 seconds instead of 11 to 17, measured on a copy of a 300 MB ledger (release build). [`1e36b86`; T-0020]
- **Fast mode is priced as fast mode.** Claude Code usage that states its speed gets the matching price instead of an assumed standard price. Usage that states the inference region `us` is shown as unpriced, because the catalog has no price for it. Applies to newly read records. [`547e9d3`]
- Finishing a day now reports "Day reviewed" or "Review updated" instead of an internal revision number. [`255930e`]
- The day choices in the export show the weekday and date without repeating the ISO date. [`255930e`]
- Timeline tooltips use the same words as the detail sheet ("inferred", "your timer", "confirmed by you"). [`416f527`; T-0034]

## Fixed

- A reviewed day mixed saved totals with live counts. It now shows the figures of its saved review, and "Divide the day" is labelled as the current state. [`75cb986`; T-0020]
- "Other…" in the list of unresolved time did nothing. It now opens a text field with a *Set* button. [`7c388b5`; T-0031]
- The list of unresolved time lines up, and its target choices are no longer cut off. [`7c388b5`; T-0031]
- Long model and agent names in a session's token table wrap, so the cost column stays visible. [`7c388b5`; T-0031]
- Sections shorter than half a minute show "<1m" instead of "0m". [`255930e`]
- The review sheet shows "unattributed", "conflicting" and "ambiguous" in the app's language. [`255930e`]
- German: timeline tooltips, device and recording states and the day's quality notices were in English. [`416f527`; T-0034]
- Light theme: notes, warning chips, input fields, timeline lanes and trace marks have enough contrast. [`746c80b`; T-0037]
- "Einstellungen" no longer touches the edges of the sidebar. [`416f527`; T-0034]

- Agent usage could be counted twice, or a session lose its prompts and usage, until the next full rebuild: when one request appeared in two sessions, or when a Codex thread started by another thread grew. [T-0036, T-0039]

- A backup that was interrupted during an update had the name of a finished one. [T-0042]
- The window froze when you approved a folder while tracr was still reading your history for the first time. [T-0047]
- The app no longer asks for a terminal command when days are missing: it shows how far it is, and a button if it needs you. [T-0047]
- Your history stays visible when no folder is approved any more. [T-0049]
- After an update, the window says that it is updating your data. It showed a technical error until that was done. [T-0046]

## Before you update

- The first start upgrades the ledger and rebuilds the derived data once, so it takes longer than usual. A backup of the ledger is written to `backups/` in the data folder first. [`1e36b86`, `7da9bee`; T-0020, T-0026]
- 0.12.0 could show wrong figures after an update (see *Fixed*). The rebuild corrects them, so a day you reviewed with such figures can show a difference. [T-0042]
- tracr 0.12.0 cannot open the ledger after the upgrade. To go back you need that backup. [`crates/tracr-store/src/migrate.rs`, `0004_derive_indexes.sql`]

## Known limits

- There is no installer package (.pkg) this time. Use a .dmg or Homebrew. [T-0059]
- The cost estimate leaves out Claude's web searches, which are billed per search. This is fixed for the next version (#73). [T-0050]
- An issue key is a plain label. It is not linked to GitHub or Huly. [T-0023]
- Projects groups agent tokens and cost by repository. Only its Targets view follows bindings. [T-0045]
- Session search looks at metadata only, because tracr does not store prompts or answers. Sessions without a price never match a cost filter. [T-0024]
- Compactions are counted only for Claude Code 2.1.231 to 2.1.281 and 2.1.316 to 2.1.355. Sessions from other versions show no compaction note, even if there were compactions. [T-0026, T-0041; `manifest.rs`]
- Reasons for recording gaps are still shown in English. [T-0034]
