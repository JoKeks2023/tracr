// Mirrors of the tracr-app DTOs (crates/tracr-app/src/day.rs). Times are
// epoch milliseconds (UTC); the day's timezone is part of the payload.

export interface DayList {
  timezone: string;
  timezone_from_setting: boolean;
  days: string[]; // newest first, YYYY-MM-DD
  derived_as_of: number | null;
}

export interface Segment {
  start: number;
  end: number;
  start_basis: "observed" | "bounded" | string;
  end_basis: "observed" | "bounded" | string;
  clipped_start: boolean;
  clipped_end: boolean;
}

export interface ActorDay {
  actor_id: string;
  actor_kind: "known" | "main" | "unknown";
  native_agent_id: string | null;
  segments: Segment[];
  execution_ms: number;
  turns: number;
  tool_calls: number;
}

/** Sum over records that state the category, and records that do not (unknown ≠ 0). */
export interface TokenCount {
  sum: number;
  unknown_records: number;
}

export interface UsageLine {
  actor_id: string | null;
  model: string | null;
  identified: boolean;
  records: number;
  input_fresh: TokenCount;
  cache_creation: TokenCount;
  cache_read: TokenCount;
  output: TokenCount;
  cost: CostView;
}

/** Estimates of usage records under one pricing revision. Not spend.
 * `amount_nano` covers the priced parts only; null means unpriced, never zero. */
export interface CostView {
  amount_nano: number | null;
  priced_records: number;
  partially_priced_records: number;
  unpriced_records: number;
  not_estimated_records: number;
  priced_tokens: number;
  unpriced_tokens: number;
  reasons: string[];
  assumptions: string[];
}

/** The provider's own running cost figure: never summed, not spend. */
export interface ReportedView {
  source_field: string;
  value_as_stated: string;
  value_nano: number | null;
  currency: string;
  semantics: string;
  scope: string;
  recorded_at: number;
  label: string;
}

export interface PricingInfo {
  revision: string;
  catalog_version: string;
  currency: string;
  source_urls: string[];
  oldest_fetched_at: string | null;
  label: string;
}

export interface DayCost {
  pricing: PricingInfo;
  identified: CostView;
  /** Usage without a dedup identity: its own line (AD-17). */
  unidentified: CostView;
  /** Usage whose extent crosses a day boundary: belongs to no single day (AD-16). */
  spanning_records: number;
  spanning: CostView;
}

export interface SessionDay {
  /** Work the provider runs by itself (e.g. Codex's auto-review). */
  automated: boolean;
  session_id: string;
  provider: string;
  native_session_id: string;
  label: string | null;
  cwd: string | null;
  git_branch: string | null;
  repository: string | null;
  repository_label: string | null;
  first_evidence_at: number | null;
  last_evidence_at: number | null;
  diagnostics: Record<string, number>;
  engagement_instants: number[];
  actors: ActorDay[];
  usage: UsageLine[];
  cost: CostView;
  reported: ReportedView[];
  /** Context compactions on this day: their requests are not in the transcript, so not in the estimate. */
  compactions: number;
  /** Targets of bindings of this session or its repository valid during the day. */
  bound_to: string[];
  /** Targets read from evidence (branch name); they count only once accepted. */
  suggestions: Suggestion[];
}

export interface Suggestion {
  target: string;
  label: string;
  /** `branch:<name>` */
  evidence: string;
}

export interface PendingLane {
  lane: "human" | "device" | "coverage" | "cost" | string;
  reason: string;
}

export interface HumanAtom {
  start: number;
  end: number;
  status: "work" | "unknown" | "non_work";
  unknown_reason: "coverage_gap" | "conflicting_evidence" | "unresolved_window" | null;
  duration_basis: string;
  engaged_session: string | null;
  start_boundary: string | null;
  end_boundary: string | null;
  reasons: string[];
  proposals: { at: number; kind: string }[];
  /** Report-target attribution; work only. */
  attribution: {
    level: "explicit" | "binding" | "repository" | "worktree" | "none";
    state: "confirmed" | "conflicting" | "unattributed";
    targets: string[];
    labels: string[];
  } | null;
  /** The correction that decided the status (else inference). */
  decided_by: string | null;
  /** The derivation underneath: work | unknown | non_work | blank. */
  candidate_status: string | null;
  candidate_reason: string | null;
  /** The manual entry that counts this time, if any. */
  manual_entry: string | null;
}

