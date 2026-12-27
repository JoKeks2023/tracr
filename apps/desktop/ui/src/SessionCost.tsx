import { useEffect, useRef, useState } from "react";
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

/** All splits of a session or a period that state something. */
function Splits({ data, about }: { data: Breakdown; about: string }) {
  if (data.requests === 0) return <p className="muted">{t("costNothing")}</p>;
  return (
    <div>
      {SPLITS.filter((by) => data[by].length > 0).map((by) => <Split key={by} by={by} parts={data[by]} currency={data.currency} />)}
      {data.not_found > 0 && <p className="note">{t("costNotFound", { n: data.not_found, m: data.requests })}</p>}
      <p className="note">{about} {t("costSplitNote")}</p>
    </div>
  );
}

/** The splits of a period, of all projects or one, read when asked. */
export function RangeCost({ from, to, project }: { from: string; to: string; project: string | null }) {
  const [data, setData] = useState<Breakdown | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // An answer for a period that is no longer shown is dropped.
  const asked = useRef(0);
  useEffect(() => {
    asked.current += 1;
    setData(null);
    setError(null);
    setBusy(false);
  }, [from, to, project]);
  const run = () => {
    const mine = ++asked.current;
    setBusy(true);
    setError(null);
    api
      .rangeBreakdown(from, to, project)
      .then((v) => mine === asked.current && setData(v))
      .catch((e) => mine === asked.current && setError(errorText(e)))
      .finally(() => mine === asked.current && setBusy(false));
  };
  if (data)
    return (
      <>
        <Splits data={data} about={t("costForSessions", { n: data.sessions })} />
        {data.unsupported > 0 && <p className="note">{t("costForCodex", { n: data.unsupported })}</p>}
      </>
    );
  return (
    <>
      <p className="vnote">{t("costForHint")}</p>
      {error && <p className="vnote">{error}</p>}
      <button className="btn s" disabled={busy} onClick={run}>{t(busy ? "costForBusy" : "costForRun")}</button>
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
  if (data.unsupported > 0) return <p className="muted">{t("costUnsupported")}</p>;
  return <Splits data={data} about={t("costWholeSession")} />;
}
