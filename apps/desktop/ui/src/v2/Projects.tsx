import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorText } from "../api";
import { agentHint, agentSum, agentTime, ago, branchesN, sessionsN, compact, duration, estimate, modelName, providerName, sessionTokens, spanLabel } from "../format";
import { t } from "../i18n";
import { periodLabel, type Scope } from "../nav";
import { ChatView, type ChatJump } from "../Chat";
import { SessionDetail } from "../SessionDetail";
import { CostTab } from "../SessionCost";
import { HooksSection } from "../SessionHooks";
import { FilesView } from "../SessionFiles";
import { ContextView, ToolsView, TraceView, useAbout, useOutcomes, useTrace } from "../SessionInsights";
import type { CostView, NoticePrefs, ProjectEntry, ProjectOverview, SessionDay, SessionList, TargetEntry, TargetOverview, TargetSession } from "../types";
import { Stat } from "./ui";

const SCOPES: Scope[] = ["day", "week", "month"];
const SCOPE_LABEL = { day: "scopeDay", week: "scopeWeek", month: "scopeMonth" } as const;

type Tab = "overview" | "chat" | "files" | "trace" | "context" | "tools" | "cost";
type View = "projects" | "targets";
const KIND_LABEL = { project: "kindProject", category: "kindCategory", label: "kindLabel", repository: "kindRepository" } as const;

/** A row of the list: a project or a target. */
interface Row {
  key: string;
  title: string;
  elapsed: number;
  sum: number;
  cost: CostView;
  last_at: number | null;
  session_ids: string[];
  /** Also searched. */
  words: string[];
  project?: ProjectEntry;
  target?: TargetEntry;
}

function targetTitle(e: TargetEntry): string {
  if (e.kind === "conflicting") return t("targetConflicting");
  if (e.kind === "unattributed") return t("targetUnattributed");
  return e.label || t("targetDeleted");
}

const projectRow = (e: ProjectEntry): Row => ({
  key: e.key, title: entryTitle(e), elapsed: e.elapsed_ms, sum: e.agent_ms, cost: e.cost, last_at: e.last_at,
  session_ids: e.session_ids, words: [...e.repositories.map((r) => r.label), ...e.branches], project: e,
});
const targetRow = (e: TargetEntry): Row => ({
  key: e.key, title: targetTitle(e), elapsed: e.elapsed_ms, sum: e.agent_ms, cost: e.cost, last_at: e.last_at,
  session_ids: e.sessions.map((s) => s.session_id), words: [], target: e,
});

function entryTitle(e: ProjectEntry): string {
  return e.kind === "none" ? t("projectOther") : e.label;
}

/** Mutes the notices about one project's sessions, or lets them come again. */
function MuteButton({ entry }: { entry: ProjectEntry }) {
  const [prefs, setPrefs] = useState<NoticePrefs | null>(null);
  useEffect(() => {
    void api.getNoticePrefs().then(setPrefs).catch(() => setPrefs(null));
  }, [entry.key]);
  if (!prefs) return null;
  const muted = prefs.muted.some((m) => m.key === entry.key);
  const toggle = () => {
    const rest = prefs.muted.filter((m) => m.key !== entry.key);
    const next = { ...prefs, muted: muted ? rest : [...rest, { key: entry.key, label: entry.label }] };
    // Shown only once it is saved.
    void api.setNoticePrefs(next).then(() => setPrefs(next)).catch(() => {});
  };
  return <button className="btn s" title={t("muteHint")} onClick={toggle}>{t(muted ? "unmuteNotices" : "muteNotices")}</button>;
}

