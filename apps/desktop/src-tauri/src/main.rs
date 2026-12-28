//! tracr desktop host (architecture §10, §13.4, AD-03).
//!
//! The app process hosts the collector runtime while it runs: closing the
//! window only hides it, and Quit (tray menu or ⌘Q) stops the collector
//! cleanly with `coverage_ended`. The window talks only to `tracr-app`
//! through the commands below and gets no filesystem, shell or HTTP
//! capability (AD-12); transcript content is never rendered (PS-03).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    Emitter, Manager, PhysicalPosition, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent,
    Wry,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tracr_app::day::{DayAgents, DayList, SessionList};
use tracr_app::quota::{self, Appearance, Level, QuotaPrefs};
use tracr_app::runtime::{Refreshed, Runtime, RuntimeStatus};
use tracr_app::terminal::Jump;
use tracr_app::{App, Reader, RootKind, SystemClock, default_data_dir, proposed_provider_roots};

mod mark;
mod notice;

const CLIENT: &str = "tracr-desktop";

/// The window tells the native side its language (menu, menu bar, notifications).
static GERMAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What the menu bar shows for the quota right now, written by the quota watcher.
static QUOTA_TITLE: Mutex<Option<String>> = Mutex::new(None);
static QUOTA_LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// How many Claude Code sessions wait for you right now (from the hooks), for the menu bar.
static WAITING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn german() -> bool {
    GERMAN.load(std::sync::atomic::Ordering::Relaxed)
}

struct Ctx {
    data_dir: Option<PathBuf>,
    from_env: bool,
    /// Locked only to look at or swap the value: the main thread takes it for
    /// the menu, so nobody may start or stop a runtime while holding it
    /// (T-0047: the window froze for the whole first import).
    runtime: Mutex<Option<Runtime>>,
    /// Held while the collector is started, stopped or restarted.
    lifecycle: Mutex<()>,
    /// The collector is being started, which can include a migration.
    starting: AtomicBool,
    /// Why the collector is not running here (e.g. `tracr run` holds the lock).
    runtime_error: Mutex<Option<String>>,
}

impl Ctx {
    fn dir(&self) -> Result<PathBuf, String> {
        self.data_dir
            .clone()
            .ok_or_else(|| "no data directory: set TRACR_DATA_DIR".to_owned())
    }

    fn config_roots(&self) -> Vec<String> {
        self.data_dir
            .as_ref()
            .and_then(|d| Reader::open(d).ok())
            .and_then(|r| r.config_roots().ok())
            .unwrap_or_default()
    }

    fn repository_roots(&self) -> Vec<String> {
        self.data_dir
            .as_ref()
            .and_then(|d| Reader::open(d).ok())
            .and_then(|r| r.repository_roots().ok())
            .unwrap_or_default()
    }

    /// Runs `change` with the writer lock while the collector is stopped, then
    /// restarts the collector so a changed root set is watched (or dropped).
    fn change_roots(
        &self,
        reason: &str,
        change: impl FnOnce(&mut App) -> anyhow::Result<()>,
    ) -> Result<(), String> {
        let dir = self.dir()?;
        let _one = self.lifecycle.lock().expect("lifecycle lock");
        self.starting.store(true, Ordering::SeqCst);
        self.stop_runtime(reason);
        let result = App::open_writer(&dir, Box::new(SystemClock))
            .map(|app| app.with_client(CLIENT))
            .and_then(|mut app| change(&mut app));
        self.start_runtime();
        self.starting.store(false, Ordering::SeqCst);
        result.map_err(err)
    }

    fn approved_roots(&self) -> Vec<String> {
        self.data_dir
            .as_ref()
            .and_then(|d| Reader::open(d).ok())
            .and_then(|r| r.provider_roots().ok())
            .unwrap_or_default()
    }

    /// Starts the collector unless it runs. Can take a while: never call this
    /// on the main thread.
    fn ensure_runtime(&self) {
        let _one = self.lifecycle.lock().expect("lifecycle lock");
        self.starting.store(true, Ordering::SeqCst);
        self.start_runtime();
        self.starting.store(false, Ordering::SeqCst);
    }

    /// Starts the collector if there is something to collect. The caller holds `lifecycle`.
    fn start_runtime(&self) {
        let Ok(dir) = self.dir() else { return };
        if self.approved_roots().is_empty() {
            let result = keep_history_readable(&dir).err().map(|e| format!("{e:#}"));
            *self.runtime_error.lock().expect("error lock") = result;
            return;
        }
        if self.runtime.lock().expect("runtime lock").is_some() {
            return;
        }
        match Runtime::start(&dir, CLIENT) {
            Ok(rt) => {
                *self.runtime.lock().expect("runtime lock") = Some(rt);
                *self.runtime_error.lock().expect("error lock") = None;
            }
            Err(e) => *self.runtime_error.lock().expect("error lock") = Some(format!("{e:#}")),
        }
    }

    fn stop_runtime(&self, reason: &str) {
        // A statement of its own: in `if let` the lock would be held until `stop` returns.
        let running = self.runtime.lock().expect("runtime lock").take();
        if let Some(rt) = running {
            rt.stop(reason);
        }
    }
}

/// Without approved folders no collector runs, but what was imported stays
/// (GH #64). Brings it up to date if this version cannot read it as it is.
fn keep_history_readable(dir: &std::path::Path) -> anyhow::Result<()> {
    if !dir.join("ledger.sqlite").exists() || Reader::open(dir).and_then(|r| r.days()).is_ok() {
        return Ok(());
    }
    App::open_writer(dir, Box::new(SystemClock))?
        .with_client(CLIENT)
        .update_derived()?;
    Ok(())
}

/// Approved roots are stored resolved (`add_root` canonicalizes), while a
/// proposal is the plain path, which may be a symlink (dotfile managers do
/// that to `~/.claude`). Compare both spellings.
fn is_approved(proposal: &std::path::Path, approved: &[String]) -> bool {
    let plain = proposal.display().to_string();
    let resolved = std::fs::canonicalize(proposal)
        .ok()
        .map(|p| p.display().to_string());
    approved.contains(&plain) || resolved.is_some_and(|r| approved.contains(&r))
}

fn err(e: anyhow::Error) -> String {
    format!("{e:#}")
}

#[derive(Serialize)]
struct ProposedRoot {
    path: String,
    approved: bool,
}

#[derive(Serialize)]
struct Status {
    data_dir: Option<String>,
    data_dir_from_env: bool,
    ledger_present: bool,
    approved_roots: Vec<String>,
    approved_repository_roots: Vec<String>,
    /// Claude Code's home folder(s) tracr may read (the session registry, later the configuration).
    approved_config_roots: Vec<String>,
    /// `~/.claude` when it exists and is not approved yet.
    proposed_config_root: Option<String>,
    proposed_roots: Vec<ProposedRoot>,
    /// The user's home folder, so the window can show `~/…` instead of a user name.
    home: Option<String>,
    app_version: &'static str,
    /// The reporting zone in force, whether the user chose it, and the system zone it would fall back to.
    timezone: Option<String>,
    timezone_chosen: bool,
    system_timezone: Option<String>,
    /// Reviewed days fix the zone (AD-14), so the window shows it as locked.
    reviewed_days: i64,
    /// `collecting`, `stalled` (no heartbeat for 3 min), `elsewhere` (another
    /// tracr process holds the lock), `stopped` or `not_configured`.
    collector: &'static str,
    collector_detail: Option<String>,
    runtime: Option<RuntimeStatus>,
    running_timer: Option<tracr_app::day::ManualEntryInfo>,
}

// Read commands are async: Tauri runs sync commands on the main thread, and
// the UI polls `status` every 5 s. They must never block the event loop.
#[tauri::command]
async fn status(ctx: tauri::State<'_, Ctx>) -> Result<Status, String> {
    let approved = ctx.approved_roots();
    let runtime = ctx
        .runtime
        .lock()
        .expect("runtime lock")
        .as_ref()
        .map(Runtime::status);
    let error = ctx.runtime_error.lock().expect("error lock").clone();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    // Heartbeats come every 60 s: older than 3 min means the collector is stuck.
    let stalled = runtime
        .as_ref()
        .and_then(|r| r.last_heartbeat)
        .is_some_and(|t| now - t > 3 * 60_000);
    let collector = match (&runtime, &error) {
        _ if ctx.starting.load(Ordering::SeqCst) => "starting",
        (Some(r), _) if r.collecting && stalled => "stalled",
        (Some(r), _) if r.collecting => "collecting",
        (_, Some(e)) if e.contains("another tracr process") => "elsewhere",
        _ if approved.is_empty() => "not_configured",
        _ => "stopped",
    };
    let reader = ctx.data_dir.as_ref().and_then(|d| Reader::open(d).ok());
    let zone = reader.as_ref().and_then(|r| r.reporting_zone().ok());
    Ok(Status {
        data_dir: ctx.data_dir.as_ref().map(|d| d.display().to_string()),
        data_dir_from_env: ctx.from_env,
        ledger_present: ctx
            .data_dir
            .as_ref()
            .is_some_and(|d| d.join("ledger.sqlite").exists()),
        proposed_roots: proposed_provider_roots()
            .into_iter()
            .map(|p| ProposedRoot {
                approved: is_approved(&p, &approved),
                path: p.display().to_string(),
            })
            .collect(),
        approved_roots: approved,
        approved_repository_roots: ctx.repository_roots(),
        approved_config_roots: ctx.config_roots(),
        proposed_config_root: std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join(".claude"))
            .filter(|p| p.is_dir())
            .map(|p| p.display().to_string())
            .filter(|p| {
                !ctx.config_roots().iter().any(|r| {
                    r == p || std::fs::canonicalize(p).is_ok_and(|c| c.display().to_string() == *r)
                })
            }),
        home: std::env::var("HOME").ok(),
        app_version: env!("CARGO_PKG_VERSION"),
        timezone: zone.as_ref().map(|z| z.name.clone()),
        timezone_chosen: zone.as_ref().is_some_and(|z| z.from_setting),
        system_timezone: tracr_app::day::ReportingZone::resolve(None)
            .ok()
            .map(|z| z.name),
        reviewed_days: reader
            .as_ref()
            .and_then(|r| r.reviewed_day_count().ok())
            .unwrap_or(0),
        collector,
        collector_detail: error,
        runtime,
        running_timer: ctx
            .data_dir
            .as_ref()
            .and_then(|d| Reader::open(d).ok())
            .and_then(|r| r.running_timer().ok().flatten()),
    })
}

