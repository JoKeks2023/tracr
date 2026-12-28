import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, errorText } from "../api";
import { tildify } from "../format";
import { locale, t } from "../i18n";
import { Markdown } from "../Markdown";
import { RangeHooksView } from "../SessionHooks";
import type { Tool } from "../nav";
import type { CanonRecord, EnvHook, EnvItem, EnvOrigin, Environment, Library, LibraryDocument, SetupView, Status } from "../types";
import { AgentModels } from "./AgentModels";
import { Asked } from "./Asked";
import { DocumentView } from "./Document";
import { HealthView } from "./Health";
import { Repos } from "./Repos";
import { Safeguards } from "./Safeguards";
import { Secrets } from "./Secrets";
import { Facts, dateLabel, kb, num, originLabel } from "./setupParts";

export const TOOL_TITLE: Record<Tool, Parameters<typeof t>[0]> = {
  plans: "setupPlans",
  hooks: "envHooks",
  commands: "envCommands",
  mcp: "envMcp",
  skills: "envSkills",
  agents: "envAgents",
  plugins: "envPlugins",
  memory: "envMemory",
  canon: "setupCanon",
  permissions: "envPermissions",
  check: "envCheck",
};

/** One row of the middle column and what it opens on the right. */
interface Entry {
  key: string;
  title: string;
  sub?: string | null;
  side?: string | null;
  /** Rows with the same group stand under one heading. */
  group?: string;
  origin?: EnvOrigin["kind"];
  off?: boolean;
  /** Also searched. */
  words?: string;
  chips?: ReactNode;
  /** Wide content (tables, the check) instead of a text column. */
  body: () => ReactNode;
}

const byName = <T extends { name: string }>(a: T, b: T) => a.name.localeCompare(b.name, locale, { sensitivity: "base" });

/** `-Users-me-projects-shop` as Claude Code names the folder: without the home part. */
function memoryProject(name: string, home: string | null): string {
  const prefix = home ? `${home.replace(/[^A-Za-z0-9]/g, "-")}-` : null;
  return prefix && name.startsWith(prefix) ? name.slice(prefix.length) : name;
}

function OriginChips({ origin, active }: { origin: EnvOrigin; active: boolean }) {
  return (
    <>
      <span className="chip">{originLabel(origin)}</span>
      {!active && <span className="chip">{t("envOff")}</span>}
    </>
  );
}

function items(list: EnvItem[]): Entry[] {
  return [...list].sort(byName).map((i) => ({
    key: i.path,
    title: i.name,
    sub: i.description,
    side: kb(i.bytes),
    origin: i.origin.kind,
    off: !i.active,
    chips: (
      <>
        <OriginChips origin={i.origin} active={i.active} />
        <span className="chip">{t("envLines", { n: num.format(i.lines) })}</span>
        {i.modified_ms !== null && <span className="chip">{t("envModified", { date: dateLabel(i.modified_ms)! })}</span>}
      </>
    ),
    body: () => <DocumentView path={i.path} />,
  }));
}

function documents(list: LibraryDocument[], home: string | null): Entry[] {
  return list.map((d) => ({
    key: d.path,
    title: d.name,
    side: kb(d.bytes),
    group: d.kind === "plan" ? undefined : d.project === null ? t("memYours") : d.kind === "memory_index" || d.kind === "memory_topic" ? t("memAuto", { name: memoryProject(d.project, home) }) : d.project,
    sub: d.kind === "plan" ? dateLabel(d.modified_ms) : t(({ instructions: "envMemGlobal", rule: "envMemRule", memory_index: "memIndex", memory_topic: "memTopic" } as const)[d.kind]),
    chips: (
      <>
        <span className="chip mono">{tildify(d.path, home)}</span>
        {d.modified_ms !== null && <span className="chip">{t("envModified", { date: dateLabel(d.modified_ms)! })}</span>}
      </>
    ),
    body: () => <DocumentView path={d.path} />,
  }));
}

function hookEntries(list: EnvHook[], home: string | null): Entry[] {
  return [...list]
    .sort((a, b) => a.event.localeCompare(b.event))
    .map((h, i) => ({
      key: `${h.file}/${h.event}/${i}`,
      title: h.program ?? h.event,
      sub: h.matcher,
      group: h.event,
      origin: h.origin.kind,
      off: !h.active,
      chips: (
        <>
          <span className="chip">{h.event}</span>
          <OriginChips origin={h.origin} active={h.active} />
          {h.missing && <span className="chip hot">{t("envMissing")}</span>}
        </>
      ),
      body: () => (
        <>
          <Facts
            home={home}
            rows={[
              [t("hookEvent"), h.event],
              [t("hookMatcher"), h.matcher ?? t("hookEvery")],
              [t("hookProgram"), h.program],
              [t("hookTimeout"), h.timeout_s === null ? t("hookDefault") : `${h.timeout_s} s`],
              [t("hookFile"), h.file],
            ]}
          />
          <p className="vnote">{t("envSecrets")}</p>
        </>
      ),
    }));
}

