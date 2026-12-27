import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorText } from "../api";
import { compact, dayLabelYear, modelName, money, sessionsN } from "../format";
import { t } from "../i18n";
import { isoToday, rangeBack } from "../nav";
import { RangeCost } from "../SessionCost";
import type { Analytics, ProjectCost, TokenCount } from "../types";
import { bucketsOf, grainOf, type Bucket, type Grain } from "./buckets";
import { BarList, CostChart, ModelRing, TokenChart, percent } from "./CostChart";
import { Panel, Stat } from "./ui";

const RANGES = ["today", "d7", "d30", "d90", "all", "custom"] as const;
type Range = (typeof RANGES)[number];
/** Days up to today. */
const DAYS: Partial<Record<Range, number>> = { today: 1, d7: 7, d30: 30, d90: 90 };
const RANGE_LABEL = { today: "anToday", d7: "an7", d30: "an30", d90: "an90", all: "anAll", custom: "anCustom" } as const;

const TABS = ["overview", "cache", "models"] as const;
type Tab = (typeof TABS)[number];
const TAB_LABEL = { overview: "tabOverview", cache: "anTabCache", models: "anTabModels" } as const;

const PER = {
  tokens: { day: "anTokensDay", week: "anTokensWeek", month: "anTokensMonth" },
  cache: { day: "anCacheDay", week: "anCacheWeek", month: "anCacheMonth" },
  cost: { day: "costPerDay", week: "anCostWeek", month: "anCostMonth" },
} as const;

/** How many projects the overview names; the list on the left has all of them. */
const TOP = 8;

interface Cost {
  amount_nano: number | null;
  partial: boolean;
}

/** "≥ $4.20", "unpriced", or "—" where there was nothing to price. */
function costText(c: Cost, requests: number, currency: string): string {
  if (c.amount_nano === null) return requests > 0 ? t("unpricedWord") : "—";
  return `${c.partial ? "≥ " : ""}${money(c.amount_nano, currency)}`;
}

/** Added up: what has no price makes the sum a floor, never smaller. */
function sumCost(list: Cost[]): Cost {
  const priced = list.filter((c) => c.amount_nano !== null);
  return { amount_nano: priced.length > 0 ? priced.reduce((a, c) => a + c.amount_nano!, 0) : null, partial: list.some((c) => c.partial) };
}

/** Tokens of some kinds added up; at least that many where a request does not state one of them. */
function sumTokens(...kinds: TokenCount[]): string {
  return `${kinds.some((k) => k.unknown_records > 0) ? "≥ " : ""}${compact(kinds.reduce((a, k) => a + k.sum, 0))}`;
}

const titleOf = (p: { kind: string; label: string }): string => (p.kind === "none" ? t("projectOther") : p.label);

/** Codex does not say what it wrote to the cache. */
function WritesUnknown({ n }: { n: number }) {
  return n > 0 ? <p className="vnote">{t("anWriteUnknown", { n: n.toLocaleString("en-US") })}</p> : null;
}

function Overview({ an, buckets, grain }: { an: Analytics; buckets: Bucket[]; grain: Grain }) {
  const { currency } = an.pricing;
  const { sessions, prompts, requests, tokens } = an.total;
  const cost = sumCost(an.models);
  const all = sumCost(an.projects);
  const rest = an.projects.slice(TOP);
  const share = (p: Cost) => (p.amount_nano === null || !all.amount_nano ? "—" : percent(p.amount_nano / all.amount_nano));
  return (
    <>
      <div className="stats">
        <Stat label={t("statSessions")} value={sessions.toLocaleString("en-US")} />
        <Stat label={t("anPrompts")} value={prompts.toLocaleString("en-US")} note={t("anRequests", { n: requests.toLocaleString("en-US") })} />
        <Stat label={t("costTokens")} value={sumTokens(tokens.input, tokens.output)} note={t("anPlusCache", { x: sumTokens(tokens.cache_read, tokens.cache_write) })} title={t("anTokensHint")} />
        <Stat label={t("statCost")} value={cost.amount_nano === null ? "—" : costText(cost, requests, currency)} tone={cost.amount_nano === null ? "muted" : undefined} note={cost.amount_nano === null ? (requests > 0 ? t("unpricedWord") : undefined) : t("anNotSpend")} />
      </div>
      <Panel title={t(PER.tokens[grain])}>
        <TokenChart title={t(PER.tokens[grain])} kinds={["input", "output"]} buckets={buckets} />
      </Panel>
      <Panel title={t(PER.cache[grain])}>
        <TokenChart title={t(PER.cache[grain])} kinds={["cache_read", "cache_write"]} buckets={buckets} />
        <WritesUnknown n={tokens.cache_write.unknown_records} />
      </Panel>
      <div className={an.project === null ? "an-two" : undefined}>
        {an.project === null && (
          <Panel title={t("anByProject")} aside={t("costEstimated")}>
            <BarList
              format={(n) => money(n, currency)}
              rows={an.projects.slice(0, TOP).map((p) => ({ key: p.key, label: titleOf(p), value: { n: p.amount_nano, floor: p.partial }, aside: share(p) }))}
            />
            {rest.length > 0 && <p className="vnote">{t("anMoreProjects", { n: rest.length, x: costText(sumCost(rest), 1, currency) })}</p>}
          </Panel>
        )}
        <Panel title={t("anModelShare")} aside={t("anShareOfRequests")}>
          <ModelRing models={an.models} />
        </Panel>
      </div>
    </>
  );
}

