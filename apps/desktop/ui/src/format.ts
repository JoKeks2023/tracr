import { locale, t } from "./i18n";
import type { CostView, TokenCount } from "./types";

const clock = new Map<string, Intl.DateTimeFormat>();

/** 24-hour clock time in the reporting timezone. */
export function hhmm(ms: number, timeZone: string): string {
  let f = clock.get(timeZone);
  if (!f) {
    f = new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit", hour12: false, timeZone });
    clock.set(timeZone, f);
  }
  return f.format(ms);
}

/** "2026-09-28" → "Mon 28 Sep". */
/** "Mon 28 Sep", with the year when it is not the current one. */
export function dayLabelYear(day: string): string {
  const label = dayLabel(day);
  const year = day.slice(0, 4);
  return year === String(new Date().getFullYear()) ? label : `${label} ${year}`;
}

export function dayLabel(day: string): string {
  const [y, m, d] = day.split("-").map(Number);
  const date = new Date(Date.UTC(y, m - 1, d));
  return new Intl.DateTimeFormat(locale, { weekday: "short", day: "numeric", month: "short", timeZone: "UTC" }).format(date);
}

export function duration(ms: number): string {
  const minutes = Math.round(ms / 60_000);
  // A section shorter than half a minute is not "0m" (GH #8).
  if (minutes === 0 && ms > 0) return "<1m";
  if (minutes < 60) return `${minutes}m`;
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return m === 0 ? `${h}h` : `${h}h ${m}m`;
}

export function compact(n: number): string {
  if (n >= 1e9) return `${(n / 1e9).toFixed(2)}B`;
  if (n >= 1e6) return `${(n / 1e6).toFixed(n >= 1e8 ? 0 : n >= 1e7 ? 1 : 2)}M`;
  if (n >= 1e3) return `${(n / 1e3).toFixed(n >= 1e5 ? 0 : 1)}k`;
  return String(n);
}

/** A token sum; records that state no value are marked, never counted as zero. */
export function tokens(t: TokenCount): { text: string; unknown: number } {
  return { text: compact(t.sum), unknown: t.unknown_records };
}

export function shortId(id: string, n = 8): string {
  return id.slice(0, n);
}

/** An amount in nano-units, e.g. "$12.34"; amounts under a cent as "<$0.01". */
export function money(nano: number, currency: string): string {
  const units = nano / 1e9;
  const sign = currency === "USD" ? "$" : "";
  const suffix = currency === "USD" ? "" : ` ${currency}`;
  if (units > 0 && units < 0.01) return `<${sign}0.01${suffix}`;
  const digits = units >= 1000 ? 0 : 2;
  return `${sign}${units.toLocaleString("en-US", { minimumFractionDigits: digits, maximumFractionDigits: digits })}${suffix}`;
}

/** An estimate as text: unpriced is never shown as zero. */
export function estimate(c: CostView, currency: string): string {
  if (c.amount_nano === null) {
    return c.unpriced_records + c.not_estimated_records > 0 ? t("unpricedWord") : "—";
  }
  const partial = c.partially_priced_records + c.unpriced_records + c.not_estimated_records > 0;
  return `${partial ? "≥ " : ""}${money(c.amount_nano, currency)}`;
}

/** Why part of an estimate is missing, in words. */
export function reasonText(r: string): string {
  const fixed: Record<string, string> = {
    cache_write_tier_not_reported: t("rCacheWriteTier"),
    service_tier_unknown: t("rServiceTier"),
    model_unknown: t("rModel"),
    web_search_count_not_recorded: t("rWebSearch"),
  };
  if (fixed[r]) return fixed[r];
  const [kind, arg] = r.split(/:(.*)/s);
  if (kind === "no_price_rule") return t("rNoPriceFor", { x: arg });
  if (kind === "category_not_reported") return t("rNotReported", { x: arg.replaceAll("_", " ") });
  if (kind === "no_price_for" || kind === "no_price_for_tool") return t("rNoPriceFor", { x: arg.replaceAll("_", " ") });
  if (kind === "cache_tier_unknown") return t("rCacheTier", { x: arg });
  if (kind === "speed_not_recorded") return t("rSpeed", { x: arg });
  if (kind === "inference_geo_not_recorded") return t("rGeo", { x: arg });
  return r.replaceAll("_", " ");
}

/** "/Users/ada/.claude/projects" → "~/.claude/projects" (the window never needs a user name). */
export function tildify(path: string, home: string | null): string {
  if (!home) return path;
  const h = home.replace(/\/+$/, "");
  return path === h ? "~" : path.startsWith(`${h}/`) ? `~${path.slice(h.length)}` : path;
}

/** A provider as a person names it. */
export function providerName(p: string): string {
  return ({ claude_code: "Claude Code", codex: "Codex" } as Record<string, string>)[p] ?? p.replaceAll("_", " ");
}

/** "1 interval" / "3 intervals" (the unclear windows of a day). */
export function intervals(n: number): string {
  return n === 1 ? t("intervalOne") : t("unclearHint", { n });
}

/** "09:12–10:40", or with the first day named when the session crossed midnight. */
export function spanLabel(first: number, last: number, tz: string): string {
  const day = (ms: number) => new Intl.DateTimeFormat("en-CA", { timeZone: tz }).format(ms);
  const range = `${hhmm(first, tz)}–${hhmm(last, tz)}`;
  if (day(first) === day(last)) return range;
  const short = new Intl.DateTimeFormat(locale, { day: "numeric", month: "short", timeZone: tz }).format(first);
  return `${short} ${range}`;
}

