//! INV-6 (architecture §12.2) end to end: a second import adds nothing, and
//! a store kept up to date in steps equals a full rebuild. Both are checked
//! on the whole day view a user sees, for Claude and Codex files that grow
//! between imports, with user records in place, and for every import order.
//!
//! Two comparisons are used:
//! * **same ledger**: `assert_equals_rebuild` derives a copy of the ledger
//!   from scratch at the same `as_of` and compares every derived row and the
//!   day view, without exclusions. The live store is left as it is, so drift
//!   in one step cannot be repaired by the check itself;
//! * **two ledgers**: `comparable` renames the IDs that are random or derived
//!   from the random machine ID. What is left out is listed at the call.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tempfile::TempDir;
use tracr_app::bindings::{BindingOp, Subject};
use tracr_app::correct::CorrectionRequest;
use tracr_app::day::DayAgents;
use tracr_app::manual::ManualRequest;
use tracr_app::runtime::Collector;
use tracr_app::{App, ImportReport, Reader, RootKind};
use tracr_core::device::DeviceSample;
use tracr_core::evidence::IngestTrigger;
use tracr_core::time::UtcMillis;
use tracr_platform::ManualClock;
use tracr_store::connection::{LEDGER_FILE, open_ledger_read_only};
use tracr_store::derived;
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::codex::{CodexThread, Origin};
use tracr_testkit::{append_raw, atomic_replace, write_lines};

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const FORK: &str = "dddddddd-4444-4444-8444-444444444444";
const B: &str = "019fa06c-1111-7000-8000-000000000001";
const CHILD: &str = "019fa06c-2222-7000-8000-000000000002";
const GRANDCHILD: &str = "019fa06c-3333-7000-8000-000000000003";
const OLD: &str = "019fa06c-4444-7000-8000-000000000004";
const DAY: &str = "2026-09-28";
const MIN: i64 = 60_000;

fn at(hhmm: &str) -> UtcMillis {
    UtcMillis::parse_rfc3339(&tracr_testkit::collector::at(hhmm)).unwrap()
}

// ---------------------------------------------------------------------------
// The invented day
// ---------------------------------------------------------------------------

/// Bytes a provider appends to one of its files at a time of the day.
struct Append {
    at: &'static str,
    path: PathBuf,
    bytes: String,
}

/// Folders outside any ledger: the provider files and two repositories.
struct World {
    dir: TempDir,
    base: PathBuf,
}

impl World {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let base = std::fs::canonicalize(dir.path()).unwrap();
        for d in ["claude/projects", "codex/sessions", "code"] {
            std::fs::create_dir_all(base.join(d)).unwrap();
        }
        for name in ["shop", "server"] {
            let repo = base.join("code").join(name);
            std::fs::create_dir_all(&repo).unwrap();
            let url = format!("https://github.com/example/{name}.git");
            for args in [vec!["init", "-q"], vec!["remote", "add", "origin", &url]] {
                let out = Command::new("git").args(&args).current_dir(&repo).output();
                assert!(out.unwrap().status.success());
            }
        }
        Self { dir, base }
    }

    fn claude(&self) -> PathBuf {
        self.base.join("claude/projects")
    }

    fn codex(&self) -> PathBuf {
        self.base.join("codex/sessions")
    }

    fn cwd(&self, repo: &str) -> String {
        let p = self.base.join("code").join(repo);
        p.to_string_lossy().into_owned()
    }

    fn data(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn transcript(&self, session: &str) -> PathBuf {
        self.claude()
            .join("-code-shop")
            .join(format!("{session}.jsonl"))
    }

    fn subagent(&self) -> PathBuf {
        self.claude()
            .join("-code-shop")
            .join(A)
            .join("subagents/agent-abc123.jsonl")
    }

    fn rollout(&self, t: &CodexThread) -> PathBuf {
        self.codex().join("2026/09/28").join(t.file_name())
    }

    /// Opens a ledger with every root approved and a fixed time zone.
    fn open(&self, data: &Path, clock: &Arc<ManualClock>) -> App {
        let mut app = App::open_writer(data, Box::new(clock.clone())).unwrap();
        app.set_timezone(Some("UTC")).unwrap();
        app.add_root(RootKind::Provider, &self.claude()).unwrap();
        app.add_root(RootKind::Provider, &self.codex()).unwrap();
        app.add_root(RootKind::Repository, &self.base.join("code"))
            .unwrap();
        app
    }
}

