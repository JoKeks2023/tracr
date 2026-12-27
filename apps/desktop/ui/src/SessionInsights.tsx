import { useEffect, useMemo, useState } from "react";
import { api, errorText } from "./api";
import type { ChatJump } from "./Chat";
import { compact, duration, hhmm, money, shortId } from "./format";
import { t } from "./i18n";
import type { Outcome, SessionAbout, SessionContext, SessionOutcomes, SessionTrace, TraceActor, TraceTool } from "./types";

/** Loads the trace once per session; the three views share it. */
export function useTrace(sessionId: string, enabled: boolean) {
  const [trace, setTrace] = useState<SessionTrace | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    setTrace(null);
    setError(null);
    if (!enabled) return;
    let live = true;
    api
      .sessionTrace(sessionId)
      .then((v) => live && setTrace(v))
      .catch((e) => live && setError(errorText(e)));
    return () => {
      live = false;
    };
  }, [sessionId, enabled]);
  return { trace, error };
}

/** Which calls did not go through. Null while loading or when it cannot be read. */
export function useOutcomes(sessionId: string, enabled: boolean): SessionOutcomes | null {
  const [data, setData] = useState<SessionOutcomes | null>(null);
  useEffect(() => {
    setData(null);
    if (!enabled) return;
    let live = true;
    // The trace stands without it, so an error only leaves the outcomes out.
    api.sessionOutcomes(sessionId).then((v) => live && setData(v)).catch(() => undefined);
    return () => {
      live = false;
    };
  }, [sessionId, enabled]);
  return data;
}

/** What the session is about. Null while loading or when it cannot be read. */
export function useAbout(sessionId: string): SessionAbout | null {
  const [data, setData] = useState<SessionAbout | null>(null);
  useEffect(() => {
    setData(null);
    let live = true;
    // The page stands without it, so an error only leaves these details out.
    api.sessionAbout(sessionId).then((v) => live && setData(v)).catch(() => undefined);
    return () => {
      live = false;
    };
  }, [sessionId]);
  return data;
}

/** Outcomes by call, only when every transcript could be read. */
function byCall(o: SessionOutcomes | null): Map<string, Outcome> | null {
  return o?.supported && o.unreadable === 0 ? new Map(o.calls.map((c) => [c.call, c.outcome])) : null;
}

export const OUTCOME_LABEL = { failed: "outFailed", blocked: "outBlocked", refused: "outRefused" } as const;

type Category = "read" | "write" | "exec" | "agent" | "mcp" | "other";
export const CAT_LABEL = { read: "catRead", write: "catWrite", exec: "catExec", agent: "catAgent", mcp: "catMcp", other: "catOther" } as const;
const CATEGORIES: Category[] = ["read", "write", "exec", "agent", "mcp", "other"];

export function toolCategory(name: string, kind: string): Category {
  if (kind === "extension") return "mcp";
  if (/^(Read|Grep|Glob|LS|WebFetch|WebSearch|NotebookRead)$/.test(name)) return "read";
  if (/^(Edit|Write|MultiEdit|NotebookEdit)$/.test(name)) return "write";
  if (/^(Bash|BashOutput|KillShell|KillBash)$/.test(name)) return "exec";
  if (/^(Task|Agent)$/.test(name)) return "agent";
  return "other";
}

const BREAK_MS = 5 * 60_000;
const BREAK_PX = 28;

/** Time to pixels with every pause over five minutes shortened to a fixed gap. */
function buildAxis(times: number[], width: number) {
  const ts = [...new Set(times)].sort((a, b) => a - b);
  const breaks: { at: number; ms: number }[] = [];
  let active = 0;
  for (let i = 1; i < ts.length; i++) {
    const gap = ts[i] - ts[i - 1];
    if (gap > BREAK_MS) breaks.push({ at: ts[i - 1], ms: gap });
    else active += gap;
  }
  const perMs = active > 0 ? Math.max(0, width - breaks.length * BREAK_PX) / active : 0;
  const x = (t0: number): number => {
    let px = 0;
    let prev = ts[0];
    for (const b of breaks) {
      if (t0 <= b.at) break;
      px += (b.at - prev) * perMs + BREAK_PX;
      prev = b.at + b.ms;
    }
    return px + (t0 - prev) * perMs;
  };
  return { x, breaks: breaks.map((b) => ({ ...b, px: x(b.at) })) };
}

