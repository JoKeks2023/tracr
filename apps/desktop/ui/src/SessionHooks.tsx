import { useEffect, useRef, useState } from "react";
import { api, errorText } from "./api";
import { duration } from "./format";
import { locale, t } from "./i18n";
import { rangeBack } from "./nav";
import type { HookRun, HookRuns, RangeHooks } from "./types";
import { Panel, Stat } from "./v2/ui";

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

function HookTable({ hooks }: { hooks: HookRun[] }) {
  return (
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
        {hooks.map((h) => <Row key={`${h.name}/${h.program}/${h.number}`} h={h} />)}
      </tbody>
    </table>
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
      {data.hooks.length > 0 && <HookTable hooks={data.hooks} />}
      {data.other > 0 && <p className="note">{t("hookRunsOther", { n: data.other })}</p>}
      {data.unreadable > 0 && <p className="note">{t("filesUnreadable", { n: data.unreadable })}</p>}
      <p className="note">{t("hookRunsNote")}</p>
    </div>
  );
}

/** The hooks of all sessions of the last 30 days (T-0083). */
export function RangeHooksView({ onError }: { onError: (text: string) => void }) {
  const [data, setData] = useState<RangeHooks | null>(null);
  const errorRef = useRef(onError);
  errorRef.current = onError;
  useEffect(() => {
    let live = true;
    api.rangeHooks(...rangeBack(30)).then((v) => live && setData(v)).catch((e) => live && errorRef.current(errorText(e)));
    return () => {
      live = false;
    };
  }, []);
  if (!data) return <p className="vnote">{t("hookReading")}</p>;
  const sum = (f: (h: HookRun) => number) => data.hooks.reduce((n, h) => n + f(h), 0);
  const n = new Intl.NumberFormat(locale);
  const [runs, failed, timed] = [sum((h) => h.runs), sum((h) => h.failed), sum((h) => h.timed)];
  return (
    <>
      <div className="stats">
        <Stat label={t("hookRunsCount")} value={n.format(runs)} note={t("toolsInSessions", { n: n.format(data.sessions) })} />
        <Stat label={t("hookRunsFailed")} value={n.format(failed)} tone={failed ? "warn" : "muted"} />
        <Stat label={t("hookRunsTotal")} value={runTime(timed ? sum((h) => h.total_ms ?? 0) : null, timed < runs)} />
      </div>
      {data.hooks.length > 0 && (
        <Panel title={t("envHooks")} aside={t("permRecent")}>
          <HookTable hooks={data.hooks} />
        </Panel>
      )}
      <p className="note">
        {t("hookRunsNote")}
        {data.other > 0 && ` ${t("hookRunsOther", { n: data.other })}`}
        {data.unsupported > 0 && ` ${t("hookRunsCodex", { n: data.unsupported })}`}
        {data.unreadable > 0 && ` ${t("toolsUnreadable", { n: data.unreadable })}`}
      </p>
    </>
  );
}