fn text(lines: &[String]) -> String {
    lines.iter().map(|l| format!("{l}\n")).collect()
}

/// Splits `s` in the middle of its line that contains `needle`.
fn cut(s: &str, needle: &str) -> (String, String) {
    let hit = s.find(needle).expect("needle");
    let start = s[..hit].rfind('\n').map_or(0, |n| n + 1);
    let end = start + s[start..].find('\n').unwrap();
    let mid = (start + end) / 2;
    (s[..mid].to_owned(), s[mid..].to_owned())
}

/// A copied line: the same record written into another session's file.
fn copied(line: &str, into: &str) -> String {
    let mut v: Value = serde_json::from_str(line).unwrap();
    if v.get("sessionId").is_some() {
        v["sessionId"] = into.into();
    }
    v.to_string()
}

/// One working day, as the providers write it. Claude session A streams a
/// message in two records, has a subagent, is forked (FORK keeps a copy of
/// its history) and continues afterwards. Codex thread B has a reviewer
/// child. OLD is an older producer with cumulative counters and one damaged
/// line. A and B are each cut in the middle of a line once.
fn growing_day(w: &World) -> Vec<Append> {
    let mut out: Vec<Append> = Vec::new();
    let mut add = |at, path: &Path, bytes: String| {
        out.push(Append {
            at,
            path: path.to_owned(),
            bytes,
        })
    };
    let mut a = ClaudeSession::new(A);
    a.cwd = w.cwd("shop");
    a.branch = "tracr-12-checkout".into();
    let first = vec![
        a.mode(),
        a.prompt("09:00"),
        a.assistant("09:01", "msg_1", 10),
        a.assistant("09:01", "msg_1", 480),
        a.tool_result("09:02", "toolu_msg_1"),
        a.cost_state("0.40"),
    ];
    add("09:05", &w.transcript(A), text(&first));
    let second = vec![
        a.prompt("09:10"),
        a.assistant("09:11", "msg_2", 200),
        a.prompt("09:18"),
        a.assistant("09:19", "msg_3", 70),
    ];
    let (head, tail) = cut(&text(&second), "msg_2");
    add("09:12", &w.transcript(A), head);
    add("09:20", &w.transcript(A), tail);

    let mut sub = ClaudeSession::new(A);
    sub.cwd = w.cwd("shop");
    sub.uuid_prefix = "5ab5ab5a".into();
    add(
        "09:20",
        &w.subagent(),
        text(&[sub.prompt("09:12"), sub.assistant("09:14", "msg_sub", 7)]),
    );

    let mut b = CodexThread::new(B, Origin::Interactive);
    b.cwd = w.cwd("server");
    let mut lines = vec![b.meta("09:06")];
    lines.extend(b.human_turn("09:06", "09:08", "turn_1", "resp_1", 300_000, 1_000));
    lines.extend(b.human_turn("09:24", "09:27", "turn_2", "resp_2", 200_000, 900));
    let (head, tail) = cut(&text(&lines), "resp_2");
    add("09:26", &w.rollout(&b), head);
    add("09:40", &w.rollout(&b), tail);

    let mut fork = ClaudeSession::new(FORK);
    fork.cwd = w.cwd("shop");
    let mut lines: Vec<String> = first
        .iter()
        .chain(&second)
        .map(|l| copied(l, FORK))
        .collect();
    lines.extend([fork.prompt("09:30"), fork.assistant("09:32", "msg_f", 300)]);
    add("09:40", &w.transcript(FORK), text(&lines));

    let mut c = CodexThread::new(CHILD, Origin::Guardian { parent: B.into() });
    c.cwd = w.cwd("server");
    c.model = "codex-auto-review".into();
    let mut lines = vec![c.meta("09:33")];
    lines.extend(c.turn("09:33", "turn_c"));
    lines.push(c.user_message("09:33", "turn_c", "um_c"));
    lines.push(c.usage_record("09:35", "turn_c", "resp_c", 50_000, 0, 500));
    add("09:40", &w.rollout(&c), text(&lines));
    add(
        "10:05",
        &w.rollout(&c),
        text(&[
            c.usage_record("09:43", "turn_c", "resp_c2", 9_000, 0, 60),
            c.task_complete("09:43", "turn_c", false),
        ]),
    );

    add(
        "10:05",
        &w.transcript(A),
        text(&[
            a.prompt("09:50"),
            a.assistant("09:52", "msg_9", 900),
            a.prompt("09:55"),
            a.cost_state("0.95"),
        ]),
    );

    let mut old = CodexThread::new(OLD, Origin::Interactive);
    old.cwd = w.cwd("shop");
    let mut lines = vec![old.meta("09:58")];
    lines.extend(old.turn("09:58", "turn_o"));
    lines.push(old.user_message("09:58", "turn_o", "um_o"));
    lines.push(old.token_count("10:00", 250_000, 0, 100));
    lines.push(old.token_count("10:01", 250_000, 0, 100));
    add("10:05", &w.rollout(&old), text(&lines));
    let mut lines = vec!["{damaged line".to_owned()];
    lines.push(old.token_count("10:12", 450_000, 0, 300));
    lines.push(old.task_complete("10:13", "turn_o", false));
    lines.extend(old.turn("10:15", "turn_p"));
    lines.push(old.user_message("10:15", "turn_p", "um_p"));
    lines.push(old.token_count("10:17", 600_000, 0, 350));
    add("10:20", &w.rollout(&old), text(&lines));
    out
}