export interface ManualEntryInfo {
  id: string;
  rev: number;
  kind: "timer" | "retroactive";
  start: number;
  end: number | null;
  running: boolean;
  target: string | null;
  target_label: string | null;
  note: string | null;
}

export interface ManualRequest {
  op: "start_timer" | "stop_timer" | "add" | "edit" | "delete";
  id?: string;
  start?: number;
  end?: number;
  target?: string;
  note?: string;
}

export interface CorrectionInfo {
  id: string;
  op: "confirm_work" | "mark_non_work" | "set_target" | "reject_target" | "revoke";
  start: number | null;
  end: number | null;
  target: string | null;
  target_label: string | null;
  revokes: string | null;
  at: number;
  status: "effective" | "partly superseded" | "superseded" | "revoked";
  reason: string | null;
}

export interface TargetOption {
  key: string;
  label: string;
  group: "project" | "repository" | "category" | "other";
}

export interface CorrectionRequest {
  op: CorrectionInfo["op"];
  start?: number;
  end?: number;
  target?: string;
  revokes?: string;
  ui_op?: string;
  reason?: string;
}

/** Counted and unknown are separate figures and are never added together. */
export interface HumanDay {
  atoms: HumanAtom[];
  counted_ms: number;
  unknown_ms: number;
  unknown_by_reason: Record<string, number>;
  /** Counted time per report target label (repository, "conflicting", "unattributed"). */
  counted_by_target: Record<string, number>;
  /** First to last human prompt: an upper bound, never a total. */
  evidence_span: [number, number] | null;
}

export interface LaneInterval {
  start: number;
  end: number;
  state: string;
  reason: string | null;
}

export interface ReviewedInterval {
  start: number;
  end: number;
  status: "work" | "unknown" | "non_work";
  duration_basis: string;
  unknown_reason: string | null;
  attribution_state: string | null;
  target_keys: string[];
  target_labels: string[];
  engaged_session: string | null;
}

export interface Snapshot {
  day: string;
  timezone: string;
  intervals: ReviewedInterval[];
  counted_ms: number;
  unknown_ms: number;
  non_work_ms: number;
  counted_by_target: Record<string, number>;
  counted_by_basis: Record<string, number>;
  derived_as_of: number | null;
}

export interface DayAgents {
  /** counted minutes grouped by project; empty until a project exists */
  counted_by_project: ProjectTotal[];
  day: string;
  timezone: string;
  start: number;
  end: number;
  derived_as_of: number | null;
  sessions: SessionDay[];
  human: HumanDay;
  device: LaneInterval[];
  coverage: Record<string, LaneInterval[]>;
  corrections: CorrectionInfo[];
  manual_entries: ManualEntryInfo[];
  review: { revision_id: string; rev: number; at: number; reason: string | null; snapshot: Snapshot } | null;
  discrepancy: {
    fingerprint: string;
    counted_delta_ms: number;
    unknown_delta_ms: number;
    non_work_delta_ms: number;
    draft: Snapshot;
  } | null;
  quality: {
    provisional: boolean;
    provisional_reasons: string[];
    ingestion_complete: boolean;
    ingestion_verified_through: number | null;
    recovered_records: number;
    stream_extents: LaneInterval[];
  };
  cost: DayCost;
  ledger_counts: { quarantined: number; key_conflicts: number };
  pending: PendingLane[];
}

export interface RuntimeStatus {
  collecting: boolean;
  run_id: string | null;
  keys: Record<string, string>;
  last_heartbeat: number | null;
  last_rebuild: number | null;
  last_error: string | null;
  sensor: string;
  /** The file an import is at and how many there are, while one runs. */
  import: [number, number] | null;
}

