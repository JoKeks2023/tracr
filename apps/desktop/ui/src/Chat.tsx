import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorText } from "./api";
import { compact, hhmm, modelName, money, shortId } from "./format";
import { t } from "./i18n";
import { Markdown } from "./Markdown";
import { OUTCOME_LABEL } from "./SessionInsights";
import type { ChatItem, ChatPage, ChatUsage } from "./types";

/** Where another tab wants the chat to open. */
export interface ChatJump {
  agent: string | null;
  /** Null: from the start of that conversation. */
  call: string | null;
}

/** Entries shown before a match that is on another page. */
const LEAD = 10;
const PAGE = 200;

const WHO = {
  prompt: "chatYou",
  input: "chatInput",
  answer: "chatAgent",
  thinking: "chatThinking",
  tool: "chatTool",
  summary: "chatSummary",
  compaction: "chatCompaction",
  error: "chatError",
} as const;

/** The text with every occurrence of the searched term marked. */
function Marked({ text, term }: { text: string; term: string }) {
  const parts = useMemo(() => {
    if (!term) return [text];
    return text.split(new RegExp(`(${term.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")})`, "gi"));
  }, [text, term]);
  return <>{parts.map((p, i) => (i % 2 ? <mark key={i}>{p}</mark> : p))}</>;
}

/** One line that says what a tool call is about. */
function gist(input: string): string {
  try {
    const o = JSON.parse(input) as Record<string, unknown>;
    for (const k of ["description", "file_path", "command", "pattern", "query", "url", "skill", "prompt"]) {
      if (typeof o[k] === "string") return (o[k] as string).split("\n")[0];
    }
  } catch {
    // Plain text, or JSON that was cut.
  }
  return input.split("\n").find((l) => l.trim().length > 1)?.trim() ?? "";
}

function Usage({ u, currency }: { u: ChatUsage; currency: string }) {
  const input = (u.input_fresh ?? 0) + (u.cache_read ?? 0) + (u.cache_creation ?? 0);
  const cost = u.amount_nano === null ? t("unpricedWord") : `${u.partial ? "≥ " : ""}${money(u.amount_nano, currency)}`;
  return (
    <span className="mono" title={t("chatUsageHint")}>
      {t("chatUsage", { input: compact(input), output: compact(u.output ?? 0) })} · {cost}
    </span>
  );
}

function Entry({ item, term, focused, tz, currency, load, openAgent }: {
  item: ChatItem;
  term: string;
  focused: boolean;
  tz: string;
  currency: string;
  /** Loads the entry with its complete text. */
  load: (index: number) => Promise<ChatItem | undefined>;
  openAgent: (agent: string) => void;
}) {
  const folded = item.kind === "tool" || item.kind === "thinking" || item.kind === "input" || item.kind === "summary";
  const [open, setOpen] = useState(!folded || focused);
  const [full, setFull] = useState<ChatItem | null>(null);
  const [error, setError] = useState<string | null>(null);
  const ref = useRef<HTMLLIElement>(null);
  useEffect(() => {
    if (!focused) return;
    setOpen(true);
    ref.current?.scrollIntoView({ block: "center" });
  }, [focused]);
  const shown = full ?? item;
  const tool = shown.tool;
  const missing = shown.omitted + (tool?.result_omitted ?? 0);
  const all = () => {
    setError(null);
    load(item.index).then((v) => v && setFull(v)).catch((e) => setError(errorText(e)));
  };
  const head = (
    <>
      <span className="ch-who">{tool ? tool.name : t(WHO[item.kind])}</span>
      {folded && <span className="ch-gist">{item.kind === "tool" ? gist(item.text) : item.text.split("\n")[0]}</span>}
      {tool?.outcome && <span className={`chip${tool.outcome === "failed" ? " hot" : ""}`}>{t(OUTCOME_LABEL[tool.outcome])}</span>}
    </>
  );
  return (
    <li ref={ref} className={`ch-item ch-${item.kind}${focused ? " on" : ""}`}>
      <div className="ch-head">
        {folded ? (
          <button className="ch-fold" aria-expanded={open} onClick={() => setOpen(!open)}>{head}</button>
        ) : (
          <span className="ch-fold">{head}</span>
        )}
        <span className="ch-meta">
          {item.usage && <Usage u={item.usage} currency={currency} />}
          {item.kind === "answer" && item.model && <span>{modelName(item.model)}</span>}
          {item.at !== null && <span className="mono">{hhmm(item.at, tz)}</span>}
        </span>
      </div>
      {open && (
        <div className="ch-body">
          {shown.text &&
            (item.kind === "answer" || item.kind === "summary" ? (
              <Markdown text={shown.text} mark={(s) => <Marked text={s} term={term} />} />
            ) : (
              <div className={tool ? "ch-text ch-code" : "ch-text"}><Marked text={shown.text} term={term} /></div>
            ))}
          {item.images > 0 && <p className="vnote">{item.images === 1 ? t("chatImage") : t("chatImages", { n: item.images })}</p>}
          {tool && tool.result === null && <p className="vnote">{t("chatNoResult")}</p>}
          {tool?.result && <div className="ch-text ch-code ch-result"><Marked text={tool.result} term={term} /></div>}
          {missing > 0 && (
            <p className="vnote">
              {t("chatOmitted", { n: compact(missing) })} <button className="btn s" onClick={all}>{t("chatShowAll")}</button>
            </p>
          )}
          {error && <p className="vnote" role="alert">{error}</p>}
          {tool?.agent && <button className="btn s" onClick={() => openAgent(tool.agent!)}>{t("chatOpenAgent")}</button>}
        </div>
      )}
    </li>
  );
}

