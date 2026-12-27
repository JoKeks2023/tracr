import { useState, type ReactNode } from "react";
import { tildify } from "../format";
import { locale, t } from "../i18n";
import type { EnvOrigin, EnvSeverity } from "../types";

export const SEVERITY_COLOR: Record<EnvSeverity, string> = { error: "var(--bad)", warning: "var(--warn)", info: "var(--info)" };
export const num = new Intl.NumberFormat(locale);

export function kb(bytes: number): string {
  return bytes < 1024 ? `${bytes} B` : `${num.format(Math.round(bytes / 1024))} KB`;
}

export function originLabel(o: EnvOrigin): string {
  return o.kind === "user" ? t("envYours") : o.plugin.split("@")[0];
}

export function dateLabel(ms: number | null): string | null {
  return ms === null ? null : new Intl.DateTimeFormat(locale, { dateStyle: "medium" }).format(new Date(ms));
}

/** One row that opens in place: the name and a line of description, then the facts. */
export function Row({ title, sub, chips, children }: { title: string; sub?: string | null; chips?: ReactNode; children?: ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <li className={`erow ${open ? "open" : ""}`}>
      <button className="ehead" aria-expanded={children ? open : undefined} disabled={!children} onClick={() => setOpen((o) => !o)}>
        <span className="et">
          <b>{title}</b>
          {sub && <span className="vnote">{sub}</span>}
        </span>
        <span className="chips">{chips}</span>
      </button>
      {open && children && <div className="ebody">{children}</div>}
    </li>
  );
}

export function Facts({ rows, home }: { rows: [string, ReactNode | null | undefined][]; home: string | null }) {
  return (
    <dl className="efacts">
      {rows
        .filter(([, v]) => v !== null && v !== undefined && v !== "")
        .map(([k, v], i) => (
          <div key={i}>
            <dt>{k}</dt>
            <dd className={typeof v === "string" && v.startsWith("/") ? "mono" : undefined}>{typeof v === "string" && v.startsWith("/") ? tildify(v, home) : v}</dd>
          </div>
        ))}
    </dl>
  );
}
