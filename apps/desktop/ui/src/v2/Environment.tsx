import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { api, errorText } from "../api";
import { tildify } from "../format";
import { locale, t } from "../i18n";
import type { EnvItem, EnvOrigin, EnvSeverity, Environment, ProjectSetup, SetupView, Status } from "../types";
import { Asked } from "./Asked";
import { HealthView } from "./Health";
import { setupRule } from "./rules";
import { Secrets } from "./Secrets";
import { Panel } from "./ui";

type Pane = "check" | "skills" | "commands" | "agents" | "plugins" | "mcp" | "hooks" | "memory" | "permissions" | "repos" | "secrets";
const PANES: { id: Pane; label: Parameters<typeof t>[0] }[] = [
  { id: "check", label: "envCheck" },
  { id: "skills", label: "envSkills" },
  { id: "commands", label: "envCommands" },
  { id: "agents", label: "envAgents" },
  { id: "plugins", label: "envPlugins" },
  { id: "mcp", label: "envMcp" },
  { id: "hooks", label: "envHooks" },
  { id: "memory", label: "envMemory" },
  { id: "permissions", label: "envPermissions" },
  { id: "repos", label: "envRepos" },
  { id: "secrets", label: "secTitle" },
];

const SEVERITY_COLOR: Record<EnvSeverity, string> = { error: "var(--bad)", warning: "var(--warn)", info: "var(--info)" };
const num = new Intl.NumberFormat(locale);

function kb(bytes: number): string {
  return bytes < 1024 ? `${bytes} B` : `${num.format(Math.round(bytes / 1024))} KB`;
}

function originLabel(o: EnvOrigin): string {
  return o.kind === "user" ? t("envYours") : o.plugin.split("@")[0];
}

function dateLabel(ms: number | null): string | null {
  return ms === null ? null : new Intl.DateTimeFormat(locale, { dateStyle: "medium" }).format(new Date(ms));
}

/** One repository's setup: instruction files and their imports, canon, MCP server names, findings. */
function RepoSetup({ p, home }: { p: ProjectSetup; home: string | null }) {
  const warnings = p.findings.filter((f) => f.severity === "warning").length;
  return (
    <Row
      title={tildify(p.path, home)}
      sub={p.instructions.length === 0 ? t("setupNoFiles") : p.instructions.map((i) => i.file.path).join(" · ")}
      chips={
        <>
          {warnings > 0 && <span className="chip" style={{ color: SEVERITY_COLOR.warning }}>{warnings === 1 ? t("envWarningOne") : t("envWarningsN", { n: warnings })}</span>}
          {p.canon && <span className="chip">{t("setupCanonChip", { n: p.canon.canon })}</span>}
          {p.mcp_servers && <span className="chip">{t("setupMcpChip", { n: p.mcp_servers.length })}</span>}
        </>
      }
    >
      {p.findings.length > 0 && (
        <ul className="elist">
          {p.findings.map((f, i) => {
            const [title, advice, path] = setupRule(f.rule, f.message);
            return (
              <li key={i} className="erow flat">
                <span className="et">
                  <b style={{ color: SEVERITY_COLOR[f.severity] }}>{title}</b>
                  <span className="vnote">{advice}</span>
                  {path && <span className="vnote mono">{path}</span>}
                </span>
              </li>
            );
          })}
        </ul>
      )}
      <Facts
        home={home}
        rows={[
          ...p.instructions.map((i): [string, ReactNode] => [
            i.file.path,
            <>
              {kb(i.file.bytes)}
              {i.file.modified !== null && ` · ${t("envModified", { date: dateLabel(i.file.modified) ?? "" })}`}
              {i.references.length > 0 && (
                <span className="vnote mono" style={{ display: "block" }}>{i.references.map((r) => `@${r}`).join("  ")}</span>
              )}
            </>,
          ]),
          [t("setupCanon"), p.canon ? t("setupCanonText", { file: p.canon.file.path, canon: p.canon.canon, all: p.canon.records }) : null],
          [t("envMcp"), p.mcp_servers ? (p.mcp_servers.length === 0 ? t("envNone") : p.mcp_servers.join(", ")) : null],
        ]}
      />
    </Row>
  );
}

