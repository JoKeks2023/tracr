import { dayLabelYear } from "../format";
import { locale, t } from "../i18n";
import type { CostDay, ModelCost, TokenKinds } from "../types";

/** A column of a chart: a day, or a week or month of days added up. */
export interface Bucket {
  key: string;
  tick: string;
  label: string;
  note?: string;
  models: ModelCost[];
  tokens: TokenKinds;
  requests: number;
}

export type Grain = "day" | "week" | "month";

const KINDS = ["input", "output", "cache_read", "cache_write"] as const;

/** Columns stay wide enough to hit: days up to about three months, then weeks, then months. */
export function grainOf(days: number): Grain {
  return days <= 100 ? "day" : days <= 730 ? "week" : "month";
}

const utc = (day: string): Date => new Date(`${day}T00:00:00Z`);

/** The first day of the week (Monday) or month a day is in. */
function startOf(day: string, grain: Grain): string {
  if (grain === "day") return day;
  if (grain === "month") return `${day.slice(0, 7)}-01`;
  const d = utc(day);
  d.setUTCDate(d.getUTCDate() - ((d.getUTCDay() + 6) % 7));
  return d.toISOString().slice(0, 10);
}

function names(day: string, grain: Grain): { tick: string; label: string } {
  const f = (o: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat(locale, { ...o, timeZone: "UTC" }).format(utc(day));
  if (grain === "month") return { tick: f({ month: "short", year: "2-digit" }), label: f({ month: "long", year: "numeric" }) };
  const tick = f({ day: "numeric", month: "short" });
  return { tick, label: grain === "day" ? dayLabelYear(day) : t("anWeekOf", { day: dayLabelYear(day) }) };
}

/** Adds the days up per column. Sessions are only stated per day: one that runs on two days would count twice. */
export function bucketsOf(days: CostDay[], grain: Grain): Bucket[] {
  const out = new Map<string, Bucket & { prompts: number }>();
  for (const d of days) {
    const key = startOf(d.day, grain);
    let b = out.get(key);
    if (!b) {
      const none = () => ({ sum: 0, unknown_records: 0 });
      b = { key, ...names(key, grain), models: [], tokens: { input: none(), output: none(), cache_read: none(), cache_write: none() }, requests: 0, prompts: 0 };
      out.set(key, b);
    }
    for (const m of d.models) {
      const have = b.models.find((x) => x.model === m.model);
      if (!have) b.models.push({ ...m });
      else {
        have.records += m.records;
        have.tokens += m.tokens;
        have.partial ||= m.partial;
        if (m.amount_nano !== null) have.amount_nano = (have.amount_nano ?? 0) + m.amount_nano;
      }
    }
    for (const k of KINDS) {
      b.tokens[k].sum += d.activity.tokens[k].sum;
      b.tokens[k].unknown_records += d.activity.tokens[k].unknown_records;
    }
    b.requests += d.activity.requests;
    b.prompts += d.activity.prompts;
    const counts = { requests: b.requests, prompts: b.prompts, sessions: d.activity.sessions };
    b.note = grain === "day" ? t("anDayNote", counts) : t("anSpanNote", counts);
  }
  return [...out.values()];
}
