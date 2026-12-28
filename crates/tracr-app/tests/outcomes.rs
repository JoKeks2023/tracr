//! Which tool calls did not go through (T-0053): read on demand.

use serde_json::{Value, json};
use tempfile::TempDir;
use tracr_app::outcomes::{Decider, Outcome};
use tracr_app::{App, Reader, RootKind, SystemClock};
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::write_lines;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const DAY: &str = "2026-09-28";

fn result(
    s: &mut ClaudeSession,
    call: &str,
    error: bool,
    text: &str,
    denial: Option<&str>,
) -> String {
    let mut v: Value = serde_json::from_str(&s.tool_result("09:02", call)).unwrap();
    v["message"]["content"] =
        json!([{"type": "tool_result", "tool_use_id": call, "is_error": error, "content": text}]);
    if let Some(d) = denial {
        v["toolDenialKind"] = json!(d);
    }
    v.to_string()
}

#[test]
fn who_allowed_and_who_stopped_a_call() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let mut a = ClaudeSession::new(A);
    let mut decided = |call: &str, denial: Option<&str>, d: Value| {
        let mut v: Value =
            serde_json::from_str(&result(&mut a, call, denial.is_some(), "x", denial)).unwrap();
        if !d.is_null() {
            v["permissionDecision"] = d;
        }
        v.to_string()
    };
    let auto = json!({"decision": "accept", "source": "config", "reasonType": "classifier"});
    let mut lines = vec![
        decided("t1", None, auto.clone()),
        decided("t1", None, auto.clone()), // copied by a resume: once
        decided("t2", None, auto),
        decided(
            "t3",
            None,
            json!({"decision": "accept", "source": "user_temporary"}),
        ),
        decided(
            "t4",
            None,
            json!({"decision": "accept", "source": "config"}),
        ),
        decided("t5", None, Value::Null), // not stated
        decided(
            "t6",
            Some("automode-blocked"),
            json!({"decision": "reject", "source": "config", "reasonType": "classifier", "classifierCategory": "git_destructive"}),
        ),
        decided(
            "t7",
            Some("permission-rule"),
            json!({"decision": "reject", "source": "config", "reasonType": "safetyCheck"}),
        ),
        decided("t8", Some("user-rejected"), Value::Null),
    ];
    lines.insert(0, a.prompt("09:00"));
    for n in 1..=8 {
        let made = a.assistant("09:01", &format!("t{n}"), 100);
        lines.insert(n, made.replace("toolu_", ""));
    }
    write_lines(&root.join("-x").join(format!("{A}.jsonl")), &lines);
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    let r = Reader::open(&data).unwrap();
    let id = r.day_agents(DAY).unwrap().sessions[0].session_id.clone();
    let o = r.session_outcomes(&id).unwrap();
    let counts: Vec<_> = o
        .decisions
        .iter()
        .map(|d| (d.by, d.allowed, d.stopped))
        .collect();
    assert_eq!(
        counts,
        [
            (Decider::You, 1, 1),
            (Decider::AutoCheck, 2, 1),
            (Decider::Safety, 0, 1),
            (Decider::Other, 1, 0),
        ]
    );
    let stopped: Vec<_> = o
        .stopped
        .iter()
        .map(|s| (s.call.as_str(), s.category.as_deref()))
        .collect();
    assert_eq!(
        stopped,
        [("t6", Some("git_destructive")), ("t7", None), ("t8", None)]
    );

    // The same calls by tool; the next day has none of them.
    let day = r.range_permissions(DAY, DAY).unwrap();
    assert_eq!((day.sessions, day.unsupported, day.unreadable), (1, 0, 0));
    let of = |by, allowed| -> u32 {
        let same = day
            .decided
            .iter()
            .filter(|d| d.by == by && d.allowed == allowed);
        same.map(|d| d.calls).sum()
    };
    assert_eq!((of(Decider::You, true), of(Decider::You, false)), (1, 1));
    assert_eq!(
        (of(Decider::AutoCheck, true), of(Decider::AutoCheck, false)),
        (2, 1)
    );
    assert_eq!(
        (of(Decider::Safety, false), of(Decider::Other, true)),
        (1, 1)
    );
    assert!(day.decided.iter().all(|d| d.tool == "Bash"));
    assert!(
        day.decided
            .iter()
            .any(|d| d.category.as_deref() == Some("git_destructive"))
    );
    let next = r.range_permissions("2026-09-29", "2026-09-29").unwrap();
    assert!(next.decided.is_empty());
}