function Repos({ setup, home }: { setup: SetupView; home: string | null }) {
  const latest = setup.plans.reduce<number | null>((m, x) => (x.modified !== null && (m === null || x.modified > m) ? x.modified : m), null);
  const bytes = setup.plans.reduce((n, x) => n + x.bytes, 0);
  return (
    <>
      {setup.projects.length === 0 ? (
        <div className="vempty">
          <h2>{t("repoSetupNone")}</h2>
          <p>{t("repoSetupNoneHint")}</p>
        </div>
      ) : (
        <ul className="elist">
          {setup.projects.map((p) => (
            <RepoSetup key={p.path} p={p} home={home} />
          ))}
        </ul>
      )}
      <Panel title={t("setupPlans")} aside={String(setup.plans.length)}>
        <p className="vnote">
          {setup.plans.length === 0
            ? t("envNone")
            : setup.plans.length === 1
              ? t("setupPlanOne", { size: kb(bytes), date: dateLabel(latest) ?? "—" })
              : t("setupPlansText", { n: setup.plans.length, size: kb(bytes), date: dateLabel(latest) ?? "—" })}{" "}
          {t("setupPlansPrivacy")}
        </p>
      </Panel>
    </>
  );
}

/** One row that opens in place: the name and a line of description, then the facts. */
function Row({ title, sub, chips, children }: { title: string; sub?: string | null; chips?: ReactNode; children?: ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <li className={`erow ${open ? "open" : ""}`}>
      <button className="ehead" aria-expanded={children ? open : undefined} disabled={!children} onClick={() => setOpen((o) => !o)}>
        <span className="et">
          <b>{title}</b>
          {sub && <span className="vnote">{sub}</span>}
        </span>
        <span className="chips">{chips}</span>
      </button>
      {open && children && <div className="ebody">{children}</div>}
    </li>
  );
}

function Facts({ rows, home }: { rows: [string, ReactNode | null | undefined][]; home: string | null }) {
  return (
    <dl className="efacts">
      {rows
        .filter(([, v]) => v !== null && v !== undefined && v !== "")
        .map(([k, v], i) => (
          <div key={i}>
            <dt>{k}</dt>
            <dd className={typeof v === "string" && v.startsWith("/") ? "mono" : undefined}>{typeof v === "string" && v.startsWith("/") ? tildify(v, home) : v}</dd>
          </div>
        ))}
    </dl>
  );
}

function Items({ items, home, query }: { items: EnvItem[]; home: string | null; query: string }) {
  const q = query.trim().toLowerCase();
  const shown = items.filter((i) => !q || i.name.toLowerCase().includes(q) || (i.description ?? "").toLowerCase().includes(q));
  if (shown.length === 0) return <p className="vnote">{t("envNone")}</p>;
  return (
    <ul className="elist">
      {shown.map((i) => (
        <Row
          key={i.path}
          title={i.name}
          sub={i.description}
          chips={
            <>
              {!i.active && <span className="chip">{t("envOff")}</span>}
              <span className="chip">{originLabel(i.origin)}</span>
            </>
          }
        >
          <Facts
            home={home}
            rows={[
              ...Object.entries(i.fields)
                .filter(([k]) => k !== "name" && k !== "description")
                .map(([k, v]) => [k, v] as [string, string]),
              ["", `${t("envLines", { n: num.format(i.lines) })} · ${kb(i.bytes)}`],
              ["", i.modified_ms === null ? null : t("envModified", { date: dateLabel(i.modified_ms) ?? "" })],
              ["", i.path],
            ]}
          />
        </Row>
      ))}
    </ul>
  );
}