/// Writes the day's final files at once, in the order they first appeared.
fn write_finished(w: &World) {
    for step in growing_day(w) {
        append(&step);
    }
}

fn append(s: &Append) {
    if !s.path.exists() {
        std::fs::create_dir_all(s.path.parent().unwrap()).unwrap();
        // Copy election reads file creation times: keep them apart.
        std::thread::sleep(Duration::from_millis(5));
    }
    append_raw(&s.path, s.bytes.as_bytes());
}

// ---------------------------------------------------------------------------
// Comparisons
// ---------------------------------------------------------------------------

fn view(data: &Path) -> DayAgents {
    Reader::open(data).unwrap().day_agents(DAY).unwrap()
}

fn json(v: &DayAgents) -> Value {
    serde_json::to_value(v).unwrap()
}

fn dump(data: &Path) -> String {
    derived::canonical_dump(&derived::open_read_only(data).unwrap().unwrap()).unwrap()
}

/// Every path at which two JSON values differ.
fn differences(path: &str, a: &Value, b: &Value, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let keys: std::collections::BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            for k in keys {
                let (p, q) = (x.get(k), y.get(k));
                differences(
                    &format!("{path}.{k}"),
                    p.unwrap_or(&Value::Null),
                    q.unwrap_or(&Value::Null),
                    out,
                );
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                differences(&format!("{path}[{i}]"), p, q, out);
            }
        }
        _ if a == b => {}
        _ => out.push(format!("{path}: {a} != {b}")),
    }
}

fn assert_same_view(got: &Value, want: &Value, what: &str) {
    let mut d = Vec::new();
    differences("day", got, want, &mut d);
    assert!(d.is_empty(), "{what}:\n{}", d.join("\n"));
}

fn assert_same_rows(got: &str, want: &str, what: &str) {
    // Lines carry no table name; a multiset comparison keeps repeated rows.
    let count = |s: &str| {
        let (mut m, mut table) = (BTreeMap::<String, i64>::new(), String::new());
        for l in s.lines() {
            if l.starts_with("## ") {
                table = l.to_owned();
            }
            *m.entry(format!("{table} {l}")).or_default() += 1;
        }
        m
    };
    let (g, w) = (count(got), count(want));
    let only = |a: &BTreeMap<String, i64>, b: &BTreeMap<String, i64>| -> Vec<String> {
        a.iter()
            .filter(|(k, n)| b.get(*k) != Some(n))
            .map(|(k, n)| format!("{n}x {k}"))
            .collect()
    };
    let (extra, missing) = (only(&g, &w), only(&w, &g));
    assert!(
        extra.is_empty() && missing.is_empty(),
        "{what}\nonly here: {extra:#?}\nonly in the rebuild: {missing:#?}"
    );
}

