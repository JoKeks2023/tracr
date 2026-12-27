import { useEffect, useState } from "react";
import { api } from "./api";
import { duration } from "./format";
import { locale, t } from "./i18n";
import type { HookRun, HookRuns } from "./types";

/** Hooks mostly take milliseconds, which `duration` would all show as "<1m". */
function runTime(ms: number | null, least: boolean): string {
  if (ms === null) return "—";
  const text = ms < 1000 ? `${ms} ms` : ms < 60_000 ? `${(ms / 1000).toLocaleString(locale, { maximumFractionDigits: 1 })} s` : duration(ms);
  return `${least ? "≥ " : ""}${text}`;
}

function Row({ h }: { h: HookRun }) {
  const program = [h.program, h.number].filter((x) => x !== null).join(" · ");
  const gaps = h.timed < h.runs;
  return (
    <tr>
      <td>
        <span className="mono">{h.name}</span>
        {program && <span className="vnote"> {program}</span>}
      </td>
      <td className="r mono">{h.runs}</td>
      <td className="r mono">{h.unknown === h.runs ? "—" : h.failed}</td>
      <td className="r mono">{h.unknown === 0 ? "—" : h.unknown}</td>
      <td className="r mono">{runTime(h.total_ms, gaps)}</td>
      <td className="r mono">{runTime(h.longest_ms, gaps)}</td>
    </tr>
  );
}

/** Which hooks ran in the session. Left out when none did, or while it cannot be read. */
export function HooksSection({ sessionId }: { sessionId: string }) {
  const [data, setData] = useState<HookRuns | null>(null);
  useEffect(() => {
    setData(null);
    let live = true;
    // The tools stand without it, so an error only leaves the hooks out.
    api.sessionHookRuns(sessionId).then((v) => live && setData(v)).catch(() => undefined);
    return () => {
      live = false;
    };
  }, [sessionId]);
  if (!data || (data.hooks.length === 0 && data.other === 0)) return null;
  return (
    <div>
      <h3>{t("hookRunsTitle")}</h3>
      {data.hooks.length > 0 && (
        <table className="data tools-table">
          <thead>
            <tr>
              <th>{t("hookRunsHook")}</th>
              <th className="r">{t("hookRunsCount")}</th>
              <th className="r">{t("hookRunsFailed")}</th>
              <th className="r">{t("hookRunsUnknown")}</th>
              <th className="r">{t("hookRunsTotal")}</th>
              <th className="r">{t("hookRunsLongest")}</th>
            </tr>
          </thead>
          <tbody>
            {data.hooks.map((h) => <Row key={`${h.name}/${h.program}/${h.number}`} h={h} />)}
          </tbody>
        </table>
      )}
      {data.other > 0 && <p className="note">{t("hookRunsOther", { n: data.other })}</p>}
      {data.unreadable > 0 && <p className="note">{t("filesUnreadable", { n: data.unreadable })}</p>}
      <p className="note">{t("hookRunsNote")}</p>
    </div>
  );
}
