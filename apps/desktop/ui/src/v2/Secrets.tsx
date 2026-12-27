import { useEffect, useState } from "react";
import { api, errorText } from "../api";
import { providerName } from "../format";
import { locale, t } from "../i18n";
import type { SecretFinding, SecretRule, SecretScan } from "../types";
import { Panel } from "./ui";

const RULE: Record<SecretRule, Parameters<typeof t>[0]> = {
  anthropic: "secAnthropic",
  openai: "secOpenai",
  github: "secGithub",
  gitlab: "secGitlab",
  aws: "secAws",
  google: "secGoogle",
  slack: "secSlack",
  stripe: "secStripe",
  npm: "secNpm",
  private_key: "secPrivateKey",
};

// Kept by the window only, so that the list is still there after a look at a
// session, and a scan that runs is not started twice. Never written down.
let last: SecretScan | null = null;
let running: Promise<SecretScan> | null = null;

const num = new Intl.NumberFormat(locale);
const when = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" });
const isoDay = new Intl.DateTimeFormat("en-CA");

/** Looks for known keys and tokens in the approved transcripts, on request (T-0070). */
export function Secrets({ onOpenSession, onError }: { onOpenSession: (id: string, day: string) => void; onError: (text: string) => void }) {
  const [scan, setScan] = useState(last);
  const [busy, setBusy] = useState(running !== null);
  const follow = (p: Promise<SecretScan>, live: () => boolean) => {
    setBusy(true);
    void p
      .then((s) => live() && setScan(s))
      .catch((e) => live() && onError(errorText(e)))
      .finally(() => live() && setBusy(false));
  };
  useEffect(() => {
    let live = true;
    if (running) follow(running, () => live);
    return () => void (live = false);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const start = () => {
    last = null;
    setScan(null);
    running = api
      .secretScan()
      .then((s) => (last = s))
      .finally(() => (running = null));
    follow(running, () => true);
  };
  return (
    <>
      <p className="vnote">{t("secIntro")}</p>
      <div>
        <button className="btn p" disabled={busy} onClick={start}>{t(busy ? "secRunning" : scan ? "secAgain" : "secStart")}</button>
      </div>
      {scan && <Result scan={scan} onOpenSession={onOpenSession} />}
    </>
  );
}

function Result({ scan, onOpenSession }: { scan: SecretScan; onOpenSession: (id: string, day: string) => void }) {
  const place = (f: SecretFinding) =>
    [f.at === null ? t("secNoDate") : when.format(f.at), f.label ?? t(f.session_id === null ? "secNoSession" : "noWorkingDir"), t(f.subagent ? "secInSubagent" : "secInMain")].join(" · ");
  const read = [
    scan.files === 1 ? t("secFileOne") : t("secFiles", { n: num.format(scan.files) }),
    scan.unreadable > 0 && t("secUnreadable", { n: num.format(scan.unreadable) }),
    scan.gone > 0 && t("secGone", { n: num.format(scan.gone) }),
  ];
  return (
    <Panel
      title={scan.secrets === 0 ? t("secNothing") : scan.secrets === 1 ? t("secFoundOne") : t("secFound", { n: num.format(scan.secrets) })}
      aside={scan.findings.length > scan.secrets ? t("secPlaces", { n: num.format(scan.findings.length) }) : undefined}
    >
      <p className="vnote">{t(scan.secrets === 0 ? "secNothingNote" : "secAdvice")}</p>
      <p className="vnote">{read.filter(Boolean).join(" ")}</p>
      <ul className="elist">
        {scan.findings.map((f, i) => (
          <li key={i} className="erow flat">
            <span className="et">
              <b>{t(RULE[f.rule])}</b>
              <span className="vnote">{place(f)}</span>
            </span>
            <span className="chips">
              <span className="chip">{providerName(f.provider)}</span>
              <span className="chip">{f.records === 1 ? t("secRecordOne") : t("secRecords", { n: num.format(f.records) })}</span>
              {f.session_id !== null && f.at !== null && (
                <button className="chip" onClick={() => onOpenSession(f.session_id!, isoDay.format(f.at!))}>{t("secOpen")}</button>
              )}
            </span>
          </li>
        ))}
      </ul>
    </Panel>
  );
}
