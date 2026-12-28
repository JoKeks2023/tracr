import { invoke } from "@tauri-apps/api/core";
export type RootKind = "provider" | "repository" | "config";
import type { BindingConfig, BindingOp, ProjectOp, ProjectsView, SessionQuery, SessionSearch, SetupView } from "./types";
import type { CorrectionRequest, ManualRequest, DayAgents, DayList, Refreshed, SessionList, ChatPage, ChatQuery, FilesOnDisk, SessionAbout, SessionContext, SessionFiles, SessionOutcomes, SessionTitle, SessionTrace, Limits, ProjectOverview, QuotaPrefs, RangePermissions, Routing, Safeguard, SafeguardId, RangeTools, RangeHooks, HookRuns, HooksView, AutostartView, Jump, DocumentText, Environment, Library, Analytics, Breakdown, CostAlertPrefs, McpView, NoticePrefs, SecretScan, Fleet, Status, TargetOption, TargetOverview } from "./types";

// The only way the window reaches tracr: its own commands (AD-12).
export const api = {
  status: () => invoke<Status>("status"),
  days: () => invoke<DayList>("days"),
  dayAgents: (day: string) => invoke<DayAgents>("day_agents", { day }),
  /** Sessions active between two days (inclusive), newest first. */
  sessions: (from: string, to: string) => invoke<SessionList>("sessions", { from, to }),
  /** One session in time: actors, prompts, tool calls (names), request sizes. */
  sessionTrace: (sessionId: string) => invoke<SessionTrace>("session_trace", { sessionId }),
  sessionFiles: (sessionId: string) => invoke<SessionFiles>("session_files", { sessionId }),
  sessionFilesOnDisk: (sessionId: string) => invoke<FilesOnDisk>("session_files_on_disk", { sessionId }),
  sessionChat: (sessionId: string, query: ChatQuery) => invoke<ChatPage>("session_chat", { sessionId, query }),
  sessionOutcomes: (sessionId: string) => invoke<SessionOutcomes>("session_outcomes", { sessionId }),
  sessionBreakdown: (sessionId: string) => invoke<Breakdown>("session_breakdown", { sessionId }),
  rangePermissions: (from: string, to: string) => invoke<RangePermissions>("range_permissions", { from, to }),
  rangeHooks: (from: string, to: string) => invoke<RangeHooks>("range_hooks", { from, to }),
  rangeTools: (from: string, to: string) => invoke<RangeTools>("range_tools", { from, to }),
  rangeBreakdown: (from: string, to: string, project: string | null) => invoke<Breakdown>("range_breakdown", { from, to, project }),
  sessionHookRuns: (sessionId: string) => invoke<HookRuns>("session_hook_runs", { sessionId }),
  sessionContext: (sessionId: string) => invoke<SessionContext>("session_context", { sessionId }),
  sessionAbout: (sessionId: string) => invoke<SessionAbout>("session_about", { sessionId }),
  sessionTitles: (from: string, to: string) => invoke<SessionTitle[]>("session_titles", { from, to }),
  openPullRequest: (sessionId: string, repository: string, number: number) =>
    invoke<void>("open_pull_request", { sessionId, repository, number }),
  openChangedFile: (sessionId: string, path: string, reveal: boolean) =>
    invoke<void>("open_changed_file", { sessionId, path, reveal }),
  /** Percent of each limit window as the providers report it. */
  limits: () => invoke<Limits>("limits"),
  /** Opt in (true) or out (false) of routing Claude Code's statusLine through tracr. */
  limitsTap: (install: boolean) => invoke<void>("limits_tap", { install }),
  /** Sessions of a range grouped by project, repository or none. */
  projectOverview: (from: string, to: string) => invoke<ProjectOverview>("project_overview", { from, to }),
  targetOverview: (from: string, to: string) => invoke<TargetOverview>("target_overview", { from, to }),
  /** Running Claude Code sessions (registry of the approved home), spend of the last hour, cache life. */
  fleetState: () => invoke<Fleet>("fleet_state"),
  /** Brings the terminal tab of a running session to the front. */
  showTerminal: (nativeSessionId: string) => invoke<Jump>("show_terminal", { nativeSessionId }),
  autostartState: () => invoke<AutostartView>("autostart_state"),
  /** Open tracr at login (a LaunchAgent in your own Library folder) or stop doing so. */
  autostartSet: (on: boolean) => invoke<void>("autostart_set", { on }),
  /** How Claude Code is set up and its check, read on demand from the approved Claude folder. */
  environment: () => invoke<Environment>("environment"),
  /** Skills, commands, agents, memory, plans and canon of the approved folders: names, no text. */
  library: () => invoke<Library>("library"),
  document: (path: string) => invoke<DocumentText>("document", { path }),
  openDocument: (path: string, reveal: boolean) => invoke<void>("open_document", { path, reveal }),
  hooksState: () => invoke<HooksView>("hooks_state"),
  /** Opt in or out of Claude Code's hooks (needs you, your turn); a copy of the settings is made first. */
  hooksSet: (install: boolean) => invoke<void>("hooks_set", { install }),
  /** Groups of permission rules tracr can add to Claude Code's settings, and which are there. */
  safeguards: () => invoke<Safeguard[]>("safeguards"),
  /** Adds the rules of one group, or removes those tracr added; a copy of the settings is made first. */
  safeguardSet: (id: SafeguardId, on: boolean) => invoke<void>("safeguard_set", { id, on }),
  /** The models subagents run on: the default and those of your own agents. */
  agentModels: () => invoke<Routing>("agent_models"),
  /** Sets (or with null removes) the model of an agent file, or without a path the default. A copy is made first. */
  agentModelSet: (path: string | null, model: string | null) => invoke<void>("agent_model_set", { path, model }),
  /** Activity, tokens and cost per day, model and project, cache health and a what-if over a range of days (estimates), of all projects or one. */
  analytics: (from: string, to: string, project: string | null) => invoke<Analytics>("analytics", { from, to, project }),
  getCostAlerts: () => invoke<CostAlertPrefs>("get_cost_alerts"),
  setCostAlerts: (prefs: CostAlertPrefs) => invoke<void>("set_cost_alerts", { prefs }),
  getNoticePrefs: () => invoke<NoticePrefs>("get_notice_prefs"),
  setNoticePrefs: (prefs: NoticePrefs) => invoke<void>("set_notice_prefs", { prefs }),
  mcpState: () => invoke<McpView>("mcp_state"),
  mcpSet: (enabled: boolean) => invoke<void>("mcp_set", { enabled }),
  getQuotaPrefs: () => invoke<QuotaPrefs>("get_quota_prefs"),
  setQuotaPrefs: (prefs: QuotaPrefs) => invoke<void>("set_quota_prefs", { prefs }),
  refresh: () => invoke<Refreshed>("refresh"),
  /** Several corrections as one step: all are recorded or none. */
  correctBatch: (reqs: CorrectionRequest[]) => invoke<string[]>("correct_batch", { reqs }),
  correct: (req: CorrectionRequest) => invoke<string>("correct", { req }),
  manual: (req: ManualRequest) => invoke<string>("manual", { req }),
  review: (day: string, reason?: string) => invoke<string>("review", { day, reason }),
  dismiss: (day: string, fingerprint: string) => invoke<string>("dismiss", { day, fingerprint }),
  targets: () => invoke<TargetOption[]>("targets"),
  /** Approves `~/.claude` (Claude Code's home: the session registry, later its configuration). */
  approveConfigRoot: () => invoke<void>("approve_config_root"),
  approveRoots: (paths: string[]) => invoke<void>("approve_roots", { paths }),
  /** Opens the native folder panel and approves the pick. Resolves to the path, or null if cancelled. */
  chooseRoot: (kind: RootKind) => invoke<string | null>("choose_root", { kind }),
  /** Chooses the reporting time zone (null: follow the system) and rebuilds. Refused once a day is reviewed. */
  setTimezone: (name: string | null) => invoke<void>("set_timezone", { name }),
  setMenuLanguage: (german: boolean) => invoke<void>("set_menu_language", { german }),
  projects: () => invoke<ProjectsView>("projects"),
  /** Creates, renames or deletes a project, or maps a repository; resolves to the project id. */
  projectOp: (op: ProjectOp) => invoke<string>("project_op", { op }),
  bindings: () => invoke<BindingConfig>("bindings"),
  bindingOp: (op: BindingOp) => invoke<string>("binding_op", { op }),
  searchSessions: (query: SessionQuery) => invoke<SessionSearch>("search_sessions", { query }),
  /** Looks for known keys in all approved transcripts; can take a while. */
  secretScan: () => invoke<SecretScan>("secret_scan"),
  projectSetup: () => invoke<SetupView>("project_setup"),
  /** Stops reading a root; what was imported stays in the ledger. */
  removeRoot: (kind: RootKind, path: string) => invoke<void>("remove_root", { kind, path }),
  /** Resolves to the written path, or null if the save panel was cancelled. */
  /** Saves a drawn picture where the user chooses; null: cancelled. */
  saveCard: (png: number[]) => invoke<string | null>("save_card", { png }),
  exportCsv: (kind: "timesheet" | "agent_sessions", from: string, to: string) =>
    invoke<string | null>("export_csv", { kind, from, to }),
  /** Resolves to the written folder, or null if cancelled. */
  exportEverything: () => invoke<string | null>("export_everything"),
};

export function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}
