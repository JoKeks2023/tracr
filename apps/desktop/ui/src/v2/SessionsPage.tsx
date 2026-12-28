import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorText } from "../api";
import { agentTime, compact, duration, estimate, modelName, money, providerName, sessionTokens, spanLabel } from "../format";
import { t } from "../i18n";
import { periodLabel, type Scope } from "../nav";
import { SessionSheet, targetName } from "../SessionSheet";
import type { SessionDay, SessionQuery, SessionSearch, SessionTitle, TargetOption } from "../types";
import { SessionPage, type SessionTab } from "./SessionPage";

/** Minimum estimated cost, in whole currency units (presets, never free text). */
const MIN_COST = [0.1, 1, 5, 10, 50];
const SCOPES: Scope[] = ["day", "week", "month"];
const SCOPE_LABEL = { day: "scopeDay", week: "scopeWeek", month: "scopeMonth" } as const;

type Filters = Omit<SessionQuery, "from" | "to" | "text">;

/** One dropdown over a facet; "" means any. A selected value stays listed even if the facet no longer has it. */
function Pick({ label, value, options, onPick }: { label: string; value: string | null | undefined; options: [string, string][]; onPick: (v: string | null) => void }) {
  const opts = value && !options.some(([v]) => v === value) ? [...options, [value, value] as [string, string]] : options;
  return (
    <label className="sfilter">
      <span className="vnote">{label}</span>
      <select className="ssel" value={value ?? ""} onChange={(e) => onPick(e.target.value === "" ? null : e.target.value)}>
        <option value="">{t("filterAny")}</option>
        {opts.map(([v, l]) => (
          <option key={v} value={v}>{l}</option>
        ))}
      </select>
    </label>
  );
}

/** When it ran within the period, first and last. */
function spanOf(s: SessionDay): [number, number] | null {
  const run = s.actors.flatMap((a) => a.segments);
  const first = run.length ? Math.min(...run.map((g) => g.start)) : s.first_evidence_at;
  const last = run.length ? Math.max(...run.map((g) => g.end)) : s.last_evidence_at;
  return first && last ? [first, last] : null;
}

/**
 * All sessions of the period by project, the chosen one in full next to them
 * (T-0077). The filters are metadata of the period (TRACR-21); the text also
 * searches the titles, which are read from the transcripts and not kept.
 */
