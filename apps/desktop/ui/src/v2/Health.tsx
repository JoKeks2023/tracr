import { useState, type ReactNode } from "react";
import { tildify } from "../format";
import { locale, t } from "../i18n";
import type { EnvCategory, EnvFinding, EnvSeverity, Environment } from "../types";
import { rule } from "./rules";

type Key = Parameters<typeof t>[0];
type By = "category" | "rule" | "file";

const SEVERITIES: { id: EnvSeverity; one: Key; many: Key }[] = [
  { id: "error", one: "healthError", many: "envErrors" },
  { id: "warning", one: "healthWarning", many: "envWarnings" },
  { id: "info", one: "healthInfo", many: "envInfos" },
];
const RANK: Record<EnvSeverity, number> = { error: 0, warning: 1, info: 2 };

const CATEGORIES: { id: EnvCategory; label: Key; icon: ReactNode }[] = [
  { id: "security", label: "healthSecurity", icon: <path d="M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z" /> },
  { id: "sessions", label: "healthSessions", icon: <path d="M4 5h16v11H10l-5 4v-4H4z" /> },
  { id: "skills_hooks", label: "healthSkillsHooks", icon: <path d="M13 3L5 13h6l-1 8 9-11h-6z" /> },
  { id: "configuration", label: "healthConfiguration", icon: <path d="M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4" /> },
  { id: "plugins", label: "healthPlugins", icon: <path d="M9 3v5M15 3v5M6 8h12v3a6 6 0 01-12 0zM12 17v4" /> },
  { id: "instructions", label: "healthInstructions", icon: <path d="M6 3h9l4 4v14H6zM9 11h7M9 15h7" /> },
];

const num = new Intl.NumberFormat(locale);

function kb(bytes: number): string {
  return bytes < 1024 ? `${bytes} B` : `${num.format(Math.round(bytes / 1024))} KB`;
}

function detailText(f: EnvFinding): string | null {
  if (!f.detail) return null;
  const tpl = rule(f.rule)[2];
  const d = f.rule === "CMD-01" ? kb(Number(f.detail)) : /^\d+$/.test(f.detail) ? num.format(Number(f.detail)) : f.detail;
  return tpl ? tpl.replace("{d}", () => d) : d;
}

function subjectText(f: EnvFinding): string {
  return f.subject || t("noWorkingDir");
}

function counted(n: number, one: Key, many: Key): string {
  return n === 1 ? t(one) : t(many, { n: num.format(n) });
}

interface Group {
  id: string;
  title: string;
  icon?: ReactNode;
  mono?: boolean;
  rules: { id: string; severity: EnvSeverity; list: EnvFinding[] }[];
}

/** Findings of one group by rule, the worst first. */
function byRule(list: EnvFinding[]): Group["rules"] {
  const by = new Map<string, EnvFinding[]>();
  for (const f of list) by.set(f.rule, [...(by.get(f.rule) ?? []), f]);
  return [...by.entries()]
    .map(([id, fs]) => ({ id, list: fs, severity: fs.reduce<EnvSeverity>((s, f) => (RANK[f.severity] < RANK[s] ? f.severity : s), "info") }))
    .sort((a, b) => RANK[a.severity] - RANK[b.severity] || a.id.localeCompare(b.id));
}

function groupsOf(findings: EnvFinding[], by: By, home: string | null): Group[] {
  const pick = (id: string, title: string, list: EnvFinding[], more?: Partial<Group>): Group => ({ id, title, rules: byRule(list), ...more });
  if (by === "category") return CATEGORIES.map((c) => pick(c.id, t(c.label), findings.filter((f) => f.category === c.id), { icon: c.icon })).filter((g) => g.rules.length > 0);
  if (by === "rule") {
    const rules = byRule(findings);
    return SEVERITIES.map((s) => ({ id: s.id, title: t(s.many), rules: rules.filter((r) => r.severity === s.id) })).filter((g) => g.rules.length > 0);
  }
  const files = new Map<string, EnvFinding[]>();
  for (const f of findings) {
    const key = f.file ?? (f.session ? "sessions" : "none");
    files.set(key, [...(files.get(key) ?? []), f]);
  }
  return [...files.entries()]
    .map(([key, list]) => (key === "sessions" ? pick(key, t("healthSessions"), list) : key === "none" ? pick(key, t("healthNoFile"), list) : pick(key, tildify(key, home), list, { mono: true })))
    .sort((a, b) => RANK[a.rules[0].severity] - RANK[b.rules[0].severity] || Number(b.mono ?? false) - Number(a.mono ?? false) || a.title.localeCompare(b.title));
}

