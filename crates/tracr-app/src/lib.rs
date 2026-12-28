//! Application use cases (architecture §1.1). Hosts (CLI, desktop) talk
//! only to this crate. It owns the single-writer lock, wires the concrete
//! adapters into ingestion and derivation, and exposes the use cases:
//! approving roots, importing, rebuilding the derived store, and reading
//! statistics and day views.

pub mod about;
pub mod analytics;
pub mod autostart;
pub mod bindings;
pub mod breakdown;
pub mod chat;
pub mod context;
pub mod correct;
pub mod costwatch;
pub mod day;
pub mod derive;
pub mod derive_human;
pub mod environment;
pub mod export;
pub mod files;
pub mod fleet;
pub mod hardening;
pub mod health;
pub mod hookruns;
pub mod hooks;
pub mod jobs;
pub mod latest;
pub mod library;
pub mod limits;
pub mod manual;
pub mod mcp;
pub mod notices;
pub mod outcomes;
pub mod permissions;
pub mod pricing;
pub mod projects;
pub mod quota;
pub mod report;
pub mod review;
pub mod routing;
pub mod runtime;
pub mod search;
pub mod secrets;
pub mod setup;
pub mod targets;
pub mod terminal;
pub mod tools;
pub mod trace;
mod transcripts;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, anyhow, bail};
use rusqlite::Connection;
use serde::Serialize;
use tracr_core::evidence::{Channel, IngestTrigger};
use tracr_core::ids::MachineId;
use tracr_ingest::source::{RunContext, new_uuid_v7};
use tracr_ingest::{
    DiscoveryReport, GapInfo, IngestEnv, ReconcileOptions, Registry, discover, reconcile,
    record_failed_run,
};
use tracr_platform::{Clock, FileIdentity, file_identity};
use tracr_provider_claude::ClaudeAdapter;
use tracr_provider_codex::CodexAdapter;
use tracr_store::connection::{LEDGER_FILE, open_ledger, open_ledger_read_only};
use tracr_store::ledger::{self, NewUserAction, SourceSummary, UsageRecordStats};
use tracr_store::migrate::{self, migrate_ledger};

pub use tracr_core::time::UtcMillis;
pub use tracr_platform::SystemClock;

pub const LOCK_FILE: &str = "tracr.lock";
/// How often a held `tracr.lock` is retried, 50 ms apart (see `App::open_writer`).
const LOCK_RETRIES: u32 = 20;

/// The platform's default data directory (§3.1), if it has one.
pub fn default_data_dir() -> Option<PathBuf> {
    tracr_platform::app_paths().data_dir()
}
pub const PROVIDER_ROOTS_KEY: &str = "approved_provider_roots";
pub const TIMEZONE_KEY: &str = "timezone";

/// Proposed provider roots that exist on this machine (PS-02: proposals only;
/// nothing is read until the user approves one).
pub fn proposed_provider_roots() -> Vec<PathBuf> {
    tracr_platform::app_paths()
        .proposed_provider_roots()
        .into_iter()
        .filter(|p| p.is_dir())
        .collect()
}
pub const REPOSITORY_ROOTS_KEY: &str = "approved_repository_roots";
/// Folders tracr may read as Claude Code's own home (`~/.claude`): the session registry and, later, its configuration.
pub const CONFIG_ROOTS_KEY: &str = "approved_config_roots";
const CLIENT: &str = "tracr-cli";

/// The adapters tracr ships (T-0004: Claude Code transcripts).
pub fn registry() -> Registry {
    Registry::new(vec![
        Arc::new(ClaudeAdapter::new()),
        Arc::new(CodexAdapter::new()),
    ])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootKind {
    Provider,
    Repository,
    /// Claude Code's home folder (`~/.claude`).
    Config,
}

impl RootKind {
    fn key(self) -> &'static str {
        match self {
            Self::Provider => PROVIDER_ROOTS_KEY,
            Self::Repository => REPOSITORY_ROOTS_KEY,
            Self::Config => CONFIG_ROOTS_KEY,
        }
    }
}

fn read_roots(conn: &Connection, kind: RootKind) -> Result<Vec<String>> {
    Ok(match ledger::current_setting(conn, kind.key())? {
        Some(serde_json::Value::Array(items)) => items
            .into_iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        Some(other) => bail!("setting {} is not a list: {other}", kind.key()),
        None => Vec::new(),
    })
}

