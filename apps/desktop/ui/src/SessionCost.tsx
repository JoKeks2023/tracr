import { useEffect, useState } from "react";
import { api, errorText } from "./api";
import { money } from "./format";
import { t } from "./i18n";
import type { Breakdown, CostPart } from "./types";

const SPLITS = ["effort", "skill", "mcp_server", "agent"] as const;

/** One split of the session's cost, the most expensive part first. */
function Split({ by, parts, currency }: { by: (typeof SPLITS)[number]; parts: CostPart[]; currency: string }) {
  const total = parts.reduce((a, p) => a + (p.amount_nano ?? 0), 0);
  return (
    <>
      <h3>{t(`costBy_${by}`)}</h3>
      <table className="data tools-table">
        <thead>
          <tr>
            <th aria-label={t(`costBy_${by}`)} />
            <th className="r">{t("costRequests")}</th>
            <th className="r">{t("costEstimated")}</th>
            <th className="r">{t("costShare")}</th>
          </tr>
        </thead>
        <tbody>
          {parts.map((p) => (
            <tr key={p.name ?? ""}>
              <td>{p.name ?? t(`costNone_${by}`)}</td>
              <td className="r mono">{p.requests}</td>
              <td className="r mono">{p.amount_nano === null ? t("unpricedWord") : `${p.incomplete > 0 ? "≥ " : ""}${money(p.amount_nano, currency)}`}</td>
              <td className="r mono">{p.amount_nano === null || total === 0 ? "—" : `${Math.round((p.amount_nano / total) * 100)} %`}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

/** What the session's requests were made for, and what that cost. */
export function CostTab({ sessionId }: { sessionId: string }) {
  const [data, setData] = useState<Breakdown | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    setData(null);
    setError(null);
    let live = true;
    api.sessionBreakdown(sessionId).then((v) => live && setData(v)).catch((e) => live && setError(errorText(e)));
    return () => {
      live = false;
    };
  }, [sessionId]);
  if (error) return <p className="vnote">{error}</p>;
  if (!data) return <p className="vnote">…</p>;
  if (!data.supported) return <p className="muted">{t("costUnsupported")}</p>;
  if (data.requests === 0) return <p className="muted">{t("costNothing")}</p>;
  return (
    <div>
      {SPLITS.filter((by) => data[by].length > 0).map((by) => <Split key={by} by={by} parts={data[by]} currency={data.currency} />)}
      {data.not_found > 0 && <p className="note">{t("costNotFound", { n: data.not_found, m: data.requests })}</p>}
      <p className="note">{t("costSplitNote")}</p>
    </div>
  );
}
