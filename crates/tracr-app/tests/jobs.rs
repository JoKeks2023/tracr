//! Background jobs of a running session (T-0065).

use std::io::Write;

use serde_json::{Value, json};
use tempfile::TempDir;
use tracr_app::jobs::{Job, JobKind};
use tracr_app::{App, Reader, RootKind, SystemClock};
use tracr_core::time::UtcMillis;
use tracr_testkit::claude::ClaudeSession;
use tracr_testkit::write_lines;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";

fn call(a: &mut ClaudeSession, hhmm: &str, msg: &str, id: &str, what: &str) -> String {
    let mut v: Value = serde_json::from_str(&a.assistant(hhmm, msg, 10)).unwrap();
    v["message"]["content"] = json!([{"type": "tool_use", "id": id, "name": "Bash",
        "input": {"command": "QUAGGA", "description": what, "run_in_background": true}}]);
    v.to_string()
}

fn result(a: &mut ClaudeSession, hhmm: &str, id: &str, r: Value) -> String {
    let mut v: Value = serde_json::from_str(&a.tool_result(hhmm, id)).unwrap();
    v["toolUseResult"] = r;
    v.to_string()
}

fn notice(id: &str, status: &str) -> String {
    format!(
        "<task-notification>\n<task-id>{id}</task-id>\n{status}<summary>x</summary></task-notification>"
    )
}

fn at(hhmm: &str) -> i64 {
    UtcMillis::parse_rfc3339(&tracr_testkit::collector::at(hhmm))
        .unwrap()
        .0
}

#[test]
fn a_job_is_listed_from_its_start_to_its_notice() {
    let dir = TempDir::new().unwrap();
    let (data, home) = (dir.path().join("data"), dir.path().join("home"));
    let mut a = ClaudeSession::new(A);
    let done = "<status>completed</status>";
    // More than the end of the transcript that the last call is read from.
    let filler = json!({"type": "x", "text": "y".repeat(9_000)}).to_string();
    let mut lines = vec![
        a.prompt("09:00"),
        call(&mut a, "09:01", "msg_0", "toolu_0", "Before the restart"),
        result(
            &mut a,
            "09:01",
            "toolu_0",
            json!({"backgroundTaskId": "b0"}),
        ),
        call(&mut a, "09:03", "msg_1", "toolu_1", "Run all tests"),
        result(
            &mut a,
            "09:03",
            "toolu_1",
            json!({"backgroundTaskId": "b1"}),
        ),
        call(&mut a, "09:04", "msg_2", "toolu_2", "Start a server"),
        result(
            &mut a,
            "09:04",
            "toolu_2",
            json!({"backgroundTaskId": "b2"}),
        ),
        result(
            &mut a,
            "09:05",
            "toolu_3",
            json!({"isAsync": true, "agentId": "a1", "description": "Look around"}),
        ),
        // Not in the background.
        result(
            &mut a,
            "09:05",
            "toolu_4",
            json!({"isAsync": false, "agentId": "a2"}),
        ),
    ];
    lines.extend(std::iter::repeat_n(filler, 150));
    let file = home.join("projects/-x").join(format!("{A}.jsonl"));
    write_lines(&file, &lines);
    std::fs::create_dir_all(home.join("sessions")).unwrap();
    let me = std::process::id();
    std::fs::write(
        home.join(format!("sessions/{me}.json")),
        json!({"pid": me, "sessionId": A, "status": "busy", "startedAt": at("09:02")}).to_string(),
    )
    .unwrap();
    let mut app = App::open_writer(&data, Box::new(SystemClock)).unwrap();
    app.add_root(RootKind::Provider, &home.join("projects"))
        .unwrap();
    app.add_root(RootKind::Config, &home).unwrap();
    app.import(&mut |_, _| {}).unwrap();
    app.rebuild().unwrap();
    let look = || -> Vec<Job> {
        let f = Reader::open(&data).unwrap().fleet(at("09:10")).unwrap();
        assert!(!serde_json::to_string(&f).unwrap().contains("QUAGGA"));
        f.latest[0].jobs.clone()
    };
    let ids = |jobs: &[Job]| jobs.iter().map(|j| j.id.clone()).collect::<Vec<_>>();
    let jobs = look();
    assert_eq!(ids(&jobs), ["b1", "b2", "a1"], "none from before the start");
    assert_eq!(
        jobs[0],
        Job {
            id: "b1".into(),
            kind: JobKind::Command,
            description: Some("Run all tests".into()),
            started_at: at("09:03"),
        }
    );
    assert_eq!(jobs[2].kind, JobKind::Agent);
    assert_eq!(jobs[2].description.as_deref(), Some("Look around"));

    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&file)
        .unwrap();
    // A message of a running job, and a prompt that quotes a notice, end nothing.
    let queue =
        |text: String| json!({"type": "queue-operation", "operation": "enqueue", "content": text});
    writeln!(f, "{}", queue(notice("b1", ""))).unwrap();
    writeln!(f, "{}", queue(format!("look: {}", notice("b1", done)))).unwrap();
    assert_eq!(ids(&look()), ["b1", "b2", "a1"]);
    // Half a line counts once it is whole.
    let end = queue(notice("b1", done)).to_string();
    write!(f, "{}", &end[..40]).unwrap();
    assert_eq!(ids(&look()), ["b1", "b2", "a1"]);
    writeln!(f, "{}", &end[40..]).unwrap();
    assert_eq!(ids(&look()), ["b2", "a1"]);
    writeln!(
        f,
        "{}",
        result(&mut a, "09:07", "toolu_5", json!({"task_id": "b2"}))
    )
    .unwrap();
    let told = json!({"type": "attachment", "attachment": {"type": "queued_command", "prompt": notice("a1", done)}});
    writeln!(f, "{told}").unwrap();
    assert!(look().is_empty());
}