export interface Status {
  data_dir: string | null;
  data_dir_from_env: boolean;
  ledger_present: boolean;
  approved_roots: string[];
  approved_repository_roots: string[];
  approved_config_roots: string[];
  proposed_config_root: string | null;
  proposed_roots: { path: string; approved: boolean }[];
  home: string | null;
  app_version: string;
  timezone: string | null;
  timezone_chosen: boolean;
  system_timezone: string | null;
  reviewed_days: number;
  collector: "starting" | "collecting" | "stalled" | "elsewhere" | "stopped" | "not_configured";
  collector_detail: string | null;
  runtime: RuntimeStatus | null;
  running_timer: ManualEntryInfo | null;
}

export interface Refreshed {
  inserted: number;
  sessions: number;
  seconds: number;
}

export interface Project {
  id: string;
  name: string;
}

export interface ProjectsView {
  projects: Project[];
  /** repository key → project id */
  repository_projects: Record<string, string>;
  repositories: { key: string; label: string }[];
}

export interface ProjectTotal {
  kind: "project" | "other";
  project_id: string | null;
  label: string;
  ms: number;
  parts: { label: string; ms: number }[];
}

export type ProjectOp =
  | { op: "create"; name: string }
  | { op: "rename"; id: string; name: string }
  | { op: "delete"; id: string }
  | { op: "map"; repository: string; project: string | null };

/** What a binding or rejection is about: a session (native ID) or a repository (key). */
export type BindingSubject = { kind: "session"; id: string } | { kind: "repository"; id: string };

export interface Binding {
  id: string;
  subject: BindingSubject;
  target: string;
  valid_from: number;
  valid_to?: number;
}

export interface BindingConfig {
  bindings: Binding[];
  /** One with `taken_back_at` no longer applies; it is kept as history. */
  rejected: { subject: BindingSubject; target: string; at: number; taken_back_at?: number }[];
}

export type BindingOp =
  | { op: "bind"; subject: BindingSubject; target: string; valid_from: number | null }
  | { op: "end"; id: string; at: number | null }
  | { op: "reject"; subject: BindingSubject; target: string }
  | { op: "unreject"; subject: BindingSubject; target: string };

/** Metadata filters; never content. Dates are YYYY-MM-DD, inclusive. */
export interface SessionQuery {
  from: string;
  to: string;
  text?: string | null;
  provider?: string | null;
  project?: string | null;
  branch?: string | null;
  model?: string | null;
  tool?: string | null;
  subagents?: boolean | null;
  bound_to?: string | null;
  min_cost_nano?: number | null;
}

/** What a session is called; read from its transcript, not stored. */
export interface SessionTitle {
  session_id: string;
  title: string | null;
  worktree_branch: string | null;
  pull_requests: number[];
}

export interface SessionSearch {
  list: SessionList;
  /** Sessions in the period before filtering. */
  total: number;
  facets: {
    providers: string[];
    branches: string[];
    models: string[];
    tools: string[];
    projects: { id: string; name: string }[];
    bound_to: string[];
  };
}

/** Setup facts of an observed repository (TRACR-23): presence, sizes, times and references only. */
export interface ProjectSetup {
  path: string;
  instructions: { file: SetupFile; references: string[] }[];
  canon: { file: SetupFile; records: number; canon: number } | null;
  mcp_servers: string[] | null;
  findings: { rule: string; severity: "warning" | "info"; message: string }[];
}

export interface SetupFile {
  path: string;
  bytes: number;
  modified: number | null;
}

export interface SetupView {
  projects: ProjectSetup[];
  /** Plans: sizes and times only (their names come from prompt words). */
  plans: { bytes: number; modified: number | null }[];
}

export interface SessionList {
  timezone: string;
  from: string;
  to: string;
  sessions: SessionDay[];
  cost: CostView;
  pricing: PricingInfo;
}

