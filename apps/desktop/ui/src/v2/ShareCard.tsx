import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorText } from "../api";
import { compact, duration, modelName, money } from "../format";
import { locale, t } from "../i18n";
import { useTrace } from "../SessionInsights";
import type { SessionDay, SessionTrace } from "../types";
import { num } from "./setupParts";

const W = 1200;
const H = 630;
const PAD = 64;
const BARS = 60;
const FONT = '-apple-system, "SF Pro Text", system-ui, sans-serif';
const C = { bg: "#0b0c0e", panel: "#16191d", hi: "#f2f4f6", text: "#c4c9d0", dim: "#8b929b", acc: "#84cc16" };

interface Card {
  heading: string;
  project: string | null;
  date: string;
  models: string;
  facts: [string, string][];
  bars: number[];
}

/** The figures of the whole session. Nothing in here comes from the conversation. */
function cardOf(s: SessionDay, trace: SessionTrace, project: boolean, cost: boolean): Card {
  const { start, end, points } = trace;
  const date = new Intl.DateTimeFormat(locale, { dateStyle: "long", timeZone: trace.timezone });
  const bars = new Array<number>(BARS).fill(0);
  for (const p of points) bars[Math.min(BARS - 1, Math.max(0, Math.floor(((p.at - start) / Math.max(1, end - start)) * BARS)))] += 1;
  const priced = points.filter((p) => p.amount_nano !== null);
  const floor = points.some((p) => p.amount_nano === null || p.partial);
  const agents = trace.actors.length - 1;
  const facts: [string, string][] = [
    [duration(end - start), t("scSpan")],
    [num.format(trace.prompts.length), t("scPrompts")],
    [num.format(points.length), t("scRequests")],
    [num.format(trace.tools.length), t("scTools")],
    [compact(points.reduce((n, p) => n + (p.output ?? 0), 0)), t("scOutput")],
  ];
  if (agents > 0) facts.push([num.format(agents), t("scAgents")]);
  if (cost && priced.length > 0) facts.push([`${floor ? "≥ " : ""}${money(priced.reduce((n, p) => n + p.amount_nano!, 0), trace.currency)}`, t("scCostLabel")]);
  const models = new Map<string, number>();
  for (const p of points) if (p.model) models.set(p.model, (models.get(p.model) ?? 0) + 1);
  return {
    heading: t(s.provider === "codex" ? "scCodex" : "scSession"),
    project: project ? s.label : null,
    date: date.formatRange(start, end),
    models: [...models].sort((a, b) => b[1] - a[1]).slice(0, 3).map(([m]) => modelName(m)).join(" · "),
    facts,
    bars,
  };
}

/** The longest beginning of `text` that fits. */
function fit(g: CanvasRenderingContext2D, text: string, width: number): string {
  if (g.measureText(text).width <= width) return text;
  let n = text.length;
  while (n > 1 && g.measureText(`${text.slice(0, n)}…`).width > width) n -= 1;
  return `${text.slice(0, n)}…`;
}