/** The conversation of a session, read on demand (T-0052). */
export function ChatView({ sessionId, jump, names }: { sessionId: string; jump: ChatJump | null; names: Map<string, string> }) {
  const [agent, setAgent] = useState<string | null>(jump?.agent ?? null);
  const [start, setStart] = useState(0);
  const [call, setCall] = useState<string | null>(jump?.call ?? null);
  const [said, setSaid] = useState(false);
  const [text, setText] = useState("");
  const [term, setTerm] = useState("");
  const [focus, setFocus] = useState<number | null>(null);
  const [page, setPage] = useState<ChatPage | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(true);
  const top = useRef<HTMLDivElement>(null);

  // Typing pauses before the whole conversation is searched.
  useEffect(() => {
    const id = window.setTimeout(() => setTerm(text.trim()), 300);
    return () => window.clearTimeout(id);
  }, [text]);

  useEffect(() => {
    let live = true;
    setBusy(true);
    setError(null);
    api
      .sessionChat(sessionId, { agent, start, call, find: term || null, full: false, focus: said })
      .then((p) => {
        if (!live) return;
        setPage(p);
        if (p.target !== null) setFocus(p.target);
      })
      .catch((e) => live && setError(errorText(e)))
      .finally(() => live && setBusy(false));
    return () => {
      live = false;
    };
  }, [sessionId, agent, start, call, term, said]);

  const go = (to: number) => {
    setCall(null);
    setStart(Math.max(0, to));
    setFocus(null);
    top.current?.scrollIntoView({ block: "start" });
  };
  const pickAgent = (a: string | null) => {
    setPage(null);
    setAgent(a);
    setCall(null);
    setStart(0);
    setFocus(null);
  };

  if (error && !page) return <p className="vnote" role="alert">{error}</p>;
  if (!page) return <p className="vnote">…</p>;

  const { matches, total } = page;
  const end = page.start + page.items.length;
  const at = focus === null ? -1 : matches.indexOf(focus);
  const step = (dir: 1 | -1) => {
    if (matches.length === 0) return;
    // Without a chosen match, begin with the first one on or after this page.
    const next = at >= 0 ? (at + dir + matches.length) % matches.length : Math.max(0, matches.findIndex((m) => m >= page.start));
    const m = matches[next];
    if (m < page.start || m >= end) {
      setCall(null);
      setStart(Math.max(0, m - LEAD));
    }
    setFocus(m);
  };
  const load = (index: number) =>
    api.sessionChat(sessionId, { agent, start: index, call: null, find: null, full: true, focus: said }).then((p) => p.items[0]);
  const pager = total > page.items.length && (
    <div className="ch-pager">
      <button className="btn s" disabled={busy || page.start === 0} onClick={() => go(0)}>{t("chatFirst")}</button>
      <button className="btn s" disabled={busy || page.start === 0} onClick={() => go(page.start - PAGE)}>{t("chatEarlier")}</button>
      <span className="vnote mono">{t("chatRange", { from: page.start + 1, to: end, total })}</span>
      <button className="btn s" disabled={busy || end >= total} onClick={() => go(end)}>{t("chatLater")}</button>
      <button className="btn s" disabled={busy || end >= total} onClick={() => go(total - PAGE)}>{t("chatLast")}</button>
    </div>
  );

  return (
    <div ref={top} aria-busy={busy}>
      {page.unreadable > 0 && <p className="vnote">{t("filesUnreadable", { n: page.unreadable })}</p>}
      <div className="ch-bar">
        <input
          type="search"
          className="sinput"
          placeholder={t("chatSearch")}
          aria-label={t("chatSearch")}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && step(e.shiftKey ? -1 : 1)}
        />
        {term && (
          <>
            <span className="vnote" role="status">
              {matches.length === 0 ? t("chatNoMatch") : at >= 0 ? t("chatMatchAt", { n: at + 1, total: matches.length }) : t("chatMatches", { n: matches.length })}
            </span>
            <button className="btn s" aria-label={t("chatPrevMatch")} disabled={matches.length === 0} onClick={() => step(-1)}>‹</button>
            <button className="btn s" aria-label={t("chatNextMatch")} disabled={matches.length === 0} onClick={() => step(1)}>›</button>
          </>
        )}
        <label className="ch-focus">
          <input
            type="checkbox"
            checked={said}
            onChange={(e) => {
              // Entries are counted differently in both views, so the page starts over.
              setPage(null);
              setSaid(e.target.checked);
              setCall(null);
              setStart(0);
              setFocus(null);
            }}
          />
          {t("chatFocus")}
        </label>
        {page.agents.length > 0 && (
          <select className="ssel" aria-label={t("chatWhose")} value={agent ?? ""} onChange={(e) => pickAgent(e.target.value || null)}>
            <option value="">{t("chatMain")}</option>
            {page.agents.map((a) => (
              <option key={a} value={a}>{names.get(a) ?? t("fileByAgent", { id: shortId(a) })}</option>
            ))}
          </select>
        )}
      </div>
      {error && <p className="vnote" role="alert">{error}</p>}
      {pager}
      {total === 0 && page.unreadable === 0 && <p className="vnote">{t("chatEmpty")}</p>}
      <ol className="ch">
        {page.items.map((i) => (
          <Entry key={`${agent}/${i.index}`} item={i} term={term} focused={focus === i.index} tz={page.timezone} currency={page.currency} load={load} openAgent={pickAgent} />
        ))}
      </ol>
      {pager}
      <p className="note">{t("chatNote")}</p>
    </div>
  );
}