function actorLabel(a: TraceActor): string {
  return a.actor_kind === "known" && a.native_agent_id ? t("agentPrefix", { id: shortId(a.native_agent_id, 8) }) : t("mainChain");
}

const LABEL_W = 96;
const LANE_H = 30;

/** Estimated cost adding up over the session, on the same time axis as the lanes. */
function CostCurve({ trace, x }: { trace: SessionTrace; x: (at: number) => number }) {
  const priced = trace.points.filter((p) => p.amount_nano !== null);
  if (priced.length === 0) return null;
  const total = priced.reduce((n, p) => n + p.amount_nano!, 0);
  const least = priced.length < trace.points.length || priced.some((p) => p.partial);
  const h = 56;
  let sum = 0;
  let d = `M0,${h}`;
  for (const p of priced) {
    const px = x(p.at).toFixed(1);
    d += ` L${px},${(h - (sum / total) * (h - 6)).toFixed(1)}`;
    sum += p.amount_nano!;
    d += ` L${px},${(h - (sum / total) * (h - 6)).toFixed(1)}`;
  }
  d += ` L${720},6`;
  const text = `${least ? "≥ " : ""}${money(total, trace.currency)}`;
  return (
    <figure className="context-chart" aria-label={t("traceCostAria", { cost: text })}>
      <svg viewBox={`0 0 ${LABEL_W + 720} ${h + 2}`} width="100%" aria-hidden="true">
        <text x={0} y={18} className="trace-label">{t("traceCost")}</text>
        <text x={0} y={36} className="trace-axis">{text}</text>
        <g transform={`translate(${LABEL_W} 0)`}>
          <path d={`${d} L720,${h} Z`} className="ctx-area" />
          <path d={d} className="ctx-line" />
        </g>
      </svg>
    </figure>
  );
}

/** Failed and stopped calls as a list: the ticks in the drawing are too small to hit or to read aloud. */
function Problems({ trace, outcomes, onChat }: { trace: SessionTrace; outcomes: SessionOutcomes | null; onChat: (jump: ChatJump) => void }) {
  const [all, setAll] = useState(false);
  if (!outcomes) return null;
  if (!outcomes.supported) return <p className="vnote">{t("outUnsupported")}</p>;
  if (outcomes.unreadable > 0) return <p className="vnote">{t("filesUnreadable", { n: outcomes.unreadable })}</p>;
  if (outcomes.calls.length === 0) return <p className="vnote">{t("outNone")}</p>;
  const tools = new Map(trace.tools.map((x) => [x.call, x]));
  const rows = outcomes.calls
    .map((c) => ({ ...c, tool: tools.get(c.call) as TraceTool | undefined }))
    .sort((a, b) => (a.tool?.at ?? 0) - (b.tool?.at ?? 0));
  return (
    <section>
      <h3 className="out-title">{t("outTitle", { n: rows.length })}</h3>
      <ul className="out">
        {(all ? rows : rows.slice(0, 8)).map((r) => (
          <li key={r.call}>
            <span className="mono">{r.tool ? hhmm(r.tool.at, trace.timezone) : "—"}</span>
            <span className="mono">{r.tool?.name ?? t("chatTool")}</span>
            <span className={`chip${r.outcome === "failed" ? " hot" : ""}`}>{t(OUTCOME_LABEL[r.outcome])}</span>
            {r.agent && <span className="vnote">{t("fileByAgent", { id: shortId(r.agent) })}</span>}
            <button className="btn s" onClick={() => onChat({ agent: r.agent, call: r.call })}>{t("fileInChat")}</button>
          </li>
        ))}
      </ul>
      {rows.length > 8 && <button className="btn s" onClick={() => setAll(!all)}>{all ? t("outLess") : t("outAll", { n: rows.length })}</button>}
    </section>
  );
}