/// Approves proposed provider roots, several at once (PS-02: an explicit user
/// action). The collector restarts once so the new roots are watched.
#[tauri::command]
async fn approve_roots(ctx: tauri::State<'_, Ctx>, paths: Vec<String>) -> Result<(), String> {
    let proposed: Vec<String> = proposed_provider_roots()
        .iter()
        .map(|p| p.display().to_string())
        .collect();
    if paths.is_empty() || paths.iter().any(|p| !proposed.contains(p)) {
        return Err("only proposed provider roots can be approved here".into());
    }
    ctx.change_roots("roots approved; restarting", |app| {
        for p in &paths {
            app.add_root(RootKind::Provider, &PathBuf::from(p))?;
        }
        Ok(())
    })
}

/// Approves Claude Code's home folder (`~/.claude`) when it is the proposed one (an explicit user action).
#[tauri::command]
async fn approve_config_root(ctx: tauri::State<'_, Ctx>) -> Result<(), String> {
    let proposed = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".claude"))
        .filter(|p| p.is_dir())
        .ok_or_else(|| "no ~/.claude folder here".to_owned())?;
    ctx.change_roots("config root approved; restarting", |app| {
        app.add_root(RootKind::Config, &proposed)?;
        Ok(())
    })
}

fn root_kind(kind: &str) -> Result<RootKind, String> {
    match kind {
        "provider" => Ok(RootKind::Provider),
        "repository" => Ok(RootKind::Repository),
        "config" => Ok(RootKind::Config),
        other => Err(format!("unknown root kind {other}")),
    }
}

#[derive(Serialize)]
struct ProjectsView {
    projects: Vec<tracr_app::projects::Project>,
    repository_projects: std::collections::BTreeMap<String, String>,
    repositories: Vec<tracr_app::projects::KnownRepository>,
}

/// The user's projects, their repository mappings, and the repositories seen so far (S3.1).
#[tauri::command]
async fn projects(ctx: tauri::State<'_, Ctx>) -> Result<ProjectsView, String> {
    let reader = Reader::open(&ctx.dir()?).map_err(err)?;
    let config = reader.project_config().map_err(err)?;
    Ok(ProjectsView {
        projects: config.projects,
        repository_projects: config.repository_projects,
        repositories: reader.known_repositories().map_err(err)?,
    })
}

/// Creates, renames or deletes a project, or maps a repository to one, through
/// the collector (it holds the writer lock). A view: no minute moves.
#[tauri::command]
async fn project_op(
    ctx: tauri::State<'_, Ctx>,
    op: tracr_app::projects::ProjectOp,
) -> Result<String, String> {
    let handle = ctx
        .runtime
        .lock()
        .expect("runtime lock")
        .as_ref()
        .map(Runtime::handle);
    let Some(handle) = handle else {
        return Err("projects need the collector of this app; it is not running here".into());
    };
    tauri::async_runtime::spawn_blocking(move || handle.project(op))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

/// Sessions of a period filtered by metadata, with dropdown values (TRACR-21).
#[tauri::command]
async fn search_sessions(
    ctx: tauri::State<'_, Ctx>,
    query: tracr_app::search::SessionQuery,
) -> Result<tracr_app::search::SessionSearch, String> {
    let dir = ctx.dir()?;
    tauri::async_runtime::spawn_blocking(move || {
        Reader::open(&dir).and_then(|r| r.search_sessions(&query))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(err)
}

/// The user's bindings and rejected suggestions (S3.2).
#[tauri::command]
async fn bindings(
    ctx: tauri::State<'_, Ctx>,
) -> Result<tracr_app::bindings::BindingConfig, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.binding_config())
        .map_err(err)
}

/// Binds a session or repository to a target, ends a binding, rejects a
/// suggestion or takes a rejection back, through the collector. Changes attribution, never minutes.
#[tauri::command]
async fn binding_op(
    ctx: tauri::State<'_, Ctx>,
    op: tracr_app::bindings::BindingOp,
) -> Result<String, String> {
    let handle = ctx
        .runtime
        .lock()
        .expect("runtime lock")
        .as_ref()
        .map(Runtime::handle);
    let Some(handle) = handle else {
        return Err("bindings need the collector of this app; it is not running here".into());
    };
    tauri::async_runtime::spawn_blocking(move || handle.binding(op))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

/// Chooses the reporting time zone (AD-14), or `None` for the system zone, and
/// rebuilds the derived store because day boundaries move. Refused once a day
/// has been reviewed.
#[tauri::command]
async fn set_timezone(ctx: tauri::State<'_, Ctx>, name: Option<String>) -> Result<(), String> {
    ctx.change_roots("time zone changed; restarting", |app| {
        app.set_timezone(name.as_deref())?;
        app.rebuild()?;
        Ok(())
    })
}

/// Lets the user pick a folder in the native panel and approves it. The
/// window itself has no filesystem access (AD-12); the panel and the write
/// happen here. Resolves to the approved path, or `None` if cancelled.
#[tauri::command]
async fn choose_root(
    app: tauri::AppHandle,
    ctx: tauri::State<'_, Ctx>,
    kind: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let kind = root_kind(&kind)?;
    let title = match kind {
        RootKind::Provider => "Choose a folder with agent history tracr may read",
        RootKind::Repository => "Choose a folder that contains your git repositories",
        RootKind::Config => "Choose Claude Code's home folder (usually ~/.claude)",
    };
    let Some(path) = app
        .dialog()
        .file()
        .set_title(title)
        .blocking_pick_folder()
        .and_then(|p| p.into_path().ok())
    else {
        return Ok(None);
    };
    ctx.change_roots("root approved; restarting", |app| {
        app.add_root(kind, &path)?;
        Ok(())
    })?;
    Ok(Some(path.display().to_string()))
}

/// Stops reading an approved root. What was imported stays in the ledger.
#[tauri::command]
async fn remove_root(ctx: tauri::State<'_, Ctx>, kind: String, path: String) -> Result<(), String> {
    let kind = root_kind(&kind)?;
    ctx.change_roots("root removed; restarting", |app| {
        app.remove_root(kind, &PathBuf::from(&path))?;
        Ok(())
    })
}

#[tauri::command]
async fn days(ctx: tauri::State<'_, Ctx>) -> Result<DayList, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.days())
        .map_err(err)
}

#[tauri::command]
async fn day_agents(ctx: tauri::State<'_, Ctx>, day: String) -> Result<DayAgents, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.day_agents(&day))
        .map_err(err)
}

#[tauri::command]
async fn session_trace(
    ctx: tauri::State<'_, Ctx>,
    session_id: String,
) -> Result<tracr_app::trace::SessionTrace, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.session_trace(&session_id))
        .map_err(err)
}

#[tauri::command]
async fn session_files(
    ctx: tauri::State<'_, Ctx>,
    session_id: String,
) -> Result<tracr_app::files::SessionFiles, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.session_files(&session_id))
        .map_err(err)
}

/// Which files of a session changed on disk afterwards. Apart from
/// `session_files`, so that a slow volume does not hold up the list.
#[tauri::command]
async fn session_files_on_disk(
    ctx: tauri::State<'_, Ctx>,
    session_id: String,
) -> Result<tracr_app::files::OnDisk, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.session_files_on_disk(&session_id))
        .map_err(err)
}

/// Which tool calls of a session failed or were stopped, read on demand.
#[tauri::command]
async fn session_outcomes(
    ctx: tauri::State<'_, Ctx>,
    session_id: String,
) -> Result<tracr_app::outcomes::SessionOutcomes, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.session_outcomes(&session_id))
        .map_err(err)
}

/// The cost of a session by effort, skill, MCP server and subagent type, read on demand.
#[tauri::command]
async fn session_breakdown(
    ctx: tauri::State<'_, Ctx>,
    session_id: String,
) -> Result<tracr_app::breakdown::Breakdown, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.session_breakdown(&session_id))
        .map_err(err)
}

/// The same for all sessions of a range of days. Reads all their transcripts, so only when asked.
#[tauri::command]
async fn range_breakdown(
    ctx: tauri::State<'_, Ctx>,
    from: String,
    to: String,
    project: Option<String>,
) -> Result<tracr_app::breakdown::Breakdown, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.range_breakdown(&from, &to, project.as_deref()))
        .map_err(err)
}

/// Who allowed or stopped the calls of a range of days. Reads all their transcripts, so only when asked.
#[tauri::command]
async fn range_permissions(
    ctx: tauri::State<'_, Ctx>,
    from: String,
    to: String,
) -> Result<tracr_app::permissions::RangePermissions, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.range_permissions(&from, &to))
        .map_err(err)
}