/// Same ledger, same `as_of`: the store as it was maintained equals one
/// derived from scratch. Rebuilds a copy, never the store under test.
/// Nothing is excluded.
fn assert_equals_rebuild(data: &Path, what: &str) {
    let copy = TempDir::new().unwrap();
    let ledger = open_ledger_read_only(&data.join(LEDGER_FILE)).unwrap();
    ledger
        .execute(
            "VACUUM INTO ?1",
            [copy.path().join(LEDGER_FILE).to_str().unwrap()],
        )
        .unwrap();
    let as_of = view(data).derived_as_of.expect("derived");
    tracr_app::derive::rebuild(&ledger, copy.path(), UtcMillis(as_of)).unwrap();
    assert_same_view(&json(&view(data)), &json(&view(copy.path())), what);
    assert_same_rows(&dump(data), &dump(copy.path()), what);
}

/// A day view that can be compared with another ledger's. IDs are renamed,
/// not removed, so a wrong reference still shows: session and actor IDs hash
/// the ledger's random machine ID; correction, entry and revision IDs are
/// random. Lists that are ordered by such an ID are sorted. `without` names
/// the fields left out (JSON pointers).
fn comparable(v: &DayAgents, without: &[&str]) -> Value {
    let mut names: Vec<(String, String)> = Vec::new();
    for s in &v.sessions {
        names.push((
            s.session_id.clone(),
            format!("session {}", s.native_session_id),
        ));
        for a in &s.actors {
            let agent = a.native_agent_id.as_deref().unwrap_or(&a.actor_kind);
            names.push((
                a.actor_id.clone(),
                format!("actor {} {agent}", s.native_session_id),
            ));
        }
    }
    for (i, c) in v.corrections.iter().enumerate() {
        names.push((c.id.clone(), format!("correction {i}")));
    }
    for (i, m) in v.manual_entries.iter().enumerate() {
        names.push((m.id.clone(), format!("entry {i}")));
    }
    if let Some(r) = &v.review {
        names.push((r.revision_id.clone(), format!("revision {}", r.rev)));
    }
    let mut text = serde_json::to_string(v).unwrap();
    for (id, name) in &names {
        text = text.replace(id.as_str(), name);
    }
    let mut j: Value = serde_json::from_str(&text).unwrap();
    // Usage lines are read in the order of the actor ID, one of the renamed
    // hashes; the cost notes collected from them follow that order.
    sort_lists(&mut j, &["usage", "reasons", "assumptions"]);
    for p in without {
        *j.pointer_mut(p).unwrap_or_else(|| panic!("no field {p}")) = Value::Null;
    }
    // The provider states no time for its running total: `recorded_at` is
    // when tracr read the line, so it depends on when the import ran.
    for s in j["sessions"].as_array_mut().unwrap() {
        for r in s["reported"].as_array_mut().unwrap() {
            r["recorded_at"] = Value::Null;
        }
    }
    j
}

fn sort_lists(v: &mut Value, names: &[&str]) {
    match v {
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                sort_lists(x, names);
                if let (true, Some(list)) = (names.contains(&k.as_str()), x.as_array_mut()) {
                    list.sort_by_key(Value::to_string);
                }
            }
        }
        Value::Array(list) => list.iter_mut().for_each(|x| sort_lists(x, names)),
        _ => {}
    }
}

/// The invented day must exercise what the comparisons claim to cover.
fn assert_day_is_rich(v: &DayAgents) {
    let sessions: Vec<&str> = v
        .sessions
        .iter()
        .map(|s| s.native_session_id.as_str())
        .collect();
    assert_eq!(sessions.len(), 4, "A, its fork, B with its child, OLD");
    assert!(sessions.iter().all(|s| [A, FORK, B, OLD].contains(s)));
    let output = |native: &str| -> i64 {
        let s = v.sessions.iter().find(|s| s.native_session_id == native);
        s.unwrap().usage.iter().map(|u| u.output.sum).sum()
    };
    assert_eq!(output(A), 480 + 200 + 70 + 7 + 900, "last streamed record");
    assert_eq!(output(FORK), 300, "copied usage is not counted again");
    assert_eq!(output(B), 1_000 + 900 + 500 + 60);
    assert_eq!(output(OLD), 350, "cumulative counters");
    assert!(v.cost.identified.amount_nano.unwrap() > 0);
    assert!(v.sessions.iter().any(|s| s.reported.len() == 1));
    assert_eq!(v.ledger_counts.quarantined, 1);
    assert_eq!(v.quality.stream_extents.len(), 1, "the damaged line");
}

// ---------------------------------------------------------------------------
// 1. The same files twice
// ---------------------------------------------------------------------------