export interface TraceActor {
  actor_id: string;
  actor_kind: string;
  native_agent_id: string | null;
  segments: [number, number][];
}
export interface TraceTool {
  /** The provider's ID of the call, to find it in the chat. */
  call: string | null;
  actor_id: string | null;
  name: string;
  kind: string;
  at: number;
  finished_at: number | null;
}
export interface ToolSummary {
  name: string;
  kind: string;
  calls: number;
}
export interface TracePoint {
  /** Estimated cost of the request; null when unpriced. */
  amount_nano: number | null;
  partial: boolean;
  at: number;
  actor_id: string | null;
  model: string | null;
  context: number | null;
  cache_read: number | null;
  output: number | null;
}
export interface DiffHunk {
  /** 0 when the transcript does not state where the text was. */
  old_start: number;
  old_lines: number;
  new_start: number;
  new_lines: number;
  /** Each line starts with " ", "+" or "-". */
  lines: string[];
}

export interface FileEdit {
  at: number | null;
  agent: string | null;
  /** The tool call, to find the edit in the chat. */
  call: string | null;
  kind: "create" | "overwrite" | "edit";
  user_modified: boolean;
  added: number;
  removed: number;
  hunks: DiffHunk[];
  omitted: number;
}

export interface ChangedFile {
  path: string;
  label: string;
  created: boolean;
  added: number;
  removed: number;
  edits: FileEdit[];
}

/** What a session changed in files; read on demand, never stored. */
export interface SessionFiles {
  session_id: string;
  timezone: string;
  supported: boolean;
  files: ChangedFile[];
  unreadable: number;
}

/** How a session's files are on disk now; a file that is as it was left is not listed. */
export interface FilesOnDisk {
  states: Record<string, "changed" | "gone">;
  /** Files outside the approved repository folders: not looked at. */
  unchecked: number;
}

export interface ChatQuery {
  agent: string | null;
  start: number;
  call: string | null;
  find: string | null;
  full: boolean;
  /** Only what was said: no tools, thinking or automatic input. */
  focus: boolean;
}

export interface ChatUsage {
  input_fresh: number | null;
  cache_read: number | null;
  cache_creation: number | null;
  output: number | null;
  /** Null when unpriced, never zero. */
  amount_nano: number | null;
  partial: boolean;
}

export interface ChatTool {
  name: string;
  call: string | null;
  result: string | null;
  result_omitted: number;
  /** Set when the call did not go through. */
  outcome: Outcome | null;
  finished_at: number | null;
  agent: string | null;
}

export interface ChatItem {
  index: number;
  at: number | null;
  kind: "prompt" | "input" | "answer" | "thinking" | "tool" | "summary" | "compaction" | "error";
  text: string;
  omitted: number;
  images: number;
  model: string | null;
  tool: ChatTool | null;
  usage: ChatUsage | null;
}

/** One page of a conversation; read on demand, never stored. */
export interface ChatPage {
  session_id: string;
  timezone: string;
  currency: string;
  agent: string | null;
  agents: string[];
  total: number;
  start: number;
  items: ChatItem[];
  matches: number[];
  target: number | null;
  unreadable: number;
}

export interface SessionTrace {
  session_id: string;
  timezone: string;
  start: number;
  end: number;
  actors: TraceActor[];
  prompts: number[];
  tools: TraceTool[];
  tool_summary: ToolSummary[];
  points: TracePoint[];
  currency: string;
}

export interface StartedAgent {
  agent: string;
  /** The task's short description, as the starting agent wrote it. */
  label: string | null;
  /** The call that started it, and in whose conversation (null: the main one). */
  call: string;
  parent: string | null;
}

/** What a session is about; read on demand, never stored. */
export interface SessionAbout {
  session_id: string;
  title: string | null;
  title_by_you: boolean;
  worktree_path: string | null;
  worktree_branch: string | null;
  pull_requests: { repository: string; number: number }[];
  agents: StartedAgent[];
  unreadable: number;
}

export type ContextKind = "system" | "tools" | "mcp" | "skills" | "instructions" | "messages" | "calls" | "results" | "reminders";

