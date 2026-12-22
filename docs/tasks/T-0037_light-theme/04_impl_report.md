# T-0037 Light theme: contrast check and repair

WCAG contrast of the text, control and graphic pairs in `styles.css`, `v2/theme.css` and `v2/popover.css`, computed from the CSS for both themes. Targets: 4.5:1 for text, 3:1 for controls and meaningful graphics. Only CSS changed; no pair changed in dark.

## Light theme, before and after
| Pair | Target | Before | After |
|---|---|---|---|
| Note text (`--dim`) on rail / hover / selected row | 4.5 | 4.49 / 4.33 / 4.21 | 4.84 / 4.67 / 4.53 |
| Warning chip in Environment | 4.5 | 4.23 | 5.11 |
| Hot chip on panel / page / hover | 4.5 | 4.00 / 3.73 / 3.38 | 5.41 / 5.02 / 4.53 |
| Pace badge hot / room | 4.5 | 3.77 / 3.93 | 5.02 / 5.58 |
| Placeholder in search fields (before: WebKit default, assumed `#a9a9a9`) | 4.5 | 2.08 | 4.98 |
| Field border on panel / page / rail | 3 | 1.50 / 1.38 / 1.29 | 3.88 / 3.59 / 3.34 |
| Fields in sheets, edge | 3 | 1.21 | 3.88 |
| Dropdown arrow in sheets | 3 | 2.97 | 4.35 |
| Focus ring of a timeline interval | 3 | 2.85 | 4.61 |
| Prompt mark on page / selected session | 3 | 2.85 / 2.56 | 4.61 / 4.14 |
| Collapsed subagent bars on page / selected session | 3 | 1.95 / 1.86 | 3.30 / 3.10 |
| Unknown time, stripes / in the reviewed lane | 3 | 2.01 / 1.86 | 3.59 / 3.07 |
| Break, outline | 3 | 2.01 | 3.59 |
| Corrected mark on counted time | 3 | 2.92 | 3.34 |
| Device idle / locked / unknown | 3 | 1.38 / 1.38 / 1.27 | 3.59 |
| Coverage collecting / missing / stream gap | 3 | 1.83 / 2.33 / 1.95 | 3.11 / 4.62 / 3.24 |
| Trace: agent / MCP tool marks | 3 | 1.84 / 1.80 | 5.70 / 6.09 |
| Trace: run block (now with an edge) | 3 | 1.61 | 4.99 |
| Pace tick on the filled part (now with a light edge), lowest | 3 | 1.77 | 4.99 |
| Bar of untracked time against its track | 3 | 1.71 | 3.05 |
| Menu bar popover: warning / limit text, hover | 4.5 | 3.85 / 3.59 | 5.00 / 5.09 |
| Menu bar popover: notes, hover | 4.5 | 4.31 | 4.90 |
| Menu bar popover: ring against its track | 3 | 2.79 | 3.05 |
| Menu bar popover: shortcut in the menu | 4.5 | 4.11 | 6.64 |

Already met the target: body and muted text, primary button (4.99), banner (13.32, now 12.48), selected navigation text (14.50), general focus ring (4.14 to 4.99), day strip (3.99 to 4.18, now to 4.92), cost chart (4.24 and up). Disabled buttons, not changed: 3.03, primary 1.45.

## What changed
- Light tokens: `--dim`, `--warn`, `--bad`, `--gray-7`, `--gray-8`, `--warning-9`, `--warning-11`, `--accent-9` and `--accent-12` on `:root`, `--shadow-inset`; the popover's `--mute`, `--dim`, `--warn`, `--bad`, `--track`.
- `--context-purple-11` and `--context-blue-11` were used but never defined, so light got the pale fallback. They now point to `--purple` and `--info` in light.
- Light-only rules at the end of the three files, for what a token does not carry. Shadows of the timer popover and the popover menu are lighter.
- **Visible change:** input fields and dropdowns have a clear grey border in light. In dark they keep the faint one.

## Left below 3:1 in light
- Selected navigation fill (1.06), pressed segment (1.12), row hover (1.20): the text colour carries the state, as in dark. Reaching 3:1 needs a marker in both themes, which is a design decision.
- Outline of unknown time, stripes of a break, the empty bar track: the other part of the same mark meets the target.

## Dark pairs that fail, not changed
Hot chip 4.39 (hover 3.86); notes on hover or selected rows 4.32; white on the popover menu's highlight 2.42; popover limit text 3.61 (hover 2.65) and its ring 2.20; popover notes and muted text on hover 4.05 and 4.38; field borders 1.15 to 1.45; pace tick on the filled part 1.13 to 1.68; subagent bars 2.42 to 2.86, collapsed 1.58 to 1.65; unknown time 1.87; break 1.87; corrected mark 1.82; device idle and locked 1.45, unknown 1.37; coverage collecting 2.48; trace run 1.76; untracked bar 1.56.

## Issue #8: provider-roots banner
Not changed: it can no longer wrap. The banner has two buttons now ("Later" and "Approve all"; "Choose…" is no longer in it), `.main-card .banner-actions` is `nowrap` and the button text does not break.

## Validation (2026-12-22)
- `tsc --noEmit` and `vite build` pass.
- **Only computed, not seen on screen:** everything above. The app was not started in light mode.
- **Assumed:** the popover's backdrop. macOS draws it, so its ratios use `#dcdcdc` to `#f6f6f6` in light and `#1e1e1e` to `#3a3a3a` in dark, lowest value reported.