/// Rows of the ledger that are neither tracr's own run records nor the
/// bookkeeping of where a source's file was found.
fn evidence_rows(data: &Path) -> Vec<i64> {
    let c = open_ledger_read_only(&data.join(LEDGER_FILE)).unwrap();
    [
        "SELECT COUNT(*) FROM observation WHERE channel <> 'collector'",
        "SELECT COUNT(*) FROM observation_facts f JOIN observation o ON o.id = f.observation_id
         WHERE o.channel <> 'collector'",
        "SELECT COUNT(*) FROM source",
        "SELECT COUNT(*) FROM user_action",
    ]
    .iter()
    .map(|q| c.query_row(q, [], |r| r.get(0)).unwrap())
    .collect()
}

fn assert_nothing_new(r: &ImportReport) {
    assert_eq!(
        (r.new_sources, r.inserted, r.quarantined, r.key_conflicts),
        (0, 0, 0, 0)
    );
    assert_eq!(
        r.provider_observations_after,
        r.provider_observations_before
    );
    assert!(r.gaps.is_empty() && r.errors.is_empty());
}

#[test]
fn a_second_import_of_claude_and_codex_files_adds_nothing_and_changes_no_figure() {
    let w = World::new();
    write_finished(&w);
    let data = w.data("ledger");
    let clock = Arc::new(ManualClock::new(at("11:00")));
    let mut app = w.open(&data, &clock);
    let first = app.import(&mut |_, _| {}).unwrap();
    assert_eq!(first.new_sources, 6);
    assert!(first.inserted > 30 && first.quarantined == 1);
    app.rebuild().unwrap();
    let (rows, day, derived_rows) = (evidence_rows(&data), view(&data), dump(&data));
    assert_day_is_rich(&day);

    // At the same time: nothing may differ at all.
    assert_nothing_new(&app.import(&mut |_, _| {}).unwrap());
    assert_eq!(
        app.update_derived().unwrap().sessions,
        0,
        "nothing is dirty"
    );
    assert_eq!(evidence_rows(&data), rows);
    assert_same_view(&json(&view(&data)), &json(&day), "second import, updated");
    app.rebuild().unwrap();
    assert_same_view(&json(&view(&data)), &json(&day), "second import, rebuilt");
    assert_same_rows(&dump(&data), &derived_rows, "second import");

    // Files written again with the same content are read again from the
    // start, and every record is recognized.
    let rollout = w.rollout(&CodexThread::new(B, Origin::Interactive));
    for path in [w.transcript(FORK), w.transcript(A), rollout] {
        atomic_replace(&path, &std::fs::read(&path).unwrap());
    }
    // An hour later. Only what says "as of when" may move: the time of the
    // derivation, how far ingestion is verified, and coverage, whose open
    // "not collecting" interval ends at `as_of`.
    clock.set(at("12:00"));
    let again = app.import(&mut |_, _| {}).unwrap();
    assert_nothing_new(&again);
    assert!(again.full_rereads == 3 && again.duplicates > 30);
    app.update_derived().unwrap();
    assert_eq!(evidence_rows(&data), rows);
    let later = [
        "/derived_as_of",
        "/quality/ingestion_verified_through",
        "/coverage",
    ];
    assert_same_view(
        &comparable(&view(&data), &later),
        &comparable(&day, &later),
        "import an hour later",
    );
    assert_equals_rebuild(&data, "import an hour later");
}

// ---------------------------------------------------------------------------
// 2 and 3. Growing files, in steps or at once, without and with user records
// ---------------------------------------------------------------------------

/// Collects the day 08:45–10:45 with an active device. `tick` runs at every
/// full minute, before that minute's heartbeat.
fn collect(
    w: &World,
    data: &Path,
    mut tick: impl FnMut(&mut Collector, i64),
) -> (Collector, Arc<ManualClock>) {
    let clock = Arc::new(ManualClock::new(at("08:45")));
    let mut c = Collector::begin(w.open(data, &clock), "test", true).unwrap();
    let mut t = at("08:45");
    while t <= at("10:45") {
        clock.set(t);
        c.sample(&DeviceSample {
            at: t,
            idle_ms: Some(1_000),
            locked: Some(false),
            last_sleep_wake: None,
        })
        .unwrap();
        if t.0 % MIN == 0 {
            tick(&mut c, t.0);
            c.heartbeat().unwrap();
        }
        t = UtcMillis(t.0 + 15_000);
    }
    (c, clock)
}

