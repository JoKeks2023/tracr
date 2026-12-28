import { useState } from "react";
import { providerName } from "../format";
import { t } from "../i18n";
import type { Limits } from "../types";
import { useQuotaPrefs } from "./quota";
import { Panel, QuotaBar, QuotaRings, QuotaViewSwitch, clockLabel } from "./ui";

/** Quota and credits as the providers report them, and the switch that lets Claude Code report its own. */
export function LimitsPage({ limits, onTap }: { limits: Limits | null; onTap: (install: boolean) => Promise<void> }) {
  const [busy, setBusy] = useState(false);
  const { prefs } = useQuotaPrefs();

  const windows = [...(limits?.windows ?? [])].sort((a, b) => a.provider.localeCompare(b.provider) || (a.window_minutes ?? 0) - (b.window_minutes ?? 0));
  const tap = limits?.claude_tap;
  const toggle = async () => {
    setBusy(true);
    try {
      await onTap(!tap?.installed);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="body">
      {windows.length > 0 ? (
        <>
          <div>
            <QuotaViewSwitch />
          </div>
          {prefs.rings ? (
            <Panel title={t("quotaTitle")} aside={t("quotaStated")}>
              <QuotaRings windows={windows} />
            </Panel>
          ) : (
            <div className="qgrid">
              {windows.map((w) => (
                <section key={`${w.provider}-${w.window}`} className="qcard">
                  <QuotaBar w={w} big />
                </section>
              ))}
            </div>
          )}
        </>
      ) : (
        <Panel title={t("quotaTitle")} aside={t("quotaStated")}>
          <p className="vnote">{t("quotaNone")}. {t("quotaNoneHint")}</p>
        </Panel>
      )}

      {(limits?.credits ?? []).map((c) => (
        <Panel key={c.provider} title={`${providerName(c.provider)} · ${t("credits")}`} aside={t("statedAt", { time: clockLabel(c.observed_at) })}>
          <p className="mono">{c.unlimited ? t("creditsUnlimited") : c.has_credits ? `${c.balance ?? "?"}` : t("creditsNone")}</p>
        </Panel>
      ))}

      <Panel title="Claude Code" aside={tap?.installed ? (tap.chained ? "✓ + status line" : "✓") : undefined}>
        <div className="need" style={{ borderTop: 0, paddingTop: 0 }}>
          <div className="t">
            <div className="vnote">{t("quotaClaudeHint")}</div>
          </div>
          <button className="btn s" disabled={busy || !tap} onClick={toggle}>
            {busy ? t("tapWorking") : tap?.installed ? t("quotaClaudeOff") : t("quotaClaudeOn")}
          </button>
        </div>
      </Panel>

    </div>
  );
}
