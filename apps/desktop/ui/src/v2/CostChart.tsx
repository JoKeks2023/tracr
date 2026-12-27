import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { compact, money } from "../format";
import { t } from "../i18n";
import type { ModelCost, TokenKinds } from "../types";
import type { Bucket } from "./buckets";

/** Model → family and colour: the chart reads by family (a handful of colours), the table by model. */
export function familyOf(model: string): { key: string; label: string; color: string } {
  if (model.includes("opus")) return { key: "opus", label: "Opus", color: "var(--purple)" };
  if (model.includes("sonnet")) return { key: "sonnet", label: "Sonnet", color: "var(--teal)" };
  if (model.includes("haiku")) return { key: "haiku", label: "Haiku", color: "var(--info)" };
  if (model.startsWith("gpt") || model.includes("codex")) return { key: "gpt", label: "GPT", color: "var(--warn)" };
  return { key: "other", label: t("catOther"), color: "var(--dim)" };
}

/** In stacking order: neighbours stay apart for colour-blind readers. */
const FAMILIES = ["opus", "sonnet", "haiku", "gpt", "other"].map(familyOf);

export interface Series {
  key: string;
  label: string;
  color: string;
}
/** `n` is null when it is not known (no price); `floor`: at least this much. */
export interface Value {
  n: number | null;
  floor?: boolean;
}
export interface Row {
  key: string;
  /** Under the axis. */
  tick: string;
  /** In the tooltip and the table. */
  label: string;
  values: Partial<Record<string, Value>>;
  note?: string;
}

const sum = (r: Row): number => Object.values(r.values).reduce((a, v) => a + (v?.n ?? 0), 0);

/** The next round number of 1, 2 or 5 at or above `max`. */
function nice(max: number): number {
  if (max <= 0) return 1;
  const mag = 10 ** Math.floor(Math.log10(max));
  const n = max / mag;
  return (n <= 1 ? 1 : n <= 2 ? 2 : n <= 5 ? 5 : 10) * mag;
}

/** A column from `y` down to `y + h`, its upper corners round when it is the end of the stack. */
function column(x: number, y: number, w: number, h: number, top: boolean): string {
  const r = top ? Math.min(4, w / 2, h) : 0;
  return `M${x} ${y + h}V${y + r}q0 ${-r} ${r} ${-r}H${x + w - r}q${r} 0 ${r} ${r}V${y + h}z`;
}

/** Named amounts, each with a bar: for one period, where columns over time say nothing. */
export function BarList({ rows, format }: { rows: { key: string; label: string; value: Value; color?: string; aside?: string }[]; format: (n: number) => string }) {
  const max = Math.max(0, ...rows.map((r) => r.value.n ?? 0));
  return (
    <ul className="barlist">
      {rows.map((r) => (
        <li key={r.key}>
          <span className="t">
            <span className="nm">{r.label}</span>
            <span className="mono">{shown(r.value, format)}</span>
            {r.aside !== undefined && <span className="mono pc">{r.aside}</span>}
          </span>
          <span className="meter" aria-hidden>
            {!!r.value.n && <i style={{ width: `${Math.max(0.5, (r.value.n / max) * 100)}%`, background: r.color }} />}
          </span>
        </li>
      ))}
    </ul>
  );
}

function shown(v: Value | undefined, format: (n: number) => string): string {
  if (!v) return "—";
  return v.n === null ? t("unpricedWord") : `${v.floor ? "≥ " : ""}${format(v.n)}`;
}