function levelOf(score: number): { word: Key; color: string } {
  if (score >= 90) return { word: "healthExcellent", color: "var(--acc)" };
  if (score >= 75) return { word: "healthGood", color: "var(--acc)" };
  if (score >= 50) return { word: "healthFair", color: "var(--warn)" };
  return { word: "healthPoor", color: "var(--bad)" };
}

/** Severity as a shape and a word, not only as a colour. */
function Mark({ severity }: { severity: EnvSeverity }) {
  return (
    <svg className={`hl-mark ${severity}`} viewBox="0 0 16 16" role="img" aria-label={t(SEVERITIES[RANK[severity]].one)}>
      {severity === "error" ? (
        <path d="M5.2 1.5h5.6l3.7 3.7v5.6l-3.7 3.7H5.2l-3.7-3.7V5.2zM5.8 5.8l4.4 4.4M10.2 5.8l-4.4 4.4" />
      ) : severity === "warning" ? (
        <path d="M8 1.8l6.6 12H1.4zM8 6.4v3.4M8 11.7v.1" />
      ) : (
        <path d="M8 1.5a6.5 6.5 0 100 13 6.5 6.5 0 000-13zM8 7.3v3.8M8 4.8v.1" />
      )}
    </svg>
  );
}

function Score({ score }: { score: number }) {
  const { word, color } = levelOf(score);
  const r = 34;
  const c = 2 * Math.PI * r;
  return (
    <div className="hl-score">
      <svg viewBox="0 0 80 80" width="96" height="96" role="img" aria-label={`${t("envScore")}: ${t("healthOf", { n: score, word: t(word) })}`}>
        <circle cx="40" cy="40" r={r} fill="none" stroke="var(--track)" strokeWidth="6" />
        {score > 0 && <circle cx="40" cy="40" r={r} fill="none" stroke={color} strokeWidth="6" strokeLinecap="round" strokeDasharray={`${(score / 100) * c} ${c}`} transform="rotate(-90 40 40)" />}
        <text x="40" y="41" textAnchor="middle" className="ringtext">{score}</text>
        <text x="40" y="53" textAnchor="middle" className="hl-word">{t(word)}</text>
      </svg>
    </div>
  );
}

function RuleRow({ r, home, showFile, onOpenSession }: { r: Group["rules"][number]; home: string | null; showFile: boolean; onOpenSession: (id: string, day: string) => void }) {
  const [open, setOpen] = useState(false);
  const [title, advice] = rule(r.id);
  const sessions = r.list.every((f) => f.session);
  const n = r.list.length;
  return (
    <li className="hl-rule">
      <div className="hl-head">
        <Mark severity={r.severity} />
        <div className="hl-text">
          <b>{title}</b>
          <p className="vnote">{advice}</p>
        </div>
        <div className="hl-side">
          <span className="vnote">{sessions ? counted(n, "healthSessionOne", "healthSessionsN") : counted(n, "healthPlaceOne", "healthPlaces")}</span>
          <button className="btn s" aria-expanded={open} aria-label={`${t(open ? "healthHide" : n === 1 ? "healthShow" : "healthShowAll")}: ${title}`} onClick={() => setOpen(!open)}>
            {t(open ? "healthHide" : n === 1 ? "healthShow" : "healthShowAll")}
          </button>
        </div>
      </div>
      {open && (
        <ul className="elist hl-items">
          {r.list.map((f, i) => {
            const detail = detailText(f);
            return (
              <li key={i} className="erow flat">
                <span className="et">
                  <b title={subjectText(f)}>{subjectText(f)}</b>
                  {showFile && f.file && <span className="vnote mono" title={f.file}>{tildify(f.file, home)}</span>}
                </span>
                <span className="chips">
                  {detail && <span className="chip" title={detail}>{detail}</span>}
                  {f.session && <button className="chip" onClick={() => onOpenSession(f.session!.id, f.session!.day)}>{t("secOpen")}</button>}
                </span>
              </li>
            );
          })}
          <li className="vnote mono hl-id">{r.id}</li>
        </ul>
      )}
    </li>
  );
}

