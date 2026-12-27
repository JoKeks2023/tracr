//! The hook runs of a session (T-0069): read on demand.

use serde_json::{Value, json};
use std::path::Path;
use tempfile::TempDir;
use tracr_app::{App, Reader, RootKind, SystemClock};
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::write_lines;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const B: &str = "bbbbbbbb-2222-4222-8222-222222222222";
const DAY: &str = "2026-09-28";

/// A record of the session with these fields instead of a prompt's.
fn record(s: &mut ClaudeSession, fields: Value) -> String {
    let mut v: Value = serde_json::from_str(&s.prompt("09:01")).unwrap();
    for k in ["message", "promptSource", "turnOrigin", "origin"] {
        v.as_object_mut().unwrap().remove(k);
    }
    for (k, x) in fields.as_object().unwrap() {
        v[k] = x.clone();
    }
    v.to_string()
}

/// A run with its own record; `name` is `Event` or `Event:matched`.
fn ran(s: &mut ClaudeSession, id: &str, name: &str, command: &str, exit: i64, ms: u64) -> String {
    let kind = if exit == 0 {
        "hook_success"
    } else {
        "hook_non_blocking_error"
    };
    let event = name.split(':').next().unwrap();
    record(
        s,
        json!({"type": "attachment", "attachment": {
            "type": kind, "hookEvent": event, "hookName": name, "toolUseID": id, "command": command,
            "exitCode": exit, "durationMs": ms, "stdout": "OUTPUT", "stderr": "OUTPUT", "content": "OUTPUT",
        }}),
    )
}

fn stopped(s: &mut ClaudeSession, id: &str, infos: Value, errors: Value) -> String {
    let count = infos.as_array().unwrap().len();
    record(
        s,
        json!({"type": "system", "subtype": "stop_hook_summary", "toolUseID": id, "hookCount": count,
            "hookInfos": infos, "hookErrors": errors, "hookAdditionalContext": []}),
    )
}

fn import(data: &Path, root: &Path) -> App {
    let mut app = App::open_writer(data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, root).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    app
}