export function SessionsPage({
  from,
  to,
  scope,
  anchor,
  canPrev,
  canNext,
  home,
  reloadKey,
  focusSession,
  onScope,
  onShift,
  onError,
  onChanged,
}: {
  from: string;
  to: string;
  scope: Scope;
  anchor: string;
  canPrev: boolean;
  canNext: boolean;
  home: string | null;
  reloadKey: unknown;
  /** Open this one, from a card or a finding. */
  focusSession: string | null;
  onScope: (s: Scope) => void;
  onShift: (dir: -1 | 1) => void;
  onError: (text: string) => void;
  /** After a binding change in the sheet. */
  onChanged: (text: string, error?: boolean) => void;
}) {
  const [filters, setFilters] = useState<Filters>({});
  const [more, setMore] = useState(false);
  const [text, setText] = useState("");
  const [result, setResult] = useState<SessionSearch | null>(null);
  const [found, setFound] = useState<Set<string> | null>(null);
  const [titles, setTitles] = useState<Map<string, SessionTitle>>(new Map());
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState<string | null>(focusSession);
  const [closed, setClosed] = useState<Set<string>>(new Set());
  const [tab, setTab] = useState<SessionTab>("chat");
  const [sheet, setSheet] = useState(false);
  const [targets, setTargets] = useState<TargetOption[]>([]);
  const [bump, setBump] = useState(0);
  const errorRef = useRef(onError);
  errorRef.current = onError;

  useEffect(() => {
    void api.targets().then(setTargets).catch(() => setTargets([]));
  }, []);
  useEffect(() => {
    if (focusSession) setOpen(focusSession);
  }, [focusSession]);

  useEffect(() => {
    let live = true;
    setBusy(true);
    api
      .searchSessions({ from, to, ...filters, text: null })
      .then((r) => live && setResult(r))
      .catch((e) => live && errorRef.current(errorText(e)))
      .finally(() => live && setBusy(false));
    return () => {
      live = false;
    };
  }, [from, to, filters, reloadKey, bump]);

  // The list stands without the titles, so an error only leaves them out.
  useEffect(() => {
    let live = true;
    api.sessionTitles(from, to).then((l) => live && setTitles(new Map(l.map((x) => [x.session_id, x])))).catch(() => undefined);
    return () => {
      live = false;
    };
  }, [from, to, reloadKey]);

  // Typing waits a moment before the backend searches folders, branches and models.
  const typed = text.trim();
  useEffect(() => {
    setFound(null);
    if (!typed) return;
    let live = true;
    const id = setTimeout(() => {
      api
        .searchSessions({ from, to, ...filters, text: typed })
        .then((r) => live && setFound(new Set(r.list.sessions.map((s) => s.session_id))))
        .catch((e) => live && errorRef.current(errorText(e)));
    }, 250);
    return () => {
      live = false;
      clearTimeout(id);
    };
  }, [typed, from, to, filters, reloadKey]);

  const set = (patch: Filters) => setFilters((f) => ({ ...f, ...patch }));
  const active = Object.values(filters).filter((v) => v !== null && v !== undefined).length;
  const list = result?.list ?? null;
  const facets = result?.facets;
  const currency = list?.pricing.currency ?? "USD";

  const groups = useMemo(() => {
    const q = typed.toLowerCase();
    const by = new Map<string, SessionDay[]>();
    for (const s of list?.sessions ?? []) {
      if (q && !found?.has(s.session_id) && !titles.get(s.session_id)?.title?.toLowerCase().includes(q)) continue;
      const name = s.repository_label ?? s.label ?? t("noWorkingDir");
      by.set(name, [...(by.get(name) ?? []), s]);
    }
    return [...by.entries()];
  }, [list, titles, typed, found]);
  const shown = groups.flatMap(([, l]) => l);
  const session = shown.find((s) => s.session_id === open) ?? shown[0] ?? null;
  // A session you jumped to is not hidden in a folded project.
  const folded = (name: string, l: SessionDay[]) => closed.has(name) && !typed && !l.some((s) => s.session_id === focusSession);

  return (
    <div className="pj">
      <aside className="pj-list" aria-label={t("railSessions")} aria-busy={busy}>
        <div className="pj-list-head">
          <div className="pj-headrow">
            <h1>{t("railSessions")}{result && <em className="ecount"> {shown.length === result.total ? result.total : t("ofTotal", { n: shown.length, total: result.total })}</em>}</h1>
            <button className="btn s" aria-expanded={more} onClick={() => setMore((m) => !m)}>{active ? t("filterOn", { n: active }) : t("filterWord")}</button>
          </div>
          <input type="search" className="pj-search" placeholder={t("sessionsFilterHint")} aria-label={t("sessionsFilterHint")} value={text} onChange={(e) => setText(e.target.value)} />
          <div className="seg" role="group" aria-label={t("scopeAria")}>
            {SCOPES.map((s) => (
              <button key={s} aria-pressed={scope === s} onClick={() => onScope(s)}>{t(SCOPE_LABEL[s])}</button>
            ))}
          </div>
          <div className="pager" style={{ justifyContent: "space-between" }}>
            <button aria-label={t("prevPeriod")} disabled={!canPrev} onClick={() => onShift(-1)}>‹</button>
            <span className="lbl">{periodLabel(scope, anchor)}</span>
            <button aria-label={t("nextPeriod")} disabled={!canNext} onClick={() => onShift(1)}>›</button>
          </div>
          {more && (
            <div className="sx-filters">
              <Pick label={t("provider")} value={filters.provider} options={(facets?.providers ?? []).map((p) => [p, providerName(p)])} onPick={(v) => set({ provider: v })} />
              <Pick label={t("projects")} value={filters.project} options={(facets?.projects ?? []).map((p) => [p.id, p.name])} onPick={(v) => set({ project: v })} />
              <Pick label={t("filterBranch")} value={filters.branch} options={(facets?.branches ?? []).map((b) => [b, b])} onPick={(v) => set({ branch: v })} />
              <Pick label={t("filterModel")} value={filters.model} options={(facets?.models ?? []).map((m) => [m, modelName(m)])} onPick={(v) => set({ model: v })} />
              <Pick label={t("filterTool")} value={filters.tool} options={(facets?.tools ?? []).map((x) => [x, x])} onPick={(v) => set({ tool: v })} />
              <Pick label={t("filterBoundTo")} value={filters.bound_to} options={(facets?.bound_to ?? []).map((b) => [b, targetName(b, targets)])} onPick={(v) => set({ bound_to: v })} />
              <Pick label={t("filterSubagents")} value={filters.subagents === true ? "yes" : filters.subagents === false ? "no" : null} options={[["yes", t("filterWithSubagents")], ["no", t("filterWithoutSubagents")]]} onPick={(v) => set({ subagents: v === null ? null : v === "yes" })} />
              <Pick label={t("filterMinCost")} value={filters.min_cost_nano ? String(filters.min_cost_nano) : null} options={MIN_COST.map((c) => [String(Math.round(c * 1e9)), `≥ ${money(Math.round(c * 1e9), currency)}`])} onPick={(v) => set({ min_cost_nano: v === null ? null : Number(v) })} />
              {filters.min_cost_nano ? <p className="vnote">{t("searchUnpricedNote")}</p> : null}
              {active > 0 && <button className="btn s" onClick={() => setFilters({})}>{t("filterReset")}</button>}
            </div>
          )}
        </div>
        <div className="pj-items">
          {groups.map(([name, l]) => (
            <section key={name} aria-label={name}>
              <button className="sx-group" aria-expanded={!folded(name, l)} onClick={() => setClosed((c) => { const n = new Set(c); if (!n.delete(name)) n.add(name); return n; })}>
                <span>{name}</span>
                <em className="ecount">{l.length}</em>
              </button>
              {!folded(name, l) &&
                l.map((s) => {
                  const span = spanOf(s);
                  const about = titles.get(s.session_id);
                  const time = span ? spanLabel(span[0], span[1], list!.timezone) : "";
                  const model = s.usage.find((u) => u.identified && u.model)?.model;
                  return (
                    <button key={s.session_id} className="pj-item" aria-current={session?.session_id === s.session_id ? "true" : undefined} onClick={() => setOpen(s.session_id)}>
                      <span className="t">
                        <b title={about?.title ?? undefined}>{about?.title ?? s.git_branch ?? time}</b>
                        <span className="mono vnote">{s.cost.amount_nano === null ? "—" : estimate(s.cost, currency)}</span>
                      </span>
                      <span className="pj-sub">{[time, duration(agentTime([s]).elapsed), `${compact(sessionTokens(s.usage))} ${t("tokensShort")}`].filter(Boolean).join(" · ")}</span>
                      <span className="chips">
                        <span className="chip">{model ? modelName(model) : providerName(s.provider)}</span>
                        {about?.worktree_branch && <span className="chip" title={t("worktreeChip", { name: about.worktree_branch })}>⑂ {about.worktree_branch}</span>}
                        {about && about.pull_requests.length > 0 && <span className="chip">#{about.pull_requests[about.pull_requests.length - 1]}</span>}
                        {s.compactions > 0 && <span className="chip">{t("compactedN", { n: s.compactions })}</span>}
                      </span>
                    </button>
                  );
                })}
            </section>
          ))}
          {result && shown.length === 0 && (
            <div className="vempty" style={{ margin: "2rem 1rem" }}>
              <h2>{t(active || typed ? "searchNone" : "sessionsEmpty")}</h2>
              <p>{t(active || typed ? "searchNoneHint" : "sessionsEmptyHint")}</p>
            </div>
          )}
        </div>
      </aside>
      <div className="pj-detail sx-detail">
        {session && list && (
          <SessionPage
            key={session.session_id}
            s={session}
            list={list}
            tab={tab}
            onTab={setTab}
            actions={<button className="btn s" onClick={() => setSheet(true)}>{t("sessionAssign")}</button>}
          />
        )}
      </div>
      {sheet && session && list && (
        <SessionSheet
          s={session}
          tz={list.timezone}
          pricing={list.pricing}
          home={home}
          targets={targets}
          onChanged={(msg, err) => (onChanged(msg, err), setBump((b) => b + 1))}
          onClose={() => setSheet(false)}
        />
      )}
    </div>
  );
}
