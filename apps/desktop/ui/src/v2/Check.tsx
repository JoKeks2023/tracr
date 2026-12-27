import { useMemo, useState, type ReactNode } from "react";
import { tildify } from "../format";
import { t } from "../i18n";
import type { EnvFinding, EnvSeverity, Environment, ProjectSetup, SetupView } from "../types";
import { rule, setupRule } from "./rules";
import { Facts, Row, SEVERITY_COLOR, dateLabel, kb, num } from "./setupParts";
import { Panel, Stat } from "./ui";

function detailText(f: EnvFinding): string | null {
  if (!f.detail) return null;
  const tpl = rule(f.rule)[2];
  const d = f.rule === "CMD-01" ? kb(Number(f.detail)) : /^\d+$/.test(f.detail) ? num.format(Number(f.detail)) : f.detail;
  return tpl ? tpl.replace("{d}", d) : d;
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

export function Repos({ setup, home }: { setup: SetupView; home: string | null }) {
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
    </>
  );
}

export function Check({ env, home }: { env: Environment; home: string | null }) {
  const [only, setOnly] = useState<EnvSeverity | "all">("all");
  const count = (s: EnvSeverity) => env.findings.filter((f) => f.severity === s).length;
  const groups = useMemo(() => {
    const by = new Map<string, EnvFinding[]>();
    for (const f of env.findings) if (only === "all" || f.severity === only) by.set(f.rule, [...(by.get(f.rule) ?? []), f]);
    return [...by.entries()];
  }, [env.findings, only]);
  return (
    <>
      <div className="stats">
        <Stat label={t("envScore")} value={String(env.score)} note={t("envScoreNote")} tone={env.score < 90 ? "warn" : undefined} />
        <Stat label={t("envErrors")} value={String(count("error"))} tone={count("error") === 0 ? "muted" : undefined} />
        <Stat label={t("envWarnings")} value={String(count("warning"))} tone={count("warning") === 0 ? "muted" : undefined} />
        <Stat label={t("envInfos")} value={String(count("info"))} tone="muted" />
      </div>
      <div className="seg" role="group" aria-label={t("envCheck")}>
        {(["all", "error", "warning", "info"] as const).map((s) => (
          <button key={s} aria-pressed={only === s} onClick={() => setOnly(s)}>
            {t(s === "all" ? "envAll" : s === "error" ? "envErrors" : s === "warning" ? "envWarnings" : "envInfos")}
          </button>
        ))}
      </div>
      {groups.length === 0 && <p className="vnote">{t("envNoFindings")}</p>}
      {groups.map(([id, list]) => {
        const [title, advice] = rule(id);
        return (
          <Panel
            key={id}
            title={title}
            aside={
              <span className="live mono vnote">
                <i className="sdot" style={{ background: SEVERITY_COLOR[list[0].severity] }} />
                {id}
              </span>
            }
          >
            <p className="vnote">{advice}</p>
            <ul className="elist">
              {list.map((f, i) => (
                <li key={`${f.subject}-${i}`} className="erow flat">
                  <span className="et">
                    <b>{f.subject}</b>
                    {f.file && <span className="vnote mono">{tildify(f.file, home)}</span>}
                  </span>
                  <span className="chips">{detailText(f) && <span className="chip">{detailText(f)}</span>}</span>
                </li>
              ))}
            </ul>
          </Panel>
        );
      })}
    </>
  );
}