/** How full the context is, and with what; read on demand, never stored. */
export interface SessionContext {
  session_id: string;
  model: string | null;
  window: number | null;
  /** True when the transcript states the window, false when the model's documentation does. */
  window_recorded: boolean;
  latest: number | null;
  /** Estimated from the length of the recorded texts, largest first. */
  parts: { kind: ContextKind; tokens: number }[];
  unassigned: number;
  compactions: { at: number | null; automatic: boolean; before: number | null; after: number | null }[];
  unreadable: number;
}

export type Outcome = "failed" | "blocked" | "refused";

/** Tool calls that did not go through; read on demand, never stored. */
export type SecretRule = "anthropic" | "openai" | "github" | "gitlab" | "aws" | "google" | "slack" | "stripe" | "npm" | "private_key";
/** Where a key was found. The key itself never reaches the window. */
export interface SecretFinding {
  rule: SecretRule;
  provider: string;
  /** Null for a session tracr has not derived. */
  session_id: string | null;
  label: string | null;
  subagent: boolean;
  /** The first record with it. */
  at: number | null;
  records: number;
}
export interface SecretScan {
  findings: SecretFinding[];
  /** Different keys over all findings. */
  secrets: number;
  files: number;
  unreadable: number;
  /** Transcripts that are gone or not approved any more. */
  gone: number;
}
/** One part of a session's requests; `name` null: the request states none. */
export interface CostPart {
  name: string | null;
  requests: number;
  amount_nano: number | null;
  /** Requests without a price, or with a price for a part only. */
  incomplete: number;
}
/** The cost of a session or a period, split four ways; every split covers all found requests. */
export interface Breakdown {
  /** Claude Code sessions. */
  sessions: number;
  /** Sessions of a provider that does not state what a request was for. */
  unsupported: number;
  currency: string;
  requests: number;
  not_found: number;
  effort: CostPart[];
  skill: CostPart[];
  mcp_server: CostPart[];
  agent: CostPart[];
  /** By subagent type and model, without the main conversation. */
  agent_model: { agent: string; model: string | null; requests: number; amount_nano: number | null; incomplete: number }[];
}
/** Runs of one hook. `failed` and `unknown` are parts of `runs`. */
export interface HookRun {
  name: string;
  /** Only when several hooks share the name. */
  program: string | null;
  number: number | null;
  runs: number;
  failed: number;
  /** No outcome is recorded. */
  unknown: number;
  /** Runs with a recorded duration; the durations cover only these. */
  timed: number;
  total_ms: number | null;
  longest_ms: number | null;
}
export interface HookRuns {
  session_id: string;
  supported: boolean;
  hooks: HookRun[];
  /** Hook records of a kind tracr does not know. */
  other: number;
  unreadable: number;
}
export type Decider = "you" | "auto_check" | "rule" | "safety" | "hook" | "mode" | "other";
/** The calls of one tool that ended the same way. */
export interface Decided {
  tool: string;
  by: Decider;
  allowed: boolean;
  category: string | null;
  calls: number;
}
/** The hook runs of all sessions of a period. */
export interface RangeHooks {
  sessions: number;
  unsupported: number;
  hooks: HookRun[];
  other: number;
  unreadable: number;
}

export interface ToolUse {
  name: string;
  kind: string;
  calls: number;
  /** Calls whose transcripts state how they ended. */
  known: number;
  failed: number;
  blocked: number;
  refused: number;
  timed: number;
  median_ms: number | null;
  longest_ms: number | null;
  days: number[];
  session_count: number;
  sessions: { session_id: string; day: string; calls: number; failed: number }[];
}

/** How the tools were used in a period, over all sessions. */
export interface RangeTools {
  sessions: number;
  unsupported: number;
  unreadable: number;
  days: string[];
  tools: ToolUse[];
}

