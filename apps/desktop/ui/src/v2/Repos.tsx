import type { ReactNode } from "react";
import { tildify } from "../format";
import { t } from "../i18n";
import type { ProjectSetup, SetupView } from "../types";
import { setupRule } from "./rules";
import { Facts, Row, SEVERITY_COLOR, dateLabel, kb } from "./setupParts";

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