/// The hook runs of a range of days. Reads all its transcripts, so only when asked.
#[tauri::command]
async fn range_hooks(
    ctx: tauri::State<'_, Ctx>,
    from: String,
    to: String,
) -> Result<tracr_app::hookruns::RangeHooks, String> {
    let dir = ctx.dir()?;
    tauri::async_runtime::spawn_blocking(move || {
        Reader::open(&dir).and_then(|r| r.range_hooks(&from, &to))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(err)
}

/// How the tools were used in a range of days. Reads all its transcripts, so only when asked.
#[tauri::command]
async fn range_tools(
    ctx: tauri::State<'_, Ctx>,
    from: String,
    to: String,
) -> Result<tracr_app::tools::RangeTools, String> {
    let dir = ctx.dir()?;
    tauri::async_runtime::spawn_blocking(move || {
        Reader::open(&dir).and_then(|r| r.range_tools(&from, &to))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(err)
}

/// The hook runs of a session: count, failures and duration, read on demand.
#[tauri::command]
async fn session_hook_runs(
    ctx: tauri::State<'_, Ctx>,
    session_id: String,
) -> Result<tracr_app::hookruns::HookRuns, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.session_hook_runs(&session_id))
        .map_err(err)
}

/// How full the context of a session is, and with what, read on demand.
#[tauri::command]
async fn session_context(
    ctx: tauri::State<'_, Ctx>,
    session_id: String,
) -> Result<tracr_app::context::SessionContext, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.session_context(&session_id))
        .map_err(err)
}

/// Title, worktree, pull requests and started subagents, read on demand.
#[tauri::command]
async fn session_about(
    ctx: tauri::State<'_, Ctx>,
    session_id: String,
) -> Result<tracr_app::about::SessionAbout, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.session_about(&session_id))
        .map_err(err)
}

/// Opens a pull request of this session on github.com in the browser.
#[tauri::command]
async fn open_pull_request(
    ctx: tauri::State<'_, Ctx>,
    session_id: String,
    repository: String,
    number: u64,
) -> Result<(), String> {
    let url = Reader::open(&ctx.dir()?)
        .and_then(|r| r.session_about(&session_id))
        .and_then(|a| tracr_app::about::pull_request_url(&a, &repository, number))
        .map_err(err)?;
    let done = std::process::Command::new("open")
        .arg(url)
        .status()
        .map_err(|e| e.to_string())?;
    done.success()
        .then_some(())
        .ok_or_else(|| "macOS could not open the address".to_owned())
}

/// One page of a session's conversation, read on demand.
#[tauri::command]
async fn session_chat(
    ctx: tauri::State<'_, Ctx>,
    session_id: String,
    query: tracr_app::chat::ChatQuery,
) -> Result<tracr_app::chat::ChatPage, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.session_chat(&session_id, &query))
        .map_err(err)
}

/// Shows a file this session changed in Finder, or opens it in the text editor.
/// As text on purpose: opening a script with its default app could run it.
#[tauri::command]
async fn open_changed_file(
    ctx: tauri::State<'_, Ctx>,
    session_id: String,
    path: String,
    reveal: bool,
) -> Result<(), String> {
    let path = Reader::open(&ctx.dir()?)
        .and_then(|r| r.session_files(&session_id))
        .and_then(|f| tracr_app::files::changed_path(&f, &path))
        .map_err(err)?;
    open_as_text(&path, reveal)
}

fn open_as_text(path: &std::path::Path, reveal: bool) -> Result<(), String> {
    let done = std::process::Command::new("open")
        .arg(if reveal { "-R" } else { "-t" })
        .arg(path)
        .status()
        .map_err(|e| e.to_string())?;
    done.success()
        .then_some(())
        .ok_or_else(|| "macOS could not open the file".to_owned())
}

fn claude_settings() -> Result<PathBuf, String> {
    tracr_app::limits::default_claude_settings().ok_or_else(|| "no home directory".to_owned())
}

/// What the providers report about their usage limits (percent of a window).
#[tauri::command]
async fn limits(ctx: tauri::State<'_, Ctx>) -> Result<tracr_app::limits::Limits, String> {
    let settings = claude_settings()?;
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.limits(&settings))
        .map_err(err)
}

/// Opt in: route Claude Code's statusLine through tracr (a copy of the settings is made first).
#[tauri::command]
async fn limits_tap(ctx: tauri::State<'_, Ctx>, install: bool) -> Result<(), String> {
    let dir = ctx.dir()?;
    let settings = claude_settings()?;
    if !install {
        return tracr_app::limits::uninstall_tap(&dir, &settings).map_err(err);
    }
    let cli = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .map(|p| p.join("tracr"))
        .filter(|p| p.exists())
        .ok_or_else(|| "the tracr command line tool was not found next to the app".to_owned())?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    tracr_app::limits::install_tap(&dir, &settings, &cli, now).map_err(err)
}

#[tauri::command]
async fn project_overview(
    ctx: tauri::State<'_, Ctx>,
    from: String,
    to: String,
) -> Result<tracr_app::projects::ProjectOverview, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.project_overview(&from, &to))
        .map_err(err)
}

#[tauri::command]
async fn target_overview(
    ctx: tauri::State<'_, Ctx>,
    from: String,
    to: String,
) -> Result<tracr_app::targets::TargetOverview, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.target_overview(&from, &to))
        .map_err(err)
}

#[tauri::command]
async fn get_quota_prefs(ctx: tauri::State<'_, Ctx>) -> Result<QuotaPrefs, String> {
    Ok(quota::load_prefs(&ctx.dir()?))
}

#[tauri::command]
async fn set_quota_prefs(
    app: tauri::AppHandle,
    ctx: tauri::State<'_, Ctx>,
    prefs: QuotaPrefs,
) -> Result<(), String> {
    let dir = ctx.dir()?;
    let old = quota::load_prefs(&dir);
    let before = old.jump_shortcut;
    if before != prefs.jump_shortcut
        && let Err(e) = set_shortcut(&app, prefs.jump_shortcut)
    {
        let _ = set_shortcut(&app, before);
        return Err(e);
    }
    quota::save_prefs(&dir, &prefs).map_err(err)?;
    if old.plain_icon != prefs.plain_icon {
        set_tray_icon(&app, prefs.plain_icon);
    }
    if old.appearance != prefs.appearance {
        set_appearance(&app, prefs.appearance);
    }
    quota_tick(&app, None); // show the change at once
    Ok(())
}

fn set_tray_icon(app: &tauri::AppHandle, plain: bool) {
    let Some(tray) = app.tray_by_id("tracr") else {
        return;
    };
    let _ = if plain {
        tray.set_icon_templated(Some(mark::icon()))
    } else {
        tray.set_icon(app.default_window_icon().cloned())
    };
}

/// For the whole app: the pages follow it like a change of the system, and so
/// do title bar, menus and popover.
fn set_appearance(app: &tauri::AppHandle, appearance: Appearance) {
    app.set_theme(match appearance {
        Appearance::Light => Some(tauri::Theme::Light),
        Appearance::Dark => Some(tauri::Theme::Dark),
        Appearance::System => None,
    });
}

/// Whether tracr's Claude Code hooks are registered, and which sessions are live (working, waiting for you, your turn).
#[derive(Serialize)]
struct HooksView {
    installed: bool,
    live: Vec<tracr_app::hooks::LiveSession>,
    /// How long you took to answer in the last 24 hours.
    response: tracr_app::hooks::ResponseTimes,
}

#[derive(Serialize)]
struct AutostartView {
    /// Whether tracr opens at login (a LaunchAgent in your own Library folder).
    enabled: bool,
    /// False when this copy does not run from an app bundle (a development build).
    available: bool,
}

fn app_bundle() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|e| tracr_app::autostart::bundle_of(&e))
}

#[tauri::command]
async fn autostart_state() -> Result<AutostartView, String> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let bundle = app_bundle();
    Ok(AutostartView {
        enabled: matches!((&home, &bundle), (Some(h), Some(b)) if tracr_app::autostart::enabled(h, b)),
        available: home.is_some() && bundle.is_some(),
    })
}

/// Opt in or out of opening tracr at login.
#[tauri::command]
async fn autostart_set(on: bool) -> Result<(), String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or("no home folder")?;
    let bundle = app_bundle().ok_or("launch at login needs the installed app")?;
    tracr_app::autostart::set(&home, &bundle, on).map_err(err)
}

#[tauri::command]
async fn hooks_state(ctx: tauri::State<'_, Ctx>) -> Result<HooksView, String> {
    let dir = ctx.dir()?;
    let settings = claude_settings()?;
    Ok(HooksView {
        installed: tracr_app::hooks::installed(&settings),
        live: tracr_app::hooks::live(&dir, now_ms(), 24 * 3_600_000),
        response: tracr_app::hooks::response_times(&dir, now_ms() - 24 * 3_600_000),
    })
}

/// Opt in or out of the Claude Code hooks (a copy of the settings is made first).
#[tauri::command]
async fn hooks_set(ctx: tauri::State<'_, Ctx>, install: bool) -> Result<(), String> {
    let dir = ctx.dir()?;
    let settings = claude_settings()?;
    if !install {
        return tracr_app::hooks::uninstall(&settings).map_err(err);
    }
    let cli = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .map(|p| p.join("tracr"))
        .filter(|p| p.exists())
        .ok_or_else(|| "the tracr command line tool was not found next to the app".to_owned())?;
    tracr_app::hooks::install(&dir, &settings, &cli, now_ms()).map_err(err)
}

