# T-0056 Markdown in the chat

- Answers and summaries show code blocks, lists, tables, headings, quotes, bold text and inline code. Prompts, automatic input and tools stay as written.
- `apps/desktop/ui/src/Markdown.tsx`: a small parser that builds React elements only. No new dependency, and HTML from a transcript stays text.
- Links show their address in the tooltip and do not open.
- Search marks work inside formatted text.

## Limits
- Not rendered: italics, nested quotes, code blocks inside a list item (they end the list), images, syntax colours.
- A search match that lies in a link's address or across two formats is counted but not marked.

## Validation (2026-12-25)
- Type check and production build of the UI: pass. No Rust code changed.
- Demo app with an invented answer that uses every form, an HTML tag with a script, a short table row and an unclosed code block: German, dark and light.
- There is no automatic UI test in this repository.
