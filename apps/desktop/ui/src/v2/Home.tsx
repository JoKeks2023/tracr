import { useEffect, useMemo, useState } from "react";
import { api, errorText } from "../api";
import { agentHint, agentSum, agentTime, ago, mergeCost, sessionsN, subagentsN, compact, dayLabel, duration, estimate, hhmm, intervals, modelName, providerName, sessionTokens, spanLabel } from "../format";
import { t } from "../i18n";
import { shiftAnchor } from "../nav";
import type { DayAgents, Fleet, AutostartView, HooksView, Latest, Limits, LiveSession, RegistryEntry, SessionDay, SessionList, SessionStat } from "../types";
import { useQuotaPrefs } from "./quota";
import { Panel, QuotaBar, QuotaRings, QuotaViewSwitch, Stat, clockLabel, windowName } from "./ui";

const HOUR = 3_600_000;
const ACTIVE_MS = 15 * 60_000;
/** When the window opened: the first seconds are spent reading the day, which is not "no activity". */
const OPENED_AT = Date.now();
const WARMUP_MS = 20_000;

/** Your day on one axis: what counted or is unresolved, and when agents ran. */
function DayStrip({ view }: { view: DayAgents }) {
  const human = view.human.atoms.filter((a) => a.status !== "non_work");
  const runs = view.sessions.flatMap((s) => s.actors.flatMap((a) => a.segments.map((g) => [g.start, g.end] as const)));
  const times = [...human.flatMap((a) => [a.start, a.end]), ...runs.flat()];
  if (times.length === 0) return null;
  const start = Math.floor(Math.min(...times) / HOUR) * HOUR;
  const end = Math.max(Math.ceil(Math.max(...times) / HOUR) * HOUR, start + HOUR);
  const pos = (ms: number) => `${(((ms - start) / (end - start)) * 100).toFixed(2)}%`;
  const wid = (a: number, b: number) => `${Math.max(0.3, ((b - a) / (end - start)) * 100).toFixed(2)}%`;
  const count = Math.min(7, Math.round((end - start) / HOUR) + 1);
  const ticks = Array.from({ length: count }, (_, i) => start + (i * (end - start)) / Math.max(1, count - 1));
  const tz = view.timezone;
  return (
    <Panel
      title={t("todayStrip")}
      aside={
        <span className="vlegend">
          <span><i className="sw" style={{ background: "var(--acc)" }} />{t("stripCounted")}</span>
          <span><i className="sw" style={{ background: "var(--warn)" }} />{t("stripUnclear")}</span>
          <span><i className="sw" style={{ background: "var(--dim)" }} />{t("stripAgents")}</span>
        </span>
      }
    >
      <div className="daystrip">
        <div className="dlane">
          <span className="vnote">{t("stripYou")}</span>
          <div className="tr">
            {human.map((a, i) => (
              <i key={i} style={{ left: pos(a.start), width: wid(a.start, a.end), background: a.status === "work" ? "var(--acc)" : "var(--warn)" }} title={`${a.status === "work" ? t("stripCounted") : t("stripUnclear")} · ${hhmm(a.start, tz)}–${hhmm(a.end, tz)} · ${duration(a.end - a.start)}`} />
            ))}
          </div>
        </div>
        <div className="dlane">
          <span className="vnote">{t("stripAgents")}</span>
          <div className="tr">
            {runs.map(([a, b], i) => (
              <i key={i} style={{ left: pos(a), width: wid(a, b), background: "var(--dim)" }} title={`${hhmm(a, tz)}–${hhmm(b, tz)}`} />
            ))}
          </div>
        </div>
        <div className="ticks">
          <i />
          <div className="mono">
            {ticks.map((tk) => (
              <span key={tk} style={{ left: pos(tk) }}>{hhmm(tk, tz)}</span>
            ))}
          </div>
        </div>
      </div>
    </Panel>
  );
}

function spanText(ms: number): string {
  const m = Math.max(0, Math.round(ms / 60_000));
  return m < 60 ? `${m}m` : `${Math.floor(m / 60)}h ${m % 60}m`;
}

/** How long something has lasted: a state, a call. */
function lasting(ms: number): string {
  return ms < 60_000 ? t("underMinute") : spanText(ms);
}

/** `mcp__server__tool` as a person would write it. */
function toolName(name: string): string {
  const m = /^mcp__(.+?)__(.+)$/.exec(name);
  return m ? `${m[1]} · ${m[2]}` : name;
}