/** Which call started which subagent, in the order they were started. */
function Agents({ trace, about, onChat }: { trace: SessionTrace; about: SessionAbout | null; onChat: (jump: ChatJump) => void }) {
  if (!about || about.agents.length === 0) return null;
  const at = new Map(trace.tools.map((x) => [x.call, x.at]));
  const names = new Map(about.agents.map((a) => [a.agent, a.label]));
  const run = new Map(trace.actors.map((a) => [a.native_agent_id, a.segments.reduce((n, [s, e]) => n + e - s, 0)]));
  const rows = [...about.agents].sort((a, b) => (at.get(a.call) ?? 0) - (at.get(b.call) ?? 0));
  return (
    <section>
      <h3 className="out-title">{t("agentsTitle", { n: rows.length })}</h3>
      <ul className="out">
        {rows.map((a) => (
          <li key={a.agent}>
            <span className="mono">{at.has(a.call) ? hhmm(at.get(a.call)!, trace.timezone) : "—"}</span>
            <span className="ag-name" title={a.agent}>{a.label ?? t("fileByAgent", { id: shortId(a.agent) })}</span>
            {a.parent && <span className="vnote">{t("agentFrom", { name: names.get(a.parent) ?? shortId(a.parent) })}</span>}
            {run.has(a.agent) && <span className="mono vnote">{duration(run.get(a.agent)!)}</span>}
            <button className="btn s" onClick={() => onChat({ agent: a.parent, call: a.call })}>{t("agentCall")}</button>
            <button className="btn s" onClick={() => onChat({ agent: a.agent, call: null })}>{t("chatOpenAgent")}</button>
          </li>
        ))}
      </ul>
    </section>
  );
}

