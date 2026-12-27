import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorText } from "../api";
import { dayLabel, duration, shortId, toolName } from "../format";
import { locale, t } from "../i18n";
import { rangeBack } from "../nav";
import { CAT_LABEL, toolCategory } from "../SessionInsights";
import type { RangeTools, SessionTitle, ToolUse } from "../types";
import { num } from "./setupParts";
import { Panel, Stat } from "./ui";

const SPANS = [7, 30, 90] as const;
const percent = new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 1 });

/** Under a second in milliseconds, under a minute in seconds. */
function took(ms: number | null): string {
  if (ms === null) return "—";
  if (ms < 1000) return `${ms} ms`;
  return ms < 60_000 ? `${num.format(Math.round(ms / 100) / 10)} s` : duration(ms);
}

/** Calls per day as columns; the figures are in the tooltip and in the label. */
function Days({ days, calls }: { days: string[]; calls: number[] }) {
  const max = Math.max(1, ...calls);
  const top = calls.indexOf(Math.max(...calls));
  return (
    <figure className="tl-days">
      <div role="img" aria-label={t("toolsPeak", { day: dayLabel(days[top]), n: num.format(calls[top]) })}>
        {calls.map((n, i) => (
          <span key={days[i]} title={`${dayLabel(days[i])}: ${num.format(n)}`}>
            <i style={{ height: n ? `${Math.max(3, (n / max) * 100)}%` : 0 }} />
          </span>
        ))}
      </div>
      <figcaption className="vnote">
        <span>{dayLabel(days[0])}</span>
        <span>{t("toolsPeak", { day: dayLabel(days[top]), n: num.format(calls[top]) })}</span>
        <span>{dayLabel(days[days.length - 1])}</span>
      </figcaption>
    </figure>
  );
}