/** What the session is doing and since when. The hooks say it best, then Claude's registry; else when it last did something. */
function stateText(live: LiveSession | undefined, reg: RegistryEntry | undefined, last: number | null, now: number): string {
  const [state, since] = live ? [live.state, live.since] : reg?.alive ? [reg.status, reg.status_since] : [null, null];
  if (since !== null) {
    const time = lasting(now - since);
    if (state === "waiting") return t("liveWaiting", { time });
    if (state === "your_turn") return t("liveYourTurn", { time });
    if (state === "working" || state === "busy") return t("liveWorking", { time });
    if (state === "started" || state === "idle") return t("liveReady", { time });
  }
  return last ? ago(last, now) : "";
}

/** Requests per hour of the last 24, oldest first. */
function DayBars({ hours }: { hours: number[] }) {
  const max = Math.max(...hours);
  const label = t("activityDay", { n: hours.reduce((a, b) => a + b, 0) });
  return (
    <svg className="daybars" viewBox="0 0 96 16" preserveAspectRatio="none" role="img" aria-label={label}>
      <title>{label}</title>
      {hours.map((n, i) => {
        // An hour with any activity stays visible next to a busy one.
        const h = n === 0 ? 1 : Math.max(3, (n / max) * 16);
        return <rect key={i} className={n === 0 ? "none" : ""} x={i * 4} y={16 - h} width={3} height={h} />;
      })}
    </svg>
  );
}

const JOBS_SHOWN = 3;

/** What a session has running in the background, the longest-running first. */
function Jobs({ jobs, now }: { jobs: Latest["jobs"]; now: number }) {
  return (
    <ul className="cardjobs" aria-label={t("jobsTitle")} title={t("jobsTitle")}>
      {jobs.slice(0, JOBS_SHOWN).map((j) => {
        const kind = t(j.kind === "agent" ? "jobAgent" : "jobCommand");
        return (
          <li key={j.id}>
            <span className="what" title={j.description ?? undefined}>{j.description ? `${kind}: ${j.description}` : kind}</span>
            <span className="mono">{lasting(now - j.started_at)}</span>
          </li>
        );
      })}
      {jobs.length > JOBS_SHOWN && <li>{t("jobsMore", { n: jobs.length - JOBS_SHOWN })}</li>}
    </ul>
  );
}