function Cache({ an, onOpenSession }: { an: Analytics; onOpenSession: (id: string, day: string) => void }) {
  const { cache } = an;
  // Models without a price are in neither sum: the rest is a floor, and nothing is not zero.
  const priced = an.models.filter((m) => m.amount_nano !== null).length;
  const cost = (nano: number) => `${priced < an.models.length ? "≥" : "≈"} ${money(nano, an.pricing.currency)}`;
  const noWrites = an.total.tokens.cache_write.unknown_records === an.total.requests;
  const cold = { n: cache.cold_requests.toLocaleString("en-US"), tokens: compact(cache.cold_tokens) };
  return (
    <>
      <div className="stats">
        <Stat label={t("cacheHit")} value={cache.hit_ratio === null ? "—" : percent(cache.hit_ratio)} note={t("anOfInput")} />
        <Stat label={t("anWrites5m")} value={noWrites ? "—" : compact(cache.write_5m_tokens)} note={t("costTokens")} />
        <Stat label={t("anWrites1h")} value={noWrites ? "—" : compact(cache.write_1h_tokens)} note={cache.write_untiered_tokens > 0 ? t("anWritesOther", { x: compact(cache.write_untiered_tokens) }) : t("costTokens")} />
        <Stat label={t("cacheSaved")} value={priced === 0 ? "—" : cost(cache.saved_nano)} note={t(priced === 0 && an.models.length > 0 ? "unpricedWord" : "anEstimate")} />
      </div>
      <WritesUnknown n={an.total.tokens.cache_write.unknown_records} />
      <Panel title={t("anCold")} aside={t("anEstimate")}>
        <p>{cache.cold_requests === 0 ? t("anColdNone") : priced === 0 ? t("anColdUnpriced", cold) : t("cacheColdNote", { ...cold, extra: money(cache.cold_extra_nano, an.pricing.currency) })}</p>
        <p className="vnote">{t("anColdHint")}</p>
      </Panel>
      <Panel title={t("anWorst")} aside={t("anWorstAside")}>
        {cache.worst_sessions.length === 0 ? (
          <p className="vnote">{t("anWorstNone")}</p>
        ) : (
          <table className="t">
            <thead>
              <tr>
                <th>{t("tabSessions")}</th>
                <th>{t("anLastDay")}</th>
                <th className="r">{t("anInputTokens")}</th>
                <th className="r">{t("cacheHit")}</th>
              </tr>
            </thead>
            <tbody>
              {cache.worst_sessions.map((s) => (
                <tr key={s.session_id} className="trow" onClick={() => onOpenSession(s.session_id, s.day)}>
                  <td><button className="an-open" title={t("anOpenSession")}>{s.label ?? t("noWorkingDir")}</button></td>
                  <td>{dayLabelYear(s.day)}</td>
                  <td className="r mono">{compact(s.tokens)}</td>
                  <td className="r mono">{percent(s.hit_ratio)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Panel>
    </>
  );
}

function Models({ an, buckets, grain }: { an: Analytics; buckets: Bucket[]; grain: Grain }) {
  const { currency } = an.pricing;
  const w = an.what_if;
  return (
    <>
      <Panel title={t(PER.cost[grain])} aside={t("anEstimate")}>
        <CostChart title={t(PER.cost[grain])} buckets={buckets} currency={currency} />
      </Panel>
      <Panel title={t("costByModel")}>
        <table className="t">
          <thead>
            <tr>
              <th>{t("costModel")}</th>
              <th className="r">{t("costRequests")}</th>
              <th className="r">{t("costTokens")}</th>
              <th className="r">{t("costEstimated")}</th>
            </tr>
          </thead>
          <tbody>
            {an.models.map((m) => (
              <tr key={m.model}>
                <td>{modelName(m.model)}</td>
                <td className="r mono">{m.records.toLocaleString("en-US")}</td>
                <td className="r mono">{compact(m.tokens)}</td>
                <td className="r mono">{costText(m, m.records, currency)}</td>
              </tr>
            ))}
          </tbody>
        </table>
        {an.models.length === 0 && <p className="vnote">{t("anNoUsage")}</p>}
        {w && (
          <div className="hint">
            {t("whatIf", {
              model: modelName(w.to_model),
              saving: `${w.partial || w.saving_nano < 0 ? "≥ " : ""}${money(Math.abs(w.saving_nano), currency)}`,
              dir: w.saving_nano >= 0 ? t("whatIfLess") : t("whatIfMore"),
            })}
          </div>
        )}
        <p className="vnote">{t("costNote")}</p>
      </Panel>
      <Panel title={t("costFor")}>
        <RangeCost from={an.from} to={an.to} project={an.project} />
      </Panel>
    </>
  );
}

/** From and to, applied as soon as they are a range within the recorded days. */
function CustomRange({ value, oldest, onChange }: { value: [string, string]; oldest: string; onChange: (r: [string, string]) => void }) {
  const [draft, setDraft] = useState(value);
  const today = isoToday();
  const valid = ([a, b]: [string, string]) => a !== "" && b !== "" && a >= oldest && a <= b && b <= today;
  const set = (next: [string, string]) => {
    setDraft(next);
    if (valid(next)) onChange(next);
  };
  return (
    <div className="an-custom">
      <label>
        {t("anFrom")} <input type="date" className="sinput" value={draft[0]} min={oldest} max={draft[1] || today} onChange={(e) => set([e.target.value, draft[1]])} />
      </label>
      <label>
        {t("anTo")} <input type="date" className="sinput" value={draft[1]} min={draft[0] || oldest} max={today} onChange={(e) => set([draft[0], e.target.value])} />
      </label>
      {!valid(draft) && <span className="vnote" role="status">{t("anBadRange", { from: dayLabelYear(oldest) })}</span>}
    </div>
  );
}

/**
 * Usage and estimated cost over a range, for all projects or one of them
 * (T-0079). Every figure on the right is of the chosen range and project; the
 * list on the left always has every project of the range.
 */
export function AnalyticsPage({ oldest, reloadKey, onOpenSession, onError }: {
  /** The first day with data, if there is any. */
  oldest: string | undefined;
  reloadKey: unknown;
  onOpenSession: (id: string, day: string) => void;
  onError: (text: string) => void;
}) {
  const today = isoToday();
  const first = oldest && oldest < today ? oldest : today;
  const [range, setRange] = useState<Range>("d7");
  const [custom, setCustom] = useState<[string, string] | null>(null);
  const [project, setProject] = useState<Pick<ProjectCost, "key" | "kind" | "label"> | null>(null);
  const [tab, setTab] = useState<Tab>("overview");
  const [query, setQuery] = useState("");
  const [an, setAn] = useState<Analytics | null>(null);
  const [busy, setBusy] = useState(true);

  const days = DAYS[range];
  const [from, to]: [string, string] = days !== undefined ? rangeBack(days) : range === "custom" && custom ? custom : [first, today];
  const key = project?.key ?? null;
  const pick = (r: Range) => {
    // The custom range starts as the one that was shown.
    if (r === "custom") setCustom([from < first ? first : from, to]);
    setRange(r);
  };

  const asked = useRef(0);
  useEffect(() => {
    const mine = ++asked.current;
    setBusy(true);
    api
      .analytics(from, to, key)
      .then((a) => mine === asked.current && setAn(a))
      .catch((e) => mine === asked.current && onError(errorText(e)))
      .finally(() => mine === asked.current && setBusy(false));
    return () => void (asked.current += 1);
  }, [from, to, key, reloadKey]); // eslint-disable-line react-hooks/exhaustive-deps

  const grain = grainOf(an?.days.length ?? 1);
  const buckets = useMemo(() => (an ? bucketsOf(an.days, grain) : []), [an, grain]);
  const currency = an?.pricing.currency ?? "USD";
  // The chosen project stays in the list, also in a range without it.
  const listed = an?.projects ?? [];
  const projects = !project || !an || listed.some((p) => p.key === project.key) ? listed : [...listed, { ...project, sessions: 0, requests: 0, amount_nano: null, partial: false }];
  const q = query.trim().toLowerCase();
  const shown = projects.filter((p) => !q || titleOf(p).toLowerCase().includes(q));
  const all = sumCost(listed);
  const most = Math.max(1, ...listed.map((p) => p.amount_nano ?? 0));
  const requests = listed.reduce((a, p) => a + p.requests, 0);

  const item = (k: string | null, title: string, c: Cost, n: number, width: number, onClick: () => void, hint?: string) => (
    <button key={k ?? ""} className="pj-item" aria-current={key === k ? "true" : undefined} title={hint} onClick={onClick}>
      <span className="t">
        <b>{title}</b>
        <span className="mono">{costText(c, n, currency)}</span>
      </span>
      <span className="meter" aria-hidden>{width > 0 && <i style={{ width: `${Math.max(1, width * 100)}%` }} />}</span>
    </button>
  );

  return (
    <div className="pj an">
      <aside className="pj-list" aria-label={t("anByProject")}>
        <div className="pj-list-head">
          <h2>{t("anByProject")}</h2>
          <input type="search" className="pj-search" placeholder={t("projectsSearch")} aria-label={t("projectsSearch")} value={query} onChange={(e) => setQuery(e.target.value)} />
        </div>
        <div className="pj-items">
          {an && item(null, t("anAllProjects"), all, requests, all.amount_nano ? 1 : 0, () => setProject(null))}
          {shown.map((p) => item(p.key, titleOf(p), p, p.requests, (p.amount_nano ?? 0) / most, () => setProject(p), sessionsN(p.sessions)))}
          {an && q !== "" && shown.length === 0 && <p className="vnote an-none">{t("projectsNone")}</p>}
        </div>
      </aside>
      <div className="pj-detail">
        <header className="pj-head">
          <div className="pj-headrow an-head">
            <div>
              <h1 className="pj-title">{t("railAnalytics")}</h1>
              <div className="vnote">{project ? titleOf(project) : t("anAllProjects")} · {from === to ? dayLabelYear(from) : `${dayLabelYear(from)} – ${dayLabelYear(to)}`}</div>
            </div>
            <div className="seg" role="group" aria-label={t("scopeAria")}>
              {RANGES.map((r) => (
                <button key={r} aria-pressed={range === r} onClick={() => pick(r)}>{t(RANGE_LABEL[r])}</button>
              ))}
            </div>
          </div>
          {range === "custom" && custom && <CustomRange value={custom} oldest={first} onChange={setCustom} />}
          <div className="seg an-tabs" role="group" aria-label={t("anTabsAria")}>
            {TABS.map((k) => (
              <button key={k} aria-pressed={tab === k} onClick={() => setTab(k)}>{t(TAB_LABEL[k])}</button>
            ))}
          </div>
        </header>
        <div className={busy && an ? "body an-busy" : "body"} aria-busy={busy}>
          {an && an.total.sessions === 0 && an.total.requests === 0 ? (
            <div className="vempty">
              <h2>{t("anEmpty")}</h2>
              <p>{t(project ? "anEmptyProject" : "anEmptyHint")}</p>
            </div>
          ) : an && (
            <>
              {tab === "overview" && <Overview an={an} buckets={buckets} grain={grain} />}
              {tab === "cache" && <Cache an={an} onOpenSession={onOpenSession} />}
              {tab === "models" && <Models an={an} buckets={buckets} grain={grain} />}
            </>
          )}
        </div>
      </div>
    </div>
  );
}