function draw(canvas: HTMLCanvasElement, card: Card) {
  const g = canvas.getContext("2d");
  if (!g) return;
  const text = (s: string, x: number, y: number, font: string, color: string, width = W - 2 * PAD) => {
    g.font = `${font} ${FONT}`;
    g.fillStyle = color;
    g.fillText(fit(g, s, width), x, y);
  };
  g.fillStyle = C.bg;
  g.fillRect(0, 0, W, H);
  // The bars of the app icon.
  for (const [x, y, w, o] of [[20, 0, 100, 1], [0, 55, 85, 1], [95, 55, 47, 0.45], [35, 110, 70, 1]]) {
    g.globalAlpha = o;
    g.fillStyle = C.acc;
    g.beginPath();
    g.roundRect(W - PAD - 50 + x * 0.35, PAD - 6 + y * 0.35, w * 0.35, 7, 3.5);
    g.fill();
  }
  g.globalAlpha = 1;
  g.textAlign = "right";
  text("tracr", W - PAD - 64, PAD + 26, "600 28px", C.text, 200);
  g.textAlign = "left";
  text(card.project ?? card.heading, PAD, PAD + 32, "650 46px", C.hi, 800);
  text([card.project ? card.heading : null, card.date, card.models].filter(Boolean).join("  ·  "), PAD, PAD + 78, "400 24px", C.dim);

  const columns = 4;
  const gap = 16;
  const w = (W - 2 * PAD - gap * (columns - 1)) / columns;
  card.facts.forEach(([value, label], i) => {
    const x = PAD + (i % columns) * (w + gap);
    const y = 180 + Math.floor(i / columns) * 126;
    g.fillStyle = C.panel;
    g.beginPath();
    g.roundRect(x, y, w, 110, 14);
    g.fill();
    text(value, x + 20, y + 52, "600 36px", C.hi, w - 40);
    text(label, x + 20, y + 86, "400 19px", C.dim, w - 40);
  });

  const base = H - PAD;
  const top = 462;
  const most = Math.max(1, ...card.bars);
  const step = (W - 2 * PAD) / BARS;
  text(t("scActivity"), PAD, top - 10, "400 19px", C.dim);
  card.bars.forEach((n, i) => {
    const h = n === 0 ? 2 : Math.max(5, (n / most) * (base - top - 8));
    g.fillStyle = n === 0 ? C.panel : C.acc;
    g.beginPath();
    g.roundRect(PAD + i * step, base - h, step - 4, h, Math.min(4, h / 2));
    g.fill();
  });
}

/** The session as a picture to pass on (T-0087). Project and cost only if you want them in it. */
export function ShareCard({ s, onClose }: { s: SessionDay; onClose: () => void }) {
  const { trace, error } = useTrace(s.session_id, true);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [project, setProject] = useState(false);
  const [cost, setCost] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const card = useMemo(() => (trace ? cardOf(s, trace, project, cost) : null), [s, trace, project, cost]);
  useEffect(() => {
    if (canvas.current && card) draw(canvas.current, card);
    setNote(null);
  }, [card]);

  const png = () => new Promise<Blob>((done, failed) => canvas.current?.toBlob((b) => (b ? done(b) : failed(new Error("canvas"))), "image/png"));
  const save = async () => {
    try {
      const path = await api.saveCard([...new Uint8Array(await (await png()).arrayBuffer())]);
      if (path) setNote(t("scSaved", { path }));
    } catch (e) {
      setNote(errorText(e));
    }
  };
  // The promise goes in as it is: WebKit takes a picture only right at the click.
  const copy = () => {
    try {
      navigator.clipboard.write([new ClipboardItem({ "image/png": png() })]).then(() => setNote(t("scCopied")), () => setNote(t("scCopyFailed")));
    } catch {
      setNote(t("scCopyFailed"));
    }
  };

  return (
    <section className="panel share" aria-label={t("scOpen")}>
      <div className="ph">
        <h2>{t("scOpen")}</h2>
        <button className="btn s" onClick={onClose}>{t("scClose")}</button>
      </div>
      {error && <p className="vnote">{error}</p>}
      {!error && !card && <p className="vnote">…</p>}
      {card && (
        <>
          <canvas ref={canvas} width={W} height={H} role="img" aria-label={t("scAlt", { text: [card.project ?? card.heading, card.date, ...card.facts.map(([v, l]) => `${v} ${l}`)].join(", ") })} />
          <div className="share-bar">
            <label><input type="checkbox" checked={project} disabled={!s.label} onChange={(e) => setProject(e.target.checked)} /> {t("scProject")}</label>
            <label><input type="checkbox" checked={cost} onChange={(e) => setCost(e.target.checked)} /> {t("scCost")}</label>
            <span className="grow" />
            <button className="btn" onClick={copy}>{t("scCopy")}</button>
            <button className="btn p" onClick={() => void save()}>{t("scSave")}</button>
          </div>
          <p className="vnote" role="status">{note ?? t("scNote")}</p>
        </>
      )}
    </section>
  );
}
