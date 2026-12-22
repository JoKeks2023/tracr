//! Collector runtime (architecture §4.5, §4.7, §4.8), driven job by job.

use std::path::{Path, PathBuf};

use tempfile::TempDir;
use tracr_app::runtime::Collector;
use tracr_app::{App, RootKind, SystemClock};
use tracr_core::device::DeviceSample;
use tracr_core::evidence::IngestTrigger;
use tracr_core::time::UtcMillis;
use tracr_store::connection::open_ledger_read_only;
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::{append_lines, write_lines};

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const B: &str = "bbbbbbbb-2222-4222-8222-222222222222";

fn transcript(root: &Path, s: &str) -> PathBuf {
    root.join("-Users-dev-project").join(format!("{s}.jsonl"))
}

fn setup() -> (TempDir, PathBuf, PathBuf, ClaudeSession) {
    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let root = dir.path().join("projects");
    let mut a = ClaudeSession::new(A);
    write_lines(
        &transcript(&root, A),
        &[a.prompt("09:00"), a.assistant("09:01", "m1", 1)],
    );
    let root = {
        std::fs::create_dir_all(&root).unwrap();
        std::fs::canonicalize(&root).unwrap()
    };
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    drop(app);
    (dir, data, root, a)
}

fn collector(data: &Path) -> Collector {
    let app = App::open_writer(data, Box::new(SystemClock)).unwrap();
    Collector::begin(app, "test", true).unwrap()
}

/// (kind, ingest_trigger) → count, over the whole ledger.
fn counts(data: &Path) -> Vec<(String, String, i64)> {
    let conn = open_ledger_read_only(&data.join("ledger.sqlite")).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT f.kind, o.ingest_trigger, COUNT(*) FROM observation o
             JOIN observation_facts f ON f.observation_id = o.id GROUP BY 1, 2 ORDER BY 1, 2",
        )
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn count(c: &[(String, String, i64)], kind: &str, trigger: &str) -> i64 {
    c.iter()
        .find(|(k, t, _)| k == kind && t == trigger)
        .map(|x| x.2)
        .unwrap_or(0)
}

fn sample(at: i64, idle_s: i64) -> DeviceSample {
    DeviceSample {
        at: UtcMillis(at),
        idle_ms: Some(idle_s * 1000),
        locked: Some(false),
        last_sleep_wake: None,
    }
}

#[test]
fn a_run_records_coverage_lifecycle_and_device_transitions() {
    let (_d, data, _root, _a) = setup();
    let mut c = collector(&data);
    assert_eq!(c.reconcile_all(IngestTrigger::Startup).unwrap(), 2);
    let t = 1_790_000_000_000;
    assert!(!c.sample(&sample(t, 2)).unwrap());
    c.sample(&sample(t + 15_000, 10)).unwrap(); // below the collection threshold
    c.sample(&sample(t + 75_000, 70)).unwrap(); // idle since the last input
    c.heartbeat().unwrap();
    c.end("test done").unwrap();

    let got = counts(&data);
    assert_eq!(count(&got, "coverage_started", "startup"), 1);
    assert_eq!(count(&got, "collector_heartbeat", "startup"), 1);
    assert_eq!(count(&got, "coverage_ended", "startup"), 1);
    assert_eq!(
        count(&got, "user_interaction", "startup"),
        1,
        "startup reconcile is not live"
    );
    assert_eq!(count(&got, "device_active", "sample"), 1);
    assert_eq!(count(&got, "device_idle", "sample"), 1);
}

#[test]
fn hints_read_known_files_live_and_discover_new_files() {
    let (_d, data, root, mut a) = setup();
    let mut c = collector(&data);
    c.reconcile_all(IngestTrigger::Startup).unwrap();

    append_lines(&transcript(&root, A), &[a.prompt("09:10")]);
    c.hints(&[transcript(&root, A)]).unwrap();

    let mut b = ClaudeSession::new(B);
    write_lines(&transcript(&root, B), &[b.prompt("09:20")]);
    c.hints(&[transcript(&root, B)]).unwrap();
    c.end("test done").unwrap();

    let got = counts(&data);
    assert_eq!(
        count(&got, "user_interaction", "hint"),
        1,
        "appended prompt read live"
    );
    assert_eq!(
        count(&got, "user_interaction", "dir_hint"),
        1,
        "new session found by a directory hint"
    );
}