/** A stated model; `ours`: tracr set it, `before` is what stood there. */
export interface AgentModel {
  model: string | null;
  ours: boolean;
  before: string | null;
}
export interface Routing {
  default: AgentModel;
  forced: boolean;
  agents: (AgentModel & { name: string; path: string })[];
}
export type SafeguardId = "env_files" | "ssh_keys" | "access_data" | "force_push" | "lost_changes" | "delete" | "admin";
/** A group of permission rules; `ours`: tracr added the rule and can remove it. */
export interface Safeguard {
  id: SafeguardId;
  list: "deny" | "ask";
  rules: { rule: string; set: boolean; ours: boolean }[];
}
export interface RangePermissions {
  /** Claude Code sessions. */
  sessions: number;
  /** Sessions of a provider that does not record decisions. */
  unsupported: number;
  unreadable: number;
  decided: Decided[];
}
export interface SessionOutcomes {
  session_id: string;
  supported: boolean;
  calls: { call: string; agent: string | null; outcome: Outcome }[];
  /** Who let calls through and who stopped them; empty when the session does not record it. */
  decisions: { by: Decider; allowed: number; stopped: number }[];
  /** `category`: what the automatic check saw, as its fixed word. */
  stopped: { call: string; by: Decider; category: string | null }[];
  unreadable: number;
}

export interface LimitWindow {
  provider: "codex" | "claude_code" | string;
  /** `five_hour`, `weekly` or `minutes:<n>`. */
  window: string;
  window_minutes: number | null;
  used_percent: number;
  resets_at: number | null;
  observed_at: number;
  plan: string | null;
  /** The reset time has passed since the figure was stated. */
  expired: boolean;
}
export interface TapState {
  installed: boolean;
  chained: boolean;
  settings_path: string;
}
export interface Credits {
  provider: string;
  has_credits: boolean;
  unlimited: boolean;
  balance: string | null;
  observed_at: number;
}
export interface Limits {
  windows: LimitWindow[];
  credits: Credits[];
  claude_tap: TapState;
}

export interface RepoPart {
  key: string;
  label: string;
  sessions: number;
  agent_ms: number;
}
export interface ProjectEntry {
  key: string;
  kind: "project" | "repository" | "folder" | "none";
  project_id: string | null;
  label: string;
  repositories: RepoPart[];
  session_ids: string[];
  sessions: number;
  /** Added up over sessions and agents. */
  agent_ms: number;
  /** Time in which at least one agent ran. */
  elapsed_ms: number;
  cost: CostView;
  first_at: number | null;
  last_at: number | null;
  branches: string[];
  providers: string[];
}
export interface ProjectOverview {
  from: string;
  to: string;
  timezone: string;
  entries: ProjectEntry[];
  pricing: PricingInfo;
}

/** The part of a session that counts for one target. */
export interface TargetSession {
  session_id: string;
  /** False when other parts of the session count for other targets. */
  whole: boolean;
  agent_ms: number;
  elapsed_ms: number;
  usage: UsageLine[];
  cost: CostView;
  last_at: number | null;
}

/** Agent time and cost for one target: usage follows the binding valid when it starts. */
export interface TargetEntry {
  key: string;
  kind: "project" | "category" | "label" | "repository" | "conflicting" | "unattributed";
  /** Empty for `conflicting`, `unattributed` and a deleted project. */
  label: string;
  agent_ms: number;
  elapsed_ms: number;
  cost: CostView;
  last_at: number | null;
  sessions: TargetSession[];
}
export interface TargetOverview {
  from: string;
  to: string;
  timezone: string;
  entries: TargetEntry[];
  pricing: PricingInfo;
}

export type Appearance = "system" | "light" | "dark";