const KIND_COLOR: Record<string, string> = { choice: "var(--info)", constraint: "var(--bad)", convention: "var(--teal)", gotcha: "var(--warn)" };

/** The settled decisions of one repository as cards. */
function CanonCards({ records }: { records: CanonRecord[] }) {
  const [kind, setKind] = useState<string | null>(null);
  const [old, setOld] = useState(false);
  const kinds = [...new Set(records.map((r) => r.kind).filter((k): k is string => k !== null))].sort();
  const shown = records.filter((r) => (old || r.canon) && (kind === null || r.kind === kind));
  return (
    <>
      <div className="doc-bar">
        <div className="seg" role="group" aria-label={t("canonKind")}>
          <button aria-pressed={kind === null} onClick={() => setKind(null)}>{t("envAll")}</button>
          {kinds.map((k) => (
            <button key={k} aria-pressed={kind === k} onClick={() => setKind(k)}>{k}</button>
          ))}
        </div>
        <span className="grow" />
        <label className="ch-focus">
          <input type="checkbox" checked={old} onChange={(e) => setOld(e.target.checked)} />
          {t("canonOld")}
        </label>
      </div>
      {shown.length === 0 && <p className="vnote">{t("envNone")}</p>}
      {shown.map((r, i) => (
        <section key={i} className={`panel canon ${r.canon ? "" : "old"}`} aria-label={r.title}>
          <div className="ph">
            <h2>{r.title}</h2>
            <span className="canon-meta">
              {r.kind && <span className="chip" style={{ color: KIND_COLOR[r.kind] }}>{r.kind}</span>}
              {r.date && <span className="mono">{r.date}</span>}
            </span>
          </div>
          <Markdown text={r.body} mark={(s) => s} />
          {!r.canon && <p className="vnote">{r.superseded_by ? t("canonSuperseded", { title: r.superseded_by }) : t("canonNot")}</p>}
        </section>
      ))}
    </>
  );
}

/**
 * How the agents are set up (T-0016, T-0076): one place per tool in the rail,
 * its entries in the middle, the chosen one in full on the right. Reads, but
 * for the safeguards (T-0085) and the models of subagents (T-0086).
 */
