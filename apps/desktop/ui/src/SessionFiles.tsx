import { useEffect, useState } from "react";
import { api, errorText } from "./api";
import type { ChatJump } from "./Chat";
import { hhmm, shortId } from "./format";
import { t } from "./i18n";
import type { ChangedFile, FileEdit, FilesOnDisk, SessionFiles } from "./types";

const KIND = { create: "fileCreated", overwrite: "fileOverwritten", edit: "fileEdited" } as const;

/** All edits of a file as one patch text, in the order they were made. */
function patchText(f: ChangedFile): string {
  const name = f.label.replace(/^\//, "");
  return f.edits
    .map((e) => {
      const head = `--- ${e.kind === "create" ? "/dev/null" : `a/${name}`}\n+++ b/${name}\n`;
      const body = e.hunks
        .map((h) => `@@ -${h.old_start},${h.old_lines} +${h.new_start},${h.new_lines} @@\n${h.lines.join("\n")}\n`)
        .join("");
      return head + body;
    })
    .join("");
}

function Counts({ added, removed }: { added: number; removed: number }) {
  return (
    <span className="mono df-counts">
      <span className="df-add">+{added}</span> <span className="df-del">−{removed}</span>
    </span>
  );
}

function Edit({ e, tz, onChat }: { e: FileEdit; tz: string; onChat: (jump: ChatJump) => void }) {
  return (
    <section className="df-edit">
      <header>
        {e.at !== null && <span className="mono">{hhmm(e.at, tz)}</span>}
        <span>{t(KIND[e.kind])}</span>
        <Counts added={e.added} removed={e.removed} />
        {e.agent && <span className="chip">{t("fileByAgent", { id: shortId(e.agent) })}</span>}
        {e.user_modified && <span className="chip">{t("fileUserModified")}</span>}
        {e.call && <button className="btn s" onClick={() => onChat({ agent: e.agent, call: e.call! })}>{t("fileInChat")}</button>}
      </header>
      {e.hunks.length === 0 && e.omitted === 0 && <p className="vnote">{t("fileNoDiff")}</p>}
      {e.hunks.length > 0 && (
        <pre className="df" tabIndex={0} aria-label={t("tabFiles")}>
          {e.hunks.map((h, i) => (
            <div key={i}>
              {h.new_start > 0 && <span className="df-hunk">@@ {h.new_start}</span>}
              {h.lines.map((l, k) => (
                <span key={k} className={l[0] === "+" ? "df-l df-add" : l[0] === "-" ? "df-l df-del" : "df-l"}>
                  {l || " "}
                </span>
              ))}
            </div>
          ))}
        </pre>
      )}
      {e.omitted > 0 && <p className="vnote">{t("fileOmitted", { n: e.omitted })}</p>}
    </section>
  );
}

function FileRow({ f, state, sessionId, tz, onChat }: { f: ChangedFile; state?: "changed" | "gone"; sessionId: string; tz: string; onChat: (jump: ChatJump) => void }) {
  const [open, setOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const cut = f.label.lastIndexOf("/") + 1;
  const show = (reveal: boolean) => {
    setError(null);
    api.openChangedFile(sessionId, f.path, reveal).catch((e) => {
      const text = errorText(e);
      setError(text.includes("not there any more") ? t("fileGone") : text);
    });
  };
  const copy = () => {
    void navigator.clipboard?.writeText(patchText(f)).then(() => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    });
  };
  return (
    <li>
      <button className="df-file" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className="mono df-name" title={f.path}>
          <span className="df-dir">{f.label.slice(0, cut)}</span>
          <span className="df-base">{f.label.slice(cut)}</span>
        </span>
        {f.created && <span className="chip">{t("fileNew")}</span>}
        {state && <span className="chip df-state" title={t(state === "changed" ? "fileSinceNote" : "fileGone")}>{t(state === "changed" ? "fileSince" : "fileAway")}</span>}
        <span className="vnote">{f.edits.length === 1 ? t("editOne") : t("editMany", { n: f.edits.length })}</span>
        <Counts added={f.added} removed={f.removed} />
      </button>
      {open && (
        <div className="df-body">
          <div className="df-actions">
            <button className="btn s" onClick={copy}>{copied ? t("copied") : t("filePatch")}</button>
            <button className="btn s" onClick={() => show(true)}>{t("fileReveal")}</button>
            <button className="btn s" onClick={() => show(false)}>{t("fileOpen")}</button>
            {error && <span className="vnote" role="alert">{error}</span>}
          </div>
          {f.edits.map((e, i) => <Edit key={i} e={e} tz={tz} onChat={onChat} />)}
        </div>
      )}
    </li>
  );
}

/** The files a session changed, each with its edits (T-0051). */
export function FilesView({ sessionId, onChat }: { sessionId: string; onChat: (jump: ChatJump) => void }) {
  const [data, setData] = useState<SessionFiles | null>(null);
  const [disk, setDisk] = useState<FilesOnDisk | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    setData(null);
    setDisk(null);
    setError(null);
    let live = true;
    api
      .sessionFiles(sessionId)
      .then((v) => live && setData(v))
      .catch((e) => live && setError(errorText(e)));
    // The list stands without it, so an error only leaves the marks out.
    api.sessionFilesOnDisk(sessionId).then((v) => live && setDisk(v)).catch(() => undefined);
    return () => {
      live = false;
    };
  }, [sessionId]);
  if (error) return <p className="vnote">{error}</p>;
  if (!data) return <p className="vnote">…</p>;
  if (!data.supported) return <p className="vnote">{t("filesUnsupported")}</p>;
  const sum = (k: "added" | "removed") => data.files.reduce((n, f) => n + f[k], 0);
  return (
    <div>
      {data.unreadable > 0 && <p className="vnote">{t("filesUnreadable", { n: data.unreadable })}</p>}
      {data.files.length === 0 && data.unreadable === 0 && <p className="vnote">{t("filesNone")}</p>}
      {data.files.length > 0 && (
        <>
          <p className="df-sum">
            {data.files.length === 1 ? t("fileOne") : t("fileMany", { n: data.files.length })} <Counts added={sum("added")} removed={sum("removed")} />
          </p>
          <ul className="df-files">
            {data.files.map((f) => <FileRow key={f.path} f={f} state={disk?.states[f.path]} sessionId={sessionId} tz={data.timezone} onChat={onChat} />)}
          </ul>
          <p className="note">{t("filesNote")}</p>
          {disk && disk.unchecked > 0 && <p className="note">{t(disk.unchecked === 1 ? "filesUncheckedOne" : "filesUnchecked", { n: disk.unchecked })}</p>}
        </>
      )}
    </div>
  );
}