/// The safeguards and which of their rules are in Claude Code's settings.
#[tauri::command]
async fn safeguards(
    ctx: tauri::State<'_, Ctx>,
) -> Result<Vec<tracr_app::hardening::Safeguard>, String> {
    tracr_app::hardening::state(&ctx.dir()?, &claude_settings()?).map_err(err)
}

/// Switches one safeguard on or off (a copy of the settings is made first).
#[tauri::command]
async fn safeguard_set(ctx: tauri::State<'_, Ctx>, id: String, on: bool) -> Result<(), String> {
    tracr_app::hardening::set(&ctx.dir()?, &claude_settings()?, &id, on, now_ms()).map_err(err)
}

/// The models subagents run on.
#[tauri::command]
async fn agent_models(ctx: tauri::State<'_, Ctx>) -> Result<tracr_app::routing::Routing, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.agent_models(&claude_settings().map_err(anyhow::Error::msg)?))
        .map_err(err)
}

/// Sets or removes the model of one of your agents, or with no path the default
/// of all subagents (a copy of the file is made first).
#[tauri::command]
async fn agent_model_set(
    ctx: tauri::State<'_, Ctx>,
    path: Option<String>,
    model: Option<String>,
) -> Result<(), String> {
    let reader = Reader::open(&ctx.dir()?).map_err(err)?;
    let to = model.as_deref();
    match path {
        Some(p) => reader.set_agent_model(&p, to, now_ms()),
        None => reader.set_default_agent_model(&claude_settings()?, to, now_ms()),
    }
    .map_err(err)
}

#[tauri::command]
async fn analytics(
    ctx: tauri::State<'_, Ctx>,
    from: String,
    to: String,
    project: Option<String>,
) -> Result<tracr_app::analytics::Analytics, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.project_analytics(&from, &to, project.as_deref()))
        .map_err(err)
}

#[tauri::command]
async fn get_cost_alerts(
    ctx: tauri::State<'_, Ctx>,
) -> Result<tracr_app::costwatch::CostAlertPrefs, String> {
    Ok(tracr_app::costwatch::load(&ctx.dir()?))
}

#[tauri::command]
async fn set_cost_alerts(
    ctx: tauri::State<'_, Ctx>,
    prefs: tracr_app::costwatch::CostAlertPrefs,
) -> Result<(), String> {
    tracr_app::costwatch::save(&ctx.dir()?, &prefs).map_err(err)
}

/// Sound, quiet hours and muted projects of the notices.
#[tauri::command]
async fn get_notice_prefs(
    ctx: tauri::State<'_, Ctx>,
) -> Result<tracr_app::notices::NoticePrefs, String> {
    Ok(tracr_app::notices::load(&ctx.dir()?))
}

#[tauri::command]
async fn set_notice_prefs(
    ctx: tauri::State<'_, Ctx>,
    prefs: tracr_app::notices::NoticePrefs,
) -> Result<(), String> {
    tracr_app::notices::save(&ctx.dir()?, &prefs).map_err(err)
}

/// Whether Claude may ask tracr, and the command that makes tracr known to Claude Code.
#[derive(serde::Serialize)]
struct McpView {
    enabled: bool,
    /// `None` when the command line tool is not next to the app (development build).
    register: Option<String>,
}

#[tauri::command]
async fn mcp_state(ctx: tauri::State<'_, Ctx>) -> Result<McpView, String> {
    let dir = ctx.dir()?;
    let cli = std::env::current_exe()
        .ok()
        .and_then(|p| Some(p.parent()?.join("tracr")))
        .filter(|p| p.exists());
    Ok(McpView {
        enabled: tracr_app::mcp::load(&dir).enabled,
        register: cli.map(|c| tracr_app::mcp::register_command(&c, &dir)),
    })
}

#[tauri::command]
async fn mcp_set(ctx: tauri::State<'_, Ctx>, enabled: bool) -> Result<(), String> {
    let prefs = tracr_app::mcp::McpPrefs { enabled };
    tracr_app::mcp::save(&ctx.dir()?, prefs).map_err(err)
}

/// Which Claude Code sessions run right now, with spend of the last hour and the life of their prompt cache.
/// The Claude Code setup and its check, read on demand (T-0016).
#[tauri::command]
async fn environment(
    ctx: tauri::State<'_, Ctx>,
) -> Result<tracr_app::environment::Environment, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.environment())
        .map_err(err)
}

