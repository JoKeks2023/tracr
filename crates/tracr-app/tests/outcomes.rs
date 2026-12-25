//! Which tool calls did not go through (T-0053): read on demand.

use serde_json::{Value, json};
use tempfile::TempDir;
use tracr_app::outcomes::Outcome;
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