/** A session of the project, laid out in full: overview, chat, files, trace, context, tools. */
function SessionPage({ s, list, onBack, backLabel }: { s: SessionDay; list: SessionList; onBack: () => void; backLabel: string }) {
  const [tab, setTab] = useState<Tab>("overview");
  const [jump, setJump] = useState<ChatJump | null>(null);
  const needsTrace = tab === "trace" || tab === "context" || tab === "tools";
  useEffect(() => (setTab("overview"), setJump(null)), [s.session_id]);
  const { trace, error } = useTrace(s.session_id, needsTrace);
  const outcomes = useOutcomes(s.session_id, tab === "trace" || tab === "tools");
  const about = useAbout(s.session_id);
  const names = useMemo(() => new Map((about?.agents ?? []).flatMap((a) => (a.label ? [[a.agent, a.label] as const] : []))), [about]);
  const toChat = (j: ChatJump) => (setJump(j), setTab("chat"));
  return (
    <div className="body">
      <div>
        <button className="btn s" onClick={onBack}>‹ {backLabel}</button>
      </div>
      <header>
        <h2 className="pj-title">{s.label ?? t("noWorkingDir")}</h2>
        {about?.title && <p className="pj-about" title={t(about.title_by_you ? "titleByYou" : "titleByClaude")}>{about.title}</p>}
        <div className="vnote mono">{s.native_session_id}</div>
        {about && (about.worktree_path || about.pull_requests.length > 0) && (
          <div className="chips pj-links">
            {about.worktree_path && <span className="chip" title={about.worktree_path}>{t("worktreeChip", { name: about.worktree_branch ?? about.worktree_path.split("/").pop()! })}</span>}
            {about.pull_requests.slice(-8).map((p) => (
              <button key={`${p.repository}#${p.number}`} className="chip" title={t("prOpen")} onClick={() => void api.openPullRequest(s.session_id, p.repository, p.number).catch(() => undefined)}>
                {p.repository.split("/")[1]}#{p.number}
              </button>
            ))}
            {about.pull_requests.length > 8 && <span className="vnote">{t("prMore", { n: about.pull_requests.length - 8 })}</span>}
          </div>
        )}
      </header>
      <div className="seg" role="group" aria-label={t("tabsAria")} style={{ alignSelf: "flex-start" }}>
        {(["overview", "chat", "files", "trace", "context", "tools", "cost"] as const).map((k) => (
          <button key={k} aria-pressed={tab === k} onClick={() => (setTab(k), setJump(null))}>
            {t(({ overview: "tabOverview", chat: "tabChat", files: "tabFiles", trace: "tabTrace", context: "tabContext", tools: "tabTools", cost: "tabCost" } as const)[k])}
          </button>
        ))}
      </div>
      <div className="panel">
        {tab === "overview" && <SessionDetail s={s} tz={list.timezone} pricing={list.pricing} range />}
        {tab === "chat" && <ChatView key={`${s.session_id}/${jump?.agent ?? ""}/${jump?.call ?? ""}`} sessionId={s.session_id} jump={jump} names={names} />}
        {tab === "files" && <FilesView sessionId={s.session_id} onChat={toChat} />}
        {needsTrace && error && <p className="vnote">{error}</p>}
        {needsTrace && !error && !trace && <p className="vnote">…</p>}
        {tab === "trace" && trace && <TraceView trace={trace} outcomes={outcomes} about={about} onChat={toChat} />}
        {tab === "context" && trace && <ContextView trace={trace} sessionId={s.session_id} />}
        {tab === "tools" && trace && <ToolsView trace={trace} outcomes={outcomes} />}
        {tab === "tools" && trace && <HooksSection sessionId={s.session_id} />}
        {tab === "cost" && <CostTab sessionId={s.session_id} />}
      </div>
    </div>
  );
}

/**
 * Projects or targets on the left, the sessions of the chosen one on the
 * right. Projects go by repository; targets follow the bindings (T-0045), so
 * there a session can be in several rows, each with its part of the figures.
 */