#[test]
fn failed_blocked_and_refused_calls_are_told_apart() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let mut a = ClaudeSession::new(A);
    let failed = result(&mut a, "t_failed", true, "Exit code 1", None);
    let lines = vec![
        a.prompt("09:00"),
        a.assistant("09:01", "msg_1", 100),
        result(&mut a, "t_ok", false, "\"is_error\":true", None),
        failed.clone(),
        failed, // copied by a resume: once
        result(&mut a, "t_rule", true, "x", Some("permission-rule")),
        result(&mut a, "t_auto", true, "x", Some("automode-blocked")),
        result(&mut a, "t_no", true, "x", Some("user-rejected")),
        result(
            &mut a,
            "t_old_no",
            true,
            "The user doesn't want to proceed with this",
            None,
        ),
    ];
    write_lines(
        &root.join("-Users-dev-project").join(format!("{A}.jsonl")),
        &lines,
    );
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    let r = Reader::open(&data).unwrap();
    let id = r.day_agents(DAY).unwrap().sessions[0].session_id.clone();
    let o = r.session_outcomes(&id).unwrap();
    let got: Vec<(&str, Outcome)> = o
        .calls
        .iter()
        .map(|c| (c.call.as_str(), c.outcome))
        .collect();
    assert_eq!(
        got,
        [
            ("t_failed", Outcome::Failed),
            ("t_rule", Outcome::Blocked),
            ("t_auto", Outcome::Blocked),
            ("t_no", Outcome::Refused),
            ("t_old_no", Outcome::Refused),
        ]
    );
    app.remove_root(RootKind::Provider, &root).unwrap();
    drop(app);
    let o = Reader::open(&data).unwrap().session_outcomes(&id).unwrap();
    assert_eq!((o.calls.len(), o.unreadable), (0, 1));
}

#[test]
fn the_tools_of_a_period_with_how_their_calls_ended() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let mut a = ClaudeSession::new(A);
    let mut call = |at: &str, msg: &str, id: &str, name: &str| {
        let mut v: Value = serde_json::from_str(&a.assistant(at, msg, 10)).unwrap();
        v["message"]["content"] =
            json!([{"type": "tool_use", "id": id, "name": name, "input": {}}]);
        v.to_string()
    };
    let calls = [
        call("09:01", "m1", "t1", "Bash"),
        call("09:01", "m2", "t2", "Bash"),
        call("09:01", "m3", "t3", "Bash"),
        call("09:01", "m4", "t4", "Read"),
    ];
    let failed = result(&mut a, "t1", true, "exit 1", None);
    let mut lines = vec![a.prompt("09:00")];
    lines.extend(calls);
    lines.extend([
        failed.clone(),
        failed, // copied by a resume: once
        result(&mut a, "t2", true, "no", Some("user-rejected")),
        result(&mut a, "t3", false, "ok", None),
        result(&mut a, "t4", true, "no", Some("automode-blocked")),
    ]);
    write_lines(
        &root.join("-Users-dev-project").join(format!("{A}.jsonl")),
        &lines,
    );
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    let r = Reader::open(&data).unwrap();

    let all = r.range_tools("2026-09-27", DAY).unwrap();
    assert_eq!((all.sessions, all.unsupported, all.unreadable), (1, 0, 0));
    assert_eq!(all.days, ["2026-09-27", DAY]);
    assert_eq!(all.tools.len(), 2);
    let bash = &all.tools[0];
    assert_eq!((bash.name.as_str(), bash.calls, bash.known), ("Bash", 3, 3));
    assert_eq!((bash.failed, bash.blocked, bash.refused), (1, 0, 1));
    assert_eq!(bash.days, [0, 3]);
    assert_eq!((bash.timed, bash.median_ms), (3, Some(60_000)));
    assert_eq!((bash.session_count, bash.sessions[0].calls), (1, 3));
    assert_eq!(
        (bash.sessions[0].failed, bash.sessions[0].day.as_str()),
        (1, DAY)
    );
    assert_eq!((all.tools[1].blocked, all.tools[1].failed), (1, 0));
    assert!(
        r.range_tools("2026-09-27", "2026-09-27")
            .unwrap()
            .tools
            .is_empty()
    );
}