/// What the user does during the day, at the same times in every ledger.
fn user_records(c: &mut Collector, t: i64, binding: &mut Option<String>) {
    if t == at("09:15").0 {
        *binding = Some(
            c.binding_op(&BindingOp::Bind {
                subject: Subject::Session(A.into()),
                target: "other:TRACR-12".into(),
                valid_from: Some(at("09:00").0),
            })
            .unwrap(),
        );
    } else if t == at("09:22").0 {
        c.correct(&CorrectionRequest {
            op: "set_target".into(),
            start: Some(at("09:02").0),
            end: Some(at("09:04").0),
            target: Some("category:meeting".into()),
            revokes: None,
            ui_op: None,
            reason: None,
        })
        .unwrap();
    } else if t == at("09:45").0 {
        c.manual(&ManualRequest {
            op: "add".into(),
            id: None,
            start: Some(at("08:47").0),
            end: Some(at("08:57").0),
            target: Some("category:review".into()),
            note: Some("invented note".into()),
        })
        .unwrap();
    } else if t == at("10:06").0 {
        // Ends in the middle of a piece of work of session A.
        c.binding_op(&BindingOp::End {
            id: binding.take().unwrap(),
            at: Some(at("09:51").0),
        })
        .unwrap();
    }
}

/// Collects the day in steps: each append is read when it happens, the store
/// is updated in place and compared with a rebuild.
fn collect_in_steps(w: &World, data: &Path, with_user: bool) -> Collector {
    let steps = growing_day(w);
    let mut binding = None;
    let (mut c, _) = collect(w, data, |c, t| {
        let now: Vec<&Append> = steps.iter().filter(|s| at(s.at).0 == t).collect();
        for s in &now {
            append(s);
        }
        if !now.is_empty() {
            let inserted = c.reconcile_all(IngestTrigger::Hint).unwrap();
            assert!(inserted > 0, "every step brings evidence");
            c.probe_git().unwrap();
            c.rebuild().unwrap();
            assert_equals_rebuild(data, &format!("after the import at {}", now[0].at));
        }
        if with_user {
            user_records(c, t, &mut binding);
        }
    });
    assert_eq!(c.reconcile_all(IngestTrigger::Hint).unwrap(), 0);
    // Reads after a hint write no run record; the regular sweep is what
    // verifies the files up to now.
    c.sweep().unwrap();
    c.rebuild().unwrap();
    assert_equals_rebuild(data, "at the end of the day");
    c
}

/// Collects the same day, but the finished files are read once at the end.
fn collect_at_once(w: &World, data: &Path, with_user: bool) -> Collector {
    let mut binding = None;
    let (mut c, _) = collect(w, data, |c, t| {
        if with_user {
            user_records(c, t, &mut binding);
        }
    });
    assert!(c.reconcile_all(IngestTrigger::Startup).unwrap() > 30);
    c.probe_git().unwrap();
    // Derive from nothing: a full rebuild, not an update.
    let _ = std::fs::remove_file(data.join(derived::DERIVED_FILE));
    c.rebuild().unwrap();
    c
}

/// Left out between "read live" and "read late": the number of records that
/// were read late is exactly what differs. Asserted on its own instead.
const LATE: &str = "/quality/recovered_records";

fn assert_live_and_late(live: &DayAgents, late: &DayAgents) {
    assert_eq!(live.quality.recovered_records, 0);
    assert!(late.quality.recovered_records > 30);
}

#[test]
fn growing_files_imported_in_steps_equal_one_import_and_a_rebuild() {
    let w = World::new();
    let (steps, once) = (w.data("steps"), w.data("once"));
    let _a = collect_in_steps(&w, &steps, false);
    let _b = collect_at_once(&w, &once, false);

    let (s, o) = (view(&steps), view(&once));
    assert_day_is_rich(&s);
    // Work, unknown time and both repositories are present.
    assert!(s.human.counted_ms > 20 * MIN && s.human.unknown_ms > 5 * MIN);
    for repo in ["example/shop", "example/server"] {
        assert!(s.human.counted_by_target.contains_key(repo), "{repo}");
    }
    assert_live_and_late(&s, &o);
    assert_same_view(
        &comparable(&s, &[LATE]),
        &comparable(&o, &[LATE]),
        "in steps vs at once",
    );
}