/** "claude-opus-5-5" → "Opus 5.5"; other ids as they are. */
export function modelName(id: string | null): string {
  if (!id) return "?";
  const m = /^claude-([a-z]+)-(\d+)(?:-(\d+))?(?:-\d{8})?$/.exec(id);
  if (!m) return id;
  return `${m[1][0].toUpperCase()}${m[1].slice(1)} ${m[2]}${m[3] ? `.${m[3]}` : ""}`;
}

/** All four token categories of a session, summed (unknown is not counted as zero, see the marks elsewhere). */
export function sessionTokens(usage: { input_fresh: { sum: number }; cache_creation: { sum: number }; cache_read: { sum: number }; output: { sum: number } }[]): number {
  return usage.reduce((n, u) => n + u.input_fresh.sum + u.cache_creation.sum + u.cache_read.sum + u.output.sum, 0);
}

/** "5m ago" style, coarse. */
export function ago(ms: number, now: number): string {
  const m = Math.max(0, Math.round((now - ms) / 60_000));
  if (m < 1) return t("agoNow");
  if (m < 60) return t("agoMin", { n: m });
  const h = Math.floor(m / 60);
  return h < 24 ? t("agoHour", { n: h }) : t("agoDay", { n: Math.floor(h / 24) });
}

/** `mcp__server__tool` as a person would write it. */
export function toolName(name: string): string {
  const m = /^mcp__(.+?)__(.+)$/.exec(name);
  return m ? `${m[1]} · ${m[2]}` : name;
}

export const sessionsN = (n: number): string => (n === 1 ? t("sessionOne") : t("sessionCount", { n }));
export const branchesN = (n: number): string => (n === 1 ? t("branchOne") : t("branchesN", { n }));
export const subagentsN = (n: number): string => (n === 1 ? t("subagentOne") : t("subagentCount", { n }));

/** Adds estimates of several sessions: unpriced parts stay unpriced, nothing becomes zero. */
export function mergeCost(list: CostView[]): CostView {
  const out: CostView = { amount_nano: null, priced_records: 0, partially_priced_records: 0, unpriced_records: 0, not_estimated_records: 0, priced_tokens: 0, unpriced_tokens: 0, reasons: [], assumptions: [] };
  for (const c of list) {
    if (c.amount_nano !== null) out.amount_nano = (out.amount_nano ?? 0) + c.amount_nano;
    out.priced_records += c.priced_records;
    out.partially_priced_records += c.partially_priced_records;
    out.unpriced_records += c.unpriced_records;
    out.not_estimated_records += c.not_estimated_records;
    out.priced_tokens += c.priced_tokens;
    out.unpriced_tokens += c.unpriced_tokens;
    for (const r of c.reasons) if (!out.reasons.includes(r)) out.reasons.push(r);
    for (const a of c.assumptions) if (!out.assumptions.includes(a)) out.assumptions.push(a);
  }
  return out;
}

/** "HH:MM" in `tz` on `day` → epoch ms. */
export function toMs(day: string, time: string, tz: string): number | null {
  const [h, m] = time.split(":").map(Number);
  if (Number.isNaN(h) || Number.isNaN(m)) return null;
  // Find the instant whose wall time in `tz` is day + time (two passes handle DST).
  let guess = Date.parse(`${day}T${time}:00Z`);
  for (let i = 0; i < 2; i++) {
    const parts = new Intl.DateTimeFormat("en-GB", {
      timeZone: tz, year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", hour12: false,
    }).formatToParts(guess);
    const get = (t: string) => Number(parts.find((p) => p.type === t)?.value);
    const shown = Date.UTC(get("year"), get("month") - 1, get("day"), get("hour") % 24, get("minute"));
    guess += Date.parse(`${day}T${time}:00Z`) - shown;
  }
  return guess;
}

export function toTime(ms: number, tz: string): string {
  return new Intl.DateTimeFormat("en-GB", { timeZone: tz, hour: "2-digit", minute: "2-digit", hour12: false }).format(ms);
}


/** A coverage or device state as a person reads it. */
export function stateText(state: string): string {
  const known: Record<string, string> = {
    collecting: t("stCollecting"),
    missing: t("stMissing"),
    degraded: t("stDegraded"),
    gap: t("stGap"),
    unknown: t("stUnknown"),
    active: t("stActive"),
    idle: t("stIdle"),
    locked: t("stLocked"),
    suspended: t("stSuspended"),
  };
  return known[state] ?? state.replaceAll("_", " ");
}

interface AgentRuns {
  actors: { segments: { start: number; end: number }[]; execution_ms: number }[];
}

/**
 * How long agents ran. `elapsed`: time in which at least one ran, so parallel
 * sessions and subagents count each minute once. `sum`: every agent on its own.
 */
export function agentTime(sessions: AgentRuns[]): { elapsed: number; sum: number } {
  const actors = sessions.flatMap((s) => s.actors);
  const spans = actors.flatMap((a) => a.segments).sort((a, b) => a.start - b.start);
  let elapsed = 0;
  let reached = -Infinity;
  for (const g of spans) {
    elapsed += Math.max(0, g.end - Math.max(g.start, reached));
    reached = Math.max(reached, g.end);
  }
  return { elapsed, sum: actors.reduce((n, a) => n + a.execution_ms, 0) };
}

/** "7h 36m added up" when parallel runs make the sum differ from the elapsed time. */
export function agentSum(time: { elapsed: number; sum: number }): string | undefined {
  return duration(time.sum) === duration(time.elapsed) ? undefined : t("agentSum", { x: duration(time.sum) });
}

/** What the elapsed agent time means, with the sum if it differs. */
export function agentHint(time: { elapsed: number; sum: number }): string {
  return [t("agentElapsedHint"), agentSum(time)].filter(Boolean).join("\n");
}
