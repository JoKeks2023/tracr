import { useEffect, useState } from "react";
import { api, errorText } from "../api";
import { t } from "../i18n";
import type { Safeguard } from "../types";
import { Panel } from "./ui";

/** Permission rules tracr can add to Claude Code's settings, group by group (T-0085). */
export function Safeguards({ onChanged }: { onChanged: () => void }) {
  const [list, setList] = useState<Safeguard[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<{ text: string; bad: boolean } | null>(null);
  useEffect(() => {
    let live = true;
    api.safeguards().then((v) => live && setList(v)).catch((e) => live && setNote({ text: errorText(e), bad: true }));
    return () => {
      live = false;
    };
  }, []);

  const change = async (s: Safeguard, on: boolean) => {
    setBusy(true);
    try {
      await api.safeguardSet(s.id, on);
      setList(await api.safeguards());
      setNote({ text: t(on ? "sgDoneOn" : "sgDoneOff"), bad: false });
      onChanged();
    } catch (e) {
      setNote({ text: errorText(e), bad: true });
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <p className="vnote">{t("sgIntro")}</p>
      {note && <p className="vnote" role={note.bad ? "alert" : "status"}>{note.text}</p>}
      {(["deny", "ask"] as const).map((kind) => (
        <Panel key={kind} title={t(kind === "deny" ? "sgDeny" : "sgAsk")}>
          <ul className="elist">
            {(list ?? []).filter((s) => s.list === kind).map((s) => {
              const set = s.rules.filter((r) => r.set).length;
              const all = s.rules.length;
              const name = t(`sg_${s.id}`);
              return (
                <li key={s.id} className="erow flat sg">
                  <span className="et">
                    <b>{name}</b>
                    <span className="vnote">
                      {s.rules.map((r) => (
                        <code key={r.rule} className={r.set ? "set" : ""} title={r.set && !r.ours ? t("sgYours") : undefined}>{r.rule}</code>
                      ))}
                    </span>
                  </span>
                  <span className="chips">
                    {set > 0 && <span className="chip">{set === all ? t("sgOn") : t("sgPart", { n: set, all })}</span>}
                    {set < all && <button className="btn s" disabled={busy} aria-label={`${t(set ? "sgComplete" : "sgAdd")}: ${name}`} onClick={() => void change(s, true)}>{t(set ? "sgComplete" : "sgAdd")}</button>}
                    {s.rules.some((r) => r.set && r.ours) && <button className="btn s" disabled={busy} aria-label={`${t("sgRemove")}: ${name}`} onClick={() => void change(s, false)}>{t("sgRemove")}</button>}
                  </span>
                </li>
              );
            })}
          </ul>
        </Panel>
      ))}
      <p className="vnote">{t("sgLimit")}</p>
    </>
  );
}