#[test]
fn only_one_runtime_can_collect() {
    let (_d, data, _root, _a) = setup();
    let c = collector(&data);
    assert!(App::open_writer(&data, Box::new(SystemClock)).is_err());
    c.end("test done").unwrap();
}

/// End to end: a collecting run with an active device, two prompts of one
/// session 10 minutes apart, then a prompt in another session 7 minutes later,
/// 6 minutes after the agent finished (outside the 5-minute reply window).
/// The same-session gap is counted (inferred); the cross-session gap is unknown.
#[test]
fn a_collected_day_counts_bridged_minutes_and_leaves_cross_session_gaps_unknown() {
    use std::sync::Arc;
    use tracr_platform::ManualClock;

    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let root = dir.path().join("projects");
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(&root).unwrap();
    let at = |hhmm: &str| UtcMillis::parse_rfc3339(&tracr_testkit::collector::at(hhmm)).unwrap();
    let clock = Arc::new(ManualClock::new(at("08:55")));

    let mut app = App::open_writer(&data, Box::new(clock.clone())).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    let mut c = Collector::begin(app, "test", true).unwrap();

    let mut a = ClaudeSession::new(A);
    let mut b = ClaudeSession::new(B);
    write_lines(
        &transcript(&root, A),
        &[
            a.prompt("09:00"),
            a.assistant("09:01", "m1", 1),
            a.prompt("09:10"),
            a.assistant("09:11", "m2", 1),
        ],
    );
    write_lines(&transcript(&root, B), &[b.prompt("09:17")]);

    // Collect 08:55–09:20: a sample every 15 s (always active), a heartbeat every minute.
    let mut t = at("08:55");
    while t <= at("09:20") {
        clock.set(t);
        c.sample(&DeviceSample {
            at: t,
            idle_ms: Some(1_000),
            locked: Some(false),
            last_sleep_wake: None,
        })
        .unwrap();
        if (t.0 / 1000) % 60 == 0 {
            c.heartbeat().unwrap();
        }
        t = UtcMillis(t.0 + 15_000);
    }
    c.reconcile_all(IngestTrigger::Startup).unwrap();
    c.rebuild().unwrap();
    c.end("test done").unwrap();

    let day = tracr_app::Reader::open(&data)
        .unwrap()
        .day_agents("2026-09-28")
        .unwrap();
    let h = &day.human;
    assert_eq!(
        h.counted_ms,
        10 * 60_000,
        "09:00–09:10, same session, device active"
    );
    assert_eq!(
        h.unknown_ms,
        7 * 60_000,
        "09:10–09:17 crosses sessions, reply 6 min after the agent"
    );
    assert_eq!(
        h.unknown_by_reason.get("unresolved_window"),
        Some(&(7 * 60_000))
    );
    assert_eq!(
        h.evidence_span.map(|(s, e)| e - s),
        Some(17 * 60_000),
        "an upper bound only"
    );
    assert!(day.device.iter().any(|d| d.state == "active"));
    assert!(
        day.coverage["os_sensor"]
            .iter()
            .any(|c| c.state == "collecting")
    );
    assert!(day.pending.iter().all(|p| p.lane == "cost"));
}

