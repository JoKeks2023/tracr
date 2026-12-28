import { useEffect, useState } from "react";
import { api, errorText } from "../api";
import { modelName, money, tildify } from "../format";
import { t } from "../i18n";
import { rangeBack } from "../nav";
import type { AgentModel, Breakdown, Routing } from "../types";
import { num } from "./setupParts";
import { Panel } from "./ui";

const DAYS = 30;
const MODELS = ["haiku", "sonnet", "opus", "fable"];

/** The models subagents run on: what they cost lately, the default, and your own agents (T-0086). */
export function AgentModels({ home, onChanged }: { home: string | null; onChanged: () => void }) {
  const [data, setData] = useState<Routing | null>(null);
  const [used, setUsed] = useState<Breakdown | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [usedError, setUsedError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let live = true;
    const [from, to] = rangeBack(DAYS);
    api.agentModels().then((v) => live && setData(v)).catch((e) => live && setError(errorText(e)));
    api.rangeBreakdown(from, to, null).then((v) => live && setUsed(v)).catch((e) => live && setUsedError(errorText(e)));
    return () => {
      live = false;
    };
  }, []);

  const change = async (path: string | null, model: string | null) => {
    setBusy(true);
    setError(null);
    try {
      await api.agentModelSet(path, model);
      setData(await api.agentModels());
      onChanged();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  /** The choice, with a model that is not on the list (a full id) kept as it is. */
  const choice = (path: string | null, m: AgentModel, label: string) => {
    const none = t(path === null ? "amSession" : "amUnset");
    const list = path === null ? MODELS : [...MODELS, "inherit"];
    const extra = [m.model, m.ours ? m.before : null].filter((x): x is string => x !== null && !list.includes(x));
    const name = (x: string) => (x === "inherit" ? `${t("amSession")} (inherit)` : x);
    return (
      <span className="chips">
        {m.ours && <span className="chip">{t("amBefore", { model: m.before === null ? none : name(m.before) })}</span>}
        {m.ours && <button className="btn s" disabled={busy} aria-label={`${t("amBack")}: ${label}`} onClick={() => void change(path, m.before)}>{t("amBack")}</button>}
        <select className="ssel" value={m.model ?? ""} disabled={busy} aria-label={`${t("amModel")}: ${label}`} onChange={(e) => void change(path, e.target.value || null)}>
          <option value="">{none}</option>
          {[...list, ...new Set(extra)].map((x) => (
            <option key={x} value={x}>{name(x)}</option>
          ))}
        </select>
      </span>
    );
  };

  return (
    <>
      {error && <p className="vnote" role="alert">{error}</p>}
      {data && (
        <>
          <Panel title={t("amDefault")}>
            <div className="erow flat">
              <span className="et"><span className="vnote mono">CLAUDE_CODE_SUBAGENT_MODEL</span></span>
              {choice(null, data.default, t("amDefault"))}
            </div>
            <p className="vnote">{t("amDefaultNote")}</p>
            {data.forced && <p className="vnote">{t("amForced")}</p>}
          </Panel>
          <Panel title={t("amOwn")}>
            {data.agents.length === 0 ? (
              <p className="vnote">{t("amOwnNone")}</p>
            ) : (
              <>
                <ul className="elist">
                  {data.agents.map((a) => (
                    <li key={a.path} className="erow flat">
                      <span className="et">
                        <b>{a.name}</b>
                        <span className="vnote mono">{tildify(a.path, home)}</span>
                      </span>
                      {choice(a.path, a, a.name)}
                    </li>
                  ))}
                </ul>
                <p className="vnote">{t("amOwnNote")}</p>
              </>
            )}
          </Panel>
        </>
      )}
      <Panel title={t("amUsed")} aside={t("askedPeriod", { n: DAYS })}>
        {!used ? (
          <p className="vnote">{usedError ?? t("costForBusy")}</p>
        ) : used.agent_model.length === 0 ? (
          <p className="vnote">{t("amNone")}</p>
        ) : (
          <table className="t">
            <thead>
              <tr>
                <th>{t("amAgent")}</th>
                <th>{t("amModel")}</th>
                <th className="r">{t("amRequests")}</th>
                <th className="r">{t("amCost")}</th>
              </tr>
            </thead>
            <tbody>
              {used.agent_model.map((p) => (
                <tr key={`${p.agent}/${p.model}`}>
                  <td className="mono">{p.agent}</td>
                  <td>{modelName(p.model)}</td>
                  <td className="r mono">{num.format(p.requests)}</td>
                  <td className="r mono">{p.amount_nano === null ? "—" : `${p.incomplete > 0 ? "≥ " : ""}${money(p.amount_nano, used.currency)}`}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Panel>
    </>
  );
}