function SessionCard({
  s,
  view,
  now,
  live,
  stat,
  reg,
  latest,
  budget,
  waiting,
  fleetAt,
  onOpen,
  onError,
}: {
  s: SessionDay;
  view: DayAgents;
  now: number;
  live?: LiveSession;
  stat?: SessionStat;
  reg?: RegistryEntry;
  latest?: Latest;
  /** What a session may cost in 24 hours; null without a limit. */
  budget: number | null;
  waiting?: boolean;
  /** When the fleet figures were read: the cache life is counted from then. */
  fleetAt: number;
  onOpen: () => void;
  onError: (text: string) => void;
}) {
  const models = [...new Set(s.usage.filter((u) => u.identified).map((u) => modelName(u.model)))];
  const subs = s.actors.filter((a) => a.actor_kind === "known").length;
  const run = s.actors.flatMap((a) => a.segments);
  const first = run.length ? Math.min(...run.map((g) => g.start)) : s.first_evidence_at;
  const last = s.last_evidence_at ?? first;
  const agents = agentTime([s]);
  const [copied, setCopied] = useState(false);
  const ttl = stat ? fleetAt + stat.cache_ttl_left_ms - now : null;
  const cacheLeft = ttl === null ? null : Math.round(ttl / 1000) * 1000;
  const tool = reg?.alive ? latest?.last_tool : null;
  const spent = budget && stat?.cost_day_nano ? stat.cost_day_nano / 1e9 / budget : 0;
  const resumable = !!reg?.cwd && !reg?.alive;
  const [jumping, setJumping] = useState(false);
  const toTerminal = (e: React.MouseEvent) => {
    e.stopPropagation();
    setJumping(true);
    void api
      .showTerminal(s.native_session_id)
      .then((j) => j !== "done" && onError(t(j === "not_allowed" ? "jumpNotAllowed" : "jumpNotFound")))
      .catch((x) => onError(errorText(x)))
      .finally(() => setJumping(false));
  };
  const copyResume = (e: React.MouseEvent) => {
    e.stopPropagation();
    const cmd = `cd '${(reg!.cwd ?? "").replace(/'/g, "'\\''")}' && claude --resume ${s.native_session_id}`;
    void navigator.clipboard?.writeText(cmd).then(() => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    });
  };
  return (
    <div className="card" role="button" tabIndex={0} onClick={onOpen} onKeyDown={(e) => e.key === "Enter" && onOpen()}>
      <div className="t1">
        <b>{s.label ?? t("noWorkingDir")}</b>
        <span className="mono vnote">{stateText(live, reg, last, now)}</span>
      </div>
      {reg?.name && <div className="vnote cardname">{reg.name}</div>}
      {tool && (
        <div className="vnote cardname" title={tool.open ? t("toolOpenHint") : undefined}>
          {tool.open ? t("toolOpen", { name: toolName(tool.name), time: lasting(now - tool.at) }) : t("toolLast", { name: toolName(tool.name), time: ago(tool.at, now) })}
        </div>
      )}
      <div className="chips">
        {latest?.bypass && reg?.alive && <span className="chip hot" title={t("bypassHint")}>{t("bypassMark")}</span>}
        {s.git_branch && <span className="chip mono">{s.git_branch}</span>}
        <span className="chip">{providerName(s.provider)}</span>
        {models.slice(0, 2).map((m) => (
          <span key={m} className="chip">{m}</span>
        ))}
        {subs > 0 && <span className="chip">{subagentsN(subs)}</span>}
        {cacheLeft !== null && (reg?.alive || waiting) && (
          <span className={`chip ${waiting && cacheLeft < 120_000 ? "hot" : ""}`}>
            {cacheLeft <= 0 ? t("cacheExpired") : t("cacheLeft", { time: spanText(cacheLeft) })}
          </span>
        )}
      </div>
      <div className="meters">
        <span>{first && last ? spanLabel(first, last, view.timezone) : ""}</span>
        <span title={agentHint(agents)}>{duration(agents.elapsed)}</span>
        <span>{compact(sessionTokens(s.usage))} {t("metaTokens")}</span>
        {stat?.context_tokens ? <span title={t("contextLast")}>{t("contextShort")} {compact(stat.context_tokens)}</span> : null}
        {stat?.cache_hit != null && <span>{t("cacheShort")} {Math.round(stat.cache_hit * 100)} %</span>}
        <span className="grow" />
        {stat?.cost_last_hour_nano ? <span className="mono vnote" title={t("costPerHour")}>${(stat.cost_last_hour_nano / 1e9).toFixed(2)}/h</span> : null}
        <span className="mono">{s.cost.amount_nano === null ? "—" : estimate(s.cost, view.cost.pricing.currency)}</span>
      </div>
      {reg?.alive && latest && latest.jobs.length > 0 && <Jobs jobs={latest.jobs} now={now} />}
      {reg?.alive && stat && (
        <div className="cardday">
          <DayBars hours={stat.activity} />
          {budget !== null && stat.cost_day_nano !== null && (
            <span className="cardbudget" title={t("budgetHint")}>
              <span className={`bbar ${spent >= 1 ? "bad" : spent >= 0.8 ? "warn" : ""}`}><i style={{ width: `${Math.min(100, spent * 100).toFixed(1)}%` }} /></span>
              <span className="mono">{t("budgetOf", { x: `$${(stat.cost_day_nano / 1e9).toFixed(2)}`, limit: budget })}</span>
            </span>
          )}
        </div>
      )}
      {reg?.alive && reg.terminal && (
        <div className="card-actions">
          {/* Enter on the button must not open the card as well. */}
          <button className="btn s" onClick={toTerminal} onKeyDown={(e) => e.stopPropagation()} disabled={jumping}>{t("toTerminal")}</button>
        </div>
      )}
      {resumable && (
        <div className="card-actions">
          <button className="btn s" onClick={copyResume}>{copied ? t("copied") : t("copyResume")}</button>
        </div>
      )}
    </div>
  );
}

