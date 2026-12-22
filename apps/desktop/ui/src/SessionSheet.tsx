import { useCallback, useEffect, useState } from "react";
import { useSheet } from "./useSheet";
import { locale, t } from "./i18n";
import { api, errorText } from "./api";
import { alreadyBound, changeBinding, disagreeing, openFor, sessionStart, type When } from "./bindings";
import { SessionDetail } from "./SessionDetail";
import { TargetSelect, targetKey } from "./TargetSelect";
import type { Binding, BindingConfig, BindingOp, BindingSubject, PricingInfo, SessionDay, TargetOption } from "./types";

/** A target key as a person reads it: the project's name, else the key without its kind. */
export function targetName(key: string, targets: TargetOption[]): string {
  return targets.find((o) => o.key === key)?.label ?? key.replace(/^(other|category|project):/, "");
}

/** Two or more fixed choices as buttons, one of them pressed. */
function Choice<T extends string>({ label, value, options, onPick }: { label: string; value: T; options: [T, string][]; onPick: (v: T) => void }) {
  return (
    <div className="srow">
      <div className="lbl">{label}</div>
      <div className="ctl">
        <div className="seg" role="group" aria-label={label}>
          {options.map(([v, text]) => (
            <button key={v} aria-pressed={value === v} onClick={() => onPick(v)}>{text}</button>
          ))}
        </div>
      </div>
    </div>
  );
}

/**
 * What the session is for (TRACR-40, T-0040): the bindings of the session and
 * of its repository with End, a form to bind either of them to any target or
 * to change its binding, and issue keys from the branch name. A suggestion
 * counts only once bound; a rejected one is not suggested again for this
 * session.
 */
