//! Bindings and issue suggestions (S3.2, T-0023): a binding says what a
//! session or repository is for. It changes attribution only, never the
//! counted time (TW-09); corrections still win (attribution §5); bindings
//! that disagree are conflicting; a rejected suggestion stays rejected
//! until the user takes the rejection back (T-0035). The session sheet binds
//! a session or its repository to any target and changes a binding with an
//! end and a bind at one instant (T-0040).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use tempfile::TempDir;
use tracr_app::bindings::{BindingOp, Subject};
use tracr_app::correct::CorrectionRequest;
use tracr_app::day::DayAgents;
use tracr_app::projects::ProjectOp;
use tracr_app::runtime::Collector;
use tracr_app::{App, Reader, RootKind};
use tracr_core::device::DeviceSample;
use tracr_core::evidence::IngestTrigger;
use tracr_core::time::UtcMillis;
use tracr_platform::ManualClock;
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::write_lines;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const DAY: &str = "2026-09-28";
const MIN: i64 = 60_000;

fn at(hhmm: &str) -> UtcMillis {
    UtcMillis::parse_rfc3339(&tracr_testkit::collector::at(hhmm)).unwrap()
}

fn repo(base: &Path, name: &str) -> String {
    let dir = base.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    for args in [
        vec!["init", "-q"],
        vec![
            "remote",
            "add",
            "origin",
            &format!("https://github.com/example/{name}.git"),
        ],
    ] {
        assert!(
            Command::new("git")
                .args(&args)
                .current_dir(&dir)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    dir.to_string_lossy().into_owned()
}

struct Setup {
    _dir: TempDir,
    data: PathBuf,
    c: Collector,
    clock: Arc<ManualClock>,
    /// The key of the project "Shop relaunch"; no repository is mapped to it.
    project: String,
}

impl Setup {
    fn view(&self) -> DayAgents {
        Reader::open(&self.data).unwrap().day_agents(DAY).unwrap()
    }

    fn op(&mut self, op: BindingOp) -> anyhow::Result<String> {
        self.c.binding_op(&op)
    }
}

/// Session A in repository `example/shop` on branch `tracr-12-checkout`:
/// prompts 09:00, 09:05, 09:10, so 09:00–09:10 is inferred work.
fn setup() -> Setup {
    let dir = TempDir::new().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let data = base.join("data");
    let root = base.join("projects");
    let code = base.join("code");
    std::fs::create_dir_all(&root).unwrap();
    let clock = Arc::new(ManualClock::new(at("08:55")));
    let mut app = App::open_writer(&data, Box::new(clock.clone())).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    std::fs::create_dir_all(&code).unwrap();
    app.add_root(RootKind::Repository, &code).unwrap();
    let project = app
        .project_op(&ProjectOp::Create {
            name: "Shop relaunch".into(),
        })
        .unwrap();
    let mut c = Collector::begin(app, "test", true).unwrap();
    let mut a = ClaudeSession::new(A);
    a.cwd = repo(&code, "shop");
    a.branch = "tracr-12-checkout".into();
    write_lines(
        &root.join("-code-shop").join(format!("{A}.jsonl")),
        &[a.prompt("09:00"), a.prompt("09:05"), a.prompt("09:10")],
    );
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
    c.probe_git().unwrap();
    c.rebuild().unwrap();
    Setup {
        _dir: dir,
        data,
        c,
        clock,
        project: format!("project:{project}"),
    }
}

fn work(v: &DayAgents) -> Vec<(i64, i64, String, String, Vec<String>)> {
    v.human
        .atoms
        .iter()
        .filter(|x| x.status == "work")
        .map(|x| {
            let a = x.attribution.as_ref().unwrap();
            (
                (x.start - at("09:00").0) / MIN,
                (x.end - at("09:00").0) / MIN,
                a.level.clone(),
                a.state.clone(),
                a.labels.clone(),
            )
        })
        .collect()
}

fn bind(subject: Subject, target: &str, from: &str) -> BindingOp {
    BindingOp::Bind {
        subject,
        target: target.into(),
        valid_from: Some(at(from).0),
    }
}

fn session() -> Subject {
    Subject::Session(A.into())
}

fn repository(v: &DayAgents) -> Subject {
    Subject::Repository(v.sessions[0].repository.clone().expect("repository"))
}

#[test]
fn a_branch_key_is_suggested_and_counts_only_once_accepted() {
    let mut s = setup();
    let v = s.view();
    assert_eq!(v.human.counted_ms, 10 * MIN);
    // Structural attribution: the repository.
    assert_eq!(
        work(&v),
        vec![(
            0,
            10,
            "repository".into(),
            "confirmed".into(),
            vec!["example/shop".into()]
        )]
    );
    let sess = &v.sessions[0];
    assert_eq!(sess.suggestions.len(), 1);
    assert_eq!(sess.suggestions[0].target, "other:TRACR-12");
    assert_eq!(sess.suggestions[0].evidence, "branch:tracr-12-checkout");
    assert!(sess.bound_to.is_empty());
    assert!(
        !v.human.counted_by_target.contains_key("TRACR-12"),
        "a suggestion does not count"
    );

    // Accepting binds the session from its first evidence.
    s.clock.set(at("09:30"));
    s.op(bind(session(), "other:TRACR-12", "09:00")).unwrap();
    let v = s.view();
    assert_eq!(
        v.human.counted_ms,
        10 * MIN,
        "a binding never changes counted time"
    );
    assert_eq!(
        work(&v),
        vec![(
            0,
            10,
            "binding".into(),
            "confirmed".into(),
            vec!["TRACR-12".into()]
        )]
    );
    assert_eq!(v.human.counted_by_target.get("TRACR-12"), Some(&(10 * MIN)));
    assert_eq!(v.sessions[0].bound_to, ["other:TRACR-12"]);
    assert!(
        v.sessions[0].suggestions.is_empty(),
        "bound, so no longer suggested"
    );
}

#[test]
fn a_rejected_suggestion_is_not_suggested_again() {
    let mut s = setup();
    s.clock.set(at("09:30"));
    s.op(BindingOp::Reject {
        subject: session(),
        target: "other:TRACR-12".into(),
    })
    .unwrap();
    assert!(s.view().sessions[0].suggestions.is_empty());
    // A full rebuild (reindexing) does not bring it back (AT-05).
    s.c.rebuild().unwrap();
    assert!(s.view().sessions[0].suggestions.is_empty());
    // The repository attribution is untouched.
    assert_eq!(work(&s.view())[0].2, "repository");
}

fn reject() -> BindingOp {
    BindingOp::Reject {
        subject: session(),
        target: "other:TRACR-12".into(),
    }
}

fn unreject() -> BindingOp {
    BindingOp::Unreject {
        subject: session(),
        target: "other:TRACR-12".into(),
    }
}

/// The targets suggested for the session now.
fn suggested(s: &Setup) -> Vec<String> {
    let v = s.view();
    v.sessions[0]
        .suggestions
        .iter()
        .map(|x| x.target.clone())
        .collect()
}

#[test]
fn a_rejection_can_be_taken_back_and_made_again() {
    let mut s = setup();
    let before = s.view();
    s.clock.set(at("09:30"));
    assert!(s.op(unreject()).is_err(), "nothing is rejected yet");
    s.op(reject()).unwrap();
    assert!(suggested(&s).is_empty());

    s.clock.set(at("09:31"));
    s.op(unreject()).unwrap();
    assert_eq!(suggested(&s), ["other:TRACR-12"]);
    // The same after a full rebuild, and no time or attribution moved.
    s.c.rebuild().unwrap();
    assert_eq!(suggested(&s), ["other:TRACR-12"]);
    let v = s.view();
    assert_eq!(v.human.counted_ms, before.human.counted_ms);
    assert_eq!(work(&v), work(&before));
    assert!(s.op(unreject()).is_err(), "already taken back");

    s.clock.set(at("09:32"));
    s.op(reject()).unwrap();
    s.c.rebuild().unwrap();
    assert!(suggested(&s).is_empty());

    // Both rejections are on record; only the second one stands.
    let config = Reader::open(&s.data).unwrap().binding_config().unwrap();
    let times: Vec<(i64, Option<i64>)> = config
        .rejected
        .iter()
        .map(|r| (r.at, r.taken_back_at))
        .collect();
    assert_eq!(
        times,
        [(at("09:30").0, Some(at("09:31").0)), (at("09:32").0, None)]
    );
}

#[test]
fn taking_back_one_rejection_leaves_the_others() {
    let mut s = setup();
    s.clock.set(at("09:30"));
    let other = Subject::Session("bbbbbbbb-2222-4222-8222-222222222222".into());
    s.op(reject()).unwrap();
    s.op(BindingOp::Reject {
        subject: other.clone(),
        target: "other:TRACR-12".into(),
    })
    .unwrap();
    s.op(unreject()).unwrap();
    let config = Reader::open(&s.data).unwrap().binding_config().unwrap();
    assert!(!config.is_rejected(&session(), "other:TRACR-12"));
    assert!(config.is_rejected(&other, "other:TRACR-12"));
}

#[test]
fn a_correction_wins_over_a_binding_and_an_end_stops_it() {
    let mut s = setup();
    s.clock.set(at("09:30"));
    let id = s.op(bind(session(), "other:TRACR-12", "09:00")).unwrap();
    // The user says 09:00–09:05 was a meeting: the correction wins there.
    s.c.correct(&CorrectionRequest {
        op: "set_target".into(),
        start: Some(at("09:00").0),
        end: Some(at("09:05").0),
        target: Some("category:meeting".into()),
        revokes: None,
        ui_op: None,
        reason: None,
    })
    .unwrap();
    let v = s.view();
    assert_eq!(
        work(&v),
        vec![
            (
                0,
                5,
                "explicit".into(),
                "confirmed".into(),
                vec!["Meeting".into()]
            ),
            (
                5,
                10,
                "binding".into(),
                "confirmed".into(),
                vec!["TRACR-12".into()]
            ),
        ]
    );
    // Ending the binding at 09:05 hands the rest back to the repository.
    s.op(BindingOp::End {
        id,
        at: Some(at("09:05").0),
    })
    .unwrap();
    let v = s.view();
    assert_eq!(work(&v)[1].2, "repository");
    assert_eq!(v.human.counted_ms, 10 * MIN);
}

#[test]
fn a_session_and_a_repository_bound_to_different_targets_conflict() {
    let mut s = setup();
    s.clock.set(at("09:30"));
    let v = s.view();
    s.op(bind(session(), "other:TRACR-12", "09:00")).unwrap();
    s.op(bind(repository(&v), "category:review", "08:00"))
        .unwrap();
    let v = s.view();
    let w = work(&v);
    assert_eq!(
        (w[0].2.as_str(), w[0].3.as_str()),
        ("binding", "conflicting")
    );
    // Conflicting time counts, but for no target (attribution §3).
    assert_eq!(v.human.counted_ms, 10 * MIN);
    assert!(!v.human.counted_by_target.contains_key("TRACR-12"));
    assert!(!v.human.counted_by_target.contains_key("Review"));
    assert_eq!(
        v.human.counted_by_target.get("conflicting"),
        Some(&(10 * MIN))
    );
}

#[test]
fn a_binding_that_starts_later_leaves_earlier_time_alone() {
    let mut s = setup();
    s.clock.set(at("09:30"));
    s.op(bind(session(), "other:TRACR-12", "09:05")).unwrap();
    let w = work(&s.view());
    assert_eq!(w.len(), 2, "{w:?}");
    assert_eq!(w[0].2, "repository");
    assert_eq!((w[1].0, w[1].2.as_str()), (5, "binding"));
    // A binding in the future is refused.
    assert!(s.op(bind(session(), "other:TRACR-13", "10:00")).is_err());
}

#[test]
fn another_sessions_binding_does_not_cut_this_time() {
    let mut s = setup();
    s.clock.set(at("09:30"));
    s.c.review(DAY, None).unwrap();
    // A binding of a session that has nothing to do with this work starts
    // and ends in the middle of it.
    let other = Subject::Session("bbbbbbbb-2222-4222-8222-222222222222".into());
    let id = s.op(bind(other, "other:TRACR-99", "09:03")).unwrap();
    s.op(BindingOp::End {
        id,
        at: Some(at("09:04").0),
    })
    .unwrap();
    let v = s.view();
    let w = work(&v);
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!((w[0].0, w[0].1), (0, 10));
    assert!(
        v.discrepancy.is_none(),
        "nothing about the reviewed day changed"
    );
}

#[test]
fn a_part_between_two_prompts_keeps_the_repository() {
    let mut s = setup();
    s.clock.set(at("09:30"));
    // Ended at 09:03 and bound again at 09:04: 09:03-09:04 has no prompt.
    let id = s.op(bind(session(), "other:TRACR-12", "09:00")).unwrap();
    s.op(BindingOp::End {
        id,
        at: Some(at("09:03").0),
    })
    .unwrap();
    s.op(bind(session(), "other:TRACR-12", "09:04")).unwrap();
    let w = work(&s.view());
    let levels: Vec<(i64, i64, &str)> = w.iter().map(|x| (x.0, x.1, x.2.as_str())).collect();
    assert_eq!(
        levels,
        [(0, 3, "binding"), (3, 4, "repository"), (4, 10, "binding")]
    );
}

/// `(from minute, to minute, level, label)` of the work.
fn parts(s: &Setup) -> Vec<(i64, i64, String, String)> {
    work(&s.view())
        .into_iter()
        .map(|(a, b, level, state, labels)| {
            assert_eq!(state, "confirmed", "{labels:?}");
            (a, b, level, labels.join("|"))
        })
        .collect()
}

fn part(from: i64, to: i64, level: &str, label: &str) -> (i64, i64, String, String) {
    (from, to, level.into(), label.into())
}

#[test]
fn a_session_can_be_bound_to_a_project_or_a_label() {
    for (target, label) in [
        ("project", "Shop relaunch"),
        ("other:Q4 planning", "Q4 planning"),
        ("category:meeting", "Meeting"),
    ] {
        let mut s = setup();
        s.clock.set(at("09:30"));
        let target = if target == "project" {
            s.project.clone()
        } else {
            target.to_owned()
        };
        s.op(bind(session(), &target, "09:00")).unwrap();
        assert_eq!(parts(&s), [part(0, 10, "binding", label)]);
        let v = s.view();
        assert_eq!(v.human.counted_ms, 10 * MIN);
        assert_eq!(v.sessions[0].bound_to, [target]);
    }
}

#[test]
fn a_repository_binding_without_a_start_applies_from_now_on() {
    let mut s = setup();
    let repo = repository(&s.view());
    // Bound at 09:05: the time before stays with the repository itself.
    s.clock.set(at("09:05"));
    s.op(BindingOp::Bind {
        subject: repo,
        target: "category:review".into(),
        valid_from: None,
    })
    .unwrap();
    assert_eq!(
        parts(&s),
        [
            part(0, 5, "repository", "example/shop"),
            part(5, 10, "binding", "Review")
        ]
    );
    let v = s.view();
    assert_eq!(v.human.counted_ms, 10 * MIN);
    assert_eq!(v.sessions[0].bound_to, ["category:review"]);
}

/// What the sheet does to change a binding: end the old one and bind the new
/// one at the same instant.
fn change(s: &mut Setup, id: &str, subject: Subject, target: &str, from: &str) {
    s.op(BindingOp::End {
        id: id.into(),
        at: Some(at(from).0),
    })
    .unwrap();
    s.op(bind(subject, target, from)).unwrap();
}

#[test]
fn changing_a_binding_from_now_on_keeps_the_time_before() {
    for on_repository in [false, true] {
        let mut s = setup();
        s.clock.set(at("09:30"));
        let subject = if on_repository {
            repository(&s.view())
        } else {
            session()
        };
        let id = s
            .op(bind(subject.clone(), "other:TRACR-12", "09:00"))
            .unwrap();
        change(&mut s, &id, subject, "category:review", "09:05");
        // No gap and no conflict: `parts` checks that every part is confirmed.
        assert_eq!(
            parts(&s),
            [
                part(0, 5, "binding", "TRACR-12"),
                part(5, 10, "binding", "Review")
            ]
        );
        assert_eq!(s.view().human.counted_ms, 10 * MIN);
    }
}

#[test]
fn changing_a_binding_from_its_start_replaces_it_and_keeps_the_record() {
    let mut s = setup();
    s.clock.set(at("09:30"));
    let id = s.op(bind(session(), "other:TRACR-12", "09:00")).unwrap();
    change(&mut s, &id, session(), "category:review", "09:00");
    assert_eq!(parts(&s), [part(0, 10, "binding", "Review")]);
    let v = s.view();
    assert_eq!(v.human.counted_ms, 10 * MIN);
    // The old one never applied now, so the day does not list it.
    assert_eq!(v.sessions[0].bound_to, ["category:review"]);
    let config = Reader::open(&s.data).unwrap().binding_config().unwrap();
    assert_eq!(config.bindings.len(), 2);
    assert_eq!(config.bindings[0].valid_to, Some(at("09:00").0));
}

#[test]
fn a_change_whose_second_step_is_refused_can_be_put_back() {
    let mut s = setup();
    s.clock.set(at("09:30"));
    let id = s.op(bind(session(), "other:TRACR-12", "09:00")).unwrap();
    s.op(BindingOp::End {
        id,
        at: Some(at("09:05").0),
    })
    .unwrap();
    // A project ID the backend does not accept.
    assert!(s.op(bind(session(), "project:not valid", "09:05")).is_err());
    assert_eq!(parts(&s)[1], part(5, 10, "repository", "example/shop"));
    s.op(bind(session(), "other:TRACR-12", "09:05")).unwrap();
    assert!(
        parts(&s)
            .iter()
            .all(|p| p.2 == "binding" && p.3 == "TRACR-12")
    );
    assert_eq!(s.view().human.counted_ms, 10 * MIN);
}