/** Every tool over all sessions of the last days: how often, how it ended, how long it took (T-0081). */
export function ToolsPage({ onOpenSession, onError }: { onOpenSession: (id: string, day: string) => void; onError: (text: string) => void }) {
  const [span, setSpan] = useState<(typeof SPANS)[number]>(30);
  const [data, setData] = useState<RangeTools | null>(null);
  const [titles, setTitles] = useState<Map<string, SessionTitle>>(new Map());
  const [query, setQuery] = useState("");
  const [from, setFrom] = useState<"own" | "mcp" | null>(null);
  const [sel, setSel] = useState<string | null>(null);
  const errorRef = useRef(onError);
  errorRef.current = onError;

  useEffect(() => {
    let live = true;
    const [a, b] = rangeBack(span);
    api.rangeTools(a, b).then((d) => live && setData(d)).catch((e) => live && errorRef.current(errorText(e)));
    // The page stands without the titles, so an error only leaves them out.
    api.sessionTitles(a, b).then((l) => live && setTitles(new Map(l.map((x) => [x.session_id, x])))).catch(() => undefined);
    return () => {
      live = false;
    };
  }, [span]);

  const isMcp = (x: ToolUse) => toolCategory(x.name, x.kind) === "mcp";
  const key = (x: ToolUse) => `${x.kind}/${x.name}`;
  const both = data !== null && data.tools.some(isMcp) && !data.tools.every(isMcp);
  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (data?.tools ?? []).filter((x) => (!from || (from === "mcp") === isMcp(x)) && (!q || toolName(x.name).toLowerCase().includes(q)));
  }, [data, query, from]);
  const current = shown.find((x) => key(x) === sel) ?? shown[0] ?? null;
  const share = (n: number, x: ToolUse) => (x.known > 0 ? t("toolsShare", { share: percent.format(n / x.known) }) : t("toolsNotStated"));

  return (
    <div className="pj">
      <aside className="pj-list" aria-label={t("tabTools")} aria-busy={data === null}>
        <div className="pj-list-head">
          <div className="pj-headrow">
            <h1>{t("tabTools")}{data && <em className="ecount"> {shown.length}</em>}</h1>
          </div>
          <input type="search" className="pj-search" placeholder={t("envFilter")} aria-label={t("envFilter")} value={query} onChange={(e) => setQuery(e.target.value)} />
          <div className="seg" role="group" aria-label={t("scopeAria")}>
            {SPANS.map((n) => (
              <button key={n} aria-pressed={span === n} onClick={() => setSpan(n)}>{t("toolsSpan", { n })}</button>
            ))}
          </div>
          {both && (
            <div className="seg" role="group" aria-label={t("originAria")}>
              <button aria-pressed={from === null} onClick={() => setFrom(null)}>{t("envAll")}</button>
              <button aria-pressed={from === "own"} onClick={() => setFrom("own")}>{t("toolsBuiltIn")}</button>
              <button aria-pressed={from === "mcp"} onClick={() => setFrom("mcp")}>MCP</button>
            </div>
          )}
        </div>
        <div className="pj-items">
          {shown.map((x) => {
            const stopped = x.blocked + x.refused;
            return (
              <button key={key(x)} className="pj-item" aria-current={current === x ? "true" : undefined} onClick={() => setSel(key(x))}>
                <span className="t">
                  <b title={x.name}>{toolName(x.name)}</b>
                  <span className="mono vnote">{num.format(x.calls)}</span>
                </span>
                <span className="pj-sub">{[t(CAT_LABEL[toolCategory(x.name, x.kind)]), x.failed ? t("toolsFailedN", { n: num.format(x.failed) }) : null, stopped ? t("toolsStoppedN", { n: num.format(stopped) }) : null].filter(Boolean).join(" · ")}</span>
              </button>
            );
          })}
          {data && shown.length === 0 && <p className="vnote pj-none">{t(data.tools.length ? "envNoMatch" : "toolsNoneRange")}</p>}
        </div>
      </aside>
      <div className="pj-detail">
        {data && current && (
          <>
            <header className="pj-head">
              <h2 className="pj-title">{toolName(current.name)}</h2>
              <div className="chips">
                <span className="chip">{t(CAT_LABEL[toolCategory(current.name, current.kind)])}</span>
                <span className="chip">{t("toolsInSessions", { n: num.format(current.session_count) })}</span>
              </div>
            </header>
            <div className="body" key={key(current)}>
              <div className="stats">
                <Stat label={t("toolsCalls")} value={num.format(current.calls)} note={t("toolsLast", { n: span })} />
                <Stat label={t("toolsFailed")} value={current.known ? num.format(current.failed) : "—"} tone={current.failed ? undefined : "muted"} note={share(current.failed, current)} />
                <Stat label={t("toolsStopped")} value={current.known ? num.format(current.blocked + current.refused) : "—"} tone={current.blocked + current.refused ? undefined : "muted"} note={current.refused ? t("toolsByYou", { n: num.format(current.refused) }) : share(current.blocked, current)} />
                <Stat label={t("toolsMedian")} value={took(current.median_ms)} tone={current.median_ms === null ? "muted" : undefined} note={current.longest_ms === null ? undefined : t("toolsLongest", { time: took(current.longest_ms) })} title={t("toolsTimeHint")} />
              </div>
              <Panel title={t("toolsPerDay")}>
                <Days days={data.days} calls={current.days} />
              </Panel>
              <Panel title={t("railSessions")} aside={current.session_count > current.sessions.length ? t("toolsMost", { n: current.sessions.length }) : undefined}>
                <ul className="tl-sessions">
                  {current.sessions.map((s) => (
                    <li key={s.session_id}>
                      <button onClick={() => onOpenSession(s.session_id, s.day)}>
                        <span>{titles.get(s.session_id)?.title ?? shortId(s.session_id)}</span>
                        <span className="vnote">{s.failed ? t("toolsFailedN", { n: num.format(s.failed) }) : ""}</span>
                        <span className="mono">{num.format(s.calls)}</span>
                        <span className="vnote">{dayLabel(s.day)}</span>
                      </button>
                    </li>
                  ))}
                </ul>
              </Panel>
              <p className="note">
                {t("toolsRangeNote")}
                {data.unsupported > 0 && ` ${t("toolsCodexNote", { n: num.format(data.unsupported) })}`}
                {data.unreadable > 0 && ` ${t("toolsUnreadable", { n: num.format(data.unreadable) })}`}
              </p>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