/** What the check of the Claude Code setup found (T-0080): a score, three counts that filter, and the rules in groups. */
export function HealthView({ environment, home, onOpenSession }: { environment: Environment; home: string | null; onOpenSession: (id: string, day: string) => void }) {
  const { findings, score } = environment;
  const [by, setBy] = useState<By>("category");
  const [only, setOnly] = useState<EnvSeverity | null>(null);
  const [query, setQuery] = useState("");
  const [closed, setClosed] = useState<ReadonlySet<string>>(new Set());

  const q = query.trim().toLowerCase();
  const matches = (f: EnvFinding) => [f.rule, rule(f.rule)[0], f.subject, f.file ? tildify(f.file, home) : ""].some((x) => x.toLowerCase().includes(q));
  const shown = findings.filter((f) => (only === null || f.severity === only) && (!q || matches(f)));
  const groups = groupsOf(shown, by, home);
  const toggle = (key: string) => {
    const next = new Set(closed);
    if (!next.delete(key)) next.add(key);
    setClosed(next);
  };

  return (
    <div className="hl">
      <div className="hl-top">
        <Score score={score} />
        {SEVERITIES.map((s) => {
          const list = findings.filter((f) => f.severity === s.id);
          const where = CATEGORIES.filter((c) => list.some((f) => f.category === c.id)).map((c) => t(c.label));
          return (
            <button key={s.id} className={`hl-card ${s.id}`} aria-pressed={only === s.id} disabled={list.length === 0 && only !== s.id} onClick={() => setOnly(only === s.id ? null : s.id)}>
              <span className="hl-lab"><Mark severity={s.id} />{t(s.many)}</span>
              <span className={`hl-n ${list.length === 0 ? "none" : ""}`}>{num.format(list.length)}</span>
              <span className="vnote hl-where" title={where.join(", ")}>{where.length > 0 ? where.join(", ") : t("healthNone")}</span>
            </button>
          );
        })}
      </div>
      <p className="vnote hl-how">{t("envScoreNote")}</p>
      {findings.length === 0 ? (
        <p className="vnote">{t("envNoFindings")}</p>
      ) : (
        <>
          <div className="hl-bar">
            <div className="seg" role="group" aria-label={t("healthBy")}>
              {(["category", "rule", "file"] as const).map((b) => (
                <button key={b} aria-pressed={by === b} onClick={() => setBy(b)}>
                  {t(b === "category" ? "healthByCategory" : b === "rule" ? "healthByRule" : "healthByFile")}
                </button>
              ))}
            </div>
            <input className="sinput" type="search" value={query} placeholder={t("healthFilter")} aria-label={t("healthFilter")} onChange={(e) => setQuery(e.target.value)} />
          </div>
          {groups.length === 0 && (
            <p className="vnote hl-none">
              {t("healthNoMatch")}{" "}
              <button className="btn s" onClick={() => (setOnly(null), setQuery(""))}>{t("healthReset")}</button>
            </p>
          )}
          {groups.map((g) => {
            const key = `${by}:${g.id}`;
            const open = !closed.has(key);
            const places = g.rules.reduce((n, r) => n + r.list.length, 0);
            const amount = g.rules.every((r) => r.list.every((f) => f.session)) ? counted(places, "healthSessionOne", "healthSessionsN") : counted(places, "healthPlaceOne", "healthPlaces");
            return (
              <section key={key} className="hl-group" aria-label={g.title}>
                <h2>
                  <button aria-expanded={open} onClick={() => toggle(key)}>
                    {g.icon && <svg className="hl-icon" viewBox="0 0 24 24" aria-hidden="true">{g.icon}</svg>}
                    <span className={`hl-title ${g.mono ? "mono" : ""}`} title={g.title}>{g.title}</span>
                    <span className="vnote">{counted(g.rules.length, "healthRuleOne", "healthRules")}, {amount}</span>
                    <svg className="hl-chev" viewBox="0 0 16 16" aria-hidden="true"><path d="M4 6l4 4 4-4" /></svg>
                  </button>
                </h2>
                {open && (
                  <ul className="hl-rules">
                    {g.rules.map((r) => (
                      <RuleRow key={r.id} r={r} home={home} showFile={by !== "file"} onOpenSession={onOpenSession} />
                    ))}
                  </ul>
                )}
              </section>
            );
          })}
        </>
      )}
    </div>
  );
}