/// A writer: holds `tracr.lock` for its whole lifetime (AD-03 single writer).
pub struct App {
    data_dir: PathBuf,
    conn: Connection,
    machine: MachineId,
    clock: Box<dyn Clock>,
    fid: Box<dyn FileIdentity>,
    registry: Registry,
    client: &'static str,
    /// Set to end a running import or rebuild early; see `cancel_with`.
    cancel: Arc<AtomicBool>,
    _lock: File,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RootsChange {
    Added(Vec<String>),
    AlreadyApproved(Vec<String>),
    /// The root is no longer approved. Nothing already imported is deleted.
    Removed(Vec<String>),
    NotApproved(Vec<String>),
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ImportReport {
    pub run_id: String,
    pub roots: Vec<String>,
    pub missing_roots: Vec<String>,
    pub files_seen: u64,
    pub files_claimed: u64,
    pub files_unclaimed: u64,
    pub new_sources: u64,
    pub unreadable_dirs: u64,
    pub sources_reconciled: u64,
    pub inserted: u64,
    pub duplicates: u64,
    pub quarantined: u64,
    pub key_conflicts: u64,
    pub incomplete_trailing: u64,
    pub ended: u64,
    /// Sources whose file was not found while discovery was incomplete.
    pub missing: u64,
    pub full_rereads: u64,
    pub inserted_by_kind: BTreeMap<String, u64>,
    pub ignored_by_type: BTreeMap<String, u64>,
    pub unvalidated_versions: BTreeSet<String>,
    pub gaps: Vec<GapSummary>,
    pub errors: Vec<String>,
    pub provider_observations_before: u64,
    pub provider_observations_after: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct GapSummary {
    pub source_id: String,
    pub start: String,
    pub end: String,
    pub reason: String,
}

impl App {
    /// Opens `data_dir` for writing: takes the lock, creates and migrates the ledger.
    pub fn open_writer(data_dir: &Path, clock: Box<dyn Clock>) -> Result<Self> {
        fs::create_dir_all(data_dir).with_context(|| format!("create {}", data_dir.display()))?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(data_dir.join(LOCK_FILE))?;
        // A lock that was just released can look held for a moment: the flock
        // belongs to the open file description, and a process forked by another
        // thread keeps a copy of the descriptor until its exec closes it (GH #9).
        // So a held lock is retried for up to one second before giving up.
        let mut tries = 0;
        loop {
            match lock.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) if tries < LOCK_RETRIES => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(TryLockError::WouldBlock) => {
                    bail!(
                        "another tracr process holds {}",
                        data_dir.join(LOCK_FILE).display()
                    )
                }
                Err(TryLockError::Error(e)) => return Err(e.into()),
            }
        }
        let mut conn = open_ledger(&data_dir.join(LEDGER_FILE))?;
        let stamp = clock.now().to_rfc3339().replace(':', "-");
        migrate_ledger(&mut conn, &data_dir.join("backups"), &stamp)?;
        pricing::bundled().record(&conn, clock.now())?;
        let fid = file_identity();
        let machine = {
            let env = IngestEnv {
                clock: &*clock,
                file_identity: &*fid,
            };
            ledger::ensure_machine(&conn, &new_uuid_v7(&env), None, clock.now())?
        };
        Ok(Self {
            data_dir: data_dir.to_path_buf(),
            conn,
            machine,
            clock,
            fid,
            registry: registry(),
            client: CLIENT,
            cancel: Arc::default(),
            _lock: lock,
        })
    }

    /// Lets another thread end a running import or full rebuild early by
    /// setting `flag`. The import stops between two files, and the next one
    /// goes on from there; a rebuild that is stopped installs nothing.
    pub fn cancel_with(mut self, flag: Arc<AtomicBool>) -> Self {
        self.cancel = flag;
        self
    }

    /// Names the host in user actions and runs (`tracr-cli`, `tracr-desktop`).
    pub fn with_client(mut self, client: &'static str) -> Self {
        self.client = client;
        self
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn machine(&self) -> &MachineId {
        &self.machine
    }

    /// Records an approved provider or repository root in `setting_rev` (PS-02).
    pub fn add_root(&mut self, kind: RootKind, path: &Path) -> Result<RootsChange> {
        let canonical =
            fs::canonicalize(path).with_context(|| format!("resolve {}", path.display()))?;
        if !canonical.is_dir() {
            bail!("{} is not a directory", canonical.display());
        }
        let text = canonical
            .to_str()
            .ok_or_else(|| anyhow!("path is not valid UTF-8"))?
            .to_owned();
        let mut roots = read_roots(&self.conn, kind)?;
        if roots.contains(&text) {
            return Ok(RootsChange::AlreadyApproved(roots));
        }
        roots.push(text);
        roots.sort();
        self.write_roots(kind, "add", &roots)?;
        Ok(RootsChange::Added(roots))
    }

    /// Stops reading a root (PS-02: approval is the user's and so is its
    /// withdrawal). The ledger is append-only, so what was imported stays;
    /// only future discovery changes. The path may be gone from disk.
    pub fn remove_root(&mut self, kind: RootKind, path: &Path) -> Result<RootsChange> {
        let mut roots = read_roots(&self.conn, kind)?;
        let given = path.to_str().map(str::to_owned);
        let resolved = fs::canonicalize(path)
            .ok()
            .and_then(|c| c.to_str().map(str::to_owned));
        let Some(at) = roots
            .iter()
            .position(|r| Some(r) == given.as_ref() || Some(r) == resolved.as_ref())
        else {
            return Ok(RootsChange::NotApproved(roots));
        };
        roots.remove(at);
        self.write_roots(kind, "remove", &roots)?;
        Ok(RootsChange::Removed(roots))
    }

    /// Chooses the reporting time zone (AD-14: one fixed home zone), or `None`
    /// to follow the system zone. The derived store must be rebuilt afterwards,
    /// because day boundaries move. Refused once a day has been reviewed: a
    /// reviewed revision records the zone it was cut in.
    pub fn set_timezone(&mut self, name: Option<&str>) -> Result<()> {
        if let Some(n) = name {
            jiff::tz::TimeZone::get(n).with_context(|| format!("unknown time zone {n:?}"))?;
        }
        let current = ledger::current_setting(&self.conn, TIMEZONE_KEY)?;
        if current.as_ref().and_then(|v| v.as_str()) == name {
            return Ok(());
        }
        let reviewed = ledger::reviewed_day_count(&self.conn)?;
        if reviewed > 0 {
            bail!(
                "{}; it can only be changed while no day is reviewed",
                if reviewed == 1 {
                    "1 reviewed day keeps its time zone".to_owned()
                } else {
                    format!("{reviewed} reviewed days keep their time zone")
                }
            );
        }
        let env = IngestEnv {
            clock: &*self.clock,
            file_identity: &*self.fid,
        };
        let tx = self.conn.transaction()?;
        let seq = ledger::append_user_action(
            &tx,
            &NewUserAction {
                id: &new_uuid_v7(&env),
                kind: "setting.timezone.set",
                actor: "user",
                at: self.clock.now(),
                reason: None,
                client: self.client,
            },
        )?;
        ledger::append_setting(&tx, TIMEZONE_KEY, &serde_json::json!(name), seq)?;
        tx.commit()?;
        Ok(())
    }

    fn write_roots(&mut self, kind: RootKind, action: &str, roots: &[String]) -> Result<()> {
        self.write_settings(
            &format!("setting.{}.{action}", kind.key()),
            &[(kind.key(), serde_json::json!(roots))],
        )
    }

    /// Appends one user action and the settings it changes, in one transaction.
    fn write_settings(
        &mut self,
        action_kind: &str,
        entries: &[(&str, serde_json::Value)],
    ) -> Result<()> {
        let env = IngestEnv {
            clock: &*self.clock,
            file_identity: &*self.fid,
        };
        let tx = self.conn.transaction()?;
        let seq = ledger::append_user_action(
            &tx,
            &NewUserAction {
                id: &new_uuid_v7(&env),
                kind: action_kind,
                actor: "user",
                at: self.clock.now(),
                reason: None,
                client: self.client,
            },
        )?;
        for (key, value) in entries {
            ledger::append_setting(&tx, key, value, seq)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Creates, renames, deletes projects and maps repositories to them (S3.1).
    /// Returns the project id the operation concerns. A view only: no minutes
    /// move, so nothing needs rebuilding.
    pub fn project_op(&mut self, op: &projects::ProjectOp) -> Result<String> {
        let mut config = projects::read_config(&self.conn)?;
        let id = {
            let env = IngestEnv {
                clock: &*self.clock,
                file_identity: &*self.fid,
            };
            projects::apply(&mut config, op, || format!("prj_{}", new_uuid_v7(&env)))?
        };
        self.write_settings(
            &format!("setting.projects.{}", op.action()),
            &[
                (projects::PROJECTS_KEY, serde_json::json!(config.projects)),
                (
                    projects::REPOSITORY_PROJECTS_KEY,
                    serde_json::json!(config.repository_projects),
                ),
            ],
        )?;
        Ok(id)
    }

    /// Binds a session or repository to a target, ends a binding, rejects a
    /// suggestion or takes a rejection back (S3.2). Bindings change attribution, so the caller
    /// updates the derived store afterwards (`Collector::binding_op` does).
    pub fn binding_op(&mut self, op: &bindings::BindingOp) -> Result<String> {
        let mut config = bindings::read_config(&self.conn)?;
        let id = {
            let env = IngestEnv {
                clock: &*self.clock,
                file_identity: &*self.fid,
            };
            bindings::apply(&mut config, op, self.clock.now().0, || {
                format!("bnd_{}", new_uuid_v7(&env))
            })?
        };
        self.write_settings(
            &format!("setting.bindings.{}", op.action()),
            &[
                (bindings::BINDINGS_KEY, serde_json::json!(config.bindings)),
                (bindings::REJECTED_KEY, serde_json::json!(config.rejected)),
            ],
        )?;
        Ok(id)
    }

    /// Backfill (§4.5): discovery over approved provider roots, then one
    /// reconcile per source, oldest first. Idempotent.
    pub fn import(&mut self, progress: &mut dyn FnMut(u64, u64)) -> Result<ImportReport> {
        if read_roots(&self.conn, RootKind::Provider)?.is_empty() {
            bail!("no approved provider roots; run `tracr roots add --provider <path>` first");
        }
        let env = IngestEnv {
            clock: &*self.clock,
            file_identity: &*self.fid,
        };
        let mut run = RunContext::begin_import(&mut self.conn, &env, &self.machine, self.client)?;
        self.reconcile_all(&mut run, IngestTrigger::Backfill, progress)
    }

    /// Discovery over the approved provider roots, then one reconcile per
    /// source (oldest first) with `trigger`, recorded under `run`.
    pub fn reconcile_all(
        &mut self,
        run: &mut RunContext,
        trigger: IngestTrigger,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<ImportReport> {
        let roots: Vec<PathBuf> = read_roots(&self.conn, RootKind::Provider)?
            .into_iter()
            .map(PathBuf::from)
            .collect();
        if roots.is_empty() {
            bail!("no approved provider roots; run `tracr roots add --provider <path>` first");
        }
        let env = IngestEnv {
            clock: &*self.clock,
            file_identity: &*self.fid,
        };
        let mut report = ImportReport {
            provider_observations_before: ledger::count_observations(
                &self.conn,
                Some(Channel::Collector),
            )?,
            run_id: run.run_id.clone(),
            ..ImportReport::default()
        };
        let d: DiscoveryReport = discover(
            &mut self.conn,
            &env,
            &self.registry,
            run,
            &self.machine,
            &roots,
            trigger,
        )?;
        report.roots = d
            .roots
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        report.missing_roots = d
            .missing_roots
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        (
            report.files_seen,
            report.files_claimed,
            report.files_unclaimed,
            report.new_sources,
            report.unreadable_dirs,
        ) = (
            d.files_seen,
            d.files_claimed,
            d.files_unclaimed,
            d.new_sources,
            d.unreadable_dirs,
        );

        // A file discovery did not find ends its source (§4.3) only if this
        // discovery walked every approved root completely. A missing root
        // (e.g. an unmounted volume) or an unreadable directory leaves such
        // sources `missing`; ending them would be permanent.
        let discovery_confirmed = d.missing_roots.is_empty() && d.unreadable_dirs == 0;

        // Oldest first (§4.6): by the earliest known creation time of the source's files.
        let mut sources: Vec<(Option<i64>, tracr_store::ledger::SourceRow)> = Vec::new();
        for s in ledger::sources(&self.conn, None)? {
            if self.registry.for_kind(&s.kind).is_none() {
                continue;
            }
            let birth = ledger::locators(&self.conn, &s.id)?
                .iter()
                .filter_map(|l| l.birth_time.or(l.first_seen).map(|t| t.0))
                .min();
            sources.push((birth, s));
        }
        sources.sort_by(|a, b| (a.0, &a.1.stream_key).cmp(&(b.0, &b.1.stream_key)));
        let total = sources.len() as u64;
        for (i, (_, source)) in sources.iter().enumerate() {
            if self.cancel.load(Ordering::Relaxed) {
                break;
            }
            progress(i as u64 + 1, total);
            match reconcile(
                &mut self.conn,
                &env,
                &self.registry,
                run,
                source,
                trigger,
                &ReconcileOptions {
                    discovery_confirmed,
                    ..ReconcileOptions::default()
                },
            ) {
                Ok(r) => {
                    report.sources_reconciled += 1;
                    report.inserted += r.inserted;
                    report.duplicates += r.duplicates;
                    report.quarantined += r.quarantined;
                    report.key_conflicts += r.key_conflicts;
                    report.incomplete_trailing += u64::from(r.incomplete_trailing);
                    report.ended += u64::from(r.ended);
                    report.missing += u64::from(r.mode == tracr_ingest::ReadMode::Missing);
                    report.full_rereads += u64::from(r.mode == tracr_ingest::ReadMode::FullReread);
                    for (k, n) in r.inserted_by_kind {
                        *report.inserted_by_kind.entry(k).or_default() += n;
                    }
                    for (k, n) in r.ignored_by_type {
                        *report.ignored_by_type.entry(k).or_default() += n;
                    }
                    report.unvalidated_versions.extend(r.unvalidated_versions);
                    if let Some(GapInfo { start, end, reason }) = r.gap {
                        report.gaps.push(GapSummary {
                            source_id: source.id.to_string(),
                            start: start.to_rfc3339(),
                            end: end.to_rfc3339(),
                            reason,
                        });
                    }
                }
                Err(e) => {
                    // One unreadable source never aborts the import; the failure is evidence too.
                    report.errors.push(format!("{}: {e}", source.id));
                    record_failed_run(&mut self.conn, &env, run, source, trigger, &e)?;
                }
            }
        }
        report.provider_observations_after =
            ledger::count_observations(&self.conn, Some(Channel::Collector))?;
        Ok(report)
    }
}

impl App {
    /// Rebuilds `derived.sqlite` from the ledger (§3.1). Only the lock holder rebuilds.
    pub fn rebuild(&mut self) -> Result<derive::RebuildReport> {
        derive::rebuild(&self.conn, &self.data_dir, self.clock.now(), &self.cancel)
    }

    /// Brings `derived.sqlite` up to date: an in-place update of the dirty
    /// units, or a full rebuild if the store is missing or outdated.
    pub fn update_derived(&mut self) -> Result<derive::RebuildReport> {
        match derive::update(&self.conn, &self.data_dir, self.clock.now())? {
            Some(report) => Ok(report),
            None => self.rebuild(),
        }
    }
}

// ---------------------------------------------------------------------------
// Readers (no lock; never create or migrate)
// ---------------------------------------------------------------------------

pub struct Reader {
    conn: Connection,
    data_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct Stats {
    pub machine: Option<String>,
    pub schema_version: i64,
    pub approved_provider_roots: Vec<String>,
    pub approved_repository_roots: Vec<String>,
    pub sources_by_kind: Vec<(String, i64)>,
    pub ended_sources: u64,
    pub observations_by_channel: Vec<(String, i64)>,
    pub transcript_kinds: Vec<(String, i64)>,
    pub parse_status: Vec<(String, i64)>,
    pub quarantined: Vec<(String, i64)>,
    pub producer_versions: Vec<(String, i64)>,
    pub ignored_lines: Vec<(String, i64)>,
    pub collector_records: Vec<(String, i64)>,
    pub coverage_gaps: Vec<GapSummary>,
    pub usage_records: UsageRecordStatsDto,
}

/// Project setup facts and plans (TRACR-23).
#[derive(Debug, Clone, Serialize)]
pub struct SetupView {
    pub projects: Vec<setup::ProjectSetup>,
    pub plans: Vec<setup::PlanFact>,
}

/// Counts of usage-bearing records, not token totals (election is S1.3).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct UsageRecordStatsDto {
    pub usage_bearing_observations: u64,
    pub distinct_identities: u64,
    pub without_identity: u64,
}

impl From<UsageRecordStats> for UsageRecordStatsDto {
    fn from(u: UsageRecordStats) -> Self {
        Self {
            usage_bearing_observations: u.usage_bearing_observations,
            distinct_identities: u.distinct_identities,
            without_identity: u.without_identity,
        }
    }
}

impl Reader {
    pub fn open(data_dir: &Path) -> Result<Self> {
        let conn = open_ledger_read_only(&data_dir.join(LEDGER_FILE))?;
        if migrate::user_version(&conn)? < 1 {
            bail!(
                "ledger at {} is not initialized; run `tracr import`",
                data_dir.display()
            );
        }
        Ok(Self {
            conn,
            data_dir: data_dir.to_path_buf(),
        })
    }

    /// The reporting timezone (AD-14): the `timezone` setting, else the system zone.
    pub fn reporting_zone(&self) -> Result<day::ReportingZone> {
        let setting = ledger::current_setting(&self.conn, TIMEZONE_KEY)?;
        day::ReportingZone::resolve(setting.as_ref().and_then(|v| v.as_str()))
    }

    fn derived(&self) -> Result<Connection> {
        tracr_store::derived::open_read_only(&self.data_dir)?
            .ok_or_else(|| anyhow!("no derived store yet"))
    }

    /// `tracr-export_<local date>_<HHMM>` for an everything export.
    pub fn export_folder_name(&self) -> Result<String> {
        let zone = self.reporting_zone()?;
        let now = jiff::Timestamp::now().to_zoned_datetime(zone.tz);
        Ok(format!("tracr-export_{}", now.strftime("%Y-%m-%d_%H%M")))
    }

    /// Writes every derived table as CSV into `dir` (export everything).
    pub fn export_everything(&self, dir: &Path) -> Result<Vec<(String, usize)>> {
        export::export_everything(&self.derived()?, &self.reporting_zone()?, dir)
    }

    /// Days with derived agent activity, newest first.
    pub fn days(&self) -> Result<day::DayList> {
        day::days(&self.derived()?, &self.reporting_zone()?)
    }

    /// Agent activity of one reporting day (`YYYY-MM-DD`), every session individually.
    /// Quarantined and key-conflict records observed within the day.
    fn ledger_counts(&self, d: &day::DayAgents) -> Result<report::LedgerCounts> {
        let n = |kind: &str| -> Result<i64> {
            Ok(self.conn.query_row(
                "SELECT COUNT(*) FROM observation o JOIN observation_facts f ON f.observation_id = o.id
                 WHERE f.kind = ?1 AND o.observed_at >= ?2 AND o.observed_at < ?3",
                rusqlite::params![kind, d.start, d.end],
                |r| r.get(0),
            )?)
        };
        Ok(report::LedgerCounts {
            quarantined: n("quarantined")?,
            key_conflicts: n("key_content_conflict")?,
        })
    }

    /// Sessions active between two reporting days (inclusive), newest first.
    /// Start of `from` and end of `to` (both `YYYY-MM-DD`) in the reporting zone.
    fn range_bounds(&self, from: &str, to: &str) -> Result<(i64, i64)> {
        let zone = self.reporting_zone()?;
        let parse = |d: &str| -> Result<jiff::civil::Date> {
            d.parse()
                .map_err(|e| anyhow!("day must be YYYY-MM-DD: {e}"))
        };
        Ok((zone.bounds(parse(from)?)?.0, zone.bounds(parse(to)?)?.1))
    }

    /// Bindings valid during `[start, end)` and suggestions not yet decided (S3.2).
    fn attach_bindings(
        &self,
        sessions: &mut [day::SessionDay],
        (start, end): (i64, i64),
    ) -> Result<()> {
        let config = bindings::read_config(&self.conn)?;
        for s in sessions {
            let mut subjects = vec![bindings::Subject::Session(s.native_session_id.clone())];
            subjects.extend(s.repository.clone().map(bindings::Subject::Repository));
            let bound: std::collections::BTreeSet<String> = config
                .bindings
                .iter()
                .filter(|b| subjects.contains(&b.subject) && b.overlaps(start, end))
                .map(|b| b.target.clone())
                .collect();
            s.suggestions = bindings::suggestions(
                &config,
                &s.native_session_id,
                s.git_branch.as_deref(),
                &bound,
            );
            s.bound_to = bound.into_iter().collect();
        }
        Ok(())
    }

    /// Sessions of a period filtered by metadata (TRACR-21), with the values
    /// found in the period for dropdowns. Never searches content.
    pub fn search_sessions(&self, q: &search::SessionQuery) -> Result<search::SessionSearch> {
        let list = self.sessions(&q.from, &q.to)?;
        let bounds = self.range_bounds(&q.from, &q.to)?;
        search::search(
            &self.derived()?,
            q,
            list,
            bounds,
            &projects::read_config(&self.conn)?,
        )
    }

    pub fn sessions(&self, from: &str, to: &str) -> Result<day::SessionList> {
        let mut list = day::sessions(&self.derived()?, &self.reporting_zone()?, from, to)?;
        let bounds = self.range_bounds(from, to)?;
        self.attach_bindings(&mut list.sessions, bounds)?;
        if !quota::load_prefs(&self.data_dir).show_automated {
            // Automated sessions (e.g. Codex's auto-review) are not work the user does: out of the list and its total.
            list.sessions.retain(|s| !s.automated);
            let mut cost = day::CostView::default();
            for s in &list.sessions {
                cost.absorb(&s.cost);
            }
            list.cost = cost;
        }
        Ok(list)
    }

    fn config_paths(&self) -> Result<Vec<PathBuf>> {
        Ok(self
            .config_roots()?
            .into_iter()
            .map(PathBuf::from)
            .collect())
    }

    /// The sessions that wait for you, in the order the shortcut visits them.
    pub fn waiting(&self, live: &[hooks::LiveSession]) -> Result<Vec<String>> {
        Ok(fleet::waiting(
            live,
            &fleet::registry(&self.config_paths()?),
        ))
    }

    /// The id of a session in tracr by Claude's own session id.
    pub fn session_id(&self, native_session_id: &str) -> Option<String> {
        self.derived()
            .ok()?
            .query_row(
                "SELECT id FROM agent_session WHERE native_session_id = ?1 LIMIT 1",
                [native_session_id],
                |r| r.get(0),
            )
            .ok()
    }

    /// Whether the notices of a session are muted. A session that is not imported yet is not.
    pub fn muted(&self, native_session_id: &str, prefs: &notices::NoticePrefs) -> Result<bool> {
        let Some(id) = self
            .session_id(native_session_id)
            .filter(|_| !prefs.muted.is_empty())
        else {
            return Ok(false);
        };
        let derived = self.derived()?;
        let cwd: Option<String> =
            derived.query_row("SELECT cwd FROM agent_session WHERE id = ?1", [&id], |r| {
                r.get(0)
            })?;
        let (repository, _) = tracr_store::derived::session_repository(&derived, &id)?;
        let keys = projects::keys_of(
            repository.as_deref(),
            cwd.as_deref(),
            &projects::read_config(&self.conn)?,
        );
        Ok(prefs.muted.iter().any(|m| keys.contains(&m.key)))
    }

    /// Brings the terminal tab of a running session to the front.
    pub fn show_terminal(&self, native_session_id: &str) -> Result<terminal::Jump> {
        fleet::show_terminal(&self.config_paths()?, native_session_id)
    }

    /// Running sessions (Claude Code's registry, from the approved home folder) with spend of the last hour and cache life.
    pub fn fleet(&self, now: i64) -> Result<fleet::Fleet> {
        let mut fleet = fleet::fleet(
            &self.derived()?,
            &self.config_paths()?,
            now,
            quota::load_prefs(&self.data_dir).show_automated,
        )?;
        let alerts = costwatch::load(&self.data_dir);
        fleet.session_budget = Some(alerts.session).filter(|limit| alerts.enabled && *limit > 0);
        let running = fleet.entries.iter().filter(|e| e.alive);
        let mut read = std::collections::HashSet::new();
        fleet.latest = running
            .filter_map(|e| {
                let path = self.main_transcript(&e.native_session_id)?;
                let mut latest = latest::read(&path, &e.native_session_id).ok()?;
                latest.jobs = jobs::running(&path, e.started_at).unwrap_or_default();
                read.insert(path);
                Some(latest)
            })
            .collect();
        jobs::keep_only(&read);
        Ok(fleet)
    }

    /// `None` for a session that is not imported yet or whose folder is not approved.
    fn main_transcript(&self, native_session_id: &str) -> Option<PathBuf> {
        let id = self.session_id(native_session_id)?;
        let roots = self.provider_paths().ok()?;
        let source =
            transcripts::of_session(&self.conn, &self.derived().ok()?, &roots, &id).ok()?;
        let main = source
            .transcripts
            .iter()
            .find(|t| t.stream.native_agent.is_none())?;
        Some(main.path.clone())
    }

    /// What has been spent right now (for the cost alerts).
    pub fn cost_measures(
        &self,
        now: i64,
        prefs: &costwatch::CostAlertPrefs,
    ) -> Result<costwatch::Measures> {
        costwatch::measure(
            &self.derived()?,
            &self.reporting_zone()?,
            now,
            prefs,
            quota::load_prefs(&self.data_dir).show_automated,
        )
    }

    /// The reporting day of an instant, `YYYY-MM-DD`.
    pub fn day_of(&self, ms: i64) -> Result<String> {
        Ok(self
            .reporting_zone()?
            .day_of(ms)
            .map(|d| d.to_string())
            .unwrap_or_default())
    }

    /// Cost per day and model, cache health and a what-if over a range of days (estimates).
    pub fn analytics(&self, from: &str, to: &str) -> Result<analytics::Analytics> {
        self.project_analytics(from, to, None)
    }

    /// The same for one project (its key on the projects page).
    pub fn project_analytics(
        &self,
        from: &str,
        to: &str,
        project: Option<&str>,
    ) -> Result<analytics::Analytics> {
        analytics::analytics(
            &self.derived()?,
            &self.reporting_zone()?,
            from,
            to,
            &analytics::Scope {
                show_automated: quota::load_prefs(&self.data_dir).show_automated,
                project,
                config: &projects::read_config(&self.conn)?,
            },
        )
    }

    /// One session laid out in time: actors, prompts, tool calls, request sizes.
    pub fn session_trace(&self, session_id: &str) -> Result<trace::SessionTrace> {
        trace::session_trace(&self.derived()?, &self.reporting_zone()?, session_id)
    }

    /// The files a session changed, with their diffs. Read on demand from the
    /// approved provider folders, never stored (T-0051).
    pub fn session_files(&self, session_id: &str) -> Result<files::SessionFiles> {
        files::session_files(
            &self.conn,
            &self.derived()?,
            &self.provider_paths()?,
            self.reporting_zone()?.name,
            session_id,
        )
    }

    /// Which of the session's files changed or went away afterwards (T-0058).
    pub fn session_files_on_disk(&self, session_id: &str) -> Result<files::OnDisk> {
        let roots: Vec<PathBuf> = self
            .repository_roots()?
            .into_iter()
            .map(PathBuf::from)
            .collect();
        Ok(files::on_disk(&self.session_files(session_id)?, &roots))
    }

    /// One page of a session's conversation. Read on demand from the approved
    /// provider folders, never stored (T-0052).
    pub fn session_chat(
        &self,
        session_id: &str,
        query: &chat::ChatQuery,
    ) -> Result<chat::ChatPage> {
        chat::session_chat(
            &self.conn,
            &self.derived()?,
            &self.provider_paths()?,
            self.reporting_zone()?.name,
            session_id,
            query,
        )
    }

    /// The tool calls of a session that failed or were stopped. Read on demand
    /// from the approved provider folders, never stored (T-0053).
    pub fn session_outcomes(&self, session_id: &str) -> Result<outcomes::SessionOutcomes> {
        outcomes::session_outcomes(
            &self.conn,
            &self.derived()?,
            &self.provider_paths()?,
            session_id,
        )
    }

    /// How full the model's context is, and with what. Read on demand from the
    /// approved provider folders, never stored (T-0054).
    pub fn session_context(&self, session_id: &str) -> Result<context::SessionContext> {
        context::session_context(
            &self.conn,
            &self.derived()?,
            &self.provider_paths()?,
            session_id,
        )
    }

    /// Title, worktree, pull requests and started subagents of a session. Read
    /// on demand from the approved provider folders, never stored (T-0057).
    pub fn session_about(&self, session_id: &str) -> Result<about::SessionAbout> {
        about::session_about(
            &self.conn,
            &self.derived()?,
            &self.provider_paths()?,
            session_id,
        )
    }

    /// What the sessions of a range of days are called, read on demand, never stored (T-0077).
    pub fn session_titles(&self, from: &str, to: &str) -> Result<Vec<about::SessionTitle>> {
        let list = self.sessions(from, to)?.sessions;
        let ids: Vec<String> = list.into_iter().map(|s| s.session_id).collect();
        about::titles(&self.conn, &self.derived()?, &self.provider_paths()?, &ids)
    }

    /// The cost of a session by effort, skill, MCP server and subagent type,
    /// read on demand, never stored (T-0068).
    pub fn session_breakdown(&self, session_id: &str) -> Result<breakdown::Breakdown> {
        breakdown::breakdown(
            &self.conn,
            &self.derived()?,
            &self.provider_paths()?,
            &[session_id.to_owned()],
            (i64::MIN, i64::MAX),
        )
    }

    /// The same for all sessions of a range of days (T-0071), or those of one
    /// project (its key on the projects page). Reads all their transcripts.
    pub fn range_breakdown(
        &self,
        from: &str,
        to: &str,
        project: Option<&str>,
    ) -> Result<breakdown::Breakdown> {
        let mut list = self.sessions(from, to)?.sessions;
        if let Some(key) = project {
            let config = projects::read_config(&self.conn)?;
            list.retain(|s| projects::entry_of_session(s, &config).key == key);
        }
        let ids: Vec<String> = list.into_iter().map(|s| s.session_id).collect();
        breakdown::breakdown(
            &self.conn,
            &self.derived()?,
            &self.provider_paths()?,
            &ids,
            self.range_bounds(from, to)?,
        )
    }

    /// Who allowed or stopped the calls of a range of days, by tool (T-0073).
    /// Reads the transcripts of all its sessions, never stored.
    pub fn range_permissions(&self, from: &str, to: &str) -> Result<permissions::RangePermissions> {
        let list = self.sessions(from, to)?.sessions;
        let ids: Vec<String> = list.into_iter().map(|s| s.session_id).collect();
        permissions::permissions(
            &self.conn,
            &self.derived()?,
            &self.provider_paths()?,
            &ids,
            self.range_bounds(from, to)?,
        )
    }

    /// Calls, how they ended and how long they took, by tool, for a range of
    /// days (T-0081). Reads the transcripts of all its sessions, never stored.
    pub fn range_tools(&self, from: &str, to: &str) -> Result<tools::RangeTools> {
        let list = self.sessions(from, to)?.sessions;
        let ids: Vec<String> = list.into_iter().map(|s| s.session_id).collect();
        let (mut day, last): (jiff::civil::Date, jiff::civil::Date) = (from.parse()?, to.parse()?);
        let mut days = Vec::new();
        while day <= last {
            let name = day.to_string();
            let bounds = self.range_bounds(&name, &name)?;
            days.push((name, bounds));
            day = day.tomorrow()?;
        }
        tools::tools(
            &self.conn,
            &self.derived()?,
            &self.provider_paths()?,
            &ids,
            &days,
        )
    }

    /// The hook runs of all sessions of a range of days (T-0083).
    pub fn range_hooks(&self, from: &str, to: &str) -> Result<hookruns::RangeHooks> {
        let list = self.sessions(from, to)?.sessions;
        let ids: Vec<String> = list.into_iter().map(|s| s.session_id).collect();
        hookruns::range_hooks(
            &self.conn,
            &self.derived()?,
            &self.provider_paths()?,
            &ids,
            self.range_bounds(from, to)?,
        )
    }

    /// The hook runs of a session: count, failures and duration, read on
    /// demand, never stored (T-0069).
    pub fn session_hook_runs(&self, session_id: &str) -> Result<hookruns::HookRuns> {
        hookruns::hook_runs(
            &self.conn,
            &self.derived()?,
            &self.provider_paths()?,
            session_id,
        )
    }

    /// Looks for keys and tokens in all transcripts below the approved provider
    /// folders. Only when the user asks for it, never stored (T-0070).
    pub fn secret_scan(&self) -> Result<secrets::SecretScan> {
        secrets::scan(&self.conn, &self.derived()?, &self.provider_paths()?)
    }

    /// Looks for keys in what the approved transcripts gained since the last look.
    pub fn new_secrets(&self, watch: &mut secrets::Watch, now: i64) -> Result<Vec<secrets::Alert>> {
        watch.look(&self.conn, &self.provider_paths()?, now)
    }

    fn provider_paths(&self) -> Result<Vec<PathBuf>> {
        Ok(self
            .provider_roots()?
            .into_iter()
            .map(PathBuf::from)
            .collect())
    }

    /// Limit figures the providers reported (percent of a window), newest known.
    pub fn limits(&self, settings: &Path) -> Result<limits::Limits> {
        let roots: Vec<PathBuf> = self
            .provider_roots()?
            .into_iter()
            .map(PathBuf::from)
            .collect();
        Ok(limits::read(&self.data_dir, &roots, settings))
    }

    /// Sessions of a range grouped by project (S3.1), with repositories, branches and cost.
    pub fn project_overview(&self, from: &str, to: &str) -> Result<projects::ProjectOverview> {
        let list = self.sessions(from, to)?;
        Ok(projects::overview(
            &list,
            &projects::read_config(&self.conn)?,
        ))
    }

    /// What agents did and cost per target in a range of days (T-0045).
    pub fn target_overview(&self, from: &str, to: &str) -> Result<targets::TargetOverview> {
        targets::overview(
            &self.derived()?,
            &self.sessions(from, to)?,
            self.range_bounds(from, to)?,
            &bindings::read_config(&self.conn)?,
            &projects::read_config(&self.conn)?,
        )
    }

    /// The folder name of a session by Claude's own session id (for hook notifications).
    pub fn session_label(&self, native_session_id: &str) -> Option<String> {
        self.derived()
            .ok()?
            .query_row(
                "SELECT label FROM agent_session WHERE native_session_id = ?1 AND label IS NOT NULL LIMIT 1",
                [native_session_id],
                |r| r.get(0),
            )
            .ok()
    }

    pub fn day_agents(&self, day: &str) -> Result<day::DayAgents> {
        let corrections = ledger::corrections(&self.conn)?;
        let manual = ledger::manual_entries(&self.conn)?;
        let mut v = day::day_agents(
            &self.derived()?,
            &self.reporting_zone()?,
            day,
            &corrections,
            &manual,
        )?;
        review::attach(&self.conn, &mut v)?;
        v.ledger_counts = self.ledger_counts(&v)?;
        // Grouped by project from the numbers the day shows: the reviewed
        // snapshot for a reviewed day, the live ones otherwise.
        let shown = v.review.as_ref().map_or(&v.human.counted_by_target, |r| {
            &r.snapshot.counted_by_target
        });
        let config = projects::read_config(&self.conn)?;
        v.counted_by_project = projects::project_totals(shown, &config);
        let bounds = self.range_bounds(day, day)?;
        self.attach_bindings(&mut v.sessions, bounds)?;
        // A time target on a project shows the project's current name.
        for atom in &mut v.human.atoms {
            if let Some(at) = &mut atom.attribution {
                for (i, t) in at.targets.clone().iter().enumerate() {
                    if let Some(id) = t.strip_prefix("project:") {
                        let name = config
                            .projects
                            .iter()
                            .find(|p| p.id == id)
                            .map_or_else(|| "Deleted project".to_owned(), |p| p.name.clone());
                        if let Some(l) = at.labels.get_mut(i) {
                            *l = name;
                        }
                    }
                }
            }
        }
        Ok(v)
    }

    /// The user's bindings and rejected suggestions (S3.2).
    pub fn binding_config(&self) -> Result<bindings::BindingConfig> {
        bindings::read_config(&self.conn)
    }

    /// Targets time can be assigned to (S2): repositories seen in sessions,
    /// the fixed categories, and "Other…" labels used before.
    pub fn targets(&self) -> Result<Vec<day::TargetOption>> {
        let mut out = Vec::new();
        for p in projects::read_config(&self.conn)?.projects {
            out.push(day::TargetOption {
                key: tracr_core::counting::TargetRef::Project(p.id).key(),
                label: p.name,
                group: "project".into(),
            });
        }
        if let Some(d) = tracr_store::derived::open_read_only(&self.data_dir)? {
            let mut stmt = d.prepare(
                "SELECT DISTINCT repository_key FROM agent_session WHERE repository_key IS NOT NULL ORDER BY 1",
            )?;
            let repos: Vec<String> = stmt
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for k in repos {
                let key = tracr_core::counting::TargetRef::Repository(k).key();
                out.push(day::TargetOption {
                    label: day::target_label(&key),
                    key,
                    group: "repository".into(),
                });
            }
        }
        for c in tracr_core::counting::CATEGORIES {
            let key = tracr_core::counting::TargetRef::Category((*c).to_owned()).key();
            out.push(day::TargetOption {
                label: day::target_label(&key),
                key,
                group: "category".into(),
            });
        }
        let mut others: Vec<String> = ledger::corrections(&self.conn)?
            .iter()
            .filter_map(correct::from_row)
            .filter_map(|c| match c.op {
                tracr_core::counting::CorrectionOp::SetTarget(
                    t @ tracr_core::counting::TargetRef::Other(_),
                ) => Some(t.key()),
                _ => None,
            })
            .collect();
        others.sort();
        others.dedup();
        for key in others {
            out.push(day::TargetOption {
                label: day::target_label(&key),
                key,
                group: "other".into(),
            });
        }
        Ok(out)
    }

    /// The running timer, if any (cheap enough to poll).
    pub fn running_timer(&self) -> Result<Option<day::ManualEntryInfo>> {
        Ok(ledger::manual_entries(&self.conn)?
            .iter()
            .find(|m| m.kind == "timer" && m.end_at.is_none() && !m.deleted)
            .map(day::ManualEntryInfo::from))
    }

    /// Approved provider roots (a single settings read; cheap enough to poll).
    pub fn provider_roots(&self) -> Result<Vec<String>> {
        read_roots(&self.conn, RootKind::Provider)
    }

    /// Days that carry a reviewed revision. They fix the reporting zone (AD-14).
    pub fn reviewed_day_count(&self) -> Result<i64> {
        Ok(ledger::reviewed_day_count(&self.conn)?)
    }

    /// The user's projects and repository mappings (S3.1).
    pub fn project_config(&self) -> Result<projects::ProjectConfig> {
        projects::read_config(&self.conn)
    }

    /// Repositories seen in agent sessions, for mapping them to projects.
    pub fn known_repositories(&self) -> Result<Vec<projects::KnownRepository>> {
        let Some(d) = tracr_store::derived::open_read_only(&self.data_dir)? else {
            return Ok(Vec::new());
        };
        let mut stmt = d.prepare(
            "SELECT DISTINCT repository_key FROM agent_session WHERE repository_key IS NOT NULL ORDER BY 1",
        )?;
        let keys: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(keys
            .into_iter()
            .map(|key| projects::KnownRepository {
                label: tracr_git::repository_label(&key),
                key,
            })
            .collect())
    }

    /// Approved repository roots, under which git is probed read-only.
    pub fn repository_roots(&self) -> Result<Vec<String>> {
        read_roots(&self.conn, RootKind::Repository)
    }

    /// Claude Code home folders the user approved (`~/.claude`).
    pub fn config_roots(&self) -> Result<Vec<String>> {
        read_roots(&self.conn, RootKind::Config)
    }

    /// How Claude Code is set up and what the check says about it, read on
    /// demand from the approved Claude folders (T-0016, T-0080).
    pub fn environment(&self) -> Result<environment::Environment> {
        let roots = self.config_paths()?;
        let mut more = self.session_findings()?;
        more.extend(health::security::safeguards(&self.data_dir, &roots));
        Ok(environment::read_with(&roots, &self.repositories()?, more))
    }

    /// The models subagents run on, as the settings and the user's agent files state them (T-0086).
    pub fn agent_models(&self, settings: &Path) -> Result<routing::Routing> {
        routing::state(&self.data_dir, &self.config_paths()?, settings)
    }

    /// Changes the default model for subagents, or removes it.
    pub fn set_default_agent_model(
        &self,
        settings: &Path,
        to: Option<&str>,
        now: i64,
    ) -> Result<()> {
        routing::set_default(&self.data_dir, settings, to, now)
    }

    /// Changes the model line of one of the user's own agents, or removes it.
    pub fn set_agent_model(&self, path: &str, to: Option<&str>, now: i64) -> Result<()> {
        routing::set_agent(&self.data_dir, &self.config_paths()?, path, to, now)
    }

    /// Sessions of the last 30 days worth a look; none before the first import.
    fn session_findings(&self) -> Result<Vec<health::Finding>> {
        let Some(derived) = tracr_store::derived::open_read_only(&self.data_dir)? else {
            return Ok(vec![]);
        };
        let limit = match costwatch::load(&self.data_dir).session {
            0 => health::sessions::DEFAULT_LIMIT,
            n => n,
        };
        let now = jiff::Timestamp::now().as_millisecond();
        health::sessions::findings(&derived, &self.reporting_zone()?, now, limit)
    }

    /// Every repository observed under an approved repository root.
    fn repositories(&self) -> Result<Vec<PathBuf>> {
        let roots = self.repository_roots()?;
        let mut toplevels: BTreeSet<PathBuf> = Default::default();
        for (_, _, json) in ledger::git_contexts(&self.conn)? {
            let Some(g) = serde_json::from_str::<tracr_core::evidence::Facts>(&json)
                .ok()
                .and_then(|f| f.git)
            else {
                continue;
            };
            if let Some(top) = g.toplevel.filter(|_| g.is_repo).map(PathBuf::from)
                && roots.iter().any(|r| top.starts_with(r))
                && top.is_dir()
            {
                toplevels.insert(top);
            }
        }
        Ok(toplevels.into_iter().collect())
    }

    /// Setup facts of every repository observed under an approved repository
    /// root, and the plans in the approved Claude folders (TRACR-23). Read
    /// on demand, never stored.
    pub fn project_setup(&self) -> Result<SetupView> {
        Ok(SetupView {
            projects: self
                .repositories()?
                .iter()
                .map(|t| setup::inspect(t))
                .collect(),
            plans: setup::plans(&self.config_paths()?),
        })
    }

    /// What Claude is given to read: titles and sizes, no text (T-0076).
    pub fn library(&self) -> Result<library::Library> {
        // A worktree Claude made repeats its repository.
        let repositories: Vec<PathBuf> = self
            .repositories()?
            .into_iter()
            .filter(|r| !r.to_string_lossy().contains("/.claude/worktrees/"))
            .collect();
        Ok(library::read(&self.config_paths()?, &repositories))
    }

    /// The text of one file the environment or the library lists.
    pub fn document(&self, path: &str) -> Result<library::DocumentText> {
        library::document(
            &environment::inventory(&self.config_paths()?),
            &self.library()?,
            path,
        )
    }

    /// `path`, if the environment or the library lists it.
    pub fn listed_document(&self, path: &str) -> Result<PathBuf> {
        library::listed(
            &environment::inventory(&self.config_paths()?),
            &self.library()?,
            path,
        )
    }

    pub fn sources(&self, kind: Option<&str>) -> Result<Vec<SourceSummary>> {
        Ok(ledger::source_summaries(&self.conn, kind)?)
    }

    pub fn stats(&self) -> Result<Stats> {
        let c = &self.conn;
        let ended: i64 = c.query_row(
            "SELECT COUNT(*) FROM source_cursor WHERE ended_at IS NOT NULL",
            [],
            |r| r.get(0),
        )?;
        Ok(Stats {
            machine: ledger::machine_id(c)?.map(|m| m.to_string()),
            schema_version: migrate::user_version(c)?,
            approved_provider_roots: read_roots(c, RootKind::Provider)?,
            approved_repository_roots: read_roots(c, RootKind::Repository)?,
            sources_by_kind: ledger::source_counts_by_kind(c)?,
            ended_sources: ended.max(0) as u64,
            observations_by_channel: ledger::observation_counts_by_channel(c)?,
            transcript_kinds: ledger::fact_counts(c, Channel::Transcript)?,
            parse_status: ledger::parse_status_counts(c)?,
            quarantined: ledger::quarantine_counts(c)?,
            producer_versions: ledger::producer_version_counts(c)?,
            ignored_lines: ledger::ignored_line_counts(c)?,
            collector_records: ledger::collector_record_counts(c)?,
            coverage_gaps: ledger::coverage_gaps(c)?
                .into_iter()
                .map(|g| GapSummary {
                    source_id: g.source_id,
                    start: g.start.to_rfc3339(),
                    end: g.end.to_rfc3339(),
                    reason: g.reason,
                })
                .collect(),
            usage_records: ledger::usage_record_stats(c)?.into(),
        })
    }
}