export function SetupPage({ tool, onTool, status, onApproved, onOpenSession, onError }: { tool: Tool; onTool: (tool: Tool) => void; status: Status; onApproved: () => void; onOpenSession: (id: string, day: string) => void; onError: (text: string) => void }) {
  const [env, setEnv] = useState<Environment | null>(null);
  const [lib, setLib] = useState<Library | null>(null);
  const [repos, setRepos] = useState<SetupView | null>(null);
  const [readAt, setReadAt] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [query, setQuery] = useState("");
  const [from, setFrom] = useState<EnvOrigin["kind"] | null>(null);
  const [sel, setSel] = useState<Partial<Record<Tool, string>>>({});
  const home = status.home ?? null;
  const approved = status.approved_config_roots.length > 0;
  const proposed = status.proposed_config_root;

  // The parent's handler changes on every render; reading it through a ref keeps `load` stable.
  const errorRef = useRef(onError);
  errorRef.current = onError;
  const load = useCallback(() => {
    setBusy(true);
    void Promise.all([api.environment().then(setEnv), api.library().then(setLib), api.projectSetup().then(setRepos)])
      .then(() => setReadAt(Date.now()))
      .catch((e) => errorRef.current(errorText(e)))
      .finally(() => setBusy(false));
  }, []);
  useEffect(load, [approved, load]);
  useEffect(() => (setQuery(""), setFrom(null)), [tool]);

  const entries = useMemo<Entry[]>(() => {
    if (!env || !lib) return [];
    switch (tool) {
      case "skills": return items([...env.skills, ...lib.skills]);
      case "commands": return items([...env.commands, ...lib.commands]).map((e) => ({ ...e, title: `/${e.title}` }));
      case "agents": return [{ key: "recent", title: t("amTitle"), sub: t("amSub"), body: () => <AgentModels home={home} onChanged={load} /> }, ...items([...env.agents, ...lib.agents])];
      case "plans": return documents(lib.plans, home);
      case "memory": return documents(lib.memory, home);
      case "hooks":
        return [
          { key: "recent", title: t("permRecent"), sub: t("hookRecentSub"), body: () => <RangeHooksView onError={onError} /> },
          ...hookEntries([...env.hooks, ...lib.hooks], home),
        ];
      case "mcp":
        return [...env.mcp_servers, ...lib.mcp_servers].sort(byName).map((s, i) => ({
          key: `${s.name}/${i}`,
          title: s.name,
          sub: s.target,
          side: s.transport,
          origin: s.origin.kind,
          off: !s.active,
          chips: <OriginChips origin={s.origin} active={s.active} />,
          body: () => (
            <>
              <Facts home={home} rows={[[t("mcpTransport"), s.transport], [t(s.transport === "stdio" ? "hookProgram" : "mcpHost"), s.target], [t("mcpEnv"), s.env_keys.length ? s.env_keys.join(", ") : t("mcpNoEnv")]]} />
              <p className="vnote">{t("envSecrets")}</p>
            </>
          ),
        }));
      case "plugins":
        return [...env.plugins].sort(byName).map((p) => {
          const own = (o: EnvOrigin) => o.kind === "plugin" && o.plugin === p.id;
          const parts: [Tool, { key: string; name: string }[]][] = [
            ["skills", env.skills.filter((x) => own(x.origin)).map((x) => ({ key: x.path, name: x.name }))],
            ["commands", env.commands.filter((x) => own(x.origin)).map((x) => ({ key: x.path, name: `/${x.name}` }))],
            ["agents", env.agents.filter((x) => own(x.origin)).map((x) => ({ key: x.path, name: x.name }))],
          ];
          return {
            key: p.id,
            title: p.name,
            sub: p.description,
            side: p.version,
            off: p.installed && !p.enabled,
            words: p.marketplace,
            chips: (
              <>
                <span className="chip">{p.marketplace}</span>
                {!p.installed && <span className="chip hot">{t("envNotInstalled")}</span>}
                {p.installed && !p.enabled && <span className="chip">{t("envOff")}</span>}
              </>
            ),
            body: () => (
              <>
                {p.description && <p className="doc-lead">{p.description}</p>}
                <Facts home={home} rows={[[t("plugVersion"), p.version], [t("plugFolder"), p.path], [t("plugHolds"), t("envComponents", { s: p.skills, c: p.commands, a: p.agents, h: p.hooks, m: p.mcp_servers })]]} />
                {parts.filter(([, l]) => l.length > 0).map(([to, l]) => (
                  <section key={to}>
                    <h3 className="doc-h">{t(TOOL_TITLE[to])}</h3>
                    <div className="chips">
                      {l.map((x) => (
                        <button key={x.key} className="chip" onClick={() => (setSel((o) => ({ ...o, [to]: x.key })), onTool(to))}>{x.name}</button>
                      ))}
                    </div>
                  </section>
                ))}
              </>
            ),
          };
        });
      case "canon":
        return lib.canons.map((c) => ({
          key: c.path,
          title: c.project,
          sub: t("canonCount", { canon: c.records.filter((r) => r.canon).length, all: c.records.length }),
          words: c.records.map((r) => r.title).join(" "),
          chips: <span className="chip mono">{tildify(c.path, home)}</span>,
          body: () => <CanonCards key={c.path} records={c.records} />,
        }));
      case "permissions":
        return [
          { key: "asked", title: t("permRecent"), sub: t("permRecentSub"), body: () => <Asked /> },
          { key: "safeguards", title: t("sgTitle"), sub: t("sgSub"), body: () => <Safeguards onChanged={load} /> },
          ...(["allow", "ask", "deny"] as const).map((list): Entry => {
            const rules = env.permissions.filter((p) => p.list === list);
            return {
              key: list,
              title: t(list === "allow" ? "envPermAllow" : list === "ask" ? "envPermAsk" : "envPermDeny"),
              sub: t("permRules"),
              side: num.format(rules.length),
              words: rules.map((r) => r.rule).join(" "),
              body: () =>
                rules.length === 0 ? (
                  <p className="vnote">{t("envNone")}</p>
                ) : (
                  <ul className="elist">
                    {rules.map((p, i) => (
                      <li key={i} className="erow flat">
                        <span className="et">
                          <b className="mono">{p.rule}</b>
                          <span className="vnote mono">{tildify(p.file, home)}</span>
                        </span>
                      </li>
                    ))}
                  </ul>
                ),
            };
          }),
        ];
      case "check":
        return [
          { key: "health", title: t("checkHealth"), sub: t("checkHealthSub"), side: num.format(env.findings.filter((f) => f.severity !== "info").length), body: () => <HealthView environment={env} home={home} onOpenSession={onOpenSession} /> },
          { key: "secrets", title: t("secTitle"), sub: t("checkSecretsSub"), body: () => <Secrets onOpenSession={onOpenSession} onError={onError} /> },
          { key: "repos", title: t("envRepos"), sub: t("checkReposSub"), side: repos ? num.format(repos.projects.length) : null, body: () => (repos ? <Repos setup={repos} home={home} /> : null) },
        ];
    }
  }, [tool, env, lib, repos, home]); // eslint-disable-line react-hooks/exhaustive-deps

  const q = query.trim().toLowerCase();
  const origins = (["user", "plugin", "project"] as const).filter((o) => entries.some((e) => e.origin === o));
  const shown = entries.filter((e) => (from === null || e.origin === from) && (!q || [e.title, e.sub, e.group, e.words].some((x) => x?.toLowerCase().includes(q))));
  const current = shown.find((e) => e.key === sel[tool]) ?? shown[0] ?? null;
  // The Claude folder holds all of it but the canon, the keys and the repositories.
  const locked = !approved && tool !== "canon" && !(tool === "check" && current !== null && current.key !== "health");
  const few = tool === "check" || tool === "permissions";

  return (
    <div className="pj">
      <aside className="pj-list" aria-label={t(TOOL_TITLE[tool])} aria-busy={busy}>
        <div className="pj-list-head">
          <div className="pj-headrow">
            <h1>{t(TOOL_TITLE[tool])}{!few && env && lib && <em className="ecount"> {num.format(shown.filter((e) => e.key !== "recent").length)}</em>}</h1>
            <button className="btn s" disabled={busy} title={readAt ? t("envReadFrom", { path: (env?.roots ?? []).map((r) => tildify(r, home)).join(", "), time: new Intl.DateTimeFormat(locale, { timeStyle: "short" }).format(new Date(readAt)) }) : undefined} onClick={load}>{t("envRefresh")}</button>
          </div>
          {!few && <input type="search" className="pj-search" placeholder={t("envFilter")} aria-label={t("envFilter")} value={query} onChange={(e) => setQuery(e.target.value)} />}
          {origins.length > 1 && (
            <div className="seg" role="group" aria-label={t("originAria")}>
              <button aria-pressed={from === null} onClick={() => setFrom(null)}>{t("envAll")}</button>
              {origins.map((o) => (
                <button key={o} aria-pressed={from === o} onClick={() => setFrom(o)}>{t(o === "user" ? "originYours" : o === "plugin" ? "envPlugins" : "areaProjects")}</button>
              ))}
            </div>
          )}
        </div>
        <div className="pj-items">
          {shown.map((e, i) => (
            <div key={e.key}>
              {e.group && e.group !== shown[i - 1]?.group && <h2 className="pj-group">{e.group}</h2>}
              <button className={`pj-item ${e.off ? "off" : ""}`} aria-current={current?.key === e.key ? "true" : undefined} onClick={() => setSel((o) => ({ ...o, [tool]: e.key }))}>
                <span className="t">
                  <b>{e.title}</b>
                  {e.side && <span className="mono vnote">{e.side}</span>}
                </span>
                {e.sub && <span className="pj-sub">{e.sub}</span>}
              </button>
            </div>
          ))}
          {env && lib && shown.length === 0 && !locked && <p className="vnote pj-none">{t(q || from ? "envNoMatch" : tool === "canon" ? "canonNone" : "envNone")}</p>}
        </div>
        {tool === "mcp" && <p className="vnote pj-foot">{t("envMcpNote")}</p>}
      </aside>
      <div className="pj-detail">
        {locked ? (
          <div className="vempty">
            <h2>{t("envNoRoot")}</h2>
            <p>{t("envNoRootHint")}</p>
            {proposed ? (
              <button className="btn p" disabled={busy} onClick={() => (setBusy(true), void api.approveConfigRoot().then(onApproved).catch((e) => onError(errorText(e))).finally(() => setBusy(false)))}>
                {t("envApprove", { path: tildify(proposed, home) })}
              </button>
            ) : (
              <p className="vnote">{t("envNoRootSettings")}</p>
            )}
          </div>
        ) : (
          current && (
            <>
              <header className="pj-head">
                <h2 className="pj-title">{current.title}</h2>
                {current.chips && <div className="chips">{current.chips}</div>}
              </header>
              <div className="body" key={`${tool}/${current.key}`}>{current.body()}</div>
            </>
          )
        )}
      </div>
    </div>
  );
}
