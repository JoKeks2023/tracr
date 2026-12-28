# T-0087 A session as an image

- *Share as image* on a session draws a card of 1200 × 630 pixels: length, prompts, requests, tool calls, subagents, tokens written, models, and requests over time.
- The project's name and the estimated cost are left out unless you tick them. Title, folder, branch and anything from the conversation are never in it. The page says so.
- *Save image* asks where to; *Copy image* puts it on the clipboard. Nothing is uploaded.
- Drawn in the window from the trace it already loads. New command `save_card`: takes only a PNG of up to 8 MB and writes where the save dialog says.

## Limits
- One look, dark, in both appearances.
- A cost with requests that have no price is shown as a floor ("≥").
- Not verified in the app: the save dialog and copying in WebKit. The card was looked at in a headless browser with invented data.