export function TraceView({ trace, outcomes, about, onChat }: { trace: SessionTrace; outcomes: SessionOutcomes | null; about: SessionAbout | null; onChat: (jump: ChatJump) => void }) {
  const names = new Map((about?.agents ?? []).map((a) => [a.agent, a.label]));
  const bad = useMemo(() => byCall(outcomes), [outcomes]);
  const width = 720;
  const lanes = useMemo(
    () => [...trace.actors].sort((a, b) => Number(a.actor_kind === "known") - Number(b.actor_kind === "known")),
    [trace],
  );
  const axis = useMemo(() => {
    const times = [trace.start, trace.end, ...trace.prompts, ...trace.tools.map((x) => x.at), ...trace.points.map((p) => p.at), ...trace.actors.flatMap((a) => a.segments.flat())];
    return buildAxis(times, width);
  }, [trace]);
  if (trace.tools.length === 0 && trace.prompts.length === 0 && trace.actors.every((a) => a.segments.length === 0)) {
    return <p className="muted">{t("traceNone")}</p>;
  }
  const tz = trace.timezone;
  const laneOf = (id: string | null) => Math.max(0, lanes.findIndex((a) => a.actor_id === id));
  const top = LANE_H; // the first lane holds your prompts
  const height = top + lanes.length * LANE_H + 22;
  const ticks = [trace.start, trace.end];
  return (
    <div>
    <figure className="trace" aria-label={t("traceAria", { tools: trace.tools.length, prompts: trace.prompts.length, actors: lanes.length })}>
      <svg viewBox={`0 0 ${LABEL_W + width} ${height}`} width="100%" role="img" aria-hidden="true">
        <text x={0} y={LANE_H / 2 + 4} className="trace-label">{t("traceYou")}</text>
        {lanes.map((a, i) => (
          <text key={a.actor_id} x={0} y={top + i * LANE_H + LANE_H / 2 + 4} className="trace-label">{actorLabel(a)}<title>{names.get(a.native_agent_id ?? "") ?? actorLabel(a)}</title></text>
        ))}
        {[0, ...lanes.map((_, i) => i + 1)].map((i) => (
          <line key={i} x1={LABEL_W} x2={LABEL_W + width} y1={i * LANE_H + LANE_H} y2={i * LANE_H + LANE_H} className="trace-rule" />
        ))}
        {axis.breaks.map((b) => (
          <g key={b.at}>
            <rect x={LABEL_W + b.px} y={4} width={BREAK_PX} height={height - 26} className="trace-break" />
            <title>{t("traceBreak", { time: duration(b.ms) })}</title>
          </g>
        ))}
        {trace.prompts.map((p) => (
          <circle key={p} cx={LABEL_W + axis.x(p)} cy={LANE_H / 2} r={3} className="trace-prompt">
            <title>{`${t("traceYou")} · ${hhmm(p, tz)}`}</title>
          </circle>
        ))}
        {lanes.map((a, i) =>
          a.segments.map(([s, e], j) => (
            <rect key={`${a.actor_id}${j}`} x={LABEL_W + axis.x(s)} y={top + i * LANE_H + 8} width={Math.max(2, axis.x(e) - axis.x(s))} height={LANE_H - 16} rx={3} className="trace-run">
              <title>{`${actorLabel(a)} · ${hhmm(s, tz)}–${hhmm(e, tz)} · ${duration(e - s)}`}</title>
            </rect>
          )),
        )}
        {trace.tools.map((tool, k) => {
          const cat = toolCategory(tool.name, tool.kind);
          const lane = laneOf(tool.actor_id);
          const out = tool.call ? bad?.get(tool.call) : undefined;
          const x = LABEL_W + axis.x(tool.at);
          const y = top + lane * LANE_H;
          return (
            <line key={k} x1={x} x2={x} y1={y + 5} y2={y + LANE_H - 5} className={`trace-tool cat-${cat}${out ? " out" : ""}`}>
              <title>{`${tool.name} · ${t(CAT_LABEL[cat])} · ${hhmm(tool.at, tz)}${out ? ` · ${t(OUTCOME_LABEL[out])}` : ""}`}</title>
            </line>
          );
        })}
        {ticks.map((tk, i) => (
          <text key={tk} x={LABEL_W + (i === 0 ? 0 : width)} y={height - 6} textAnchor={i === 0 ? "start" : "end"} className="trace-axis">
            {hhmm(tk, tz)}
          </text>
        ))}
      </svg>
      <figcaption className="note">
        <span className="legend">
          {CATEGORIES.map((c) => (
            <span key={c}>
              <i className={`swatch cat-${c}`} aria-hidden /> {t(CAT_LABEL[c])}
            </span>
          ))}
        </span>
        <br />
        {t("traceLegend")}
      </figcaption>
    </figure>
    <CostCurve trace={trace} x={axis.x} />
    <Agents trace={trace} about={about} onChat={onChat} />
    <Problems trace={trace} outcomes={outcomes} onChat={onChat} />
    </div>
  );
}

const PART_LABEL = {
  system: "ctxSystem",
  tools: "ctxTools",
  mcp: "ctxMcp",
  skills: "ctxSkills",
  instructions: "ctxInstructions",
  messages: "ctxMessages",
  calls: "ctxCalls",
  results: "ctxResults",
  reminders: "ctxReminders",
} as const;

