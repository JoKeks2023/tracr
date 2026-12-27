import { useEffect, useState } from "react";
import { api, errorText } from "../api";
import { t } from "../i18n";
import { Markdown } from "../Markdown";
import type { DocumentText } from "../types";

/** The `---` block at the start as rows, and the text after it. Values over several lines become one. */
function split(text: string): { front: [string, string][]; body: string } {
  const m = /^---\r?\n([\s\S]*?)\r?\n---[ \t]*(?:\r?\n|$)/.exec(text);
  if (!m) return { front: [], body: text };
  const front: [string, string][] = [];
  for (const line of m[1].split(/\r?\n/)) {
    const kv = /^([\w-]+):\s*(.*)$/.exec(line);
    if (kv) front.push([kv[1], kv[2].replace(/^[>|][+-]?$/, "").replace(/^(["'])(.*)\1$/, "$2")]);
    else if (front.length && line.trim()) front[front.length - 1][1] = `${front[front.length - 1][1]} ${line.trim()}`.trim();
  }
  return { front: front.filter(([, v]) => v !== ""), body: text.slice(m[0].length) };
}

/** The text of one setup file, read when it is opened and kept nowhere (T-0076). */
export function DocumentView({ path }: { path: string }) {
  const [doc, setDoc] = useState<DocumentText | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [raw, setRaw] = useState(false);
  useEffect(() => {
    let live = true;
    setDoc(null);
    setError(null);
    api.document(path).then((d) => live && setDoc(d)).catch((e) => live && setError(errorText(e)));
    return () => {
      live = false;
    };
  }, [path]);
  const act = (reveal: boolean) => void api.openDocument(path, reveal).catch((e) => setError(errorText(e)));
  const { front, body } = split(doc?.text ?? "");
  return (
    <>
      <div className="doc-bar">
        <div className="seg" role="group" aria-label={t("docView")}>
          <button aria-pressed={!raw} onClick={() => setRaw(false)}>{t("docFormatted")}</button>
          <button aria-pressed={raw} onClick={() => setRaw(true)}>{t("docSource")}</button>
        </div>
        <span className="grow" />
        <button className="btn s" onClick={() => act(false)}>{t("docEdit")}</button>
        <button className="btn s" onClick={() => act(true)}>{t("docReveal")}</button>
      </div>
      {error && <p className="vnote" role="alert">{error}</p>}
      {!doc && !error && <p className="vnote" aria-busy="true">…</p>}
      {doc && raw && <pre className="doc-raw" tabIndex={0}>{doc.text}</pre>}
      {doc && !raw && (
        <article className="doc">
          {front.length > 0 && (
            <dl className="efacts">
              {front.map(([k, v]) => (
                <div key={k}>
                  <dt>{k}</dt>
                  <dd>{v}</dd>
                </div>
              ))}
            </dl>
          )}
          {body.trim() === "" ? <p className="vnote">{t("docEmpty")}</p> : <Markdown text={body} mark={(s) => s} />}
        </article>
      )}
      {doc?.cut && <p className="vnote">{t("docCut")}</p>}
    </>
  );
}