export function Projects({
  from,
  to,
  scope,
  anchor,
  canPrev,
  canNext,
  reloadKey,
  focusSession,
  onScope,
  onShift,
  onError,
}: {
  from: string;
  to: string;
  scope: Scope;
  anchor: string;
  canPrev: boolean;
  canNext: boolean;
  reloadKey: unknown;
  focusSession: string | null;
  onScope: (s: Scope) => void;
  onShift: (dir: -1 | 1) => void;
  onError: (text: string) => void;
}) {
  const [view, setView] = useState<View>("projects");
  const [overview, setOverview] = useState<ProjectOverview | null>(null);
  const [targets, setTargets] = useState<TargetOverview | null>(null);
  const [list, setList] = useState<SessionList | null>(null);
  const [sel, setSel] = useState<string | null>(null);
  const [session, setSession] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [now] = useState(Date.now());

  useEffect(() => {
    let live = true;
    Promise.all([api.projectOverview(from, to), api.targetOverview(from, to), api.sessions(from, to)])
      .then(([o, g, l]) => live && (setOverview(o), setTargets(g), setList(l)))
      .catch((e) => live && onError(errorText(e)));
    return () => {
      live = false;
    };
  }, [from, to, reloadKey]); // eslint-disable-line react-hooks/exhaustive-deps

  // Arriving from a session card: open the project that holds it, once, not again after every reload.
  const focused = useRef<string | null>(null);
  useEffect(() => {
    if (!focusSession || !overview || focused.current === focusSession) return;
    focused.current = focusSession;
    const e = overview.entries.find((x) => x.session_ids.includes(focusSession));
    if (e) {
      setView("projects");
      setSel(e.key);
      setSession(focusSession);
    }
  }, [focusSession, overview]);

  const rows = useMemo<Row[]>(
    () => (view === "projects" ? (overview?.entries ?? []).map(projectRow) : (targets?.entries ?? []).map(targetRow)),
    [view, overview, targets],
  );
  const entries = useMemo(() => {
    const q = query.trim().toLowerCase();
    return rows.filter((e) => !q || [e.title, ...e.words].some((x) => x.toLowerCase().includes(q)));
  }, [rows, query]);
  const current = rows.find((e) => e.key === sel) ?? entries[0] ?? null;
  const maxAgent = Math.max(1, ...entries.map((e) => e.elapsed));
  const sessions = useMemo(() => {
    if (!current || !list) return [];
    const ids = new Set(current.session_ids);
    return list.sessions.filter((s) => ids.has(s.session_id));
  }, [current, list]);
  const parts = useMemo(() => new Map<string, TargetSession>((current?.target?.sessions ?? []).map((p) => [p.session_id, p])), [current]);
  const open = sessions.find((s) => s.session_id === session) ?? null;

  const picker = (
    <div className="pj-list-head">
      <h1>{t("projectsTitle")}</h1>
      <div className="seg" role="group" aria-label={t("viewAria")}>
        {(["projects", "targets"] as const).map((v) => (
          <button key={v} aria-pressed={view === v} onClick={() => (setView(v), setSel(null), setSession(null))}>{t(v === "projects" ? "projectsTitle" : "viewTargets")}</button>
        ))}
      </div>
      <input type="search" className="pj-search" placeholder={t(view === "projects" ? "projectsSearch" : "targetsSearch")} aria-label={t(view === "projects" ? "projectsSearch" : "targetsSearch")} value={query} onChange={(e) => setQuery(e.target.value)} />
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
    </div>
  );

  return (
    <div className="pj">
      <aside className="pj-list" aria-label={t("projectsTitle")}>
        {picker}
        <div className="pj-items">
          {entries.map((e) => (
            <button key={e.key} className="pj-item" aria-current={current?.key === e.key ? "true" : undefined} onClick={() => (setSel(e.key), setSession(null))}>
              <span className="t">
                <b>{e.title}</b>
                <span className="mono">{e.cost.amount_nano === null ? "—" : estimate(e.cost, overview!.pricing.currency)}</span>
              </span>
              <span className="m">
                <span className="mono" title={agentHint(e)}>{duration(e.elapsed)}</span>
                <span>{sessionsN(e.session_ids.length)}</span>
                <span>{e.last_at ? ago(e.last_at, now) : ""}</span>
              </span>
              <span className="meter" aria-hidden><i style={{ width: `${Math.max(2, (e.elapsed / maxAgent) * 100)}%` }} /></span>
            </button>
          ))}
          {overview && entries.length === 0 && (
            <div className="vempty" style={{ margin: "2rem 1rem" }}>
              <h2>{t(view === "projects" ? "projectsNone" : "targetsNone")}</h2>
              <p>{t("projectsNoneHint")}</p>
            </div>
          )}
        </div>
      </aside>
      <div className="pj-detail">
        {!current || !list || !overview ? (
          <div className="body" aria-busy={!overview} />
        ) : open ? (
          <SessionPage s={open} list={list} onBack={() => setSession(null)} backLabel={current.title} />
        ) : (
          <>
            <header className="pj-head">
              <div className="pj-headrow">
                <h2 className="pj-title">{current.title}</h2>
                {current.project && current.project.kind !== "none" && <MuteButton entry={current.project} />}
              </div>
              <div className="chips">
                {current.project?.repositories.map((r) => (
                  <span key={r.key} className="chip mono">{r.key}</span>
                ))}
                {current.project && current.project.branches.length > 0 && <span className="chip">{branchesN(current.project.branches.length)}</span>}
                {current.target && current.target.kind in KIND_LABEL && <span className="chip">{t(KIND_LABEL[current.target.kind as keyof typeof KIND_LABEL])}</span>}
                {(current.project?.providers ?? [...new Set(sessions.map((s) => s.provider))]).map((p) => (
                  <span key={p} className="chip">{providerName(p)}</span>
                ))}
              </div>
              {current.target && (
                <p className="vnote">
                  {t(current.target.kind === "conflicting" ? "targetConflictingHint" : current.target.kind === "unattributed" ? "targetUnattributedHint" : "targetsNote")}
                </p>
              )}
            </header>
            <div className="body">
              <div className="stats">
                <Stat label={t("statAgents")} value={duration(current.elapsed)} note={agentSum(current)} title={agentHint(current)} />
                <Stat label={t("statSessions")} value={String(current.session_ids.length)} />
                <Stat label={t("statCost")} value={current.cost.amount_nano === null ? "—" : estimate(current.cost, overview.pricing.currency)} tone={current.cost.amount_nano === null ? "muted" : undefined} note={current.cost.amount_nano === null ? t("unpricedWord") : undefined} />
                <Stat label={t("lastActive")} value={current.last_at ? ago(current.last_at, now) : "—"} />
              </div>
              <section className="panel" aria-label={t("tabSessions")}>
                <div className="ph"><h2>{t("tabSessions")}</h2></div>
                <table className="t">
                  <thead>
                    <tr>
                      <th>{t("tabSessions")}</th>
                      <th>{t("provider")}</th>
                      <th className="r">{t("execution")}</th>
                      <th className="r">{t("metaTokens")}</th>
                      <th className="r">{t("metaCost")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {sessions.map((s) => {
                      const run = s.actors.flatMap((a) => a.segments);
                      const first = run.length ? Math.min(...run.map((g) => g.start)) : s.first_evidence_at;
                      const last = run.length ? Math.max(...run.map((g) => g.end)) : s.last_evidence_at;
                      const part = parts.get(s.session_id);
                      const time = part ? { elapsed: part.elapsed_ms, sum: part.agent_ms } : agentTime([s]);
                      const cost = part?.cost ?? s.cost;
                      return (
                        <tr key={s.session_id} className="trow" tabIndex={0} onClick={() => setSession(s.session_id)} onKeyDown={(e) => e.key === "Enter" && setSession(s.session_id)}>
                          <td>
                            {s.label ?? t("noWorkingDir")} <span className="vnote mono">{s.git_branch ?? ""}</span>{" "}
                            <span className="vnote mono">{first && last ? spanLabel(first, last, list.timezone) : ""}</span>
                            {part && !part.whole && <span className="chip" style={{ marginLeft: 8 }}>{t("targetPart")}</span>}
                          </td>
                          <td>{providerName(s.provider)} <span className="vnote">{[...new Set(s.usage.filter((u) => u.identified).map((u) => modelName(u.model)))].slice(0, 1).join("")}</span></td>
                          <td className="r mono" title={agentHint(time)}>{duration(time.elapsed)}</td>
                          <td className="r mono">{compact(sessionTokens(part?.usage ?? s.usage))}</td>
                          <td className="r mono">{cost.amount_nano === null ? "—" : estimate(cost, list.pricing.currency)}</td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </section>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
