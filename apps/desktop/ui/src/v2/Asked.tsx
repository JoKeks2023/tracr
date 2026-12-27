import { useEffect, useState } from "react";
import { api, errorText } from "../api";
import { rangeBack } from "../nav";
import { t } from "../i18n";
import { DECIDER } from "../SessionInsights";
import type { Decided, RangePermissions } from "../types";
import { Panel } from "./ui";

const DAYS = 30;

/** Adds the calls up by `key`, most first. */
function sums(list: Decided[], key: (d: Decided) => string) {
  const by = new Map<string, { first: Decided; allowed: number; stopped: number }>();
  for (const d of list) {
    const s = by.get(key(d)) ?? { first: d, allowed: 0, stopped: 0 };
    s[d.allowed ? "allowed" : "stopped"] += d.calls;
    by.set(key(d), s);
  }
  return [...by.values()].sort((a, b) => b.allowed + b.stopped - (a.allowed + a.stopped));
}

/** What the permission rules led to lately: where you were asked and what was stopped (T-0073). */
export function Asked() {
  const [data, setData] = useState<RangePermissions | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    const [from, to] = rangeBack(DAYS);
    api.rangePermissions(from, to).then((v) => live && setData(v)).catch((e) => live && setError(errorText(e)));
    return () => {
      live = false;
    };
  }, []);
  if (error) return <p className="vnote">{error}</p>;
  if (!data) return <p className="vnote">{t("costForBusy")}</p>;
  const period = t("askedPeriod", { n: DAYS });
  const you = sums(data.decided.filter((d) => d.by === "you"), (d) => d.tool);
  const stopped = sums(data.decided.filter((d) => d.by !== "you" && !d.allowed), (d) => `${d.tool}/${d.by}/${d.category}`);
  const notes = [
    t("costForSessions", { n: data.sessions }),
    data.unsupported > 0 && t("askedCodex", { n: data.unsupported }),
    data.unreadable > 0 && t("filesUnreadable", { n: data.unreadable }),
  ];
  return (
    <>
      <Panel title={t("askedDecided")} aside={period}>
        {data.decided.length === 0 ? (
          <p className="vnote">{t("askedNone")}</p>
        ) : (
          <table className="t">
            <thead>
              <tr>
                <th>{t("permBy")}</th>
                <th className="r">{t("permAllowed")}</th>
                <th className="r">{t("permStopped")}</th>
              </tr>
            </thead>
            <tbody>
              {sums(data.decided, (d) => d.by).map((s) => (
                <tr key={s.first.by}>
                  <td>{t(DECIDER[s.first.by])}</td>
                  <td className="r mono">{s.allowed}</td>
                  <td className="r mono">{s.stopped}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <p className="vnote">{notes.filter(Boolean).join(" ")}</p>
      </Panel>
      {you.length > 0 && (
        <Panel title={t("askedYou")} aside={period}>
          <p className="vnote">{t("askedYouNote")}</p>
          <table className="t">
            <thead>
              <tr>
                <th>{t("askedTool")}</th>
                <th className="r">{t("permAllowed")}</th>
                <th className="r">{t("askedRefused")}</th>
              </tr>
            </thead>
            <tbody>
              {you.map((s) => (
                <tr key={s.first.tool}>
                  <td className="mono">{s.first.tool}</td>
                  <td className="r mono">{s.allowed}</td>
                  <td className="r mono">{s.stopped}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </Panel>
      )}
      {stopped.length > 0 && (
        <Panel title={t("askedStopped")} aside={period}>
          <table className="t">
            <thead>
              <tr>
                <th>{t("askedTool")}</th>
                <th>{t("permBy")}</th>
                <th>{t("askedSeen")}</th>
                <th className="r">{t("askedCalls")}</th>
              </tr>
            </thead>
            <tbody>
              {stopped.map(({ first: d, stopped: n }) => (
                <tr key={`${d.tool}/${d.by}/${d.category}`}>
                  <td className="mono">{d.tool}</td>
                  <td>{t(DECIDER[d.by])}</td>
                  <td>{d.category?.replace(/_/g, " ") ?? "—"}</td>
                  <td className="r mono">{n}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </Panel>
      )}
    </>
  );
}
