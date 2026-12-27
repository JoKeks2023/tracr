import { useMemo, type ReactNode } from "react";

/**
 * Markdown as agents write it: code, lists, tables, headings, quotes, bold
 * and inline code. It builds React elements only, so HTML in a transcript
 * stays text. Links show their address but do not open: the text comes from
 * a transcript, and the app opens nothing from there by itself.
 */

type Block =
  | { kind: "code"; text: string }
  | { kind: "heading"; level: number; text: string }
  | { kind: "quote"; text: string }
  | { kind: "para"; text: string }
  | { kind: "list"; items: { depth: number; mark: string; text: string }[] }
  | { kind: "table"; head: string[]; rows: string[][] };

const ITEM = /^(\s*)([-*+]|\d{1,3}[.)])\s+(.*)$/;
const RULE = /^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$/;

/** Cells of a table row; `\|` and pipes in inline code do not split. */
function cells(line: string): string[] {
  const out = [""];
  let code = false;
  const s = line.trim().replace(/^\|/, "");
  for (let i = 0; i < s.length; i++) {
    if (s[i] === "\\" && s[i + 1] === "|") {
      out[out.length - 1] += "|";
      i++;
    } else if (s[i] === "|" && !code) {
      out.push("");
    } else {
      if (s[i] === "`") code = !code;
      out[out.length - 1] += s[i];
    }
  }
  if (out.length > 1 && out[out.length - 1].trim() === "") out.pop();
  return out.map((c) => c.trim());
}

function parse(text: string): Block[] {
  const lines = text.split("\n");
  const out: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    const fence = /^\s*(`{3,}|~{3,})/.exec(line);
    if (fence) {
      const body: string[] = [];
      i++;
      // A cut text can lack the closing fence: then the rest is code.
      while (i < lines.length && !lines[i].trim().startsWith(fence[1])) body.push(lines[i++]);
      i++;
      out.push({ kind: "code", text: body.join("\n") });
      continue;
    }
    if (line.trim() === "" || /^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) {
      i++;
      continue;
    }
    const heading = /^(#{1,6})\s+(.*)$/.exec(line);
    if (heading) {
      out.push({ kind: "heading", level: heading[1].length, text: heading[2] });
      i++;
      continue;
    }
    if (line.includes("|") && i + 1 < lines.length && lines[i + 1].includes("|") && RULE.test(lines[i + 1])) {
      const head = cells(line);
      const rows: string[][] = [];
      i += 2;
      while (i < lines.length && lines[i].includes("|") && lines[i].trim() !== "") rows.push(cells(lines[i++]));
      out.push({ kind: "table", head, rows });
      continue;
    }
    if (/^\s*>/.test(line)) {
      const body: string[] = [];
      while (i < lines.length && /^\s*>/.test(lines[i])) body.push(lines[i++].replace(/^\s*>\s?/, ""));
      out.push({ kind: "quote", text: body.join("\n") });
      continue;
    }
    if (ITEM.test(line)) {
      const items: { depth: number; mark: string; text: string }[] = [];
      while (i < lines.length) {
        const m = ITEM.exec(lines[i]);
        if (m) {
          items.push({ depth: Math.min(4, Math.floor(m[1].replace(/\t/g, "    ").length / 2)), mark: /\d/.test(m[2]) ? m[2] : "•", text: m[3] });
        } else if (/^\s{2,}\S/.test(lines[i]) && !/^\s*(`{3,}|~{3,})/.test(lines[i])) {
          items[items.length - 1].text += `\n${lines[i].trim()}`;
        } else {
          break;
        }
        i++;
      }
      out.push({ kind: "list", items });
      continue;
    }
    const body = [line];
    i++;
    while (i < lines.length && lines[i].trim() !== "" && !/^\s*(`{3,}|~{3,}|>|#{1,6}\s)/.test(lines[i]) && !ITEM.test(lines[i]) && !(lines[i].includes("|") && RULE.test(lines[i + 1] ?? ""))) body.push(lines[i++]);
    out.push({ kind: "para", text: body.join("\n") });
  }
  return out;
}

export function Markdown({ text, mark }: { text: string; mark: (text: string) => ReactNode }) {
  const blocks = useMemo(() => parse(text), [text]);
  const inline = (s: string): ReactNode[] =>
    s.split(/(`[^`\n]+`|\*\*[^*\n]+\*\*|\[[^\]\n]+\]\([^)\s]+\))/g).map((p, i) => {
      if (i % 2 === 0) return <span key={i}>{mark(p)}</span>;
      if (p[0] === "`") return <code key={i}>{mark(p.slice(1, -1))}</code>;
      if (p[0] === "*") return <strong key={i}>{mark(p.slice(2, -2))}</strong>;
      const [, label, url] = /^\[([^\]]+)\]\((.+)\)$/.exec(p)!;
      return <span key={i} className="md-link" title={url}>{mark(label)}</span>;
    });
  return (
    <div className="md">
      {blocks.map((b, i) => {
        switch (b.kind) {
          case "code":
            return <pre key={i} tabIndex={0}>{mark(b.text)}</pre>;
          case "heading":
            return <p key={i} className={`md-h md-h${b.level}`} role="heading" aria-level={Math.min(6, b.level + 2)}>{inline(b.text)}</p>;
          case "quote":
            return <blockquote key={i}>{inline(b.text)}</blockquote>;
          case "para":
            return <p key={i}>{inline(b.text)}</p>;
          case "list":
            return (
              <ul key={i}>
                {b.items.map((x, k) => (
                  <li key={k} style={{ marginLeft: x.depth * 16 }}>
                    <span className="md-mark" aria-hidden={x.mark === "•"}>{x.mark}</span>
                    <span>{inline(x.text)}</span>
                  </li>
                ))}
              </ul>
            );
          case "table":
            return (
              <div key={i} className="md-table" tabIndex={0}>
                <table>
                  <thead>
                    <tr>{b.head.map((c, k) => <th key={k}>{inline(c)}</th>)}</tr>
                  </thead>
                  <tbody>
                    {b.rows.map((r, k) => (
                      <tr key={k}>{b.head.map((_, n) => <td key={n}>{inline(r[n] ?? "")}</td>)}</tr>
                    ))}
                  </tbody>
                </table>
              </div>
            );
        }
      })}
    </div>
  );
}