/** Stacked columns over time. Hover or the arrow keys read one column; the table below has them all. */
export function StackChart({ title, series, rows, format, axis }: { title: string; series: Series[]; rows: Row[]; format: (n: number) => string; axis: (n: number) => string }) {
  const [at, setAt] = useState<number | null>(null);
  // The chart is drawn at the width it has, so text and bars keep their size.
  const box = useRef<HTMLDivElement>(null);
  const [w, setW] = useState(800);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const measure = () => setW(Math.max(320, Math.round(el.clientWidth)));
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    measure();
    return () => ro.disconnect();
  }, []);
  useEffect(() => setAt(null), [rows]);

  const used = series.filter((s) => rows.some((r) => r.values[s.key]));
  const peak = rows.reduce<Row | null>((a, r) => (a && sum(a) >= sum(r) ? a : r), null);
  if (!peak || sum(peak) === 0) {
    const unpriced = rows.some((r) => Object.values(r.values).some((v) => v?.n === null));
    return <p className="vnote">{t(unpriced ? "anNoPrice" : "anNoUsage")}</p>;
  }
  if (rows.length === 1)
    return <BarList rows={used.map((s) => ({ key: s.key, label: s.label, color: s.color, value: rows[0].values[s.key]! }))} format={format} />;

  const h = 200;
  const left = 48;
  const top = 8;
  const plotH = h - 24 - top;
  const max = nice(sum(peak));
  const band = (w - left) / rows.length;
  const bw = Math.max(1, Math.min(24, band * 0.7));
  const every = Math.ceil(rows.length / Math.max(1, Math.floor((w - left) / 60)));
  const read = (r: Row) => used.filter((s) => r.values[s.key]).map((s) => `${s.label} ${shown(r.values[s.key], format)}`).join(", ") || t("anNoUsage");
  const step = (e: KeyboardEvent) => {
    const to = { ArrowLeft: (at ?? rows.length) - 1, ArrowRight: (at ?? -1) + 1, Home: 0, End: rows.length - 1 }[e.key];
    if (to === undefined) return e.key === "Escape" ? setAt(null) : undefined;
    e.preventDefault();
    setAt(Math.max(0, Math.min(rows.length - 1, to)));
  };
  const tip = at === null ? null : (rows[at] ?? null);
  const tipX = left + ((at ?? 0) + 0.5) * band;
  return (
    <figure className="costchart">
      <div ref={box} className="plot">
        <svg viewBox={`0 0 ${w} ${h}`} width={w} height={h} role="group" tabIndex={0} aria-label={t("anChartAria", { title, n: rows.length, peak: format(sum(peak)), at: peak.label })} onKeyDown={step} onBlur={() => setAt(null)} onPointerLeave={() => setAt(null)}>
          {[0, 0.5, 1].map((f) => {
            const y = top + plotH - f * plotH;
            return (
              <g key={f} aria-hidden="true">
                <line x1={left} x2={w} y1={y} y2={y} stroke="var(--line)" />
                <text x={left - 8} y={y + 4} textAnchor="end" className="chartlab">{axis(max * f)}</text>
              </g>
            );
          })}
          {rows.map((r, i) => {
            const x = left + i * band;
            const parts = used.filter((s) => (r.values[s.key]?.n ?? 0) > 0);
            let y = top + plotH;
            return (
              <g key={r.key} role="img" aria-label={`${r.label}: ${read(r)}`} className={at === i ? "col on" : at === null ? "col" : "col off"} onPointerEnter={() => setAt(i)}>
                <rect x={x} y={0} width={band} height={h} fill="transparent" />
                {parts.map((s, k) => {
                  const full = (r.values[s.key]!.n! / max) * plotH;
                  y -= full;
                  // Two pixels of ground between the parts, where a part is tall enough to give them.
                  const hh = Math.max(1, full - (k > 0 && full > 4 ? 2 : 0));
                  return <path key={s.key} d={column(x + (band - bw) / 2, y, bw, hh, k === parts.length - 1)} fill={s.color} />;
                })}
                {i % every === 0 && (
                  <text x={Math.min(x + band / 2, w - 22)} y={h - 6} textAnchor="middle" className="chartlab" aria-hidden="true">{r.tick}</text>
                )}
              </g>
            );
          })}
        </svg>
        {tip && (
          <div className="ctip" role="status" style={tipX > w / 2 ? { right: w - tipX + band / 2 + 6 } : { left: tipX + band / 2 + 6 }}>
            <b>{tip.label}</b>
            {[...used].reverse().filter((s) => tip.values[s.key]).map((s) => (
              <span key={s.key}>
                <i style={{ background: s.color }} />
                <strong className="mono">{shown(tip.values[s.key], format)}</strong>
                {s.label}
              </span>
            ))}
            {Object.keys(tip.values).length === 0 && <span>{t("anNoUsage")}</span>}
            {tip.note && <small>{tip.note}</small>}
          </div>
        )}
      </div>
      <figcaption>
        <span className="vlegend vnote">
          {used.map((s) => (
            <span key={s.key}>
              <i className="sw" style={{ background: s.color }} />
              {s.label}
              {rows.every((r) => (r.values[s.key]?.n ?? null) === null) && ` (${t("unpricedWord")})`}
            </span>
          ))}
        </span>
        <details>
          <summary>{t("anAsTable")}</summary>
          <div className="scroll">
            <table className="t" aria-label={title}>
              <thead>
                <tr>
                  <th>{t("anPeriod")}</th>
                  {used.map((s) => <th key={s.key} className="r">{s.label}</th>)}
                </tr>
              </thead>
              <tbody>
                {rows.filter((r) => Object.keys(r.values).length > 0).map((r) => (
                  <tr key={r.key}>
                    <td>{r.label}{r.note && <span className="vnote"> {r.note}</span>}</td>
                    {used.map((s) => <td key={s.key} className="r mono">{shown(r.values[s.key], format)}</td>)}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </details>
      </figcaption>
    </figure>
  );
}

/** "$0.50", "$20": amounts on an axis. */
const axisMoney = (currency: string) => (n: number) => {
  const text = n.toLocaleString("en-US", { maximumFractionDigits: n < 0.1 ? 3 : 2 });
  return currency === "USD" ? `$${text}` : `${text} ${currency}`;
};
/** "500k", "2.5M": counts on an axis. */
const axisCount = (n: number) => compact(n).replace(/(\.\d*?)0+(?=[kMB]$)/, "$1").replace(/\.(?=[kMB]$)/, "");

/** What the models of a family cost together: null only when none has a price. */
function familyCost(models: ModelCost[], key: string): Value | undefined {
  const mine = models.filter((m) => familyOf(m.model).key === key);
  if (mine.length === 0) return undefined;
  const priced = mine.filter((m) => m.amount_nano !== null);
  return { n: priced.length > 0 ? priced.reduce((a, m) => a + m.amount_nano! / 1e9, 0) : null, floor: mine.some((m) => m.partial) };
}

/** Cost over time by model family (estimates; what has no price has no bar, never a zero-cost claim). */
export function CostChart({ title, buckets, currency }: { title: string; buckets: Bucket[]; currency: string }) {
  const rows = useMemo(
    () =>
      buckets.map((b) => {
        const values: Row["values"] = Object.fromEntries(FAMILIES.flatMap((f) => {
          const v = familyCost(b.models, f.key);
          return v ? [[f.key, v]] : [];
        }));
        const parts = Object.values(values);
        const total: Value = { n: parts.reduce((a, v) => a + (v?.n ?? 0), 0), floor: parts.some((v) => v?.floor) };
        const together = parts.length > 1 && total.n! > 0;
        return { key: b.key, tick: b.tick, label: b.label, values, note: together ? t("anTogether", { x: shown(total, (n) => money(n * 1e9, currency)) }) : undefined };
      }),
    [buckets, currency],
  );
  return <StackChart title={title} series={FAMILIES} rows={rows} format={(n) => money(n * 1e9, currency)} axis={axisMoney(currency)} />;
}

export type TokenKind = keyof TokenKinds;

/** Tokens over time by kind, each kind in its own colour wherever it appears. */
export function TokenChart({ title, kinds, buckets }: { title: string; kinds: TokenKind[]; buckets: Bucket[] }) {
  const all: Record<TokenKind, Series> = {
    input: { key: "input", label: t("anInput"), color: "var(--info)" },
    output: { key: "output", label: t("output"), color: "var(--acc)" },
    cache_read: { key: "cache_read", label: t("anCacheRead"), color: "var(--purple)" },
    cache_write: { key: "cache_write", label: t("anCacheWrite"), color: "var(--teal)" },
  };
  const names = kinds.join();
  const rows = useMemo(
    () =>
      buckets.map((b) => ({
        key: b.key,
        tick: b.tick,
        label: b.label,
        note: b.note,
        values: b.requests === 0 ? {} : Object.fromEntries(kinds.map((k) => [k, { n: b.tokens[k].sum, floor: b.tokens[k].unknown_records > 0 }])),
      })),
    [buckets, names], // eslint-disable-line react-hooks/exhaustive-deps
  );
  return <StackChart title={title} series={kinds.map((k) => all[k])} rows={rows} format={compact} axis={axisCount} />;
}

/** Which models answered, as a ring with a legend: share of the requests by family. */
export function ModelRing({ models }: { models: ModelCost[] }) {
  const total = models.reduce((a, m) => a + m.records, 0);
  const parts = FAMILIES.map((f) => ({ ...f, n: models.filter((m) => familyOf(m.model).key === f.key).reduce((a, m) => a + m.records, 0) })).filter((p) => p.n > 0);
  if (total === 0) return <p className="vnote">{t("anNoUsage")}</p>;
  const r = 44;
  const c = 2 * Math.PI * r;
  const gap = parts.length > 1 ? 2 : 0;
  let from = 0;
  return (
    <div className="mring">
      <svg viewBox="0 0 108 108" width="108" height="108" role="img" aria-label={parts.map((p) => `${p.label} ${percent(p.n / total)}`).join(", ")}>
        {parts.map((p) => {
          const len = (p.n / total) * c;
          const start = from;
          from += len;
          return (
            <circle key={p.key} cx="54" cy="54" r={r} fill="none" stroke={p.color} strokeWidth="16" strokeDasharray={`${Math.max(1, len - gap)} ${c}`} strokeDashoffset={-start} transform="rotate(-90 54 54)">
              <title>{`${p.label} · ${percent(p.n / total)} · ${p.n.toLocaleString("en-US")}`}</title>
            </circle>
          );
        })}
      </svg>
      <ul>
        {parts.map((p) => (
          <li key={p.key}>
            <i className="sw" style={{ background: p.color }} />
            <span className="nm">{p.label}</span>
            <span className="mono vnote">{p.n.toLocaleString("en-US")}</span>
            <span className="mono pc">{percent(p.n / total)}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** A share in whole percent; one too small to round is still not nothing. */
export function percent(x: number): string {
  if (x > 0 && x < 0.005) return "<1 %";
  if (x < 1 && x > 0.995) return ">99 %";
  return `${Math.round(x * 100)} %`;
}