function SessionTargets({ s, tz, targets, onChanged }: {
  s: SessionDay;
  tz: string;
  targets: TargetOption[];
  onChanged: (message: string, error?: boolean) => void;
}) {
  const [busy, setBusy] = useState(false);
  const [config, setConfig] = useState<BindingConfig | null>(null);
  const [scope, setScope] = useState<BindingSubject["kind"]>("session");
  const [when, setWhen] = useState<When>("now");
  const [choice, setChoice] = useState("");
  const [other, setOther] = useState("");
  const [unread, setUnread] = useState<string | null>(null);
  const load = useCallback(() => {
    void api.bindings().then((c) => (setConfig(c), setUnread(null))).catch((e) => (setConfig(null), setUnread(errorText(e))));
  }, []);
  // `s` is new after every reload of the day, also when a binding changed elsewhere.
  useEffect(load, [load, s]);

  const session: BindingSubject = { kind: "session", id: s.native_session_id };
  const repository: BindingSubject | null = s.repository ? { kind: "repository", id: s.repository } : null;
  const repoName = s.repository_label ?? s.repository ?? "";
  const name = (key: string) => targetName(key, targets);
  const names = (keys: string[]) => keys.map(name).join(", ");
  const subjectName = (x: BindingSubject) => (x.kind === "session" ? t("bindThisSession") : repoName);
  const date = (ms: number) => new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short", timeZone: tz }).format(new Date(ms));

  /** `act` resolves to the message to show; the sheet shows what is stored afterwards either way. */
  const guard = async (act: () => Promise<string>) => {
    setBusy(true);
    try {
      onChanged(await act());
      setWhen("now");
    } catch (e) {
      onChanged(errorText(e), true);
    } finally {
      load();
      setBusy(false);
    }
  };
  const run = (op: BindingOp, done: string) => guard(async () => (await api.bindingOp(op), done));

  const subject = scope === "repository" && repository ? repository : session;
  const active = config ? [...openFor(config, session), ...(repository ? openFor(config, repository) : [])] : [];
  const activeTargets = [...new Set(active.map((b) => b.target))];
  const past = s.bound_to.filter((k) => !activeTargets.includes(k));

  // The form binds `subject`, or changes its one binding. Two that disagree are not changed but ended first.
  const own = config ? openFor(config, subject) : [];
  const replaced = own.length === 1 ? own[0] : undefined;
  const key = targetKey(choice, other);
  const start = !config || subject.kind === "repository" ? null : sessionStart(config, session, s.first_evidence_at);
  const from = (replaced && when === "start" ? replaced.valid_from : replaced ? null : start) ?? Date.now();
  const clash = config && key ? disagreeing(config, repository ? [session, repository] : [session], key, from, replaced) : [];
  const taken = !!config && key !== "" && alreadyBound(config, subject, key, from, replaced);

  /** Binds `to`, or puts `target` in the place of the one binding there is (`old`). */
  const bind = async (to: BindingSubject, target: string, label: string, old: Binding | undefined, validFrom: number | null) => {
    if (old) {
      const r = await changeBinding(api, old, target, when, Date.now());
      if (r.outcome === "ended") {
        // Part of it happened: let the day reload, then say what is missing.
        onChanged(t("bindingEnded", { name: name(old.target) }));
        throw t("changeHalfDone", { old: name(old.target), name: label, error: errorText(r.error) });
      }
      if (r.outcome === "unchanged") throw t("changeNotDone", { old: name(old.target), error: errorText(r.error) });
      if (r.outcome === "unsure") throw t("changeUnsure", { error: errorText(r.error) });
    } else {
      await api.bindingOp({ op: "bind", subject: to, target, valid_from: validFrom });
    }
    return t("bindDone", { subject: subjectName(to), name: label });
  };
  const submit = () =>
    guard(async () => {
      const done = await bind(subject, key, name(key), replaced, start);
      setChoice("");
      setOther("");
      return done;
    });

  // A suggestion takes the same way, so that it never disagrees with what the session is bound to.
  const ofSession = config ? openFor(config, session) : [];
  const accept = (target: string, label: string) =>
    guard(() => bind(session, target, label, ofSession[0], config ? sessionStart(config, session, s.first_evidence_at) : s.first_evidence_at));

  const note = replaced
    ? subject.kind === "repository" ? t("bindRepoChangeNote", { repo: repoName }) : null
    : subject.kind === "repository"
      ? t("bindRepoNote", { repo: repoName })
      : start !== null && start !== s.first_evidence_at
        ? t("bindFromLastEnd", { date: date(start) })
        : t("bindSessionNote");

  return (
    <section>
      <h3>{t("sessionTargets")}</h3>
      {!config && s.bound_to.length > 0 && <p>{t("boundTo", { list: names(s.bound_to) })}</p>}
      {unread !== null && <p className="hint">{t("bindingsUnread", { error: unread })}</p>}
      {active.length > 0 && (
        <ul className="rlist">
          {active.map((b) => (
            <li key={b.id}>
              <span className="path" title={`${subjectName(b.subject)} → ${name(b.target)}, ${t("bindingSince", { date: date(b.valid_from) })}`}>
                {subjectName(b.subject)} → <b>{name(b.target)}</b> <span className="vnote">{t("bindingSince", { date: date(b.valid_from) })}</span>
              </span>
              <span className="acts">
                <button
                  className="btn s"
                  disabled={busy}
                  onClick={() => void run({ op: "end", id: b.id, at: when === "start" ? b.valid_from : null }, t("bindingEnded", { name: name(b.target) }))}
                >
                  {t("bindingEnd")}
                </button>
              </span>
            </li>
          ))}
        </ul>
      )}
      {activeTargets.length > 1 && <p className="hint">{t("bindConflict")}</p>}
      {config && past.length > 0 && <p className="note">{t("boundEarlier", { list: names(past) })}</p>}
      {active.length > 0 && (
        <>
          <Choice label={t("bindWhen")} value={when} options={[["now", t("bindWhenNow")], ["start", t("bindWhenStart")]]} onPick={setWhen} />
          <p className="note">{t(when === "now" ? "bindWhenNowNote" : "bindWhenStartNote")}</p>
        </>
      )}
      {s.suggestions.map((g) => (
        <div key={g.target} className="srow">
          <div className="lbl">
            {t("suggestedTarget", { name: g.label })} <span className="muted">{t("fromBranch")}</span>
          </div>
          <div className="ctl acts">
            <button
              className="btn p"
              disabled={busy || ofSession.length > 1}
              onClick={() => void accept(g.target, g.label)}
            >
              {t(ofSession.length > 0 ? "bindChange" : "bindSet")}
            </button>
            <button className="btn s" disabled={busy} onClick={() => run({ op: "reject", subject: session, target: g.target }, t("rejectedDone", { name: g.label }))}>
              {t("rejectAction")}
            </button>
          </div>
        </div>
      ))}
      {config && (
        <>
          {repository && (
            <Choice label={t("bindScope")} value={scope} options={[["session", t("bindThisSession")], ["repository", t("bindWholeRepo")]]} onPick={setScope} />
          )}
          {own.length > 1 ? (
            <p className="note">{t("bindEndOneFirst")}</p>
          ) : (
            <>
              <div className="target-row">
                {/* A repository is observed, not bound to. */}
                <TargetSelect targets={targets.filter((o) => o.group !== "repository")} value={choice} onChange={setChoice} other={other} onOther={setOther} />
                <button className="btn" disabled={busy || !key || key === replaced?.target || taken} onClick={() => void submit()}>
                  {t(replaced ? "bindChange" : "bindSet")}
                </button>
              </div>
              {note && <p className="note">{note}</p>}
              {taken && key !== replaced?.target && <p className="hint">{t("bindTaken", { name: name(key) })}</p>}
              {clash.length > 0 && <p className="hint">{t("bindClash", { list: names(clash) })}</p>}
            </>
          )}
        </>
      )}
    </section>
  );
}

export function SessionSheet({ s, tz, pricing, home = null, targets = [], onChanged, onClose }: {
  s: SessionDay;
  tz: string;
  pricing: PricingInfo;
  /** The user's home folder: paths below it show as `~/…`. */
  home?: string | null;
  /** Known targets, for project names. */
  targets?: TargetOption[];
  /** After a binding change: show the message and reload the day. */
  onChanged?: (message: string, error?: boolean) => void;
  onClose: () => void;
}) {
  const sheetRef = useSheet<HTMLElement>();
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <>
      <div className="scrim" onClick={onClose} />
      <aside ref={sheetRef} aria-modal="true" className="sheet" role="dialog" aria-label={t("sessionAria", { name: s.label ?? s.native_session_id })}>
        <header>
          <div style={{ flex: 1, minWidth: 0 }}>
            <h2>{s.label ?? t("noWorkingDir")}</h2>
            <div className="mono muted">{s.native_session_id}</div>
          </div>
          <button className="btn s" onClick={onClose} style={{ minWidth: 0 }}>
            {t("close")}
          </button>
        </header>
        <div className="body">
          {onChanged && <SessionTargets s={s} tz={tz} targets={targets} onChanged={onChanged} />}
          <SessionDetail s={s} tz={tz} pricing={pricing} home={home} />
        </div>
      </aside>
    </>
  );
}