/** What fills the latest request, and the compactions the transcript states. */
function ContextDetails({ c, tz }: { c: SessionContext; tz: string }) {
  const latest = c.latest ?? 0;
  const rows = [...c.parts.map((p) => ({ label: t(PART_LABEL[p.kind]), tokens: p.tokens })), ...(c.unassigned > 0 ? [{ label: t("ctxUnassigned"), tokens: c.unassigned }] : [])];
  const max = Math.max(1, ...rows.map((r) => r.tokens));
  return (
    <>
      {c.unreadable > 0 && <p className="vnote">{t("filesUnreadable", { n: c.unreadable })}</p>}
      {c.parts.length > 0 && (
        <section>
          <h3 className="out-title">{t("ctxFills")}</h3>
          <table className="data tools-table">
            <thead>
              <tr>
                <th>{t("ctxPart")}</th>
                <th>{t("ctxEstTokens")}</th>
                <th className="r">{t("ctxShare")}</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((r) => (
                <tr key={r.label}>
                  <td>{r.label}</td>
                  <td className="calls">
                    <span className="bar-track inline" aria-hidden>
                      <i style={{ width: `${Math.max(2, Math.round((r.tokens / max) * 100))}%` }} />
                    </span>
                    <span className="mono">{compact(r.tokens)}</span>
                  </td>
                  <td className="r mono">{share(r.tokens, latest)}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <p className="note">{t("ctxFillsNote")}</p>
        </section>
      )}
      {c.compactions.length > 0 && (
        <section>
          <h3 className="out-title">{t("ctxCompactions", { n: c.compactions.length })}</h3>
          <ul className="out">
            {c.compactions.map((x, i) => (
              <li key={i}>
                <span className="mono">{x.at === null ? "—" : hhmm(x.at, tz)}</span>
                <span className="chip">{t(x.automatic ? "ctxAuto" : "ctxManual")}</span>
                {x.before !== null && x.after !== null && <span className="mono">{compact(x.before)} → {compact(x.after)}</span>}
              </li>
            ))}
          </ul>
        </section>
      )}
    </>
  );
}

const share = (n: number, of: number) => `${((n / of) * 100).toFixed(n / of < 0.1 ? 1 : 0)}%`;

export function ContextView({ trace, sessionId }: { trace: SessionTrace; sessionId: string }) {
  const [details, setDetails] = useState<SessionContext | null>(null);
  useEffect(() => {
    setDetails(null);
    let live = true;
    // The sizes stand without it, so an error only leaves the details out.
    api.sessionContext(sessionId).then((v) => live && setDetails(v)).catch(() => undefined);
    return () => {
      live = false;
    };
  }, [sessionId]);
  const limit = details?.window ?? null;
  const subs = new Set(trace.actors.filter((a) => a.actor_kind === "known").map((a) => a.actor_id));
  const main = trace.points.filter((p) => p.context !== null && !subs.has(p.actor_id ?? ""));
  const all = trace.points.filter((p) => p.context !== null);
  if (main.length === 0) return <p className="muted">{t("ctxNone")}</p>;
  const peak = Math.max(...main.map((p) => p.context!));
  const last = main[main.length - 1].context!;
  const cacheRead = all.reduce((n, p) => n + (p.cache_read ?? 0), 0);
  const total = all.reduce((n, p) => n + p.context!, 0);
  const w = 720;
  const h = 150;
  const x = (i: number) => (main.length === 1 ? w / 2 : (i / (main.length - 1)) * w);
  const y = (v: number) => h - 4 - (v / peak) * (h - 12);
  const path = main.map((p, i) => `${i === 0 ? "M" : "L"}${x(i).toFixed(1)},${y(p.context!).toFixed(1)}`).join(" ");
  const drops = main.flatMap((p, i) => (i > 0 && p.context! < main[i - 1].context! * 0.5 ? [i] : []));
  return (
    <div>
      <dl className="facts">
        <div>
          <dd>{compact(peak)}{limit !== null && <small> · {share(peak, limit)}</small>}</dd>
          <dt>{t("ctxPeak")}</dt>
        </div>
        <div>
          <dd>{compact(last)}{limit !== null && <small> · {share(last, limit)}</small>}</dd>
          <dt>{t("ctxLast")}</dt>
        </div>
        {limit !== null && (
          <div title={t(details!.window_recorded ? "ctxWindowRecorded" : "ctxWindowDocumented")}>
            <dd>{compact(limit)}</dd>
            <dt>{t("ctxWindow")}</dt>
          </div>
        )}
        <div>
          <dd>{main.length}</dd>
          <dt>{t("ctxRequests")}</dt>
        </div>
        <div>
          <dd>{total > 0 ? `${Math.round((cacheRead / total) * 100)}%` : "—"}</dd>
          <dt>{t("ctxCached")}</dt>
        </div>
      </dl>
      <figure className="context-chart" aria-label={t("ctxAria", { peak: compact(peak), n: main.length })}>
        <svg viewBox={`0 0 ${w} ${h}`} width="100%" aria-hidden="true">
          <path d={`${path} L${x(main.length - 1)},${h} L${x(0)},${h} Z`} className="ctx-area" />
          <path d={path} className="ctx-line" />
          {drops.map((i) => (
            <circle key={i} cx={x(i)} cy={y(main[i].context!)} r={4} className="ctx-drop">
              <title>{t("ctxDrop")}</title>
            </circle>
          ))}
        </svg>
        <figcaption className="note">{t("ctxNote")} {details && t(limit === null ? "ctxWindowUnknown" : details.window_recorded ? "ctxWindowRecorded" : "ctxWindowDocumented")}</figcaption>
      </figure>
      {details && <ContextDetails c={details} tz={trace.timezone} />}
    </div>
  );
}

/** A count and its share of all calls. */
function Share({ n, of }: { n: number; of: number }) {
  return <td className="r mono">{n === 0 ? "—" : `${n} · ${share(n, of)}`}</td>;
}

export const DECIDER = { you: "permYou", auto_check: "permAutoCheck", rule: "permRule", safety: "permSafety", hook: "permHook", mode: "permMode", other: "permOther" } as const;

/** Who let the calls of a session through, who stopped them, and what was stopped. */
function Permissions({ trace, outcomes }: { trace: SessionTrace; outcomes: SessionOutcomes }) {
  const names = new Map(trace.tools.map((x) => [x.call, x.name]));
  return (
    <>
      <h3>{t("permTitle")}</h3>
      <table className="data tools-table">
        <thead>
          <tr>
            <th>{t("permBy")}</th>
            <th className="r">{t("permAllowed")}</th>
            <th className="r">{t("permStopped")}</th>
          </tr>
        </thead>
        <tbody>
          {outcomes.decisions.map((d) => (
            <tr key={d.by}>
              <td>{t(DECIDER[d.by])}</td>
              <td className="r mono">{d.allowed}</td>
              <td className="r mono">{d.stopped}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="note">{t("permNote")}</p>
      {outcomes.stopped.length > 0 && (
        <>
          <h3>{t("permStoppedTitle")}</h3>
          <table className="data tools-table">
            <tbody>
              {outcomes.stopped.map((x) => (
                <tr key={x.call}>
                  <td className="mono">{names.get(x.call) ?? "–"}</td>
                  <td>{t(DECIDER[x.by])}</td>
                  <td>{x.category?.replace(/_/g, " ")}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </>
  );
}

export function ToolsView({ trace, outcomes }: { trace: SessionTrace; outcomes: SessionOutcomes | null }) {
  const bad = byCall(outcomes);
  const count = (name: string, kind: string, out: (o: Outcome) => boolean) =>
    trace.tools.filter((x) => {
      const o = x.name === name && x.kind === kind && x.call ? bad?.get(x.call) : undefined;
      return o !== undefined && out(o);
    }).length;
  if (trace.tool_summary.length === 0) return <p className="muted">{t("toolsNone")}</p>;
  const max = Math.max(...trace.tool_summary.map((x) => x.calls));
  return (
    <div>
      <table className="data tools-table">
        <thead>
          <tr>
            <th>{t("tabTools")}</th>
            <th>{t("toolsKind")}</th>
            <th>{t("toolsCalls")}</th>
            {bad && <th className="r">{t("toolsFailed")}</th>}
            {bad && <th className="r">{t("toolsStopped")}</th>}
          </tr>
        </thead>
        <tbody>
          {trace.tool_summary.map((x) => (
            <tr key={`${x.kind}:${x.name}`}>
              <td className="mono">{x.name}</td>
              <td>{t(CAT_LABEL[toolCategory(x.name, x.kind)])}</td>
              <td className="calls">
                <span className="bar-track inline" aria-hidden>
                  <i style={{ width: `${Math.max(3, Math.round((x.calls / max) * 100))}%` }} />
                </span>
                <span className="mono">{x.calls}</span>
              </td>
              {bad && <Share n={count(x.name, x.kind, (o) => o === "failed")} of={x.calls} />}
              {bad && <Share n={count(x.name, x.kind, (o) => o !== "failed")} of={x.calls} />}
            </tr>
          ))}
        </tbody>
      </table>
      <p className="note">{t(bad ? "toolsNote" : outcomes?.supported === false ? "outUnsupported" : "toolsNoteNone")}</p>
      {outcomes && outcomes.decisions.length > 0 && <Permissions trace={trace} outcomes={outcomes} />}
    </div>
  );
}