/// Collected day in a real git repository: the counted interval is
/// attributed to the repository (normalized remote, no credentials), only
/// once its root is approved.
#[test]
fn counted_time_is_attributed_to_the_repository_only_under_an_approved_root() {
    use std::process::Command;
    use std::sync::Arc;
    use tracr_platform::ManualClock;

    for approved in [true, false] {
        let dir = TempDir::new().unwrap();
        let data = dir.path().join("data");
        let root = dir.path().join("projects");
        std::fs::create_dir_all(&root).unwrap();
        let root = std::fs::canonicalize(&root).unwrap();
        let repo = std::fs::canonicalize(dir.path()).unwrap().join("code/repo");
        std::fs::create_dir_all(&repo).unwrap();
        let git = |args: &[&str]| {
            assert!(
                Command::new("git")
                    .args(args)
                    .current_dir(&repo)
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
        };
        git(&["init", "-q"]);
        git(&[
            "remote",
            "add",
            "origin",
            "https://user:ghp_secret@github.com/Example/Repo.git",
        ]);

        let at =
            |hhmm: &str| UtcMillis::parse_rfc3339(&tracr_testkit::collector::at(hhmm)).unwrap();
        let clock = Arc::new(ManualClock::new(at("08:55")));
        let mut app = App::open_writer(&data, Box::new(clock.clone())).unwrap();
        app.add_root(RootKind::Provider, &root).unwrap();
        if approved {
            app.add_root(RootKind::Repository, repo.parent().unwrap())
                .unwrap();
        }
        let mut c = Collector::begin(app, "test", true).unwrap();
        let mut a = ClaudeSession::new(A);
        a.cwd = repo.to_string_lossy().into_owned();
        write_lines(
            &transcript(&root, A),
            &[
                a.prompt("09:00"),
                a.assistant("09:01", "m1", 1),
                a.prompt("09:10"),
            ],
        );
        let mut t = at("08:55");
        while t <= at("09:15") {
            clock.set(t);
            c.sample(&DeviceSample {
                at: t,
                idle_ms: Some(1_000),
                locked: Some(false),
                last_sleep_wake: None,
            })
            .unwrap();
            if (t.0 / 1000) % 60 == 0 {
                c.heartbeat().unwrap();
            }
            t = UtcMillis(t.0 + 15_000);
        }
        c.reconcile_all(IngestTrigger::Startup).unwrap();
        c.probe_git().unwrap();
        c.rebuild().unwrap();
        c.end("test done").unwrap();

        let day = tracr_app::Reader::open(&data)
            .unwrap()
            .day_agents("2026-09-28")
            .unwrap();
        assert_eq!(day.human.counted_ms, 10 * 60_000);
        let work = day.human.atoms.iter().find(|x| x.status == "work").unwrap();
        let attribution = work.attribution.as_ref().unwrap();
        if approved {
            assert_eq!(
                (attribution.level.as_str(), attribution.state.as_str()),
                ("repository", "confirmed")
            );
            assert_eq!(
                attribution.targets,
                vec!["github.com/example/repo".to_owned()]
            );
            assert_eq!(
                day.human.counted_by_target.get("example/repo"),
                Some(&(10 * 60_000))
            );
            assert_eq!(
                day.sessions[0].repository_label.as_deref(),
                Some("example/repo")
            );
        } else {
            assert_eq!(
                attribution.state, "unattributed",
                "git never ran outside approved roots"
            );
            assert_eq!(day.sessions[0].repository, None);
        }
        let ledger = std::fs::read(data.join("ledger.sqlite")).unwrap();
        assert!(
            !ledger.windows(10).any(|w| w == b"ghp_secret"),
            "credentials in a remote URL never reach the ledger"
        );
    }
}

/// S2.1 end to end: confirm an unknown window as work with a category target,
/// then undo it. Agent records never change (INV-5).
#[test]
fn corrections_confirm_and_undo_without_touching_agent_records() {
    use std::sync::Arc;
    use tracr_app::correct::CorrectionRequest;
    use tracr_platform::ManualClock;

    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let root = dir.path().join("projects");
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(&root).unwrap();
    let at = |hhmm: &str| UtcMillis::parse_rfc3339(&tracr_testkit::collector::at(hhmm)).unwrap();
    let clock = Arc::new(ManualClock::new(at("08:55")));
    let mut app = App::open_writer(&data, Box::new(clock.clone())).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    let mut c = Collector::begin(app, "test", true).unwrap();
    let mut a = ClaudeSession::new(A);
    let mut b = ClaudeSession::new(B);
    write_lines(
        &transcript(&root, A),
        &[
            a.prompt("09:00"),
            a.assistant("09:01", "m1", 1),
            a.prompt("09:10"),
        ],
    );
    write_lines(&transcript(&root, B), &[b.prompt("09:15")]);
    let mut t = at("08:55");
    while t <= at("09:20") {
        clock.set(t);
        c.sample(&DeviceSample {
            at: t,
            idle_ms: Some(1_000),
            locked: Some(false),
            last_sleep_wake: None,
        })
        .unwrap();
        if (t.0 / 1000) % 60 == 0 {
            c.heartbeat().unwrap();
        }
        t = UtcMillis(t.0 + 15_000);
    }
    c.reconcile_all(IngestTrigger::Startup).unwrap();
    c.rebuild().unwrap();
    let reader = || tracr_app::Reader::open(&data).unwrap();
    let day = || reader().day_agents("2026-09-28").unwrap();
    let agents_csv =
        || tracr_app::export::agent_sessions_csv(&reader(), "2026-09-28", "2026-09-28").unwrap();
    let before = day();
    let agents_before = agents_csv();
    assert_eq!(
        (before.human.counted_ms, before.human.unknown_ms),
        (10 * 60_000, 5 * 60_000)
    );
    let window = before
        .human
        .atoms
        .iter()
        .find(|x| x.status == "unknown")
        .unwrap()
        .clone();

    let req = |op: &str, target: Option<&str>, revokes: Option<&str>| CorrectionRequest {
        op: op.into(),
        start: Some(window.start),
        end: Some(window.end),
        target: target.map(str::to_owned),
        revokes: revokes.map(str::to_owned),
        ui_op: Some("interval_panel".into()),
        reason: None,
    };
    let k1 = c.correct(&req("confirm_work", None, None)).unwrap();
    c.correct(&req("set_target", Some("category:meeting"), None))
        .unwrap();
    let after = day();
    assert_eq!(
        (after.human.counted_ms, after.human.unknown_ms),
        (15 * 60_000, 0)
    );
    assert_eq!(
        after.human.counted_by_target.get("Meeting"),
        Some(&(5 * 60_000)),
        "{:?} {:?}",
        after.human.counted_by_target,
        after
            .human
            .atoms
            .iter()
            .map(|x| (x.start, x.status.clone(), x.attribution.clone()))
            .collect::<Vec<_>>()
    );
    let confirmed = after
        .human
        .atoms
        .iter()
        .find(|x| x.start == window.start)
        .unwrap();
    assert_eq!(confirmed.duration_basis, "user_asserted");
    assert_eq!(
        confirmed.candidate_status.as_deref(),
        Some("unknown"),
        "the derivation underneath is kept"
    );
    assert_eq!(confirmed.decided_by.as_deref(), Some(k1.as_str()));
    assert_eq!(
        agents_csv(),
        agents_before,
        "INV-5: agent records unchanged by human-time corrections"
    );

    // Undo: revoke the confirmation; it stays in history as revoked.
    c.correct(&CorrectionRequest {
        start: None,
        end: None,
        ..req("revoke", None, Some(&k1))
    })
    .unwrap();
    let undone = day();
    assert_eq!(
        (undone.human.counted_ms, undone.human.unknown_ms),
        (10 * 60_000, 5 * 60_000)
    );
    let status: Vec<(String, String)> = undone
        .corrections
        .iter()
        .map(|x| (x.op.clone(), x.status.clone()))
        .collect();
    assert!(
        status.contains(&("confirm_work".into(), "revoked".into())),
        "{status:?}"
    );
    assert!(status.contains(&("revoke".into(), "effective".into())));
    c.end("test done").unwrap();
}

/// S2.2 end to end: a timer and a retroactive entry on a day without
/// agents (walkthrough A shape); edit and delete are new revisions; agent
/// records never change (INV-5).
#[test]
fn timer_and_manual_entries_count_as_user_asserted_time() {
    use std::sync::Arc;
    use tracr_app::manual::ManualRequest;
    use tracr_platform::ManualClock;

    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let at = |hhmm: &str| UtcMillis::parse_rfc3339(&tracr_testkit::collector::at(hhmm)).unwrap();
    let clock = Arc::new(ManualClock::new(at("08:30")));
    let app = App::open_writer(&data, Box::new(clock.clone())).unwrap();
    let mut c = Collector::begin(app, "test", true).unwrap();
    let req = |op: &str| ManualRequest {
        op: op.into(),
        id: None,
        start: None,
        end: None,
        target: None,
        note: None,
    };
    let timer = c
        .manual(&ManualRequest {
            target: Some("other:TRACR-12 design".into()),
            ..req("start_timer")
        })
        .unwrap();
    clock.set(at("09:45"));
    c.manual(&req("stop_timer")).unwrap();
    clock.set(at("14:05"));
    let meeting = c
        .manual(&ManualRequest {
            start: Some(at("13:00").0),
            end: Some(at("14:00").0),
            target: Some("category:meeting".into()),
            ..req("add")
        })
        .unwrap();
    let day = || {
        tracr_app::Reader::open(&data)
            .unwrap()
            .day_agents("2026-09-28")
            .unwrap()
    };
    let d = day();
    assert_eq!(d.human.counted_ms, 135 * 60_000, "walkthrough A: 75 + 60");
    assert_eq!(d.human.unknown_ms, 0, "blank stays blank");
    assert_eq!(
        d.human.counted_by_target.get("TRACR-12 design"),
        Some(&(75 * 60_000))
    );
    assert_eq!(
        d.human.counted_by_target.get("Meeting"),
        Some(&(60 * 60_000))
    );
    let bases: Vec<&str> = d
        .human
        .atoms
        .iter()
        .map(|a| a.duration_basis.as_str())
        .collect();
    assert_eq!(bases, vec!["timer_measured", "user_asserted"]);
    assert_eq!(d.manual_entries.len(), 2);
    assert_eq!(
        d.human.atoms[0].manual_entry.as_deref(),
        Some(timer.as_str())
    );

    // Edit shortens the meeting; delete removes the timer. Both are revisions.
    c.manual(&ManualRequest {
        id: Some(meeting.clone()),
        start: Some(at("13:00").0),
        end: Some(at("13:30").0),
        target: Some("category:meeting".into()),
        ..req("edit")
    })
    .unwrap();
    c.manual(&ManualRequest {
        id: Some(timer),
        ..req("delete")
    })
    .unwrap();
    let d = day();
    assert_eq!(d.human.counted_ms, 30 * 60_000);
    assert_eq!(d.manual_entries.len(), 1);

    // A second timer start stops a running one (at most one runs).
    clock.set(at("15:00"));
    c.manual(&req("start_timer")).unwrap();
    clock.set(at("15:10"));
    c.manual(&req("start_timer")).unwrap();
    clock.set(at("15:20"));
    let d = day();
    assert_eq!(d.manual_entries.iter().filter(|m| m.running).count(), 1);
    c.rebuild().unwrap();
    assert_eq!(
        day().human.counted_ms,
        (30 + 20) * 60_000,
        "the running timer counts up to now"
    );
    c.end("test done").unwrap();
}

/// S2.3 end to end: review freezes the day; later changes show as a
/// discrepancy; dismiss is per difference; accept creates r2; a full
/// rebuild (renormalization, E-2) changes nothing reviewed.
#[test]
fn review_freezes_the_day_and_differences_show_as_discrepancies() {
    use std::sync::Arc;
    use tracr_app::correct::CorrectionRequest;
    use tracr_platform::ManualClock;

    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let root = dir.path().join("projects");
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(&root).unwrap();
    let at = |hhmm: &str| UtcMillis::parse_rfc3339(&tracr_testkit::collector::at(hhmm)).unwrap();
    let clock = Arc::new(ManualClock::new(at("08:55")));
    let mut app = App::open_writer(&data, Box::new(clock.clone())).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    let mut c = Collector::begin(app, "test", true).unwrap();
    let mut a = ClaudeSession::new(A);
    let mut b = ClaudeSession::new(B);
    write_lines(
        &transcript(&root, A),
        &[
            a.prompt("09:00"),
            a.assistant("09:01", "m1", 1),
            a.prompt("09:10"),
        ],
    );
    write_lines(&transcript(&root, B), &[b.prompt("09:15")]);
    let mut t = at("08:55");
    while t <= at("09:20") {
        clock.set(t);
        c.sample(&DeviceSample {
            at: t,
            idle_ms: Some(1_000),
            locked: Some(false),
            last_sleep_wake: None,
        })
        .unwrap();
        if (t.0 / 1000) % 60 == 0 {
            c.heartbeat().unwrap();
        }
        t = UtcMillis(t.0 + 15_000);
    }
    c.reconcile_all(IngestTrigger::Startup).unwrap();
    c.rebuild().unwrap();
    // Review after the collector stopped looking at the day.
    c.end("test done").unwrap();
    let fixed = || Box::new(clock.clone());
    let mut app = App::open_writer(&data, fixed()).unwrap();
    let day = |app: &App| {
        let _ = app;
        tracr_app::Reader::open(&data)
            .unwrap()
            .day_agents("2026-09-28")
            .unwrap()
    };

    let d = day(&app);
    assert!(d.review.is_none() && d.quality.provisional);
    app.review_day("2026-09-28", None).unwrap();
    let d = day(&app);
    let r1 = d.review.as_ref().expect("reviewed");
    assert_eq!(
        (r1.rev, r1.snapshot.counted_ms, r1.snapshot.unknown_ms),
        (1, 10 * 60_000, 5 * 60_000)
    );
    assert!(d.discrepancy.is_none());
    assert!(!d.quality.provisional, "reviewed and nothing differs");

    // A correction after review: the revision stays, a discrepancy shows.
    let window = d
        .human
        .atoms
        .iter()
        .find(|x| x.status == "unknown")
        .unwrap()
        .clone();
    let k = app
        .correct(&CorrectionRequest {
            op: "confirm_work".into(),
            start: Some(window.start),
            end: Some(window.end),
            target: None,
            revokes: None,
            ui_op: None,
            reason: None,
        })
        .unwrap();
    app.update_derived().unwrap();
    let d = day(&app);
    assert_eq!(
        d.review.as_ref().unwrap().snapshot.counted_ms,
        10 * 60_000,
        "r1 never changes"
    );
    let disc = d.discrepancy.clone().expect("discrepancy");
    assert_eq!(
        (disc.counted_delta_ms, disc.unknown_delta_ms),
        (5 * 60_000, -5 * 60_000)
    );
    assert!(d.quality.provisional);

    // Dismiss keeps r1 for exactly this difference.
    app.dismiss_discrepancy("2026-09-28", &disc.fingerprint)
        .unwrap();
    assert!(day(&app).discrepancy.is_none());

    // A different change (undo) shows again; accept needs a reason and creates r2.
    app.correct(&CorrectionRequest {
        op: "mark_non_work".into(),
        start: Some(window.start),
        end: Some(window.end),
        target: None,
        revokes: None,
        ui_op: None,
        reason: Some(format!("instead of {k}")),
    })
    .unwrap();
    app.update_derived().unwrap();
    let disc = day(&app).discrepancy.expect("a new difference shows again");
    assert_eq!(disc.non_work_delta_ms, 5 * 60_000);
    assert!(
        app.review_day("2026-09-28", None).is_err(),
        "r2 needs a reason"
    );
    app.review_day("2026-09-28", Some("break confirmed"))
        .unwrap();
    let d = day(&app);
    assert_eq!(d.review.as_ref().unwrap().rev, 2);
    assert!(d.discrepancy.is_none());

    // E-2: a full rebuild (renormalization) leaves the reviewed day as it is.
    app.rebuild().unwrap();
    let d = day(&app);
    assert_eq!(d.review.as_ref().unwrap().rev, 2);
    assert!(d.discrepancy.is_none(), "same evidence, same resolved day");

    // The timesheet exports the reviewed revision (worklog time).
    let csv = tracr_app::export::timesheet_csv(
        &tracr_app::Reader::open(&data).unwrap(),
        "2026-09-28",
        "2026-09-28",
    )
    .unwrap();
    assert!(
        csv.lines().skip(1).all(|l| l.contains(",reviewed r2,")),
        "{csv}"
    );
    assert!(
        csv.contains(",non_work,"),
        "the break of r2 is exported as non-work"
    );
}

/// Adding a folder stops the collector first. That must not wait for the whole
/// first import, and nothing may be lost by stopping it (T-0047).
#[test]
fn a_stopped_import_and_rebuild_go_on_at_the_next_start() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let (_dir, data, root, _) = setup();
    for i in 0..20 {
        let id = format!("cccccccc-0000-4000-8000-{i:012}");
        let mut s = ClaudeSession::new(&id);
        let lines = [s.prompt("10:00"), s.assistant("10:01", &format!("c{i}"), 1)];
        write_lines(&transcript(&root, &id), &lines);
    }
    let days = || tracr_app::Reader::open(&data).unwrap().days();
    let begin = |flag: &Arc<AtomicBool>| {
        let app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
        Collector::begin(app.cancel_with(flag.clone()), "test", true).unwrap()
    };

    let stop = Arc::new(AtomicBool::new(true));
    let mut c = begin(&stop);
    assert_eq!(c.reconcile_all(IngestTrigger::Startup).unwrap(), 0);
    assert!(c.status_handle().lock().unwrap().import.is_none());
    // Not finished is an error, and nothing is installed.
    assert!(c.rebuild().is_err());
    assert!(days().is_err());
    c.end("stopped").unwrap();

    let go = Arc::new(AtomicBool::new(false));
    let mut c = begin(&go);
    assert!(c.reconcile_all(IngestTrigger::Startup).unwrap() >= 42);
    assert_eq!(c.rebuild().unwrap(), 21);
    // A later full rebuild that is stopped leaves the finished days alone.
    go.store(true, Ordering::SeqCst);
    c.end("done").unwrap();
    let mut app = App::open_writer(&data, Box::new(SystemClock))
        .unwrap()
        .cancel_with(go);
    assert!(app.rebuild().is_err());
    assert_eq!(days().unwrap().days.len(), 1);
}
