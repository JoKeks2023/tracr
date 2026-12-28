import { useEffect, useMemo, useState, type ReactNode } from "react";
import { api } from "../api";
import { ChatView, type ChatJump } from "../Chat";
import { t } from "../i18n";
import { CostTab } from "../SessionCost";
import { SessionDetail } from "../SessionDetail";
import { FilesView } from "../SessionFiles";
import { HooksSection } from "../SessionHooks";
import { ContextView, ToolsView, TraceView, useAbout, useOutcomes, useTrace } from "../SessionInsights";
import type { SessionDay, SessionList } from "../types";
import { ShareCard } from "./ShareCard";

const TABS = ["overview", "chat", "trace", "files", "context", "tools", "cost"] as const;
export type SessionTab = (typeof TABS)[number];

/** A session laid out in full. The tab is the caller's, so that it stays while you step through a list. */
export function SessionPage({ s, list, tab, onTab: setTab, onBack, backLabel, actions }: { s: SessionDay; list: SessionList; tab: SessionTab; onTab: (tab: SessionTab) => void; onBack?: () => void; backLabel?: string; actions?: ReactNode }) {
  const [jump, setJump] = useState<ChatJump | null>(null);
  const [sharing, setSharing] = useState(false);
  const needsTrace = tab === "trace" || tab === "context" || tab === "tools";
  useEffect(() => (setJump(null), setSharing(false)), [s.session_id]);
  const { trace, error } = useTrace(s.session_id, needsTrace);
  const outcomes = useOutcomes(s.session_id, tab === "trace" || tab === "tools");
  const about = useAbout(s.session_id);
  const names = useMemo(() => new Map((about?.agents ?? []).flatMap((a) => (a.label ? [[a.agent, a.label] as const] : []))), [about]);
  const toChat = (j: ChatJump) => (setJump(j), setTab("chat"));
  return (
    <div className="body">
      {onBack && (
        <div>
          <button className="btn s" onClick={onBack}>‹ {backLabel}</button>
        </div>
      )}
      <header>
        <div className="pj-headrow">
          <h2 className="pj-title" title={about?.title ? t(about.title_by_you ? "titleByYou" : "titleByClaude") : undefined}>{about?.title ?? s.label ?? t("noWorkingDir")}</h2>
          <span className="chips">
            {!sharing && <button className="btn s" onClick={() => setSharing(true)}>{t("scOpen")}</button>}
            {actions}
          </span>
        </div>
        {about?.title && <p className="pj-about">{s.label ?? t("noWorkingDir")}{s.git_branch && <span className="vnote mono"> {s.git_branch}</span>}</p>}
        <div className="vnote mono">{s.native_session_id}</div>
        {about && (about.worktree_path || about.pull_requests.length > 0) && (
          <div className="chips pj-links">
            {about.worktree_path && <span className="chip" title={about.worktree_path}>{t("worktreeChip", { name: about.worktree_branch ?? about.worktree_path.split("/").pop()! })}</span>}
            {about.pull_requests.slice(-8).map((p) => (
              <button key={`${p.repository}#${p.number}`} className="chip" title={t("prOpen")} onClick={() => void api.openPullRequest(s.session_id, p.repository, p.number).catch(() => undefined)}>
                {p.repository.split("/")[1]}#{p.number}
              </button>
            ))}
            {about.pull_requests.length > 8 && <span className="vnote">{t("prMore", { n: about.pull_requests.length - 8 })}</span>}
          </div>
        )}
      </header>
      {sharing && <ShareCard key={s.session_id} s={s} onClose={() => setSharing(false)} />}
      <div className="seg" role="group" aria-label={t("tabsAria")} style={{ alignSelf: "flex-start" }}>
        {TABS.map((k) => (
          <button key={k} aria-pressed={tab === k} onClick={() => (setTab(k), setJump(null))}>
            {t(({ overview: "tabOverview", chat: "tabChat", files: "tabFiles", trace: "tabTrace", context: "tabContext", tools: "tabTools", cost: "tabCost" } as const)[k])}
          </button>
        ))}
      </div>
      <div className="panel">
        {tab === "overview" && <SessionDetail s={s} tz={list.timezone} pricing={list.pricing} range />}
        {tab === "chat" && <ChatView key={`${s.session_id}/${jump?.agent ?? ""}/${jump?.call ?? ""}`} sessionId={s.session_id} jump={jump} names={names} />}
        {tab === "files" && <FilesView sessionId={s.session_id} onChat={toChat} />}
        {needsTrace && error && <p className="vnote">{error}</p>}
        {needsTrace && !error && !trace && <p className="vnote">…</p>}
        {tab === "trace" && trace && <TraceView trace={trace} outcomes={outcomes} about={about} onChat={toChat} />}
        {tab === "context" && trace && <ContextView trace={trace} sessionId={s.session_id} />}
        {tab === "tools" && trace && <ToolsView trace={trace} outcomes={outcomes} />}
        {tab === "tools" && trace && <HooksSection sessionId={s.session_id} />}
        {tab === "cost" && <CostTab sessionId={s.session_id} />}
      </div>
    </div>
  );
}