/** The start page: how the day stands, the quota, what needs you, what the agents are doing. */
export function Home({
  day,
  hasData,
  reloadKey,
  limits,
  onOpenSession,
  onOpenWorktime,
  onOpenLimits,
  onOpenSettings,
  onError,
}: {
  day: string;
  hasData: boolean;
  reloadKey: unknown;
  limits: Limits | null;
  onOpenSession: (id: string) => void;
  onOpenWorktime: () => void;
  onOpenLimits: () => void;
  onOpenSettings: () => void;
  onError: (text: string) => void;
}) {
  const { prefs } = useQuotaPrefs();
  const [raw, setRaw] = useState<DayAgents | null>(null);
  const [loaded, setLoaded] = useState(false);
  // Automated sessions (e.g. Codex's auto-review) are not work you do: left out unless asked for.
  const view = useMemo<DayAgents | null>(() => {
    if (!raw || prefs.showAutomated) return raw;
    const sessions = raw.sessions.filter((s) => !s.automated);
    return { ...raw, sessions, cost: { ...raw.cost, identified: mergeCost(sessions.map((s) => s.cost)) } };
  }, [raw, prefs.showAutomated]);
  const [now, setNow] = useState(Date.now());
  const [yesterday, setYesterday] = useState<SessionList | null>(null);
  const [hooks, setHooks] = useState<HooksView | null>(null);
  const [fleet, setFleet] = useState<Fleet | null>(null);
  const [fleetAt, setFleetAt] = useState(Date.now());
  const [autostart, setAutostart] = useState<AutostartView | null>(null);
  useEffect(() => {
    void api.autostartState().then(setAutostart).catch(() => setAutostart(null));
    const left = OPENED_AT + WARMUP_MS - Date.now();
    if (left <= 0) return;
    const id = window.setTimeout(() => setNow(Date.now()), left + 50);
    return () => window.clearTimeout(id);
  }, []);
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(id);
  }, []);
  useEffect(() => {
    if (!hasData) {
      setRaw(null);
      setLoaded(true);
      return;
    }
    let live = true;
    api
      .dayAgents(day)
      .then((v) => live && (setRaw(v), setLoaded(true)))
      .catch((e) => live && (setLoaded(true), onError(errorText(e))));
    return () => {
      live = false;
    };
  }, [day, hasData, reloadKey]); // eslint-disable-line react-hooks/exhaustive-deps

  // Who is working, who needs you: every few seconds once the hooks are on.
  useEffect(() => {
    const read = () => {
      void api.hooksState().then(setHooks).catch(() => setHooks(null));
      void api.fleetState().then((f) => (setFleet(f), setFleetAt(Date.now()))).catch(() => setFleet(null));
    };
    read();
    const id = window.setInterval(read, 5_000);
    return () => window.clearInterval(id);
  }, [reloadKey]);

  useEffect(() => {
    let live = true;
    const y = shiftAnchor("day", day, -1);
    api
      .sessions(y, y)
      .then((l) => live && setYesterday(l))
      .catch(() => live && setYesterday(null));
    return () => {
      live = false;
    };
  }, [day, reloadKey]);

  const sum = useMemo(() => {
    if (!view) return null;
    const snap = view.review?.snapshot;
    // A reviewed day shows its revision only; live changes appear as the difference on the work-time page (GH #31).
    const windows = snap ? snap.intervals.filter((a) => a.status === "unknown").length : view.human.atoms.filter((a) => a.status === "unknown").length;
    const sessions = [...view.sessions].sort((a, b) => (b.last_evidence_at ?? 0) - (a.last_evidence_at ?? 0));
    return {
      counted: snap ? snap.counted_ms : view.human.counted_ms,
      unknown: snap ? snap.unknown_ms : view.human.unknown_ms,
      windows,
      agents: agentTime(sessions),
      sessions,
    };
  }, [view]);

  if (!loaded) return <div className="body" aria-busy="true" />;
  if (!view || !sum) {
    if (!hasData && now - OPENED_AT < WARMUP_MS) {
      return (
        <div className="body" aria-busy="true">
          <p className="vnote">{t("startingUp")}</p>
        </div>
      );
    }
    return (
      <div className="body">
        <div className="vempty">
          <h2>{t("nothingToday")}</h2>
          <p>{t("nothingTodayHint")}</p>
        </div>
      </div>
    );
  }

  const tz = view.timezone;
  // Tightest first: what runs out soonest is what you look at first.
  const windows = [...(limits?.windows ?? [])].sort((a, b) => Number(a.expired) - Number(b.expired) || b.used_percent - a.used_percent);
  const reached = windows.filter((w) => !w.expired && w.used_percent >= 100);
  const hasClaude = view.sessions.some((s) => s.provider === "claude_code");
  const needs: { key: string; color: string; title: string; note: string; action: string; run: () => void }[] = [];
  if (sum.unknown > 0) {
    needs.push({ key: "unclear", color: "var(--warn)", title: t("unclearTitle", { time: duration(sum.unknown) }), note: intervals(sum.windows), action: t("needResolve"), run: onOpenWorktime });
  }
  if (sum.unknown > 0 && autostart?.available && !autostart.enabled) {
    needs.push({ key: "autostart", color: "var(--info)", title: t("needAutostart"), note: t("needAutostartNote"), action: t("needOpen"), run: onOpenSettings });
  }
  for (const w of reached) {
    needs.push({ key: `lim-${w.provider}-${w.window}`, color: "var(--bad)", title: t("needLimit", { name: windowName(w) }), note: w.resets_at ? t("needLimitNote", { time: clockLabel(w.resets_at, tz) }) : "", action: t("needOpen"), run: onOpenLimits });
  }
  if (hasClaude && limits && !limits.claude_tap.installed) {
    needs.push({ key: "tap", color: "var(--info)", title: t("needTap"), note: t("needTapNote"), action: t("needOpen"), run: onOpenLimits });
  }
  if (hasClaude && hooks && !hooks.installed) {
    needs.push({ key: "hooks", color: "var(--info)", title: t("needHooks"), note: t("needHooksNote"), action: t("needOpen"), run: onOpenSettings });
  }
  if (hasClaude && fleet && !fleet.registry_available) {
    needs.push({ key: "registry", color: "var(--info)", title: t("needRegistry"), note: t("needRegistryNote"), action: t("needOpen"), run: onOpenSettings });
  }
  const liveBy = new Map<string, LiveSession>((hooks?.installed ? hooks.live : []).map((l) => [l.session, l]));
  const liveOf = (s: SessionDay) => liveBy.get(s.native_session_id);
  const regBy = new Map<string, RegistryEntry>((fleet?.entries ?? []).map((e) => [e.native_session_id, e]));
  const regOf = (s: SessionDay) => regBy.get(s.native_session_id);
  const statBy = new Map<string, SessionStat>((fleet?.stats ?? []).map((x) => [x.native_session_id, x]));
  const latestBy = new Map<string, Latest>((fleet?.latest ?? []).map((x) => [x.native_session_id, x]));
  const registry = !!fleet?.registry_available;
  const waiting = sum.sessions.filter((s) => ["waiting", "your_turn"].includes(liveOf(s)?.state ?? ""));
  // Working: the hook says so, else Claude's registry says busy, else (no information) recent evidence.
  const isWorking = (s: SessionDay) => {
    const l = liveOf(s);
    if (l) return l.state === "working" || l.state === "started";
    const r = regOf(s);
    if (registry && r) return r.alive && r.status === "busy";
    return !registry && (s.last_evidence_at ?? 0) >= now - ACTIVE_MS;
  };
  const isReady = (s: SessionDay) => registry && !!regOf(s)?.alive && !isWorking(s);
  const active = sum.sessions.filter((s) => !waiting.includes(s) && isWorking(s));
  const ready = sum.sessions.filter((s) => !waiting.includes(s) && !isWorking(s) && isReady(s));
  const earlier = sum.sessions.filter((s) => !waiting.includes(s) && !isWorking(s) && !isReady(s)).slice(0, 8);
  const burn = (fleet?.stats ?? []).reduce((n, x) => n + (x.cost_last_hour_nano ?? 0), 0) / 1e9;
  const response = hooks?.installed ? hooks.response : null;
  const cost = view.cost.identified;

  return (
    <div className="body">
      <div className="stats">
        <Stat label={t("todayCounted")} value={duration(sum.counted)} note={view.review ? t("reviewed") : t("provisional")} />
        <Stat label={t("todayUnclear")} value={duration(sum.unknown)} tone={sum.unknown > 0 ? "warn" : "muted"} note={sum.windows > 0 ? intervals(sum.windows) : undefined} />
        <Stat label={t("todayAgents")} value={duration(sum.agents.elapsed)} note={[sessionsN(view.sessions.length), agentSum(sum.agents)].filter(Boolean).join(" · ")} title={agentHint(sum.agents)} />
        <Stat label={t("statCost")} value={cost.amount_nano === null ? "—" : estimate(cost, view.cost.pricing.currency)} note={[cost.amount_nano === null ? t("unpricedWord") : t("todayCostNote"), yesterday && yesterday.sessions.length > 0 ? t("yesterdayCost", { x: yesterday.cost.amount_nano === null ? "—" : estimate(yesterday.cost, yesterday.pricing.currency) }) : ""].filter(Boolean).join(" · ")} tone={cost.amount_nano === null ? "muted" : undefined} />
        {burn > 0 && <Stat label={t("burnNow")} value={`$${burn.toFixed(2)}/h`} note={t("burnNote")} />}
        {response && response.count > 0 && <Stat label={t("responseTime")} value={spanText(response.mean_ms)} note={t("responseNote", { max: spanText(response.max_ms), n: response.count })} />}
      </div>

      <div className="row2">
        <Panel title={t("quotaTitle")} aside={windows.length > 0 ? <QuotaViewSwitch /> : t("quotaStated")}>
          {windows.length === 0 ? (
            <p className="vnote">
              {t("quotaNone")}. {t("quotaNoneHint")}
            </p>
          ) : (
            prefs.rings ? (
              <QuotaRings windows={windows} />
            ) : (
              <div className="quota">
                {windows.map((w) => (
                  <QuotaBar key={`${w.provider}-${w.window}`} w={w} />
                ))}
              </div>
            )
          )}
        </Panel>
        <Panel title={t("todayNeedsYou")} aside={needs.length > 0 ? String(needs.length) : undefined}>
          {needs.length === 0 && <p className="vnote">{t("needNone")}</p>}
          {needs.map((n) => (
            <div key={n.key} className="need">
              <i className="sdot" style={{ background: n.color }} />
              <div className="t">
                <b>{n.title}</b>
                <div className="vnote">{n.note}</div>
              </div>
              <button className="btn s" onClick={n.run}>{n.action}</button>
            </div>
          ))}
        </Panel>
      </div>

      <div className="board">
        {hooks?.installed && (
          <section className="col" aria-label={t("colWaiting")}>
            <h2><i className="sdot" style={{ background: "var(--bad)" }} />{t("colWaiting")} <em>{waiting.length}</em></h2>
            {waiting.map((s) => <SessionCard key={s.session_id} s={s} view={view} now={now} fleetAt={fleetAt} live={liveOf(s)} stat={statBy.get(s.native_session_id)} reg={regOf(s)} latest={latestBy.get(s.native_session_id)} budget={fleet?.session_budget ?? null} waiting onOpen={() => onOpenSession(s.session_id)} onError={onError} />)}
            {waiting.length === 0 && <p className="vnote">{t("needNone")}</p>}
          </section>
        )}
        <section className="col" aria-label={t("colActive")}>
          <h2><i className="sdot collecting" />{registry || hooks?.installed ? t("colRunning") : t("colActive")} <em>{active.length}</em></h2>
          {active.map((s) => <SessionCard key={s.session_id} s={s} view={view} now={now} fleetAt={fleetAt} live={liveOf(s)} stat={statBy.get(s.native_session_id)} reg={regOf(s)} latest={latestBy.get(s.native_session_id)} budget={fleet?.session_budget ?? null} onOpen={() => onOpenSession(s.session_id)} onError={onError} />)}
          {active.length === 0 && <p className="vnote">{t("boardNone")}</p>}
        </section>
        {registry && (
          <section className="col" aria-label={t("colReady")}>
            <h2><i className="sdot" style={{ background: "var(--info)" }} />{t("colReady")} <em>{ready.length}</em></h2>
            {ready.map((s) => <SessionCard key={s.session_id} s={s} view={view} now={now} fleetAt={fleetAt} live={liveOf(s)} stat={statBy.get(s.native_session_id)} reg={regOf(s)} latest={latestBy.get(s.native_session_id)} budget={fleet?.session_budget ?? null} onOpen={() => onOpenSession(s.session_id)} onError={onError} />)}
          </section>
        )}
        <section className="col" aria-label={t("colEarlier")}>
          <h2><i className="sdot" />{t("colEarlier")} <em>{sum.sessions.length - active.length - waiting.length - ready.length}</em></h2>
          {earlier.map((s) => <SessionCard key={s.session_id} s={s} view={view} now={now} fleetAt={fleetAt} stat={statBy.get(s.native_session_id)} reg={regOf(s)} latest={latestBy.get(s.native_session_id)} budget={fleet?.session_budget ?? null} onOpen={() => onOpenSession(s.session_id)} onError={onError} />)}
        </section>
      </div>

      <DayStrip view={view} />
      <p className="vnote">{dayLabel(day)} · {tz}</p>
    </div>
  );
}