/** Stored beside the data: read by the window and by the menu bar alike. */
export interface QuotaPrefs {
  remaining: boolean;
  pace_aware: boolean;
  menu_bar: boolean;
  notify: boolean;
  rings: boolean;
  notify_waiting: boolean;
  notify_finished: boolean;
  show_automated: boolean;
  jump_shortcut: JumpShortcut;
  appearance: Appearance;
  plain_icon: boolean;
}
/** Sound, quiet hours (full hours of this Mac's clock) and muted projects of the notices. */
export interface NoticePrefs {
  sound: boolean;
  quiet: boolean;
  quiet_from: number;
  quiet_to: number;
  /** `key` as in ProjectEntry. */
  muted: { key: string; label: string }[];
  /** Tell when a key turns up in a running session. */
  keys: boolean;
}
/** Whether Claude may ask tracr; `register` is null when the command line tool is missing. */
export interface McpView {
  enabled: boolean;
  register: string | null;
}
/** The system-wide shortcut to the session that waits for you. */
export type JumpShortcut = "off" | "ctrl_alt_j" | "ctrl_alt_t" | "ctrl_alt_cmd_j";

export interface LiveSession {
  /** Claude's own session id (`native_session_id` of a derived session). */
  session: string;
  state: "working" | "waiting" | "your_turn" | "started";
  since: number;
  kind: string | null;
}
export interface ResponseTimes {
  count: number;
  mean_ms: number;
  max_ms: number;
}
export interface AutostartView {
  enabled: boolean;
  available: boolean;
}

export interface HooksView {
  installed: boolean;
  live: LiveSession[];
  response: ResponseTimes;
}

export interface ModelCost {
  model: string;
  records: number;
  tokens: number;
  amount_nano: number | null;
  partial: boolean;
}
export interface TokenKinds {
  input: TokenCount;
  output: TokenCount;
  cache_read: TokenCount;
  cache_write: TokenCount;
}
export interface Activity {
  /** A session active on two days counts on both, and once in a total. */
  sessions: number;
  prompts: number;
  requests: number;
  tokens: TokenKinds;
}
export interface CostDay {
  day: string;
  models: ModelCost[];
  activity: Activity;
}
/** Cost of a project under the key it has on the projects page. */
export interface ProjectCost {
  key: string;
  kind: ProjectEntry["kind"];
  label: string;
  sessions: number;
  requests: number;
  amount_nano: number | null;
  partial: boolean;
}
export interface SessionCache {
  session_id: string;
  label: string | null;
  tokens: number;
  hit_ratio: number;
  /** The last day of the range on which it made a request. */
  day: string;
}
export interface CacheStats {
  fresh_tokens: number;
  read_tokens: number;
  write_5m_tokens: number;
  write_1h_tokens: number;
  write_untiered_tokens: number;
  hit_ratio: number | null;
  saved_nano: number;
  cold_requests: number;
  cold_tokens: number;
  cold_extra_nano: number;
  worst_sessions: SessionCache[];
}
export interface WhatIf {
  from_family: string;
  to_model: string;
  tokens: number;
  current_nano: number;
  repriced_nano: number;
  saving_nano: number;
  partial: boolean;
}
export interface Analytics {
  timezone: string;
  from: string;
  to: string;
  pricing: PricingInfo;
  /** The project the figures are of; null for all. */
  project: string | null;
  /** Every project of the range, also when the figures are of one. */
  projects: ProjectCost[];
  total: Activity;
  days: CostDay[];
  models: ModelCost[];
  cache: CacheStats;
  what_if: WhatIf | null;
}

/** Cost alert thresholds in whole currency units; 0 switches one off. */
export interface CostAlertPrefs {
  enabled: boolean;
  session: number;
  window: number;
  window_minutes: number;
  day: number;
  month: number;
}

export interface RegistryEntry {
  native_session_id: string;
  pid: number | null;
  alive: boolean;
  status: string | null;
  status_since: number | null;
  started_at: number | null;
  name: string | null;
  cwd: string | null;
  version: string | null;
  kind: string | null;
  /** Set when tracr can bring its terminal tab to the front. */
  terminal: "terminal" | "iterm2" | "ghostty" | null;
}
/** What came of a jump to a terminal tab. */
export type Jump = "done" | "not_found" | "not_allowed";
export interface SessionStat {
  native_session_id: string;
  session_id: string;
  cost_last_hour_nano: number | null;
  cost_day_nano: number | null;
  /** Requests per hour of the last 24, oldest first. */
  activity: number[];
  last_request_at: number;
  context_tokens: number | null;
  cache_hit: number | null;
  cache_ttl_left_ms: number;
}
export interface Fleet {
  registry_available: boolean;
  entries: RegistryEntry[];
  stats: SessionStat[];
  latest: Latest[];
  /** What a session may cost in 24 hours before the cost alert speaks up; null when it is off. */
  session_budget: number | null;
}
/** What a running session does, from the end of its transcript. */
export interface Latest {
  native_session_id: string;
  /** It runs without asking (bypassPermissions); null when the end of the transcript does not say. */
  bypass: boolean | null;
  last_tool: { name: string; at: number; open: boolean } | null;
  /** Commands and subagents still running in the background, oldest first. */
  jobs: { id: string; kind: "command" | "agent"; description: string | null; started_at: number }[];
}