/** How Claude Code is set up on this machine, and what looks wrong (T-0016). Read only. */
export function EnvironmentPage({ status, onApproved, onOpenSession, onError }: { status: Status; onApproved: () => void; onOpenSession: (id: string, day: string) => void; onError: (text: string) => void }) {
  const [env, setEnv] = useState<Environment | null>(null);
  const [readAt, setReadAt] = useState<number | null>(null);
  const [pane, setPane] = useState<Pane>("check");
  const [query, setQuery] = useState("");
  const [busy, setBusy] = useState(false);
  const [setup, setSetup] = useState<SetupView | null>(null);
  const home = status.home ?? null;
  const approved = status.approved_config_roots.length > 0;

  // The parent's handler changes on every render; reading it through a ref keeps `load` stable.
  const errorRef = useRef(onError);
  errorRef.current = onError;
  const load = useCallback(() => {
    setBusy(true);
    void api
      .environment()
      .then((e) => (setEnv(e), setReadAt(Date.now())))
      .catch((e) => errorRef.current(errorText(e)))
      .finally(() => setBusy(false));
  }, []);
  useEffect(() => {
    if (approved) load();
  }, [approved, load]);
  const loadSetup = useCallback(() => {
    void api
      .projectSetup()
      .then(setSetup)
      .catch((e) => errorRef.current(errorText(e)));
  }, []);
  useEffect(() => {
    if (pane === "repos" && !setup) loadSetup();
  }, [pane, setup, loadSetup]);

  // Everything but the repositories and the transcripts comes from the Claude folder.
  const ofClaude = pane !== "repos" && pane !== "secrets";
  const locked = !approved && ofClaude;
  const proposed = status.proposed_config_root;

  const counts: Record<Pane, number | null> = env
    ? {
        check: env.findings.filter((f) => f.severity !== "info").length,
        skills: env.skills.length,
        commands: env.commands.length,
        agents: env.agents.length,
        plugins: env.plugins.length,
        mcp: env.mcp_servers.length,
        hooks: env.hooks.length,
        memory: env.memory.length,
        permissions: env.permissions.length,
        repos: setup ? setup.projects.length : null,
        secrets: null,
      }
    : { check: null, skills: null, commands: null, agents: null, plugins: null, mcp: null, hooks: null, memory: null, permissions: null, repos: null, secrets: null };
  const q = query.trim().toLowerCase();
  const match = (...texts: (string | null | undefined)[]) => !q || texts.some((x) => (x ?? "").toLowerCase().includes(q));
  const searchable = pane !== "check" && pane !== "permissions" && ofClaude;

  return (
    <div className="st">
      <nav className="st-nav" aria-label={t("envTitle")}>
        <h1>{t("envTitle")}</h1>
        {PANES.map((p) => (
          <button key={p.id} aria-current={pane === p.id ? "page" : undefined} onClick={() => (setPane(p.id), setQuery(""))}>
            <span>{t(p.label)}</span>
            {counts[p.id] !== null && <em className="ecount">{counts[p.id]}</em>}
          </button>
        ))}
      </nav>
      <div className="st-pane" aria-busy={pane !== "secrets" && (busy || (pane === "repos" ? !setup : approved && !env))}>
        <div className="ebar">
          <h2 className="st-title">{t(PANES.find((p) => p.id === pane)!.label)}</h2>
          {pane !== "secrets" && <button className="btn s" disabled={busy || locked} onClick={() => (approved && load(), pane === "repos" && loadSetup())}>{t("envRefresh")}</button>}
        </div>
        {locked && (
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
        )}
        {env && readAt && pane !== "secrets" && (
          <p className="vnote">
            {t("envReadFrom", { path: env.roots.map((r) => tildify(r, home)).join(", "), time: new Intl.DateTimeFormat(locale, { timeStyle: "short" }).format(new Date(readAt)) })} {t("envSecrets")}
          </p>
        )}
        {searchable && !locked && (
          <input className="sinput" type="search" placeholder={t("envSearch")} aria-label={t("envSearch")} value={query} onChange={(e) => setQuery(e.target.value)} />
        )}
        {env && pane === "check" && <HealthView environment={env} home={home} onOpenSession={onOpenSession} />}
        {env && pane === "skills" && <Items items={env.skills} home={home} query={query} />}
        {env && pane === "commands" && <Items items={env.commands} home={home} query={query} />}
        {env && pane === "agents" && <Items items={env.agents} home={home} query={query} />}
        {env && pane === "plugins" && (
          <ul className="elist">
            {env.plugins.filter((p) => match(p.id, p.description)).map((p) => (
              <Row
                key={p.id}
                title={p.name}
                sub={p.description}
                chips={
                  <>
                    {!p.installed && <span className="chip hot">{t("envNotInstalled")}</span>}
                    {p.installed && !p.enabled && <span className="chip">{t("envOff")}</span>}
                    <span className="chip">{p.marketplace}</span>
                  </>
                }
              >
                <Facts home={home} rows={[["", t("envComponents", { s: p.skills, c: p.commands, a: p.agents, h: p.hooks, m: p.mcp_servers })], ["Version", p.version], ["", p.path]]} />
              </Row>
            ))}
          </ul>
        )}
        {env && pane === "mcp" && (
          <>
            <p className="vnote">{t("envMcpNote")}</p>
            <ul className="elist">
              {env.mcp_servers.filter((s) => match(s.name, s.target)).map((s) => (
                <li key={`${originLabel(s.origin)}-${s.name}`} className="erow flat">
                  <span className="et">
                    <b>{s.name}</b>
                    <span className="vnote mono">{[s.transport, s.target, s.env_keys.length ? t("envEnvKeys", { keys: s.env_keys.join(", ") }) : null].filter(Boolean).join(" · ")}</span>
                  </span>
                  <span className="chips">
                    {!s.active && <span className="chip">{t("envOff")}</span>}
                    <span className="chip">{originLabel(s.origin)}</span>
                  </span>
                </li>
              ))}
            </ul>
            {env.mcp_servers.length === 0 && <p className="vnote">{t("envNone")}</p>}
          </>
        )}
        {env && pane === "hooks" && (
          <ul className="elist">
            {env.hooks.filter((h) => match(h.event, h.matcher, h.program)).map((h, i) => (
              <li key={i} className="erow flat">
                <span className="et">
                  <b>{h.event}{h.matcher ? ` · ${h.matcher}` : ""}</b>
                  <span className="vnote mono">{[h.program, h.timeout_s !== null ? t("envTimeout", { s: h.timeout_s }) : null, tildify(h.file, home)].filter(Boolean).join(" · ")}</span>
                </span>
                <span className="chips">
                  {h.missing && <span className="chip hot">{t("envMissing")}</span>}
                  {!h.active && <span className="chip">{t("envOff")}</span>}
                  <span className="chip">{originLabel(h.origin)}</span>
                </span>
              </li>
            ))}
          </ul>
        )}
        {env && pane === "memory" && (
          <ul className="elist">
            {env.memory.filter((m) => match(m.name)).map((m) => (
              <li key={m.path} className="erow flat">
                <span className="et">
                  <b>{m.name}</b>
                  <span className="vnote mono">{tildify(m.path, home)}</span>
                </span>
                <span className="chips">
                  <span className="chip">{t(m.kind === "global" ? "envMemGlobal" : m.kind === "rule" ? "envMemRule" : "envMemAuto")}</span>
                  <span className="chip">{t("envLines", { n: num.format(m.lines) })}</span>
                  {m.topics > 0 && <span className="chip">{t("envTopics", { n: m.topics })}</span>}
                </span>
              </li>
            ))}
          </ul>
        )}
        {pane === "repos" && setup && <Repos setup={setup} home={home} />}
        {pane === "secrets" && <Secrets onOpenSession={onOpenSession} onError={onError} />}
        {pane === "permissions" && <Asked />}
        {env && pane === "permissions" &&
          (["allow", "ask", "deny"] as const).map((list) => {
            const rules = env.permissions.filter((p) => p.list === list);
            return (
              <Panel key={list} title={t(list === "allow" ? "envPermAllow" : list === "ask" ? "envPermAsk" : "envPermDeny")} aside={String(rules.length)}>
                {rules.length === 0 ? (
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
                )}
              </Panel>
            );
          })}
      </div>
    </div>
  );
}