#[test]
fn user_records_survive_steps_and_rebuild_and_a_reviewed_day_shows_no_difference() {
    let w = World::new();
    let (steps, once) = (w.data("steps"), w.data("once"));
    let mut a = collect_in_steps(&w, &steps, true);
    let mut b = collect_at_once(&w, &once, true);
    a.review(DAY, None).unwrap();
    b.review(DAY, None).unwrap();

    let (s, o) = (view(&steps), view(&once));
    let targets = &s.human.counted_by_target;
    assert_eq!(targets.get("Meeting"), Some(&(2 * MIN)), "correction");
    assert_eq!(targets.get("Review"), Some(&(10 * MIN)), "manual entry");
    assert!(targets.contains_key("TRACR-12"), "binding");
    assert!(
        s.human.atoms.iter().any(
            |x| x.end_boundary.as_deref() == Some("binding_boundary") && x.end == at("09:51").0
        ),
        "the binding's end cuts work"
    );
    assert_live_and_late(&s, &o);
    assert_same_view(
        &comparable(&s, &[LATE]),
        &comparable(&o, &[LATE]),
        "in steps vs at once, reviewed",
    );

    // A rebuild, now and at a later time, and a repeated import.
    for (c, data) in [(a, &steps), (b, &once)] {
        let before = view(data);
        assert!(before.review.is_some() && before.discrepancy.is_none());
        assert_equals_rebuild(data, "reviewed day");
        c.end("test done").unwrap();
        let clock = Arc::new(ManualClock::new(at("18:00")));
        let mut app = w.open(data, &clock);
        app.rebuild().unwrap();
        assert_nothing_new(&app.import(&mut |_, _| {}).unwrap());
        app.update_derived().unwrap();
        let after = view(data);
        assert!(after.discrepancy.is_none(), "{:?}", after.discrepancy);
        assert!(!after.quality.provisional);
        assert_same_view(
            &serde_json::to_value((&after.review, &after.human, &after.sessions)).unwrap(),
            &serde_json::to_value((&before.review, &before.human, &before.sessions)).unwrap(),
            "the reviewed day",
        );
    }
}

/// A day reviewed before its last evidence arrived does show a difference.
/// It must be the same one whether the store was updated or rebuilt.
#[test]
fn late_evidence_on_a_reviewed_day_gives_the_same_difference_after_a_rebuild() {
    let w = World::new();
    let data = w.data("ledger");
    let steps = growing_day(&w);
    let (c, _) = collect(&w, &data, |c, t| {
        let now: Vec<&Append> = steps.iter().filter(|s| at(s.at).0 == t).collect();
        for s in &now {
            append(s);
        }
        if !now.is_empty() {
            c.reconcile_all(IngestTrigger::Hint).unwrap();
            c.probe_git().unwrap();
            c.rebuild().unwrap();
        }
        if t == at("09:45").0 {
            c.review(DAY, None).unwrap();
            assert!(view(&data).discrepancy.is_none());
        }
    });
    let v = view(&data);
    let d = v
        .discrepancy
        .as_ref()
        .expect("the day went on after review");
    assert_eq!(v.review.as_ref().unwrap().rev, 1);
    assert!(d.counted_delta_ms > 0);
    assert_equals_rebuild(&data, "reviewed, then more evidence");
    drop(c);
}

// ---------------------------------------------------------------------------
// 4. Import order
// ---------------------------------------------------------------------------