/** Where an environment item comes from: your own Claude folder or a plugin. */
export type EnvOrigin = { kind: "user" } | { kind: "plugin" | "project"; plugin: string };

export interface LibraryDocument {
  kind: "instructions" | "rule" | "memory_index" | "memory_topic" | "plan";
  name: string;
  /** The repository or auto-memory folder; null for your Claude folder. */
  project: string | null;
  path: string;
  bytes: number;
  modified_ms: number | null;
}
export interface CanonRecord {
  title: string;
  kind: string | null;
  date: string | null;
  canon: boolean;
  superseded_by: string | null;
  body: string;
}
/** What Claude is given to read: names and sizes, no text (T-0076). */
export interface Library {
  skills: EnvItem[];
  commands: EnvItem[];
  agents: EnvItem[];
  hooks: EnvHook[];
  mcp_servers: EnvMcpServer[];
  memory: LibraryDocument[];
  plans: LibraryDocument[];
  canons: { project: string; path: string; records: CanonRecord[] }[];
}
export interface DocumentText {
  path: string;
  text: string;
  cut: boolean;
}

export interface EnvItem {
  name: string;
  description: string | null;
  fields: Record<string, string>;
  origin: EnvOrigin;
  active: boolean;
  path: string;
  bytes: number;
  lines: number;
  modified_ms: number | null;
}

export interface EnvPlugin {
  id: string;
  name: string;
  marketplace: string;
  version: string | null;
  description: string | null;
  enabled: boolean;
  installed: boolean;
  path: string | null;
  skills: number;
  commands: number;
  agents: number;
  hooks: number;
  mcp_servers: number;
}

export interface EnvMcpServer {
  name: string;
  origin: EnvOrigin;
  active: boolean;
  transport: string;
  target: string | null;
  env_keys: string[];
}

export interface EnvHook {
  event: string;
  matcher: string | null;
  program: string | null;
  timeout_s: number | null;
  origin: EnvOrigin;
  active: boolean;
  file: string;
  missing: boolean;
}

export interface EnvMemoryFile {
  kind: "global" | "rule" | "auto_memory";
  name: string;
  path: string;
  bytes: number;
  lines: number;
  chars: number;
  topics: number;
  modified_ms: number | null;
}

export interface EnvPermission {
  list: "allow" | "ask" | "deny";
  rule: string;
  file: string;
}

export type EnvSeverity = "error" | "warning" | "info";

export type EnvCategory = "security" | "sessions" | "skills_hooks" | "configuration" | "plugins" | "instructions";

export interface EnvFinding {
  rule: string;
  category: EnvCategory;
  severity: EnvSeverity;
  subject: string;
  file: string | null;
  detail: string | null;
  /** The session it is about, and a day on which it can be opened. */
  session: { id: string; day: string } | null;
}

/** How Claude Code is set up, read on demand from the approved Claude folder (T-0016). */
export interface Environment {
  roots: string[];
  skills: EnvItem[];
  commands: EnvItem[];
  agents: EnvItem[];
  plugins: EnvPlugin[];
  mcp_servers: EnvMcpServer[];
  hooks: EnvHook[];
  memory: EnvMemoryFile[];
  permissions: EnvPermission[];
  findings: EnvFinding[];
  score: number;
}