#[test]
fn runs_failures_and_durations_per_hook() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let project = root.join("-Users-dev-project");
    let mut a = ClaudeSession::new(A);
    const FMT: &str = "KEY=SECRET /srv/PRIVATE/fmt.sh --ARGUMENT";
    const LINT: &str = "'/srv/PRIVATE/lint' --ARGUMENT";
    let first = ran(&mut a, "t1", "PostToolUse:Edit", FMT, 0, 100);
    let mut lines = vec![
        a.prompt("09:00"),
        first.clone(),
        first, // copied by a resume: once
        ran(&mut a, "t2", "PostToolUse:Edit", FMT, 0, 300),
        ran(&mut a, "t2", "PostToolUse:Edit", LINT, 127, 50),
        ran(&mut a, "p1", "UserPromptSubmit", "/srv/PRIVATE/ask", 1, 7),
    ];
    // What comes with a run is no run, and an unknown kind is only counted.
    for kind in [
        "hook_additional_context",
        "hook_system_message",
        "hook_permission_decision",
        "hook_unheard_of",
    ] {
        lines.push(record(
            &mut a,
            json!({"type": "attachment", "attachment": {"type": kind, "hookEvent": "PostToolUse", "hookName": "PostToolUse:Edit", "toolUseID": "t1"}}),
        ));
    }
    let infos = json!([
        {"command": "/srv/PRIVATE/a.sh", "durationMs": 1000},
        {"command": "/srv/PRIVATE/b.sh", "durationMs": 20},
        {"command": "/srv/PRIVATE/other/b.sh"},
        {"command": "PROMPT text", "promptText": "PROMPT text", "durationMs": 5},
    ]);
    lines.extend([
        stopped(&mut a, "s1", infos.clone(), json!([])),
        // One failed: its own record and the summary are the same run.
        ran(&mut a, "s2", "Stop", "/srv/PRIVATE/a.sh", 2, 3000),
        stopped(&mut a, "s2", infos.clone(), json!(["OUTPUT"])),
        // An error that no record assigns to a hook: nobody's outcome is known.
        stopped(&mut a, "s3", infos, json!(["OUTPUT"])),
        a.assistant("09:03", "msg_1", 100),
    ]);
    // Copied from another session, whose run it stays.
    let mut b = ClaudeSession::new(B);
    lines.push(ran(&mut b, "t9", "PostToolUse:Edit", FMT, 0, 9999));
    write_lines(&project.join(format!("{A}.jsonl")), &lines);
    let mut sub = ClaudeSession::new(A);
    sub.uuid_prefix = "cccccccc".into();
    let lines: Vec<String> = [
        sub.prompt("09:01"),
        ran(&mut sub, "t3", "PostToolUse:Edit", FMT, 0, 200),
    ]
    .iter()
    .map(|l| {
        let mut v: Value = serde_json::from_str(l).unwrap();
        v["isSidechain"] = json!(true);
        v["agentId"] = json!("abc123");
        v.to_string()
    })
    .collect();
    let sub_file = project.join(A).join("subagents/agent-abc123.jsonl");
    write_lines(&sub_file, &lines);

    let app = import(&data, &root);
    drop(app);
    let r = Reader::open(&data).unwrap();
    let id = r.day_agents(DAY).unwrap().sessions[0].session_id.clone();
    let h = r.session_hook_runs(&id).unwrap();
    assert_eq!((h.supported, h.other, h.unreadable), (true, 1, 0));
    let got: Vec<_> = h
        .hooks
        .iter()
        .map(|h| {
            (
                (h.name.as_str(), h.program.as_deref(), h.number),
                (h.runs, h.failed, h.unknown),
                (h.timed, h.total_ms, h.longest_ms),
            )
        })
        .collect();
    let edit = "PostToolUse:Edit";
    assert_eq!(
        got,
        [
            (
                ("Stop", Some("a.sh"), None),
                (3, 1, 1),
                (3, Some(5000), Some(3000))
            ),
            (
                (edit, Some("fmt.sh"), None),
                (3, 0, 0),
                (3, Some(600), Some(300))
            ),
            (
                ("Stop", Some("b.sh"), Some(1)),
                (3, 0, 1),
                (3, Some(60), Some(20))
            ),
            (
                (edit, Some("lint"), None),
                (1, 1, 0),
                (1, Some(50), Some(50))
            ),
            (
                ("Stop", Some("prompt"), None),
                (3, 0, 1),
                (3, Some(15), Some(5))
            ),
            (
                ("UserPromptSubmit", None, None),
                (1, 1, 0),
                (1, Some(7), Some(7))
            ),
            // No duration: neither how long it took nor how it ended is known.
            (("Stop", Some("b.sh"), Some(2)), (3, 0, 3), (0, None, None)),
        ]
    );
    // The same runs over a period, and none on the day before.
    let range = r.range_hooks("2026-09-27", DAY).unwrap();
    assert_eq!((range.sessions, range.other, range.unreadable), (1, 1, 0));
    assert_eq!(range.hooks, h.hooks);
    let before = r.range_hooks("2026-09-27", "2026-09-27").unwrap();
    assert!(before.hooks.is_empty());
    let all = serde_json::to_string(&(&h, &range)).unwrap();
    for word in [
        "OUTPUT", "SECRET", "PRIVATE", "ARGUMENT", "PROMPT", "/srv", "ask",
    ] {
        assert!(!all.contains(word), "{word} left the module");
    }

    // A transcript that is gone is said, not passed over.
    std::fs::rename(&sub_file, dir.path().join("gone.jsonl")).unwrap();
    let h = r.session_hook_runs(&id).unwrap();
    assert_eq!((h.hooks[1].runs, h.unreadable), (2, 1));
}

#[test]
fn a_session_without_hooks_has_none() {
    let dir = TempDir::new().unwrap();
    let (data, root) = (dir.path().join("data"), dir.path().join("projects"));
    let mut a = ClaudeSession::new(A);
    let lines = [a.prompt("09:00"), a.assistant("09:01", "msg_1", 100)];
    write_lines(&root.join("-x").join(format!("{A}.jsonl")), &lines);
    drop(import(&data, &root));
    let r = Reader::open(&data).unwrap();
    let id = r.day_agents(DAY).unwrap().sessions[0].session_id.clone();
    let h = r.session_hook_runs(&id).unwrap();
    assert_eq!((h.supported, h.hooks.len(), h.other), (true, 0, 0));
}