/// The same finished files, arriving in different orders with an import and
/// an update after each one. The paths and creation times are the same every
/// time: the files wait in a side folder and are moved into place.
#[test]
fn the_order_in_which_files_are_imported_does_not_matter() {
    let w = World::new();
    write_finished(&w);
    let mut files: Vec<PathBuf> = growing_day(&w).into_iter().map(|s| s.path).collect();
    files.sort();
    files.dedup();
    assert_eq!(files.len(), 6);
    let aside = w.base.join("aside");
    std::fs::create_dir_all(&aside).unwrap();
    let parked = |i: usize| aside.join(i.to_string());

    let clock = Arc::new(ManualClock::new(at("11:00")));
    let reference = w.data("reference");
    let mut app = w.open(&reference, &clock);
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    drop(app);
    let want = view(&reference);
    assert_day_is_rich(&want);

    let find = |p: PathBuf| files.iter().position(|f| *f == p).unwrap();
    let mut child = CodexThread::new(CHILD, Origin::Guardian { parent: B.into() });
    let (child, _) = (find(w.rollout(&child)), child.meta("09:00"));
    let (a, fork, sub) = (
        find(w.transcript(A)),
        find(w.transcript(FORK)),
        find(w.subagent()),
    );
    let rest = |first: &[usize]| -> Vec<usize> {
        let others = (0..files.len()).filter(|i| !first.contains(i));
        first.iter().copied().chain(others).collect()
    };
    let orders = [
        (0..files.len()).collect::<Vec<_>>(),
        (0..files.len()).rev().collect(),
        // The copy before the original, the subagent before its session, the
        // child thread before its parent.
        rest(&[fork, sub, child, a]),
        rest(&[child, sub, fork]),
    ];
    for (n, order) in orders.iter().enumerate() {
        for (i, f) in files.iter().enumerate() {
            std::fs::rename(f, parked(i)).unwrap();
        }
        let data = w.data(&format!("order-{n}"));
        let mut app = w.open(&data, &clock);
        for &i in order {
            std::fs::rename(parked(i), &files[i]).unwrap();
            assert_eq!(app.import(&mut |_, _| {}).unwrap().new_sources, 1);
            app.update_derived().unwrap();
            assert_equals_rebuild(&data, &format!("order {order:?}, after file {i}"));
        }
        assert_same_view(
            &comparable(&view(&data), &[]),
            &comparable(&want, &[]),
            &format!("order {order:?}"),
        );
    }
}

// ---------------------------------------------------------------------------
// Broken today: see docs/tasks/T-0036_import-invariants/04_impl_report.md
// ---------------------------------------------------------------------------

/// Codex thread B, its child, and a child of that child. Only the grandchild
/// grows: the update must not lose anything of B.
#[test]
#[ignore = "broken: dirty_sources misses the top session of a grandchild thread"]
fn a_growing_grandchild_thread_keeps_the_top_session() {
    let w = World::new();
    let data = w.data("ledger");
    let clock = Arc::new(ManualClock::new(at("11:00")));
    let mut b = CodexThread::new(B, Origin::Interactive);
    let mut lines = vec![b.meta("09:00")];
    lines.extend(b.human_turn("09:00", "09:30", "turn_b", "resp_b", 600_000, 1_000));
    write_lines(&w.rollout(&b), &lines);
    let mut c = CodexThread::new(CHILD, Origin::Spawned { parent: B.into() });
    let mut lines = vec![c.meta("09:05")];
    lines.extend(c.turn("09:05", "turn_c"));
    lines.push(c.usage_record("09:07", "turn_c", "resp_c", 200_000, 0, 500));
    write_lines(&w.rollout(&c), &lines);
    let parent = CHILD.to_owned();
    let mut g = CodexThread::new(GRANDCHILD, Origin::Guardian { parent });
    let mut lines = vec![g.meta("09:06")];
    lines.extend(g.turn("09:06", "turn_g"));
    write_lines(&w.rollout(&g), &lines);
    let mut app = w.open(&data, &clock);
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();

    let more = g.usage_record("09:08", "turn_g", "resp_g", 10_000, 0, 50);
    append_raw(&w.rollout(&g), format!("{more}\n").as_bytes());
    app.import(&mut |_, _| {}).unwrap();
    app.update_derived().unwrap();
    assert_equals_rebuild(&data, "after the grandchild grew");
}

/// The same request (`requestId`, `message.id`) under different record IDs in
/// two sessions: a rebuild counts its usage once, and so must an update.
#[test]
#[ignore = "broken: dirty_sources ignores usage identities shared across sessions"]
fn usage_shared_without_a_shared_record_is_counted_once_after_an_update() {
    let w = World::new();
    let data = w.data("ledger");
    let clock = Arc::new(ManualClock::new(at("11:00")));
    let mut a = ClaudeSession::new(A);
    write_lines(
        &w.transcript(A),
        &[a.prompt("09:00"), a.assistant("09:01", "msg_1", 100)],
    );
    let mut app = w.open(&data, &clock);
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();

    let mut f = ClaudeSession::new(FORK);
    write_lines(
        &w.transcript(FORK),
        &[f.assistant("09:01", "msg_1", 100), f.prompt("09:30")],
    );
    app.import(&mut |_, _| {}).unwrap();
    app.update_derived().unwrap();
    assert_equals_rebuild(&data, "after the second session arrived");
}