/// Project setup facts and plans (TRACR-23), read on demand.
#[tauri::command]
async fn project_setup(ctx: tauri::State<'_, Ctx>) -> Result<tracr_app::SetupView, String> {
    let dir = ctx.dir()?;
    tauri::async_runtime::spawn_blocking(move || Reader::open(&dir).and_then(|r| r.project_setup()))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

/// What the sessions of a range are called, from their transcripts.
#[tauri::command]
async fn session_titles(
    ctx: tauri::State<'_, Ctx>,
    from: String,
    to: String,
) -> Result<Vec<tracr_app::about::SessionTitle>, String> {
    let dir = ctx.dir()?;
    tauri::async_runtime::spawn_blocking(move || {
        Reader::open(&dir).and_then(|r| r.session_titles(&from, &to))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(err)
}

/// Skills, commands, agents, memory, plans and canon of the approved folders: names, no text.
#[tauri::command]
async fn library(ctx: tauri::State<'_, Ctx>) -> Result<tracr_app::library::Library, String> {
    let dir = ctx.dir()?;
    tauri::async_runtime::spawn_blocking(move || Reader::open(&dir).and_then(|r| r.library()))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

/// The text of one listed file, read when it is opened.
#[tauri::command]
async fn document(
    ctx: tauri::State<'_, Ctx>,
    path: String,
) -> Result<tracr_app::library::DocumentText, String> {
    let dir = ctx.dir()?;
    tauri::async_runtime::spawn_blocking(move || Reader::open(&dir).and_then(|r| r.document(&path)))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

/// Shows a listed file in Finder, or opens it in the text editor.
#[tauri::command]
async fn open_document(
    ctx: tauri::State<'_, Ctx>,
    path: String,
    reveal: bool,
) -> Result<(), String> {
    let path = Reader::open(&ctx.dir()?)
        .and_then(|r| r.listed_document(&path))
        .map_err(err)?;
    open_as_text(&path, reveal)
}

/// Looks for keys and tokens in the approved transcripts, when the user asks for it.
#[tauri::command]
async fn secret_scan(ctx: tauri::State<'_, Ctx>) -> Result<tracr_app::secrets::SecretScan, String> {
    let dir = ctx.dir()?;
    tauri::async_runtime::spawn_blocking(move || Reader::open(&dir).and_then(|r| r.secret_scan()))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

#[tauri::command]
async fn fleet_state(ctx: tauri::State<'_, Ctx>) -> Result<tracr_app::fleet::Fleet, String> {
    let dir = ctx.dir()?;
    tauri::async_runtime::spawn_blocking(move || Reader::open(&dir).and_then(|r| r.fleet(now_ms())))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

/// Brings the terminal tab of a running session to the front. The first time
/// macOS asks whether tracr may control the terminal app, so this can take a while.
#[tauri::command]
async fn show_terminal(
    ctx: tauri::State<'_, Ctx>,
    native_session_id: String,
) -> Result<tracr_app::terminal::Jump, String> {
    let dir = ctx.dir()?;
    tauri::async_runtime::spawn_blocking(move || {
        Reader::open(&dir).and_then(|r| r.show_terminal(&native_session_id))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(err)
}

#[tauri::command]
async fn sessions(
    ctx: tauri::State<'_, Ctx>,
    from: String,
    to: String,
) -> Result<SessionList, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.sessions(&from, &to))
        .map_err(err)
}

/// Reconcile everything now and rebuild the derived store, through the
/// running collector (it holds the writer lock).
#[tauri::command]
async fn refresh(ctx: tauri::State<'_, Ctx>) -> Result<Refreshed, String> {
    // Not running, for example after an error: try again.
    if ctx.runtime.lock().expect("runtime lock").is_none() {
        ctx.ensure_runtime();
    }
    let handle = ctx
        .runtime
        .lock()
        .expect("runtime lock")
        .as_ref()
        .map(Runtime::handle);
    let Some(handle) = handle else {
        return Err(ctx
            .runtime_error
            .lock()
            .expect("error lock")
            .clone()
            .unwrap_or_else(|| "the collector is not running".into()));
    };
    tauri::async_runtime::spawn_blocking(move || handle.refresh())
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

/// Exports `[from, to]` as CSV (`timesheet` or `agent_sessions`) to a file
/// the user picks in a native save panel. The dialog and the write happen
/// here, in the host; the webview gets no filesystem access (AD-12).
#[tauri::command]
async fn export_csv(
    app: tauri::AppHandle,
    ctx: tauri::State<'_, Ctx>,
    kind: String,
    from: String,
    to: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let reader = Reader::open(&ctx.dir()?).map_err(err)?;
    let (csv, name) = match kind.as_str() {
        "timesheet" => (
            tracr_app::export::timesheet_csv(&reader, &from, &to),
            format!("tracr-timesheet_{from}_{to}.csv"),
        ),
        "agent_sessions" => (
            tracr_app::export::agent_sessions_csv(&reader, &from, &to),
            tracr_app::export::default_file_name(&from, &to),
        ),
        other => return Err(format!("unknown export {other}")),
    };
    let csv = csv.map_err(err)?;
    let picked = app
        .dialog()
        .file()
        .set_file_name(name)
        .add_filter("CSV", &["csv"])
        .blocking_save_file();
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None); // cancelled
    };
    std::fs::write(&path, csv).map_err(|e| e.to_string())?;
    Ok(Some(path.display().to_string()))
}

/// Saves the picture of a session, drawn in the window, where you choose. Only PNG.
#[tauri::command]
async fn save_card(app: tauri::AppHandle, png: Vec<u8>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") || png.len() > 8 << 20 {
        return Err("not a picture".to_owned());
    }
    let picked = app
        .dialog()
        .file()
        .set_file_name("tracr-session.png")
        .add_filter("PNG", &["png"])
        .blocking_save_file();
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None); // cancelled
    };
    std::fs::write(&path, png).map_err(|e| e.to_string())?;
    Ok(Some(path.display().to_string()))
}

/// Exports everything (one CSV per data set) into a new folder inside the
/// folder the user picks.
#[tauri::command]
async fn export_everything(
    app: tauri::AppHandle,
    ctx: tauri::State<'_, Ctx>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let reader = Reader::open(&ctx.dir()?).map_err(err)?;
    let Some(parent) = app
        .dialog()
        .file()
        .set_title("Choose where to put the export folder")
        .blocking_pick_folder()
        .and_then(|p| p.into_path().ok())
    else {
        return Ok(None);
    };
    let dir = parent.join(reader.export_folder_name().map_err(err)?);
    reader.export_everything(&dir).map_err(err)?;
    Ok(Some(dir.display().to_string()))
}

/// Records a user correction through the collector (it holds the writer
/// lock); returns once the derived store reflects it.
#[tauri::command]
async fn correct(
    ctx: tauri::State<'_, Ctx>,
    req: tracr_app::correct::CorrectionRequest,
) -> Result<String, String> {
    let handle = ctx
        .runtime
        .lock()
        .expect("runtime lock")
        .as_ref()
        .map(Runtime::handle);
    let Some(handle) = handle else {
        return Err("corrections need the collector of this app; it is not running here".into());
    };
    tauri::async_runtime::spawn_blocking(move || handle.correct(req))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

/// Several corrections as one step: all are recorded or none (a split into parts, a whole-day assignment).
#[tauri::command]
async fn correct_batch(
    ctx: tauri::State<'_, Ctx>,
    reqs: Vec<tracr_app::correct::CorrectionRequest>,
) -> Result<Vec<String>, String> {
    let handle = ctx
        .runtime
        .lock()
        .expect("runtime lock")
        .as_ref()
        .map(Runtime::handle);
    let Some(handle) = handle else {
        return Err("corrections need the collector of this app; it is not running here".into());
    };
    tauri::async_runtime::spawn_blocking(move || handle.correct_batch(reqs))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

/// Timer and manual-entry operations through the collector.
#[tauri::command]
async fn manual(
    app: tauri::AppHandle,
    ctx: tauri::State<'_, Ctx>,
    req: tracr_app::manual::ManualRequest,
) -> Result<String, String> {
    let handle = ctx
        .runtime
        .lock()
        .expect("runtime lock")
        .as_ref()
        .map(Runtime::handle);
    let Some(handle) = handle else {
        return Err("manual entries need the collector of this app; it is not running here".into());
    };
    let id = tauri::async_runtime::spawn_blocking(move || handle.manual(req))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)?;
    refresh_tray(&app);
    Ok(id)
}

fn runtime_handle(ctx: &Ctx) -> Result<tracr_app::runtime::RuntimeHandle, String> {
    ctx.runtime
        .lock()
        .expect("runtime lock")
        .as_ref()
        .map(Runtime::handle)
        .ok_or_else(|| "this needs the collector of this app; it is not running here".into())
}

/// Reviews a day: stores its current resolved state as the next revision.
#[tauri::command]
async fn review(
    ctx: tauri::State<'_, Ctx>,
    day: String,
    reason: Option<String>,
) -> Result<String, String> {
    let handle = runtime_handle(&ctx)?;
    tauri::async_runtime::spawn_blocking(move || handle.review(day, reason))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

/// Keeps the reviewed revision for exactly this difference.
#[tauri::command]
async fn dismiss(
    ctx: tauri::State<'_, Ctx>,
    day: String,
    fingerprint: String,
) -> Result<String, String> {
    let handle = runtime_handle(&ctx)?;
    tauri::async_runtime::spawn_blocking(move || handle.dismiss(day, fingerprint))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

/// Targets time can be assigned to (dropdown, UI-01).
#[tauri::command]
async fn targets(ctx: tauri::State<'_, Ctx>) -> Result<Vec<tracr_app::day::TargetOption>, String> {
    Reader::open(&ctx.dir()?)
        .and_then(|r| r.targets())
        .map_err(err)
}

fn running_timer(app: &tauri::AppHandle) -> Option<tracr_app::day::ManualEntryInfo> {
    let ctx = app.state::<Ctx>();
    ctx.data_dir
        .as_ref()
        .and_then(|d| Reader::open(d).ok())
        .and_then(|r| r.running_timer().ok().flatten())
}

fn hm(ms: i64) -> String {
    let m = (ms + 30_000) / 60_000;
    if m < 60 {
        format!("{m}m")
    } else {
        format!("{}h {:02}m", m / 60, m % 60)
    }
}

/// Today's counted and unknown human minutes, for the menu (S1.7).
fn today_line(app: &tauri::AppHandle) -> String {
    let ctx = app.state::<Ctx>();
    let Some(reader) = ctx.data_dir.as_ref().and_then(|d| Reader::open(d).ok()) else {
        return "Today: no data yet".into();
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let today = reader
        .reporting_zone()
        .ok()
        .and_then(|z| z.day_of(now))
        .map(|d| d.to_string());
    match today.and_then(|d| reader.day_agents(&d).ok()) {
        Some(v) => format!(
            "Today: {} counted · {} unknown, not counted",
            hm(v.human.counted_ms),
            hm(v.human.unknown_ms)
        ),
        None => "Today: no data yet".into(),
    }
}

fn collector_line(app: &tauri::AppHandle) -> &'static str {
    let collecting = app
        .state::<Ctx>()
        .runtime
        .lock()
        .expect("runtime lock")
        .as_ref()
        .map(Runtime::status)
        .is_some_and(|s| s.collecting);
    if collecting {
        "Collecting"
    } else {
        "Not collecting"
    }
}

/// The menu-bar item shows the running timer's elapsed time; its menu shows
/// today's minutes and the collector state, and offers start or stop.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn window_name(w: &tracr_app::limits::LimitWindow) -> String {
    let de = german();
    let provider = match w.provider.as_str() {
        "claude_code" => "Claude",
        "codex" => "Codex",
        other => other,
    };
    let span = match (w.window.as_str(), de) {
        ("five_hour", true) => "5 Stunden".to_owned(),
        ("five_hour", false) => "5 hours".to_owned(),
        ("weekly", true) => "Woche".to_owned(),
        ("weekly", false) => "Week".to_owned(),
        (other, _) => other.replace("minutes:", "") + " min",
    };
    format!("{provider} · {span}")
}

/// Reads the provider-reported quota, updates the menu bar and (when a window got worse) notifies.
fn quota_tick(app: &tauri::AppHandle, watcher: Option<&mut quota::Watcher>) {
    let ctx = app.state::<Ctx>();
    let Ok(dir) = ctx.dir() else { return };
    let prefs = quota::load_prefs(&dir);
    let Some(settings) = tracr_app::limits::default_claude_settings() else {
        return;
    };
    let limits = Reader::open(&dir).and_then(|r| r.limits(&settings));
    let (title, lines) = match &limits {
        Ok(l) if prefs.menu_bar => {
            let now = now_ms();
            let lines = l
                .windows
                .iter()
                .filter(|w| !w.expired)
                .map(|w| {
                    let shown = if prefs.remaining {
                        100.0 - w.used_percent
                    } else {
                        w.used_percent
                    };
                    format!("{}: {:.0} %", window_name(w), shown.clamp(0.0, 100.0))
                })
                .collect();
            (quota::menu_bar_text(&l.windows, &prefs, now), lines)
        }
        _ => (None, Vec::new()),
    };
    if let Ok(mut t) = QUOTA_TITLE.lock() {
        *t = title;
    }
    if let Ok(mut l) = QUOTA_LINES.lock() {
        *l = lines;
    }
    if let (Some(watcher), Ok(l)) = (watcher, &limits) {
        for a in watcher.changes(&l.windows, prefs.pace_aware) {
            if !prefs.notify {
                continue;
            }
            let de = german();
            let name = l
                .windows
                .iter()
                .find(|w| w.provider == a.provider && w.window == a.window)
                .map(window_name)
                .unwrap_or_default();
            let (title, tail) = match (a.level, de) {
                (Level::Warn, true) => ("Kontingent wird knapp", "verbraucht"),
                (Level::Warn, false) => ("Quota is running low", "used"),
                (Level::Crit, true) => ("Kontingent ist kritisch", "verbraucht"),
                (Level::Crit, false) => ("Quota is critically low", "used"),
                (_, true) => ("Kontingent ist aufgebraucht", "verbraucht"),
                (_, false) => ("Quota is used up", "used"),
            };
            let body = format!("{name}: {:.0} % {tail}", a.used_percent);
            notice::show(app, title, &body, None);
        }
    }
    refresh_tray(app);
}

/// Judges the spend (a session, a rolling window, the day, the month) and notifies when a threshold is crossed or doubled.
fn cost_tick(app: &tauri::AppHandle, watcher: &mut tracr_app::costwatch::CostWatcher) {
    use tracr_app::costwatch::{Kind, load};
    let ctx = app.state::<Ctx>();
    let Ok(dir) = ctx.dir() else { return };
    let prefs = load(&dir);
    if !prefs.enabled {
        return;
    }
    let now = now_ms();
    let Ok(reader) = Reader::open(&dir) else {
        return;
    };
    let (Ok(measures), Ok(day)) = (reader.cost_measures(now, &prefs), reader.day_of(now)) else {
        return;
    };
    let de = german();
    for a in watcher.changes(&measures, &prefs, &day) {
        let (title, what) = match (&a.kind, de) {
            (Kind::Session { label }, true) => (
                "Sitzung wird teuer",
                label.clone().unwrap_or_else(|| "Sitzung".to_owned()),
            ),
            (Kind::Session { label }, false) => (
                "A session is getting expensive",
                label.clone().unwrap_or_else(|| "Session".to_owned()),
            ),
            (Kind::Window { minutes }, true) => (
                "Hohe Ausgaben in kurzer Zeit",
                format!("letzte {minutes} Minuten"),
            ),
            (Kind::Window { minutes }, false) => (
                "High spend in a short time",
                format!("last {minutes} minutes"),
            ),
            (Kind::Day, true) => ("Tageskosten", "heute".to_owned()),
            (Kind::Day, false) => ("Spend today", "today".to_owned()),
            (Kind::Month, true) => ("Monatskosten", "dieser Monat".to_owned()),
            (Kind::Month, false) => ("Spend this month", "this month".to_owned()),
        };
        let body = if de {
            format!(
                "{what}: ≈ ${:.2} (Grenze ${:.0}, Schätzung)",
                a.amount, a.crossed
            )
        } else {
            format!(
                "{what}: ≈ ${:.2} (limit ${:.0}, estimate)",
                a.amount, a.crossed
            )
        };
        notice::show(app, title, &body, None);
    }
}

/// Notifies for hook events that arrived since the last look (needs you, your turn).
fn hook_tick(app: &tauri::AppHandle, last_seen: &mut i64) {
    let ctx = app.state::<Ctx>();
    let Ok(dir) = ctx.dir() else { return };
    let prefs = quota::load_prefs(&dir);
    let events = tracr_app::hooks::events(&dir);
    let newest = events.iter().map(|e| e.at).max().unwrap_or(*last_seen);
    if *last_seen == 0 {
        *last_seen = newest.max(now_ms() - 1); // events before this launch are history
        return;
    }
    let waiting = tracr_app::hooks::live(&dir, now_ms(), 24 * 3_600_000)
        .iter()
        .filter(|l| l.state == tracr_app::hooks::LiveState::Waiting)
        .count();
    let changed = WAITING.swap(waiting, std::sync::atomic::Ordering::Relaxed) != waiting;
    if changed {
        refresh_tray(app);
    }
    let reader = Reader::open(&dir).ok();
    for e in events.iter().filter(|e| e.at > *last_seen) {
        let (want, title) = match (e.event.as_str(), german()) {
            ("Notification", true) => (prefs.notify_waiting, "Claude braucht dich"),
            ("Notification", false) => (prefs.notify_waiting, "Claude needs you"),
            ("Stop", true) => (prefs.notify_finished, "Du bist dran"),
            ("Stop", false) => (prefs.notify_finished, "Your turn"),
            _ => (false, ""),
        };
        // Answered or closed: its notice is out of date.
        if matches!(e.event.as_str(), "UserPromptSubmit" | "SessionEnd") {
            notice::withdraw(&e.session);
        }
        if want {
            let label = reader
                .as_ref()
                .and_then(|r| r.session_label(&e.session))
                .unwrap_or_else(|| "Claude Code".to_owned());
            notice::show(app, title, &label, Some(&e.session));
        }
    }
    *last_seen = newest.max(*last_seen);
}

/// Tells when a key or token turns up in a running session, if that is switched on.
fn key_tick(app: &tauri::AppHandle, watch: &mut tracr_app::secrets::Watch) {
    use tracr_app::secrets::{Rule, Watch};
    let Ok(dir) = app.state::<Ctx>().dir() else {
        return;
    };
    if !tracr_app::notices::load(&dir).keys {
        *watch = Watch::default(); // switched on again, it starts from there
        return;
    }
    let Ok(reader) = Reader::open(&dir) else {
        return;
    };
    let de = german();
    for a in reader.new_secrets(watch, now_ms()).unwrap_or_default() {
        let what = match a.rule {
            Rule::Anthropic if de => "Anthropic-Schlüssel",
            Rule::Anthropic => "Anthropic key",
            Rule::Openai if de => "OpenAI-Schlüssel",
            Rule::Openai => "OpenAI key",
            Rule::Github if de => "GitHub-Token",
            Rule::Github => "GitHub token",
            Rule::Gitlab if de => "GitLab-Token",
            Rule::Gitlab => "GitLab token",
            Rule::Aws if de => "AWS-Zugriffsschlüssel-ID",
            Rule::Aws => "AWS access key ID",
            Rule::Google if de => "Google-API-Schlüssel",
            Rule::Google => "Google API key",
            Rule::Slack if de => "Slack-Token",
            Rule::Slack => "Slack token",
            Rule::Stripe if de => "Stripe-Live-Schlüssel",
            Rule::Stripe => "Stripe live key",
            Rule::Npm if de => "npm-Token",
            Rule::Npm => "npm token",
            Rule::PrivateKey if de => "Privater Schlüssel",
            Rule::PrivateKey => "Private key",
        };
        let session = a.session.as_deref();
        let body = match session.and_then(|s| reader.session_label(s)) {
            Some(label) => format!("{what} · {label}"),
            None => what.to_owned(),
        };
        let title = if de {
            "Schlüssel im Verlauf einer Sitzung"
        } else {
            "Key in a session's transcript"
        };
        notice::show_kept(app, title, &body, session);
    }
}

/// Updates the menu bar item. Always runs on the main thread: AppKit status
/// items must only be touched there, and a tray handle dropped on the quota
/// thread could remove the status item off the main thread, which macOS
/// answers with a crash (GH #19).
fn refresh_tray(app: &tauri::AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || refresh_tray_now(&handle));
}

fn refresh_tray_now(app: &tauri::AppHandle) {
    let Some(tray) = app.tray_by_id("tracr") else {
        return;
    };
    let running = running_timer(app);
    let title = running.as_ref().map(|t| {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(t.start);
        let mins = (now - t.start).max(0) / 60_000;
        format!("{}:{:02}", mins / 60, mins % 60)
    });
    let quota_title = QUOTA_TITLE.lock().ok().and_then(|t| t.clone());
    let waiting = WAITING.load(std::sync::atomic::Ordering::Relaxed);
    let quota_title = match (waiting, quota_title) {
        (0, q) => q,
        (n, q) => {
            let w = if german() {
                format!("{n} wartet")
            } else {
                format!("{n} waiting")
            };
            Some(q.map_or(w.clone(), |q| format!("{w} · {q}")))
        }
    };
    let title = match (title, quota_title) {
        (Some(t), Some(q)) => Some(format!("{t}  {q}")),
        (t, q) => t.or(q),
    };
    let _ = tray.set_title(title.as_deref());
    let label = if running.is_some() {
        "Stop timer"
    } else {
        "Start timer"
    };
    if let (Ok(today), Ok(state), Ok(open), Ok(timer), Ok(quit)) = (
        MenuItem::with_id(app, "today", today_line(app), false, None::<&str>),
        MenuItem::with_id(app, "state", collector_line(app), false, None::<&str>),
        MenuItem::with_id(app, "open", "Open tracr", true, None::<&str>),
        MenuItem::with_id(app, "timer", label, true, None::<&str>),
        MenuItem::with_id(app, "quit", "Quit tracr", true, None::<&str>),
    ) && let Ok(menu) = Menu::with_items(app, &[&today, &state, &open, &timer, &quit])
    {
        let lines = QUOTA_LINES.lock().map(|l| l.clone()).unwrap_or_default();
        for (i, line) in lines.iter().enumerate() {
            if let Ok(item) = MenuItem::with_id(app, format!("quota{i}"), line, false, None::<&str>)
            {
                let _ = menu.insert(&item, 2 + i);
            }
        }
        let _ = tray.set_menu(Some(menu));
    }
}

fn toggle_timer(app: &tauri::AppHandle) {
    let op = if running_timer(app).is_some() {
        "stop_timer"
    } else {
        "start_timer"
    };
    let handle = app
        .state::<Ctx>()
        .runtime
        .lock()
        .expect("runtime lock")
        .as_ref()
        .map(Runtime::handle);
    let app = app.clone();
    if let Some(handle) = handle {
        tauri::async_runtime::spawn_blocking(move || {
            let _ = handle.manual(tracr_app::manual::ManualRequest {
                op: op.into(),
                id: None,
                start: None,
                end: None,
                target: None,
                note: None,
            });
            refresh_tray(&app);
        });
    }
}

fn show_main(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Registers the system-wide shortcut, or none. The one before is given up in any case.
fn set_shortcut(app: &tauri::AppHandle, choice: quota::JumpShortcut) -> Result<(), String> {
    let keys = app.global_shortcut();
    keys.unregister_all().map_err(|e| e.to_string())?;
    match choice.keys() {
        Some(k) => keys.register(k).map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

/// A click on a notice: to the session's terminal tab, or just to tracr.
fn notice_clicked(app: &tauri::AppHandle, native_session_id: Option<&str>) {
    match native_session_id {
        Some(id) => jump_or_open(app, id.to_owned()),
        None => show_main(app),
    }
}

/// To the terminal tab of a session; when that fails, to the session in
/// tracr. On a thread of its own: macOS may ask the user first.
fn jump_or_open(app: &tauri::AppHandle, native_session_id: String) {
    let app = app.clone();
    std::thread::spawn(move || {
        let Ok(reader) = app
            .state::<Ctx>()
            .dir()
            .and_then(|d| Reader::open(&d).map_err(err))
        else {
            return show_main(&app);
        };
        let jump = reader.show_terminal(&native_session_id);
        if matches!(jump, Ok(Jump::Done)) {
            return;
        }
        show_main(&app);
        if let Some(id) = reader.session_id(&native_session_id) {
            let _ = app.emit_to("main", "menu", format!("session:{id}"));
        }
        if matches!(jump, Ok(Jump::NotAllowed)) {
            let _ = app.emit_to("main", "menu", "jump_not_allowed");
        }
    });
}

/// The shortcut: to the session that waits, and pressed again soon to the next one.
fn jump_to_waiting(app: &tauri::AppHandle) {
    static LAST: Mutex<Option<(String, i64)>> = Mutex::new(None);
    const AGAIN_MS: i64 = 20_000;
    let app = app.clone();
    std::thread::spawn(move || {
        let hooks_on = claude_settings().is_ok_and(|s| tracr_app::hooks::installed(&s));
        let list = app
            .state::<Ctx>()
            .dir()
            .and_then(|d| {
                let live = if hooks_on {
                    tracr_app::hooks::live(&d, now_ms(), 24 * 3_600_000)
                } else {
                    Vec::new()
                };
                Reader::open(&d).and_then(|r| r.waiting(&live)).map_err(err)
            })
            .unwrap_or_default();
        let mut last = LAST.lock().expect("shortcut lock");
        let after = last
            .as_ref()
            .filter(|(_, at)| now_ms() - at < AGAIN_MS)
            .and_then(|(id, _)| list.iter().position(|x| x == id));
        let Some(next) = list.get(after.map_or(0, |i| (i + 1) % list.len())) else {
            return show_main(&app); // nobody waits
        };
        *last = Some((next.clone(), now_ms()));
        drop(last);
        jump_or_open(&app, next.clone());
    });
}

/// Popover width and the height it starts with (logical points); the page reports its real height.
const POPOVER_WIDTH: f64 = 360.0;
const POPOVER_HEIGHT: f64 = 420.0;

/// The popover under the menu bar icon (T-0019): a frameless, translucent
/// window that closes when it loses focus. It is built hidden at start.
fn build_popover(app: &tauri::App) -> tauri::Result<()> {
    let mut b = WebviewWindowBuilder::new(app, "tray", WebviewUrl::App("index.html#tray".into()))
        .title("tracr")
        .inner_size(POPOVER_WIDTH, POPOVER_HEIGHT)
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible_on_all_workspaces(true)
        .visible(false);
    #[cfg(target_os = "macos")]
    {
        use tauri::window::{Effect, EffectState, EffectsBuilder};
        b = b.effects(
            EffectsBuilder::new()
                .effect(Effect::Popover)
                .state(EffectState::Active)
                .radius(12.0)
                .build(),
        );
    }
    let w = b.build()?;
    // Over a full-screen app the popover must join that Space as an
    // auxiliary window; `visible_on_all_workspaces` alone leaves it on the
    // desktop Space, so a click on the icon showed nothing.
    #[cfg(target_os = "macos")]
    if let Ok(ptr) = w.ns_window() {
        use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior as B};
        // SAFETY: `ns_window` is the live NSWindow of this webview window, and
        // setup runs on the main thread.
        let ns: &NSWindow = unsafe { &*ptr.cast::<NSWindow>() };
        ns.setCollectionBehavior(B::CanJoinAllSpaces | B::FullScreenAuxiliary | B::IgnoresCycle);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = w;
    Ok(())
}

/// Puts the popover centered under the icon, kept on the icon's screen, and shows it.
fn show_popover(app: &tauri::AppHandle, icon: Option<tauri::Rect>) {
    let Some(w) = app.get_webview_window("tray") else {
        return;
    };
    let scale = w.scale_factor().unwrap_or(2.0);
    let width = POPOVER_WIDTH * scale;
    let (x, y) = match icon {
        Some(r) => {
            let pos = r.position.to_physical::<f64>(scale);
            let size = r.size.to_physical::<f64>(scale);
            let x = pos.x + size.width / 2.0 - width / 2.0;
            let y = pos.y + size.height + 4.0 * scale;
            match app.monitor_from_point(pos.x, pos.y).ok().flatten() {
                Some(m) => {
                    let (mx, mw) = (m.position().x as f64, m.size().width as f64);
                    (x.clamp(mx + 8.0 * scale, mx + mw - width - 8.0 * scale), y)
                }
                None => (x, y),
            }
        }
        // No icon position (a development start): top right of the main screen.
        None => match app.primary_monitor().ok().flatten() {
            Some(m) => (
                m.position().x as f64 + m.size().width as f64 - width - 12.0 * scale,
                m.position().y as f64 + 32.0 * scale,
            ),
            None => (400.0, 60.0),
        },
    };
    let _ = w.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
    // A click on a menu bar icon does not activate the app. Without this the
    // popover would never become key, so a click on the desktop or another
    // app could not close it.
    #[cfg(target_os = "macos")]
    let _ = app.show();
    let _ = w.show();
    let _ = w.set_focus();
    let _ = w.emit("popover-shown", ());
}

fn toggle_popover(app: &tauri::AppHandle, icon: Option<tauri::Rect>) {
    match app.get_webview_window("tray") {
        Some(w) if w.is_visible().unwrap_or(false) => hide_popover(app),
        _ => show_popover(app, icon),
    }
}

fn hide_popover(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("tray") {
        let _ = w.hide();
    }
}

/// The popover asks the app window to go somewhere ("area_limits",
/// "session:<id>", "settings", ...): it closes and the window takes over.
#[tauri::command]
fn popover_go(app: tauri::AppHandle, action: String) {
    hide_popover(&app);
    match action.as_str() {
        "hide" => {}
        "quit" => app.exit(0),
        "open" => show_main(&app),
        _ => {
            show_main(&app);
            let _ = app.emit_to("main", "menu", action);
        }
    }
}

/// The popover reports its content height so the window fits it (logical points).
#[tauri::command]
fn popover_fit(app: tauri::AppHandle, height: f64) {
    if let Some(w) = app.get_webview_window("tray") {
        let _ = w.set_size(tauri::LogicalSize::new(
            POPOVER_WIDTH,
            height.clamp(160.0, 600.0),
        ));
    }
}

/// The Mac menu bar: tracr, File, Edit, View, Window, Help. Items carry an
/// `m:` id; the window does the work (it owns the open day and the sheets),
/// except Quit, Timer and Open, which need no window state.
fn app_menu(app: &tauri::AppHandle, de: bool) -> tauri::Result<Menu<Wry>> {
    let l = |en: &'static str, german: &'static str| if de { german } else { en };
    let item =
        |id: &str, text: &str, accel: Option<&str>| MenuItem::with_id(app, id, text, true, accel);
    let sep = || PredefinedMenuItem::separator(app);

    let tracr = Submenu::with_items(
        app,
        "tracr",
        true,
        &[
            &PredefinedMenuItem::about(app, Some(l("About tracr", "Über tracr")), None)?,
            &sep()?,
            &item(
                "m:settings",
                l("Settings…", "Einstellungen…"),
                Some("CmdOrCtrl+,"),
            )?,
            &sep()?,
            &PredefinedMenuItem::hide(app, Some(l("Hide tracr", "tracr ausblenden")))?,
            &PredefinedMenuItem::hide_others(app, Some(l("Hide Others", "Andere ausblenden")))?,
            &PredefinedMenuItem::show_all(app, Some(l("Show All", "Alle einblenden")))?,
            &sep()?,
            &item(
                "m:quit",
                l("Quit tracr", "tracr beenden"),
                Some("CmdOrCtrl+Q"),
            )?,
        ],
    )?;
    let file = Submenu::with_items(
        app,
        l("File", "Ablage"),
        true,
        &[
            &item(
                "m:new_entry",
                l("Add Time…", "Zeit hinzufügen…"),
                Some("CmdOrCtrl+N"),
            )?,
            &item(
                "m:timer",
                l("Start or Stop Timer", "Timer starten oder stoppen"),
                Some("CmdOrCtrl+T"),
            )?,
            &sep()?,
            &item(
                "m:review_day",
                l("Review Day…", "Tag prüfen…"),
                Some("CmdOrCtrl+Shift+R"),
            )?,
            &item(
                "m:resolve",
                l("Resolve Open Time…", "Offene Zeit klären…"),
                Some("CmdOrCtrl+Alt+K"),
            )?,
            &sep()?,
            &item(
                "m:export",
                l("Export CSV…", "CSV exportieren…"),
                Some("CmdOrCtrl+E"),
            )?,
            &item(
                "m:refresh",
                l("Refresh", "Aktualisieren"),
                Some("CmdOrCtrl+R"),
            )?,
            &sep()?,
            &PredefinedMenuItem::close_window(app, Some(l("Close Window", "Fenster schließen")))?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        l("Edit", "Bearbeiten"),
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &sep()?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let view = Submenu::with_items(
        app,
        l("View", "Darstellung"),
        true,
        &[
            &item("m:area_today", l("Today", "Heute"), Some("CmdOrCtrl+1"))?,
            &item(
                "m:area_projects",
                l("Projects", "Projekte"),
                Some("CmdOrCtrl+2"),
            )?,
            &item(
                "m:area_worktime",
                l("Work Time", "Arbeitszeit"),
                Some("CmdOrCtrl+3"),
            )?,
            &item("m:area_limits", l("Limits", "Limits"), Some("CmdOrCtrl+4"))?,
            &item(
                "m:area_environment",
                l("Setup", "Umgebung"),
                Some("CmdOrCtrl+5"),
            )?,
            &sep()?,
            &item(
                "m:overview",
                l("Day Overview", "Tagesübersicht"),
                Some("CmdOrCtrl+Alt+1"),
            )?,
            &item(
                "m:history",
                l("Agent Timeline", "Agenten-Zeitleiste"),
                Some("CmdOrCtrl+Alt+2"),
            )?,
            &sep()?,
            &item(
                "m:prev_day",
                l("Previous Period", "Voriger Zeitraum"),
                Some("CmdOrCtrl+["),
            )?,
            &item(
                "m:next_day",
                l("Next Period", "Nächster Zeitraum"),
                Some("CmdOrCtrl+]"),
            )?,
            &item("m:today", l("Go to Today", "Zu heute"), Some("CmdOrCtrl+0"))?,
            &sep()?,
            &item(
                "m:palette",
                l("Commands…", "Befehle …"),
                Some("CmdOrCtrl+K"),
            )?,
            &sep()?,
            &PredefinedMenuItem::fullscreen(app, None)?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        l("Window", "Fenster"),
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, Some(l("Zoom", "Zoomen")))?,
            &sep()?,
            &item("m:open", l("tracr", "tracr"), None)?,
        ],
    )?;
    let help = Submenu::with_items(
        app,
        l("Help", "Hilfe"),
        true,
        &[&item(
            "m:website",
            l("tracr Website", "tracr Website"),
            None,
        )?],
    )?;
    Menu::with_items(app, &[&tracr, &file, &edit, &view, &window, &help])
}

/// The window tells the menu bar its language once it has loaded.
#[tauri::command]
fn set_menu_language(app: tauri::AppHandle, german: bool) -> Result<(), String> {
    GERMAN.store(german, std::sync::atomic::Ordering::Relaxed);
    let menu = app_menu(&app, german).map_err(|e| e.to_string())?;
    app.set_menu(menu).map(|_| ()).map_err(|e| e.to_string())
}

fn on_app_menu(app: &tauri::AppHandle, id: &str) {
    let Some(action) = id.strip_prefix("m:") else {
        return; // the tray menu has its own handler
    };
    match action {
        "quit" => app.exit(0),
        "timer" => toggle_timer(app),
        "open" => show_main(app),
        "website" => {
            let _ = std::process::Command::new("open")
                .arg("https://tracr.jorisconrad.com")
                .spawn();
        }
        other => {
            show_main(app);
            let _ = app.emit("menu", other);
        }
    }
}

fn main() {
    let env_dir = std::env::var_os("TRACR_DATA_DIR").map(PathBuf::from);
    let ctx = Ctx {
        from_env: env_dir.is_some(),
        data_dir: env_dir.or_else(default_data_dir),
        runtime: Mutex::new(None),
        lifecycle: Mutex::new(()),
        // The first start follows at once, on a thread of its own (`setup`).
        starting: AtomicBool::new(true),
        runtime_error: Mutex::new(None),
    };
    let app = tauri::Builder::default()
        .manage(ctx)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(
            // Used from here only: the window has no permission for it.
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state == ShortcutState::Pressed {
                        jump_to_waiting(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            status,
            approve_roots,
            choose_root,
            approve_config_root,
            remove_root,
            set_timezone,
            projects,
            project_op,
            bindings,
            binding_op,
            search_sessions,
            days,
            day_agents,
            sessions,
            fleet_state,
            show_terminal,
            environment,
            project_setup,
            session_titles,
            library,
            document,
            open_document,
            secret_scan,
            get_cost_alerts,
            set_cost_alerts,
            get_notice_prefs,
            set_notice_prefs,
            mcp_state,
            mcp_set,
            analytics,
            hooks_state,
            hooks_set,
            safeguards,
            safeguard_set,
            agent_models,
            agent_model_set,
            autostart_state,
            autostart_set,
            get_quota_prefs,
            set_quota_prefs,
            project_overview,
            target_overview,
            limits,
            limits_tap,
            session_trace,
            session_files,
            session_files_on_disk,
            open_changed_file,
            session_chat,
            session_outcomes,
            session_breakdown,
            range_breakdown,
            range_permissions,
            range_tools,
            range_hooks,
            session_hook_runs,
            session_context,
            session_about,
            open_pull_request,
            refresh,
            export_csv,
            save_card,
            export_everything,
            correct,
            correct_batch,
            targets,
            manual,
            review,
            dismiss,
            set_menu_language,
            popover_go,
            popover_fit
        ])
        .on_menu_event(|app, event| on_app_menu(app, event.id().as_ref()))
        .setup(|app| {
            if let Ok(dir) = app.state::<Ctx>().dir() {
                set_appearance(app.handle(), quota::load_prefs(&dir).appearance);
            }
            // Not here on the main thread: a migration would hold up the window.
            let starter = app.handle().clone();
            std::thread::spawn(move || {
                starter.state::<Ctx>().ensure_runtime();
                refresh_tray(&starter);
            });
            // Opened at login: keep collecting, but leave the window closed.
            if std::env::args().any(|a| a == "--background")
                && let Some(w) = app.get_webview_window("main")
            {
                let _ = w.hide();
            }
            app.set_menu(app_menu(app.handle(), false)?)?;
            let open = MenuItem::with_id(app, "open", "Open tracr", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit tracr", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            // macOS lets a window onto another app's full-screen Space only
            // if it was created while the app was an accessory app (verified
            // 2026-11-05, macOS 27): created as a regular app, the popover
            // stayed on the desktop Space and a click on the icon showed
            // nothing over a full-screen app. The Dock icon is back at once.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            build_popover(app)?;
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Regular);
            // Left click: the popover. Right click: the plain native menu.
            let mut tray = TrayIconBuilder::with_id("tracr")
                .tooltip("tracr")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => show_main(app),
                    "timer" => toggle_timer(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        rect,
                        ..
                    } = event
                    {
                        toggle_popover(tray.app_handle(), Some(rect));
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            if let Ok(dir) = app.state::<Ctx>().dir()
                && quota::load_prefs(&dir).plain_icon
            {
                set_tray_icon(app.handle(), true);
            }
            refresh_tray(app.handle());
            // Development aid: open the popover at once, without clicking the icon.
            if std::env::var_os("TRACR_SHOW_POPOVER").is_some() {
                show_popover(app.handle(), None);
            }
            // macOS asks once whether tracr may notify (only when alerts are on).
            let prefs = app.state::<Ctx>().dir().map(|d| quota::load_prefs(&d));
            let keys = app.state::<Ctx>().dir();
            let keys = keys.is_ok_and(|d| tracr_app::notices::load(&d).keys);
            notice::init(
                app.handle(),
                keys || prefs
                    .as_ref()
                    .is_ok_and(|p| p.notify || p.notify_waiting || p.notify_finished),
            );
            if let Ok(p) = &prefs
                && let Err(e) = set_shortcut(app.handle(), p.jump_shortcut)
            {
                eprintln!("the shortcut is not available: {e}");
            }
            // Quota in the menu bar and alerts when a window gets worse: every 30 s.
            let quota_handle = app.handle().clone();
            std::thread::spawn(move || {
                let mut watcher = quota::Watcher::default();
                let mut costs = tracr_app::costwatch::CostWatcher::default();
                let mut keys = tracr_app::secrets::Watch::default();
                loop {
                    quota_tick(&quota_handle, Some(&mut watcher));
                    cost_tick(&quota_handle, &mut costs);
                    key_tick(&quota_handle, &mut keys);
                    std::thread::sleep(std::time::Duration::from_secs(30));
                }
            });
            // Claude Code hook events (needs you, your turn): look every few seconds.
            let hook_handle = app.handle().clone();
            std::thread::spawn(move || {
                let mut last_hook = 0_i64;
                loop {
                    hook_tick(&hook_handle, &mut last_hook);
                    std::thread::sleep(std::time::Duration::from_secs(3));
                }
            });
            // Keep the elapsed time in the menu bar current.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(30));
                    refresh_tray(&handle);
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| match (window.label(), event) {
            // The popover closes as soon as you click elsewhere.
            ("tray", WindowEvent::Focused(false)) => hide_popover(window.app_handle()),
            // Closing the window keeps collecting (AD-03); Quit stops.
            (_, WindowEvent::CloseRequested { api, .. }) => {
                api.prevent_close();
                let _ = window.hide();
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("build tracr desktop");
    app.run(|app, event| match event {
        RunEvent::Exit => app.state::<Ctx>().stop_runtime("quit"),
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => show_main(app),
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::is_approved;

    #[test]
    fn a_symlinked_proposal_counts_as_approved_when_its_target_is() {
        let base = std::env::temp_dir().join(format!("tracr-approved-{}", std::process::id()));
        let (real, link) = (base.join("real"), base.join("link"));
        std::fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let stored = std::fs::canonicalize(&real).unwrap().display().to_string();

        assert!(is_approved(&link, std::slice::from_ref(&stored)), "symlink");
        assert!(
            is_approved(&real, std::slice::from_ref(&stored)),
            "real path"
        );
        assert!(!is_approved(&link, &[]), "nothing approved");
        assert!(!is_approved(
            &base.join("other"),
            std::slice::from_ref(&stored)
        ));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
